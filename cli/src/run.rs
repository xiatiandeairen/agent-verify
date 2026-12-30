//! One execution: `runs/<id>/` holds `run.json` (who started it, with which constraints, and
//! whether it ended), `log.jsonl` (every record the agent made, in order) and
//! `evidence/` (copies of the files it pointed at). The state of a run is the log
//! replayed; av only checks presence and format.

use crate::lang::{say, Lang};
use crate::xdg::{self, Project};
use crate::{constraints, report};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::io::Write;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Code {
    /// Short HEAD; empty without git.
    pub hash: String,
    /// The work tree has uncommitted or untracked changes.
    pub dirty: bool,
    /// Why the two above do not tell the whole version.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unknown: Option<String>,
}

impl Code {
    pub fn now(p: &Project, lang: Lang) -> Code {
        let Some(top) = &p.top else {
            return Code {
                hash: String::new(),
                dirty: false,
                unknown: Some(say!(
                    lang,
                    "没有版本信息（{}）",
                    "no code version ({})",
                    xdg::no_git(lang)
                )),
            };
        };
        let hash = xdg::git(top, &["rev-parse", "--short", "HEAD"])
            .map(|h| h.trim().to_string())
            .unwrap_or_else(|_| lang.pick("（无提交）", "(no commit)").into());
        let (dirty, unknown) = match xdg::git_in(lang, top, &["status", "--porcelain"]) {
            Ok(s) => (!s.trim().is_empty(), None),
            Err(e) => (
                false,
                Some(say!(
                    lang,
                    "，查不到有没有未提交的改动：{e}",
                    ", could not tell whether anything is uncommitted: {e}"
                )),
            ),
        };
        Code {
            hash,
            dirty,
            unknown,
        }
    }
    pub fn show(&self, lang: Lang) -> String {
        if let Some(why) = &self.unknown {
            format!("{}{why}", self.hash)
        } else if self.dirty {
            say!(
                lang,
                "{} + 未提交改动",
                "{} + uncommitted changes",
                self.hash
            )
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
    /// Called `rules` in records from before the rename, as in [`Entry`]; they are still read.
    #[serde(alias = "rules")]
    pub constraints: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ended: Option<Ended>,
    /// What the change achieved, in the words of `av end --title`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// What the user reads this run in; Chinese is left out, as in records from before the choice.
    #[serde(default, skip_serializing_if = "Lang::is_default")]
    pub lang: Lang,
}

impl RunFile {
    /// `run.json` of the run directory `dir`.
    pub fn read(dir: &Path) -> Result<RunFile, String> {
        let path = dir.join("run.json");
        let t = std::fs::read_to_string(&path).map_err(|e| format!("{}：{e}", path.display()))?;
        serde_json::from_str(&t).map_err(|e| format!("{}：格式不对：{e}", path.display()))
    }
}

/// One thing that was seen, next to what shows it.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Step {
    pub text: String,
    /// Relative to the run directory; None when the agent said there is none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub evidence: Option<String>,
}

/// A claim the reviewer found its evidence does not carry.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Doubt {
    /// A constraint id, or `T<n>` for the n-th temporary test.
    pub on: String,
    pub text: String,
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
    pub fn word(self, lang: Lang) -> &'static str {
        match self {
            Outcome::Pass => lang.pick("过", "passed"),
            Outcome::Skip => lang.pick("跳过", "skipped"),
            Outcome::Look => lang.pick("要你看", "needs your look"),
            Outcome::Error => lang.pick("跑不了", "could not run"),
        }
    }
}

/// One line of `log.jsonl`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Entry {
    Result {
        at: String,
        #[serde(alias = "rules")]
        constraints: Vec<String>,
        outcome: Outcome,
        /// 理由, 建议 or 说明; empty for a pass.
        #[serde(default)]
        text: String,
        #[serde(default)]
        evidence: Vec<String>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        steps: Vec<Step>,
    },
    Temp {
        at: String,
        text: String,
        #[serde(default)]
        evidence: Vec<String>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        steps: Vec<Step>,
    },
    /// Something nobody verified, and what stands in for it.
    Gap {
        at: String,
        text: String,
        instead: String,
    },
    Change {
        at: String,
        #[serde(alias = "rule")]
        constraint: String,
        text: String,
    },
    Review {
        at: String,
        /// One of [`VERDICTS`]; empty in records from before there were verdicts.
        #[serde(default)]
        verdict: String,
        text: String,
        #[serde(default)]
        evidence: Vec<String>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        doubts: Vec<Doubt>,
    },
}

/// The verdicts `av review` accepts.
pub const VERDICTS: [&str; 3] = ["可信", "部分可信", "不可信"];

/// The same verdicts for a user who reads English. The record keeps the ones above.
const VERDICTS_EN: [&str; 3] = ["trusted", "partly-trusted", "not-trusted"];

/// What `av review` takes, in the language of the run.
pub fn verdicts(lang: Lang) -> [&'static str; 3] {
    match lang {
        Lang::Zh => VERDICTS,
        Lang::En => VERDICTS_EN,
    }
}

/// The verdict to record for one given in either language.
fn verdict_of(given: &str) -> Option<&'static str> {
    let at = |of: [&str; 3]| of.iter().position(|v| *v == given);
    at(VERDICTS)
        .or_else(|| at(VERDICTS_EN))
        .map(|n| VERDICTS[n])
}

/// A recorded verdict as the reader of `lang` sees it. Records from before there were verdicts
/// have an empty one.
pub fn verdict_word(recorded: &str, lang: Lang) -> &str {
    match (lang, recorded) {
        (Lang::En, "可信") => "Trusted",
        (Lang::En, "部分可信") => "Partly trusted",
        (Lang::En, "不可信") => "Not trusted",
        _ => recorded,
    }
}

/// The last result of one constraint and how many results it got.
#[derive(Debug, Clone)]
pub struct Last {
    pub at: String,
    pub outcome: Outcome,
    pub text: String,
    /// Paths relative to the run directory.
    pub evidence: Vec<String>,
    pub steps: Vec<Step>,
    pub count: usize,
}

#[derive(Debug, Clone)]
pub struct Temp {
    pub text: String,
    pub evidence: Vec<String>,
    pub steps: Vec<Step>,
}

#[derive(Debug, Clone)]
pub struct Review {
    pub verdict: String,
    pub text: String,
    pub evidence: Vec<String>,
    pub doubts: Vec<Doubt>,
}

/// The log replayed.
#[derive(Debug, Clone, Default)]
pub struct State {
    pub results: BTreeMap<String, Last>,
    pub temps: Vec<Temp>,
    /// What was not verified, and what stands in for it.
    pub gaps: Vec<(String, String)>,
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
        let file = RunFile::read(&dir)?;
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
        self.replay(&self.log()?)
    }

    /// The state while someone may be recording: a last line without its line end is still
    /// being written and left out.
    pub fn written(&self) -> Result<State, String> {
        let t = self.log()?;
        self.replay(t.rfind('\n').map_or("", |end| &t[..end]))
    }

    fn log(&self) -> Result<String, String> {
        let path = self.dir.join("log.jsonl");
        // By bytes: a line being written may end inside a character.
        match std::fs::read(&path) {
            Ok(t) => Ok(String::from_utf8_lossy(&t).to_string()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(String::new()),
            Err(e) => Err(format!("{}：{e}", path.display())),
        }
    }

    fn replay(&self, t: &str) -> Result<State, String> {
        let path = self.dir.join("log.jsonl");
        let mut s = State::default();
        for (n, line) in t.lines().enumerate().filter(|(_, l)| !l.trim().is_empty()) {
            let e: Entry = serde_json::from_str(line)
                .map_err(|e| format!("{} 第 {} 行格式不对：{e}", path.display(), n + 1))?;
            match e {
                Entry::Result {
                    at,
                    constraints,
                    outcome,
                    text,
                    evidence,
                    steps,
                } => {
                    for r in constraints {
                        let count = s.results.get(&r).map_or(0, |l| l.count) + 1;
                        s.results.insert(
                            r,
                            Last {
                                at: at.clone(),
                                outcome,
                                text: text.clone(),
                                evidence: evidence.clone(),
                                steps: steps.clone(),
                                count,
                            },
                        );
                    }
                }
                Entry::Temp {
                    text,
                    evidence,
                    steps,
                    ..
                } => s.temps.push(Temp {
                    text,
                    evidence,
                    steps,
                }),
                Entry::Gap { text, instead, .. } => s.gaps.push((text, instead)),
                Entry::Change {
                    constraint, text, ..
                } => s.changes.entry(constraint).or_default().push(text),
                Entry::Review {
                    verdict,
                    text,
                    evidence,
                    doubts,
                    ..
                } => {
                    s.review = Some(Review {
                        verdict,
                        text,
                        evidence,
                        doubts,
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
                // The same thing recorded again is the copy already kept, under the name it has.
                if same(p, &dest) {
                    out.push(format!("evidence/{name}"));
                    break;
                }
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

/// Whether two files, or two directories with all that is in them, hold the same bytes.
fn same(a: &Path, b: &Path) -> bool {
    if a.is_dir() != b.is_dir() || !b.exists() {
        return false;
    }
    if !a.is_dir() {
        let size = |p: &Path| std::fs::metadata(p).map(|m| m.len()).ok();
        let read = |p: &Path| std::fs::read(p).ok();
        return size(a) == size(b) && read(a).is_some() && read(a) == read(b);
    }
    let names = |d: &Path| -> Vec<std::ffi::OsString> {
        let mut all: Vec<_> = std::fs::read_dir(d)
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.file_name())
            .collect();
        all.sort();
        all
    };
    let kids = names(a);
    kids == names(b) && kids.iter().all(|k| same(&a.join(k), &b.join(k)))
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
pub fn start(p: &Project, lang: &str) -> Result<String, String> {
    let lang = Lang::parse(lang).ok_or_else(|| {
        format!(
            "--lang 是 {lang}：只能是 {} 之一（用户说中文写 zh，说英文写 en）",
            Lang::NAMES.join("、")
        )
    })?;
    let (constraints, errors) = constraints::load(&p.root);
    if !errors.is_empty() {
        return Err(format_errors(p, &errors));
    }
    let (id, dir) = allocate(p)?;
    let code = Code::now(p, lang);
    let run = Run {
        dir,
        file: RunFile {
            id: id.clone(),
            root: p.root.to_string_lossy().to_string(),
            started: xdg::now(),
            code: code.clone(),
            constraints: constraints.iter().map(|r| r.id.clone()).collect(),
            ended: None,
            title: None,
            lang,
        },
    };
    run.save()?;
    let mut o = format!(
        "执行 {id}｜代码 {}｜{} 条约束\n",
        code.show(Lang::Zh),
        constraints.len()
    );
    o.push_str(&format!(
        "{}\n",
        progress(p, lang, &constraints, 0, &State::default(), false)
    ));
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
            "\n必跑 {} 条：static {}、test {}{names}\n  一次跑完：{}\n",
            required.len(),
            of("static"),
            of("test"),
            batch(p, &id)
        ));
    } else if p.root.join(constraints::TESTS_SCRIPT).is_file() {
        o.push_str(&format!(
            "\n没有 static、test 约束，编译和测试照样跑一次：{}\n",
            batch(p, &id)
        ));
    }
    if !optional.is_empty() {
        o.push_str(&format!(
            "\n可选 {} 条：每条都要登记，不能不管。先对照这次改动看：\n  \
             符合该删除、该更新的，先改约束；符合可跳过的，跳过；没列出的条件就是没写；都不符合的照做\n  \
             登记四选一：\n    \
             --pass --step \"<看到了什么>\" [证据路径]  做了，符合要求；一步一条，没有证据就不写路径\n    \
             --skip \"<理由>\"               符合可跳过，理由写这次改动的事实\n    \
             --look --advice \"<建议>\"      要用户看或用户定；能自己改好的先改代码\n    \
             --error \"<说明>\"              检查跑不起来，和代码对错无关\n",
            optional.len()
        ));
        for r in &optional {
            o.push_str(&format!("\n{}（{}）\n", r.id, r.kind));
            for (i, a) in r.answers() {
                if i.key != "command" {
                    o.push_str(&crate::edit::indented(&a.show(i.label)));
                }
            }
            let how = match (r.kind.as_str(), r.command()) {
                (_, Some(c)) => format!("跑 {c}"),
                ("render", _) => {
                    "按造场景渲染，看图和数据对照要求判；证据是渲染出来的图和数据。画不出来算检查出错，不算过".into()
                }
                ("spec-review", _) => {
                    "拿要求逐句对照这次的 diff，判每句有没有被违反；证据是逐句的判断和依据".into()
                }
                ("e2e", _) => "在真实的应用里照要求走一遍；证据是过程截图或日志".into(),
                _ => "备好证据交给用户看，登记用 --look，建议写你的倾向".into(),
            };
            o.push_str(&format!(
                "  照做：{how}\n  登记：{} record {id} {} <四选一>\n",
                p.av, r.id
            ));
        }
    }
    Ok(o)
}

/// av does not know where the skill is installed.
pub const SKILL_DIR: &str = "<skill> 换成 agent-verify skill 的目录";

/// The command that runs every required constraint.
fn batch(p: &Project, id: &str) -> String {
    format!(
        "python3 -I <skill>/scripts/required.py --root {} --run {id}{}（{SKILL_DIR}）",
        crate::edit::quoted(&p.root),
        p.with_av()
    )
}

/// `av list --json`: every constraint with every field (`null` when not written), read by the
/// same rules as `start`; a format error refuses the whole list.
pub fn list_json(p: &Project) -> Result<String, String> {
    let (constraints, errors) = constraints::load(&p.root);
    if !errors.is_empty() {
        return Err(format_errors(p, &errors));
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
            m.insert("command".into(), r.command().into());
            for k in [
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

pub fn format_errors(p: &Project, errors: &[String]) -> String {
    let mut o = format!("约束格式不对（{} 处）：\n", errors.len());
    for e in errors {
        o.push_str(&format!("  {e}\n"));
    }
    o.push_str(&format!(
        "constraint.yaml 里的用 {av} set <约束> 看、加 --fill 改：只写要改的项，没写的项原样保留，写空才删掉",
        av = p.av
    ));
    o
}

/// What `av record` was asked to record.
pub enum Ask {
    Result {
        constraints: Vec<String>,
        outcome: Outcome,
        text: String,
    },
    Temp(String),
    /// Constraints, each with why it changed.
    Changes(Vec<(String, String)>),
    /// What was not verified, and what stands in for it.
    Gaps(Vec<(String, String)>),
}

/// A `--step` as given: what was seen, and the file or directory that shows it.
pub type Seen = (String, Option<PathBuf>);

fn non_empty(what: &str, t: &str) -> Result<(), String> {
    if t.trim().is_empty() {
        Err(format!("{what}是空的：写一句"))
    } else {
        Ok(())
    }
}

pub fn record(
    p: &Project,
    id: &str,
    ask: Ask,
    evidence: &[PathBuf],
    seen: &[Seen],
) -> Result<String, String> {
    let run = Run::open_live(p, id)?;
    let takes_steps = match &ask {
        Ask::Result { outcome, .. } => *outcome != Outcome::Skip,
        Ask::Temp(_) => true,
        Ask::Changes(_) | Ask::Gaps(_) => false,
    };
    if !seen.is_empty() && !takes_steps {
        return Err("--step 只跟 --pass、--look、--error、--temp 一起用".into());
    }
    // First, so that a constraint taken for evidence is named rather than missed.
    for (text, path) in seen {
        non_empty("--step 看到了什么", text)?;
        let Some(path) = path else { continue };
        check_evidence(std::slice::from_ref(path)).map_err(|e| {
            if constraints::exists(&p.root, &path.to_string_lossy()) {
                format!("{e}。它是约束：约束写在 --step 前面")
            } else {
                e
            }
        })?;
    }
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
        Ask::Changes(changes) => {
            for (constraint, text) in changes {
                if !constraints::valid_id(constraint) {
                    return Err(format!("约束名 {constraint} 不对：写成 <领域>/<名字>"));
                }
                non_empty("改动说明", text)?;
            }
            if !evidence.is_empty() {
                return Err("--change 不收 --evidence".into());
            }
        }
        Ask::Gaps(gaps) => {
            for (text, instead) in gaps {
                non_empty("没验证什么", text)?;
                non_empty("现在靠什么", instead)?;
            }
            if !evidence.is_empty() {
                return Err("--gap 不收 --evidence：有证据的登记成 --temp".into());
            }
        }
    }
    check_evidence(evidence)?;
    let kept = run.keep_evidence(evidence)?;
    let mut steps = Vec::new();
    for (text, path) in seen {
        let kept = run.keep_evidence(path.as_slice())?;
        steps.push(Step {
            text: text.trim().to_string(),
            evidence: kept.into_iter().next(),
        });
    }
    let at = xdg::now();
    let mut ev_note = match kept.len() {
        0 => String::new(),
        n => format!("，证据 {n} 份"),
    };
    if !steps.is_empty() {
        let bare = steps.iter().filter(|s| s.evidence.is_none()).count();
        ev_note += &format!("，{} 步", steps.len());
        if bare > 0 {
            ev_note += &format!("（{bare} 步没留证据，报告里照实显示）");
        }
    }
    let (entries, msg): (Vec<Entry>, String) = match ask {
        Ask::Result {
            constraints: mut ids,
            outcome,
            text,
        } => {
            let mut seen = std::collections::BTreeSet::new();
            ids.retain(|r| seen.insert(r.clone()));
            // The report speaks to the user, this to the agent.
            let word = match outcome {
                Outcome::Look => "要用户看",
                o => o.word(Lang::Zh),
            };
            let msg = match outcome {
                Outcome::Pass => format!("已登记 {}：{}", word, ids.join("、")),
                _ => format!("已登记 {}（{}）：{}", word, text.trim(), ids.join("、")),
            };
            (
                vec![Entry::Result {
                    at,
                    constraints: ids,
                    outcome,
                    text,
                    evidence: kept,
                    steps,
                }],
                msg,
            )
        }
        Ask::Temp(text) => {
            let n = run.state()?.temps.len() + 1;
            let msg = format!("已登记临时测试 T{n}：{}", text.trim());
            (
                vec![Entry::Temp {
                    at,
                    text,
                    evidence: kept,
                    steps,
                }],
                msg,
            )
        }
        Ask::Gaps(gaps) => {
            let all: Vec<&str> = gaps.iter().map(|g| g.0.trim()).collect();
            let msg = format!("已登记没验证的：{}", all.join("；"));
            let entries = gaps
                .iter()
                .map(|(text, instead)| Entry::Gap {
                    at: at.clone(),
                    text: text.clone(),
                    instead: instead.clone(),
                })
                .collect();
            (entries, msg)
        }
        Ask::Changes(changes) => {
            let all: Vec<&str> = changes.iter().map(|c| c.0.as_str()).collect();
            let msg = format!("已登记约束改动说明：{}", all.join("、"));
            let entries = changes
                .iter()
                .map(|(constraint, text)| Entry::Change {
                    at: at.clone(),
                    constraint: constraint.clone(),
                    text: text.clone(),
                })
                .collect();
            (entries, msg)
        }
    };
    for entry in &entries {
        run.append(entry)?;
    }
    Ok(format!("{msg}{ev_note}\n{}", left(p, &run, false)))
}

/// How many of the names of what is left are printed after each record.
const LEFT_SHOWN: usize = 12;

/// Where the run is, for the agent to pass on as it is. Only what is recorded counts: av cannot
/// see work under way, and a result that is no pass is named. `errors`: problems in constraint
/// files, whose constraints are missing from the counts. `reviewed`: nothing came after the review.
fn progress(
    p: &Project,
    lang: Lang,
    constraints: &[constraints::Constraint],
    errors: usize,
    state: &State,
    reviewed: bool,
) -> String {
    const DONE: &str = "✓";
    const OPEN: &str = "·";
    let mark = |done: bool| if done { DONE } else { OPEN };
    let group = |required: bool, name: &str| {
        let of: Vec<_> = constraints
            .iter()
            .filter(|c| c.required() == required)
            .collect();
        let got: Vec<Outcome> = of
            .iter()
            .filter_map(|c| state.results.get(&c.id).map(|l| l.outcome))
            .collect();
        let rest = report::not_passed(lang, |w| got.iter().filter(|x| **x == w).count());
        let rest = if rest.is_empty() {
            String::new()
        } else {
            say!(lang, "（{}）", " ({})", lang.list(&rest))
        };
        let count = if of.is_empty() {
            lang.pick("没有", "none").into()
        } else {
            format!("{}/{}{rest}", got.len(), of.len())
        };
        (
            errors == 0 && got.len() == of.len(),
            format!("{name} {count}"),
        )
    };
    let temps = state.temps.len();
    let (required, required_text) = group(true, lang.pick("必跑", "Required"));
    let (optional, optional_text) = group(false, lang.pick("可选", "Optional"));
    let all = required && optional;

    let mut steps = vec![(DONE, lang.pick("开始", "Start").to_string())];
    if errors > 0 {
        steps.push((
            OPEN,
            say!(
                lang,
                "改好约束格式（{errors} 处）",
                "Fix constraint files ({errors})"
            ),
        ));
    }
    let tests_only = errors == 0
        && !constraints.iter().any(|c| c.required())
        && p.root.join(constraints::TESTS_SCRIPT).is_file();
    steps.push(match (tests_only, temps) {
        (false, _) => (mark(required), required_text),
        // The batch still builds and tests. Its result is a temporary test like any other, so
        // av does not know which one it is, let alone how it went.
        (true, 0) => (OPEN, lang.pick("编译和测试", "Build and test").into()),
        (true, _) => {
            let text = lang.pick(
                "编译和测试（结果看临时测试）",
                "Build and test (result under one-off tests)",
            );
            ("–", text.into())
        }
    });
    steps.push((mark(optional), optional_text));
    steps.push(match (temps, all, state.review.is_some()) {
        (0, _, true) => (
            DONE,
            lang.pick("临时测试 没有", "One-off tests none").into(),
        ),
        (0, true, false) => {
            let text = lang.pick(
                "临时测试（没有就到审视）",
                "One-off tests (review next if none)",
            );
            (OPEN, text.into())
        }
        (0, false, false) => (OPEN, lang.pick("临时测试", "One-off tests").into()),
        (n, ..) => (
            mark(all),
            say!(lang, "临时测试 {n} 条", "One-off tests {n}"),
        ),
    });
    let verdict = state
        .review
        .as_ref()
        .map(|r| verdict_word(&r.verdict, lang));
    steps.push(match verdict {
        Some(v) if reviewed => (DONE, say!(lang, "审视（{v}）", "Review ({v})")),
        Some(v) => (
            OPEN,
            say!(
                lang,
                "审视（{v}，之后又有登记）",
                "Review ({v}, more recorded since)"
            ),
        ),
        None => (OPEN, lang.pick("审视", "Review").into()),
    });
    steps.push((OPEN, lang.pick("交付", "Deliver").into()));

    let now = steps.iter().position(|(m, _)| *m == OPEN);
    let line: Vec<String> = steps
        .iter()
        .enumerate()
        .map(|(n, (m, text))| format!("{} {text}", if Some(n) == now { "▸" } else { m }))
        .collect();
    format!(
        "进度，换阶段时原样发给用户，后面接一句正在做什么：\n  {}",
        line.join(" ")
    )
}

/// What this run still needs before it can end. Everything is already recorded when this is
/// asked, so whatever cannot be read is left out instead of failing. `reviewed`: the last thing
/// recorded is the review.
fn left(p: &Project, run: &Run, reviewed: bool) -> String {
    let lang = run.file.lang;
    let (constraints, errors) = constraints::load(&p.root);
    let Ok(state) = run.state() else {
        return String::new();
    };
    let done = |c: &&constraints::Constraint| state.results.contains_key(&c.id);
    let count = |required: bool| {
        let of: Vec<_> = constraints
            .iter()
            .filter(|c| c.required() == required)
            .collect();
        (of.iter().filter(|c| done(c)).count(), of.len())
    };
    let (r, rs) = count(true);
    let mut t = format!(
        "{}\n",
        progress(p, lang, &constraints, errors.len(), &state, reviewed)
    );
    if !errors.is_empty() {
        t.push_str(&format!(
            "另有 {} 处格式不对，结束前要改好：{} list\n",
            errors.len(),
            p.av
        ));
        if constraints.is_empty() {
            return t;
        }
    }
    let open: Vec<_> = constraints.iter().filter(|c| !done(c)).collect();
    let id = &run.file.id;
    if !open.is_empty() {
        t.push_str(&format!("还没登记 {} 条：\n", open.len()));
        for c in open.iter().take(LEFT_SHOWN) {
            t.push_str(&format!("  {}（{}）\n", c.id, c.kind));
        }
        if open.len() > LEFT_SHOWN {
            t.push_str(&format!("  ……另外 {} 条\n", open.len() - LEFT_SHOWN));
        }
        if r < rs {
            t.push_str(&format!("其中必跑的一次跑完：{}\n", batch(p, id)));
        }
        return t;
    }
    let of = |w: Outcome| {
        constraints
            .iter()
            .filter(|c| state.results[&c.id].outcome == w)
            .count()
    };
    t.push_str(&format!(
        "都登记了：过 {}、跳过 {}、要用户看 {}、跑不了 {}\n",
        of(Outcome::Pass),
        of(Outcome::Skip),
        of(Outcome::Look),
        of(Outcome::Error)
    ));
    // `end` closes the run, so a missing reason can only be added now.
    let changes = report::constraint_changes(p, Lang::Zh).constraints;
    let silent: Vec<_> = changes
        .iter()
        .filter(|(c, _)| !state.changes.contains_key(*c))
        .collect();
    if !silent.is_empty() {
        t.push_str(&format!(
            "{} 条约束改过还没写原因，出报告后补不了：{} record {id} --change <约束> \"<为什么>\"\n",
            silent.len(),
            p.av
        ));
        for (c, change) in silent.iter().take(LEFT_SHOWN) {
            t.push_str(&format!("  {c} {}\n", change.name(Lang::Zh)));
        }
        if silent.len() > LEFT_SHOWN {
            t.push_str(&format!("  ……另外 {} 条\n", silent.len() - LEFT_SHOWN));
        }
    }
    let review = format!(
        "{} review {id} <{}> \"<它的说明>\"",
        p.av,
        verdicts(lang).join("|")
    );
    let end = format!("{} end {id} --title \"<这次做成了什么>\"", p.av);
    t.push_str(&match (&state.review, reviewed) {
        (None, _) => format!(
            "接下来独立审视：交给没参与这次改动的 agent，给它需求原话、哪些要求没验证和理由，让它看这次的 diff、约束（{} list）和登记的结果与证据（{}），判断这次验证可不可信；再登记它的结论，证据撑不起说法的逐项加 --doubt <约束或 T1、T2…> \"<哪里对不上>\"（临时测试按登记顺序是 T1、T2…）：\n  {review}\n这次有没验证到的，审视前先登记：{} record {id} --gap \"<没验证什么>\" \"<现在靠什么>\"\n",
            p.av,
            run.dir.display(),
            p.av
        ),
        (Some(_), true) => format!("接下来出报告：{end}\n"),
        (Some(_), false) => format!(
            "审视是在这次登记之前做的。登记影响到它的结论就重新审视（{review}），不影响就出报告：{end}\n"
        ),
    });
    t
}

pub fn review(
    p: &Project,
    id: &str,
    verdict: Option<&str>,
    text: Option<&str>,
    evidence: &[PathBuf],
    doubts: Vec<Doubt>,
) -> Result<String, String> {
    let run = Run::open_live(p, id)?;
    let known = verdicts(run.file.lang);
    let usage = format!("av review <编号> <{}> \"<说明>\"", known.join("|"));
    let verdict = match verdict.map(str::trim) {
        None | Some("") => {
            return Err(format!("缺结论：要是 {} 之一（{usage}）", known.join("、")))
        }
        Some(v) => verdict_of(v)
            .ok_or_else(|| format!("结论是 {v}：只能是 {} 之一（{usage}）", known.join("、")))?,
    };
    let text = text.unwrap_or("");
    non_empty("审视说明", text)?;
    let temps = run.state()?.temps.len();
    let ids: Vec<String> = constraints::load(&p.root)
        .0
        .into_iter()
        .map(|c| c.id)
        .collect();
    for d in &doubts {
        // Compared as written: the report looks the item up by this name.
        let known = (1..=temps).any(|n| d.on == format!("T{n}")) || ids.contains(&d.on);
        if !known {
            return Err(format!(
                "没有 {}：--doubt 写约束 <领域>/<名字>，或临时测试 T1、T2…（现在有 {temps} 条）",
                d.on
            ));
        }
        non_empty("--doubt 哪里对不上", &d.text)?;
    }
    check_evidence(evidence)?;
    let kept = run.keep_evidence(evidence)?;
    let n = kept.len();
    run.append(&Entry::Review {
        at: xdg::now(),
        verdict: verdict.to_string(),
        text: text.to_string(),
        evidence: kept,
        doubts,
    })?;
    Ok(if n == 0 {
        format!("已登记审视：{verdict}\n{}", left(p, &run, true))
    } else {
        format!(
            "已登记审视：{verdict}，证据 {n} 份\n{}",
            left(p, &run, true)
        )
    })
}
