//! `av end`: refuse while records are missing, then write the report. The report only
//! shows what the agent recorded and what changed on disk; it concludes nothing.

use crate::rules::{self, Rule};
use crate::run::{Code, Ended, Outcome, Run, State};
use crate::xdg::{self, Project};
use std::collections::BTreeMap;

/// How one rule changed relative to the default branch.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Change {
    Added,
    /// Changed files, relative to the rule directory.
    Updated(Vec<String>),
    Removed,
}

/// The rule changes relative to the merge-base with the default branch.
#[derive(Debug, Clone)]
pub struct Changes {
    /// e.g. `origin/HEAD@abc1234`; None when no default branch was found.
    pub base: Option<String>,
    pub rules: BTreeMap<String, Change>,
}

pub struct Report {
    pub run: Run,
    pub state: State,
    pub rules: Vec<Rule>,
    pub changes: Changes,
    pub text: String,
    /// True when some result is look or error.
    pub needs_you: bool,
}

/// Compare `.agents/verify/constraints/` with the merge-base of HEAD and the default
/// branch (`origin/HEAD`, then `main`, then `master`), uncommitted and untracked files included.
pub fn rule_changes(p: &Project) -> Changes {
    let mut out = Changes {
        base: None,
        rules: BTreeMap::new(),
    };
    let Some((name, base)) = ["origin/HEAD", "main", "master"].iter().find_map(|b| {
        xdg::git(&p.top, &["merge-base", "HEAD", b])
            .ok()
            .map(|h| (b.to_string(), h.trim().to_string()))
            .filter(|(_, h)| !h.is_empty())
    }) else {
        return out;
    };
    let short = xdg::git(&p.top, &["rev-parse", "--short", &base])
        .map(|s| s.trim().to_string())
        .unwrap_or_else(|_| base.chars().take(7).collect());
    out.base = Some(format!("{name}@{short}"));
    let dir = p.from_top(".agents/verify/constraints");
    let mut touched: Vec<(String, bool)> = Vec::new();
    if let Ok(t) = xdg::git(
        &p.top,
        &[
            "diff",
            "--no-renames",
            "--name-status",
            "-z",
            &base,
            "--",
            &dir,
        ],
    ) {
        let parts: Vec<&str> = t.split('\0').filter(|s| !s.is_empty()).collect();
        for pair in parts.chunks(2) {
            if let [status, path] = pair {
                touched.push((path.to_string(), status.starts_with('A')));
            }
        }
    }
    if let Ok(t) = xdg::git(
        &p.top,
        &[
            "ls-files",
            "-z",
            "--others",
            "--exclude-standard",
            "--",
            &dir,
        ],
    ) {
        for path in t.split('\0').filter(|s| !s.is_empty()) {
            touched.push((path.to_string(), true));
        }
    }
    let cdir = rules::constraints_dir(&p.root);
    for (path, added) in touched {
        let Some(rel) = path.strip_prefix(&format!("{dir}/")) else {
            continue;
        };
        let parts: Vec<&str> = rel.splitn(3, '/').collect();
        let [domain, name, file] = parts[..] else {
            continue;
        };
        let id = format!("{domain}/{name}");
        let change = if !cdir.join(&id).join("rule.yaml").is_file() {
            Change::Removed
        } else if file == "rule.yaml" && added {
            Change::Added
        } else {
            Change::Updated(vec![file.to_string()])
        };
        let slot = out.rules.entry(id).or_insert(Change::Updated(Vec::new()));
        match (slot, change) {
            (Change::Updated(files), Change::Updated(more)) => {
                for m in more {
                    if !files.contains(&m) {
                        files.push(m);
                    }
                }
            }
            (slot @ Change::Updated(_), c) => *slot = c,
            // Added or removed already says it all.
            _ => {}
        }
    }
    out
}

/// `av end`: returns the report, or the reason it refuses (exit 3).
pub fn end(p: &Project, id: &str, html: bool) -> Result<(Report, Option<String>), String> {
    let mut run = Run::open_live(p, id)?;
    let (rules, errors) = rules::load(&p.root);
    if !errors.is_empty() {
        return Err(crate::run::format_errors(&errors).replace("没有开始", "没有结束"));
    }
    let state = run.state()?;
    let missing: Vec<&str> = rules
        .iter()
        .filter(|r| !state.results.contains_key(&r.id))
        .map(|r| r.id.as_str())
        .collect();
    if !missing.is_empty() {
        let mut m = format!("还有 {} 条规则没登记结果，没有结束：\n", missing.len());
        for r in &missing {
            m.push_str(&format!("  {r}\n"));
        }
        return Err(m.trim_end().to_string());
    }
    if state.review.is_none() {
        return Err(format!(
            "还没有审视结论，没有结束：av review {id} \"<结论>\""
        ));
    }
    run.file.ended = Some(Ended {
        at: xdg::now(),
        code: Code::now(p),
    });
    let changes = rule_changes(p);
    let needs_you = rules
        .iter()
        .any(|r| matches!(state.results[&r.id].outcome, Outcome::Look | Outcome::Error));
    let mut rep = Report {
        run,
        state,
        rules,
        changes,
        text: String::new(),
        needs_you,
    };
    rep.text = render(&rep);
    let txt = rep.run.dir.join("report.txt");
    std::fs::write(&txt, &rep.text).map_err(|e| format!("{}：{e}", txt.display()))?;
    let html_path = if html {
        let path = rep.run.dir.join("report.html");
        std::fs::write(&path, crate::html::render(&rep))
            .map_err(|e| format!("{}：{e}", path.display()))?;
        Some(path.to_string_lossy().to_string())
    } else {
        None
    };
    rep.run.save()?;
    Ok((rep, html_path))
}

impl Report {
    /// Absolute paths of evidence copies.
    pub fn evidence_paths(&self, rel: &[String]) -> Vec<String> {
        rel.iter()
            .map(|r| self.run.dir.join(r).to_string_lossy().to_string())
            .collect()
    }
    /// Rules changed on disk plus rules with `--change` notes, sorted:
    /// (id, how it changed, the notes if any).
    pub fn change_rows(&self) -> Vec<(&str, String, Option<&[String]>)> {
        let mut ids: Vec<&String> = self.changes.rules.keys().collect();
        ids.extend(
            self.state
                .changes
                .keys()
                .filter(|k| !self.changes.rules.contains_key(*k)),
        );
        ids.sort();
        ids.into_iter()
            .map(|id| {
                let what = match self.changes.rules.get(id) {
                    Some(Change::Added) => "新增".to_string(),
                    Some(Change::Removed) => "删除".to_string(),
                    Some(Change::Updated(files)) => format!("更新 {}", files.join(", ")),
                    None => "文件没有改动".to_string(),
                };
                (
                    id.as_str(),
                    what,
                    self.state.changes.get(id).map(Vec::as_slice),
                )
            })
            .collect()
    }
    /// Rules with more than one result: (id, count).
    pub fn recorded_many(&self) -> Vec<(&str, usize)> {
        self.state
            .results
            .iter()
            .filter(|(_, l)| l.count > 1)
            .map(|(k, l)| (k.as_str(), l.count))
            .collect()
    }
    pub fn of(&self, outcome: Outcome) -> Vec<&Rule> {
        self.rules
            .iter()
            .filter(|r| self.state.results[&r.id].outcome == outcome)
            .collect()
    }
}

fn render(r: &Report) -> String {
    let f = &r.run.file;
    let ended = f.ended.as_ref().expect("ended before rendering");
    let mut o = format!(
        "执行 {}｜{} 条规则都已登记｜代码 {} → {}\n",
        f.id,
        r.rules.len(),
        f.code.hash,
        ended.code.show()
    );
    let review = r.state.review.as_ref().expect("review checked before");
    o.push_str(&format!("审视：{}\n", review.text.trim()));
    for e in r.evidence_paths(&review.evidence) {
        o.push_str(&format!("  证据：{e}\n"));
    }

    let look = r.of(Outcome::Look);
    let error = r.of(Outcome::Error);
    o.push_str(&format!("\n要你决定（{}）\n", look.len() + error.len()));
    for rule in &look {
        let last = &r.state.results[&rule.id];
        o.push_str(&format!("  {} 要你看：{}\n", rule.id, last.text.trim()));
        for e in r.evidence_paths(&last.evidence) {
            o.push_str(&format!("    证据：{e}\n"));
        }
    }
    for rule in &error {
        let last = &r.state.results[&rule.id];
        o.push_str(&format!("  {} 跑不了：{}\n", rule.id, last.text.trim()));
        for e in r.evidence_paths(&last.evidence) {
            o.push_str(&format!("    证据：{e}\n"));
        }
    }

    let skip = r.of(Outcome::Skip);
    o.push_str(&format!(
        "\n过 {}｜跳过 {}｜要你看 {}｜跑不了 {}\n",
        r.of(Outcome::Pass).len(),
        skip.len(),
        look.len(),
        error.len()
    ));
    for rule in &skip {
        o.push_str(&format!(
            "  跳过 {}：{}\n",
            rule.id,
            r.state.results[&rule.id].text.trim()
        ));
    }

    o.push_str(&format!("\n临时测试（{}）\n", r.state.temps.len()));
    for t in &r.state.temps {
        o.push_str(&format!("  {}\n", t.text.trim()));
        for e in r.evidence_paths(&t.evidence) {
            o.push_str(&format!("    证据：{e}\n"));
        }
    }

    match &r.changes.base {
        Some(b) => o.push_str(&format!("\n规则改动（相对 {b}）\n")),
        None => o.push_str("\n规则改动：取不到默认分支\n"),
    }
    let rows = r.change_rows();
    if rows.is_empty() {
        o.push_str("  没有\n");
    }
    for (id, what, notes) in rows {
        o.push_str(&format!("  {id} {what}\n"));
        match notes {
            Some(notes) => {
                for n in notes {
                    o.push_str(&format!("    agent 说明：{}\n", n.trim()));
                }
            }
            None => o.push_str("    agent 说明：（无）\n"),
        }
    }

    let many = r.recorded_many();
    if !many.is_empty() {
        o.push_str("\n中途多次登记\n");
        for (id, n) in many {
            o.push_str(&format!("  {id} {n} 次\n"));
        }
    }
    o
}
