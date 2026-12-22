//! One execution: `runs/<id>/` holds `run.json` (who started it, with which constraints, and
//! whether it ended), `log.jsonl` (every record the agent made, in order) and
//! `evidence/` (copies of the files it pointed at). The state of a run is the log
//! replayed; av only checks presence and format.

use crate::constraints;
use crate::xdg::{self, Project};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::io::Write;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Code {
    pub hash: String,
    pub dirty: bool,
}

impl Code {
    pub fn now(p: &Project) -> Code {
        let (hash, dirty) = xdg::code_version(&p.top);
        Code { hash, dirty }
    }
    pub fn show(&self) -> String {
        if self.dirty {
            format!("{} + 未提交改动", self.hash)
        } else {
            self.hash.clone()
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Ended {
    pub at: String,
    pub code: Code,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RunFile {
    pub id: String,
    pub root: String,
    pub started: String,
    pub code: Code,
    pub constraints: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ended: Option<Ended>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Outcome {
    Pass,
    Skip,
    Look,
    Error,
}

impl Outcome {
    pub fn word(self) -> &'static str {
        match self {
            Outcome::Pass => "过",
            Outcome::Skip => "跳过",
            Outcome::Look => "要你看",
            Outcome::Error => "跑不了",
        }
    }
}

/// One line of `log.jsonl`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Entry {
    Result {
        at: String,
        constraints: Vec<String>,
        outcome: Outcome,
        /// 理由, 建议 or 说明; empty for a pass.
        #[serde(default)]
        text: String,
        #[serde(default)]
        evidence: Vec<String>,
    },
    Temp {
        at: String,
        text: String,
        #[serde(default)]
        evidence: Vec<String>,
    },
    Change {
        at: String,
        constraint: String,
        text: String,
    },
    Review {
        at: String,
        /// One of [`VERDICTS`].
        verdict: String,
        text: String,
        #[serde(default)]
        evidence: Vec<String>,
    },
}

/// The verdicts `av review` accepts.
pub const VERDICTS: [&str; 3] = ["可信", "部分可信", "不可信"];

/// The last result of one constraint and how many results it got.
#[derive(Debug, Clone)]
pub struct Last {
    pub outcome: Outcome,
    pub text: String,
    /// Paths relative to the run directory.
    pub evidence: Vec<String>,
    pub count: usize,
}

#[derive(Debug, Clone)]
pub struct Temp {
    pub text: String,
    pub evidence: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct Review {
    pub verdict: String,
    pub text: String,
    pub evidence: Vec<String>,
}

/// The log replayed.
#[derive(Debug, Clone, Default)]
pub struct State {
    pub results: BTreeMap<String, Last>,
    pub temps: Vec<Temp>,
    /// `--change` notes per constraint, in the order recorded.
    pub changes: BTreeMap<String, Vec<String>>,
    pub review: Option<Review>,
}

pub struct Run {
    pub dir: PathBuf,
    pub file: RunFile,
}

impl Run {
    pub fn open(p: &Project, id: &str) -> Result<Run, String> {
        let ok = !id.is_empty() && id.chars().all(|c| c.is_ascii_digit() || c == '-');
        let dir = xdg::runs_dir(p).join(id);
        let path = dir.join("run.json");
        if !ok || !path.is_file() {
            return Err(format!("没有执行 {id}：先 av start 拿编号"));
        }
        let t = std::fs::read_to_string(&path).map_err(|e| format!("{}：{e}", path.display()))?;
        let file: RunFile =
            serde_json::from_str(&t).map_err(|e| format!("{}：格式不对：{e}", path.display()))?;
        Ok(Run { dir, file })
    }

    pub fn open_live(p: &Project, id: &str) -> Result<Run, String> {
        let r = Run::open(p, id)?;
        if r.file.ended.is_some() {
            return Err(format!("执行 {id} 已经结束，不再收登记：重新 av start"));
        }
        Ok(r)
    }

    pub fn save(&self) -> Result<(), String> {
        let path = self.dir.join("run.json");
        let tmp = self.dir.join("run.json.tmp");
        let t = serde_json::to_string_pretty(&self.file).map_err(|e| e.to_string())?;
        std::fs::write(&tmp, t + "\n").map_err(|e| format!("{}：{e}", tmp.display()))?;
        std::fs::rename(&tmp, &path).map_err(|e| format!("{}：{e}", path.display()))
    }

    pub fn append(&self, e: &Entry) -> Result<(), String> {
        let path = self.dir.join("log.jsonl");
        let line = serde_json::to_string(e).map_err(|e| e.to_string())? + "\n";
        let mut f = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&path)
            .map_err(|e| format!("{}：{e}", path.display()))?;
        f.write_all(line.as_bytes())
            .map_err(|e| format!("{}：{e}", path.display()))
    }

    pub fn state(&self) -> Result<State, String> {
        let path = self.dir.join("log.jsonl");
        let t = match std::fs::read_to_string(&path) {
            Ok(t) => t,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
            Err(e) => return Err(format!("{}：{e}", path.display())),
        };
        let mut s = State::default();
        for (n, line) in t.lines().enumerate().filter(|(_, l)| !l.trim().is_empty()) {
            let e: Entry = serde_json::from_str(line)
                .map_err(|e| format!("{} 第 {} 行格式不对：{e}", path.display(), n + 1))?;
            match e {
                Entry::Result {
                    constraints,
                    outcome,
                    text,
                    evidence,
                    ..
                } => {
                    for r in constraints {
                        let count = s.results.get(&r).map_or(0, |l| l.count) + 1;
                        s.results.insert(
                            r,
                            Last {
                                outcome,
                                text: text.clone(),
                                evidence: evidence.clone(),
                                count,
                            },
                        );
                    }
                }
                Entry::Temp { text, evidence, .. } => s.temps.push(Temp { text, evidence }),
                Entry::Change {
                    constraint, text, ..
                } => s.changes.entry(constraint).or_default().push(text),
                Entry::Review {
                    verdict,
                    text,
                    evidence,
                    ..
                } => {
                    s.review = Some(Review {
                        verdict,
                        text,
                        evidence,
                    })
                }
            }
        }
        Ok(s)
    }

    /// Copy each evidence path (file or directory) into `evidence/` under a unique name;
    /// returns the copies relative to the run directory. Check existence first with
    /// [`check_evidence`], so a missing path records nothing.
    pub fn keep_evidence(&self, paths: &[PathBuf]) -> Result<Vec<String>, String> {
        let dir = self.dir.join("evidence");
        std::fs::create_dir_all(&dir).map_err(|e| format!("{}：{e}", dir.display()))?;
        let mut out = Vec::new();
        for p in paths {
            let base = p
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_else(|| "evidence".into());
            let mut n = 1;
            loop {
                let name = if n == 1 {
                    base.clone()
                } else {
                    format!("{n}-{base}")
                };
                let dest = dir.join(&name);
                match claim(&dest, p.is_dir()) {
                    Ok(true) => {
                        copy_into(p, &dest)?;
                        out.push(format!("evidence/{name}"));
                        break;
                    }
                    Ok(false) => n += 1,
                    Err(e) => return Err(format!("{}：{e}", dest.display())),
                }
            }
        }
        Ok(out)
    }
}

/// Every evidence path exists, or the error names the missing ones.
pub fn check_evidence(paths: &[PathBuf]) -> Result<(), String> {
    let missing: Vec<String> = paths
        .iter()
        .filter(|p| !p.exists())
        .map(|p| p.display().to_string())
        .collect();
    if missing.is_empty() {
        Ok(())
    } else {
        Err(format!("证据不存在：{}", missing.join("、")))
    }
}

/// Atomically take a name: false when it is already taken.
fn claim(dest: &Path, dir: bool) -> std::io::Result<bool> {
    let r = if dir {
        std::fs::create_dir(dest)
    } else {
        std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(dest)
            .map(|_| ())
    };
    match r {
        Ok(()) => Ok(true),
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => Ok(false),
        Err(e) => Err(e),
    }
}

fn copy_into(src: &Path, dest: &Path) -> Result<(), String> {
    if src.is_dir() {
        let rd = std::fs::read_dir(src).map_err(|e| format!("{}：{e}", src.display()))?;
        for e in rd.flatten() {
            let to = dest.join(e.file_name());
            if e.path().is_dir() {
                std::fs::create_dir_all(&to).map_err(|e| format!("{}：{e}", to.display()))?;
            }
            copy_into(&e.path(), &to)?;
        }
        Ok(())
    } else {
        std::fs::copy(src, dest)
            .map(|_| ())
            .map_err(|e| format!("复制 {} 失败：{e}", src.display()))
    }
}

/// Allocate `MMDD-NN` (local date, per project per day) and create its directory.
/// Creating the directory is the claim: two concurrent starts cannot both create it.
pub fn allocate(p: &Project) -> Result<(String, PathBuf), String> {
    let runs = xdg::runs_dir(p);
    std::fs::create_dir_all(&runs).map_err(|e| format!("{}：{e}", runs.display()))?;
    let day = chrono::Local::now().format("%m%d").to_string();
    let prefix = format!("{day}-");
    let mut n = std::fs::read_dir(&runs)
        .map_err(|e| format!("{}：{e}", runs.display()))?
        .flatten()
        .filter_map(|e| {
            e.file_name()
                .to_string_lossy()
                .strip_prefix(&prefix)
                .and_then(|s| s.parse::<u32>().ok())
        })
        .max()
        .unwrap_or(0);
    loop {
        n += 1;
        let id = format!("{day}-{n:02}");
        let dir = runs.join(&id);
        match claim(&dir, true) {
            Ok(true) => return Ok((id, dir)),
            Ok(false) => continue,
            Err(e) => return Err(format!("{}：{e}", dir.display())),
        }
    }
}

/// `av start`: load the constraints, allocate an id, write `run.json`; returns the text to print.
pub fn start(p: &Project) -> Result<String, String> {
    let (constraints, errors) = constraints::load(&p.root);
    if !errors.is_empty() {
        return Err(format_errors(&errors));
    }
    let (id, dir) = allocate(p)?;
    let code = Code::now(p);
    let run = Run {
        dir,
        file: RunFile {
            id: id.clone(),
            root: p.root.to_string_lossy().to_string(),
            started: xdg::now(),
            code: code.clone(),
            constraints: constraints.iter().map(|r| r.id.clone()).collect(),
            ended: None,
        },
    };
    run.save()?;
    let mut o = format!(
        "执行 {id}｜代码 {}｜{} 条约束\n",
        code.show(),
        constraints.len()
    );
    let (required, optional): (Vec<_>, Vec<_>) = constraints.iter().partition(|r| r.required());
    if !required.is_empty() {
        let of = |k: &str| required.iter().filter(|r| r.kind == k).count();
        let tests: usize = required.iter().map(|r| r.tests.len()).sum();
        let names = if tests > 0 {
            format!("（名单共 {tests} 个测试）")
        } else {
            String::new()
        };
        o.push_str(&format!(
            "\n必跑 {} 条：static {}、test {}{names}\n  一次跑完：python3 -I <skill>/scripts/required.py --root {} --out <证据目录>\n",
            required.len(),
            of("static"),
            of("test"),
            p.root.display()
        ));
    }
    if !optional.is_empty() {
        o.push_str(&format!(
            "\n可选 {} 条：逐条判 remove_when、update_when、skip_when\n",
            optional.len()
        ));
        for r in &optional {
            o.push_str(&format!("\n{}（{}）\n", r.id, r.kind));
            for k in constraints::SHOWN {
                if let Some(v) = r.field(k) {
                    o.push_str(&format!("  {k}: {}\n", indent(v)));
                }
            }
        }
    }
    Ok(o)
}

/// `av list --json`: every constraint with every field (`null` when not written), read by the
/// same rules as `start`; a format error refuses the whole list.
pub fn list_json(p: &Project) -> Result<String, String> {
    let (constraints, errors) = constraints::load(&p.root);
    if !errors.is_empty() {
        return Err(format_errors(&errors));
    }
    let text = |r: &constraints::Constraint, k: &str| {
        r.field(k)
            .map_or(serde_json::Value::Null, serde_json::Value::from)
    };
    let list = |v: &[String]| {
        if v.is_empty() {
            serde_json::Value::Null
        } else {
            serde_json::Value::from(v.to_vec())
        }
    };
    let items: Vec<serde_json::Value> = constraints
        .iter()
        .map(|r| {
            let mut m = serde_json::Map::new();
            m.insert("id".into(), r.id.clone().into());
            m.insert("type".into(), r.kind.clone().into());
            m.insert(
                "path".into(),
                format!(".agents/verify/constraints/{}", r.id).into(),
            );
            m.insert("constraint".into(), r.constraint.clone().into());
            m.insert("why".into(), r.why.clone().into());
            for k in [
                "command",
                "setup",
                "skip_when",
                "update_when",
                "remove_when",
                "existing",
            ] {
                m.insert(k.into(), text(r, k));
            }
            m.insert("gaps".into(), list(&r.gaps));
            m.insert("tests".into(), list(&r.tests));
            serde_json::Value::Object(m)
        })
        .collect();
    serde_json::to_string_pretty(&items).map_err(|e| e.to_string())
}

/// Multi-line values continue under their field.
fn indent(v: &str) -> String {
    v.trim_end().replace('\n', "\n    ")
}

pub fn format_errors(errors: &[String]) -> String {
    let mut o = format!("约束格式不对（{} 处），没有开始：\n", errors.len());
    for e in errors {
        o.push_str(&format!("  {e}\n"));
    }
    o.trim_end().to_string()
}

/// What `av record` was asked to record.
pub enum Ask {
    Result {
        constraints: Vec<String>,
        outcome: Outcome,
        text: String,
    },
    Temp(String),
    Change {
        constraint: String,
        text: String,
    },
}

fn non_empty(what: &str, t: &str) -> Result<(), String> {
    if t.trim().is_empty() {
        Err(format!("{what}是空的：写一句"))
    } else {
        Ok(())
    }
}

pub fn record(p: &Project, id: &str, ask: Ask, evidence: &[PathBuf]) -> Result<String, String> {
    let run = Run::open_live(p, id)?;
    match &ask {
        Ask::Result {
            constraints: ids,
            outcome,
            text,
        } => {
            if ids.is_empty() {
                return Err("写要登记的约束 <领域>/<名字>，可写多条".into());
            }
            match outcome {
                Outcome::Pass => {}
                Outcome::Skip => non_empty("跳过的理由", text)?,
                Outcome::Look => non_empty("建议", text)?,
                Outcome::Error => non_empty("跑不了的说明", text)?,
            }
            let unknown: Vec<&str> = ids
                .iter()
                .filter(|r| !constraints::exists(&p.root, r))
                .map(String::as_str)
                .collect();
            if !unknown.is_empty() {
                return Err(format!(
                    "没有这些约束：{}（.agents/verify/constraints/<领域>/<名字>/constraint.yaml）",
                    unknown.join("、")
                ));
            }
        }
        Ask::Temp(text) => non_empty("临时测试验了什么", text)?,
        Ask::Change { constraint, text } => {
            if !constraints::valid_id(constraint) {
                return Err(format!("约束名 {constraint} 不对：写成 <领域>/<名字>"));
            }
            non_empty("改动说明", text)?;
            if !evidence.is_empty() {
                return Err("--change 不收 --evidence".into());
            }
        }
    }
    check_evidence(evidence)?;
    let kept = run.keep_evidence(evidence)?;
    let at = xdg::now();
    let ev_note = if kept.is_empty() {
        String::new()
    } else {
        format!("，证据 {} 份", kept.len())
    };
    let (entry, msg) = match ask {
        Ask::Result {
            constraints: mut ids,
            outcome,
            text,
        } => {
            let mut seen = std::collections::BTreeSet::new();
            ids.retain(|r| seen.insert(r.clone()));
            let msg = match outcome {
                Outcome::Pass => format!("已登记 {}：{}", outcome.word(), ids.join("、")),
                _ => format!(
                    "已登记 {}（{}）：{}",
                    outcome.word(),
                    text.trim(),
                    ids.join("、")
                ),
            };
            (
                Entry::Result {
                    at,
                    constraints: ids,
                    outcome,
                    text,
                    evidence: kept,
                },
                msg,
            )
        }
        Ask::Temp(text) => {
            let msg = format!("已登记临时测试：{}", text.trim());
            (
                Entry::Temp {
                    at,
                    text,
                    evidence: kept,
                },
                msg,
            )
        }
        Ask::Change { constraint, text } => {
            let msg = format!("已登记约束改动说明：{constraint}");
            (
                Entry::Change {
                    at,
                    constraint,
                    text,
                },
                msg,
            )
        }
    };
    run.append(&entry)?;
    Ok(format!("{msg}{ev_note}"))
}

pub fn review(
    p: &Project,
    id: &str,
    verdict: Option<&str>,
    text: Option<&str>,
    evidence: &[PathBuf],
) -> Result<String, String> {
    let run = Run::open_live(p, id)?;
    let usage = "av review <编号> <可信|部分可信|不可信> \"<说明>\"";
    let verdict = match verdict.map(str::trim) {
        None | Some("") => {
            return Err(format!(
                "缺结论：要是 {} 之一（{usage}）",
                VERDICTS.join("、")
            ))
        }
        Some(v) if !VERDICTS.contains(&v) => {
            return Err(format!(
                "结论是 {v}：只能是 {} 之一（{usage}）",
                VERDICTS.join("、")
            ))
        }
        Some(v) => v,
    };
    let text = text.unwrap_or("");
    non_empty("审视说明", text)?;
    check_evidence(evidence)?;
    let kept = run.keep_evidence(evidence)?;
    let n = kept.len();
    run.append(&Entry::Review {
        at: xdg::now(),
        verdict: verdict.to_string(),
        text: text.to_string(),
        evidence: kept,
    })?;
    Ok(if n == 0 {
        format!("已登记审视：{verdict}")
    } else {
        format!("已登记审视：{verdict}，证据 {n} 份")
    })
}
