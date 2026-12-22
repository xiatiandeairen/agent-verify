//! `av end`: refuse while records are missing, then write the report. The report only
//! shows what the agent recorded and what changed on disk; it concludes nothing.

use crate::constraints::{self, Constraint};
use crate::run::{Code, Ended, Outcome, Run, State};
use crate::xdg::{self, Project};
use std::collections::BTreeMap;

/// How one constraint changed relative to the default branch.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Change {
    Added,
    /// Changed files, relative to the constraint directory.
    Updated(Vec<String>),
    Removed,
}

impl Change {
    pub fn name(&self) -> &'static str {
        match self {
            Change::Added => "新增",
            Change::Updated(_) => "更新",
            Change::Removed => "删除",
        }
    }
}

/// The constraint changes relative to the merge-base with the default branch.
#[derive(Debug, Clone)]
pub struct Changes {
    /// e.g. `origin/HEAD@abc1234`; None when no default branch was found.
    pub base: Option<String>,
    pub constraints: BTreeMap<String, Change>,
    /// The diff of each changed constraint's `constraint.yaml` against the base, when git has one.
    pub diffs: BTreeMap<String, String>,
}

/// One line under 约束改动.
pub struct ChangeRow<'a> {
    pub id: &'a str,
    /// 新增, 更新, 删除, or 文件没有改动 when there is only a note.
    pub kind: &'static str,
    /// Changed files relative to the constraint directory, for 更新.
    pub files: &'a [String],
    pub notes: Option<&'a [String]>,
}

impl ChangeRow<'_> {
    pub fn what(&self) -> String {
        if self.files.is_empty() {
            return self.kind.to_string();
        }
        // Files directly in the constraint directory are listed; files under a subdirectory
        // (samples/) collapse to "dir/（N 个）" so one line stays readable.
        let mut top: Vec<String> = Vec::new();
        let mut dirs: std::collections::BTreeMap<&str, usize> = std::collections::BTreeMap::new();
        for f in self.files {
            match f.split_once('/') {
                Some((d, _)) => *dirs.entry(d).or_default() += 1,
                None => top.push(f.clone()),
            }
        }
        top.sort();
        top.extend(dirs.iter().map(|(d, n)| format!("{d}/（{n} 个）")));
        format!("{} {}", self.kind, top.join("、"))
    }
}

pub struct Report {
    pub run: Run,
    pub state: State,
    pub constraints: Vec<Constraint>,
    pub changes: Changes,
    pub text: String,
    /// True when some result is look or error.
    pub needs_you: bool,
}

/// Compare `.agents/verify/constraints/` with the merge-base of HEAD and the default
/// branch (`origin/HEAD`, then `main`, then `master`), uncommitted and untracked files included.
pub fn constraint_changes(p: &Project) -> Changes {
    let mut out = Changes {
        base: None,
        constraints: BTreeMap::new(),
        diffs: BTreeMap::new(),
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
    let cdir = constraints::constraints_dir(&p.root);
    for (path, added) in touched {
        let Some(rel) = path.strip_prefix(&format!("{dir}/")) else {
            continue;
        };
        let parts: Vec<&str> = rel.splitn(3, '/').collect();
        let [domain, name, file] = parts[..] else {
            continue;
        };
        let id = format!("{domain}/{name}");
        let change = if !cdir.join(&id).join("constraint.yaml").is_file() {
            Change::Removed
        } else if file == "constraint.yaml" && added {
            Change::Added
        } else {
            Change::Updated(vec![file.to_string()])
        };
        let slot = out
            .constraints
            .entry(id)
            .or_insert(Change::Updated(Vec::new()));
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
    for (id, change) in &out.constraints {
        let yaml = format!("{dir}/{id}/constraint.yaml");
        let touched = match change {
            Change::Updated(files) => files.iter().any(|f| f == "constraint.yaml"),
            Change::Added | Change::Removed => true,
        };
        if !touched {
            continue;
        }
        let mut diff =
            xdg::git(&p.top, &["diff", "--no-color", &base, "--", &yaml]).unwrap_or_default();
        if diff.trim().is_empty() && *change == Change::Added {
            // Untracked: git diff does not see it, so show the whole file as added.
            if let Ok(t) = std::fs::read_to_string(cdir.join(id).join("constraint.yaml")) {
                diff = t.lines().map(|l| format!("+{l}\n")).collect();
            }
        }
        if !diff.trim().is_empty() {
            out.diffs.insert(id.clone(), diff);
        }
    }
    out
}

/// `av end`: returns the report, or the reason it refuses (exit 3).
pub fn end(p: &Project, id: &str, html: bool) -> Result<(Report, Option<String>), String> {
    let mut run = Run::open_live(p, id)?;
    let (constraints, errors) = constraints::load(&p.root);
    if !errors.is_empty() {
        return Err(format!(
            "没有结束。{}",
            crate::run::format_errors(p, &errors)
        ));
    }
    let state = run.state()?;
    let missing: Vec<&str> = constraints
        .iter()
        .filter(|r| !state.results.contains_key(&r.id))
        .map(|r| r.id.as_str())
        .collect();
    if !missing.is_empty() {
        let mut m = format!("还有 {} 条约束没登记结果，没有结束：\n", missing.len());
        for r in &missing {
            m.push_str(&format!("  {r}\n"));
        }
        m.push_str(&format!(
            "做完一条登记一条；每条的内容看 {av} set <约束>，登记写法看 {av} record --help",
            av = p.av
        ));
        return Err(m);
    }
    if state.review.is_none() {
        return Err(format!(
            "还没有审视结论，没有结束。交给没参与这次改动的 agent 审，再登记它的结论：{} review {id} <{}> \"<它的说明>\"",
            p.av,
            crate::run::VERDICTS.join("|")
        ));
    }
    run.file.ended = Some(Ended {
        at: xdg::now(),
        code: Code::now(p),
    });
    let changes = constraint_changes(p);
    let needs_you = constraints
        .iter()
        .any(|r| matches!(state.results[&r.id].outcome, Outcome::Look | Outcome::Error));
    let mut rep = Report {
        run,
        state,
        constraints,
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
    /// Constraints changed on disk plus constraints with `--change` notes, sorted by id.
    pub fn change_rows(&self) -> Vec<ChangeRow<'_>> {
        let mut ids: Vec<&String> = self.changes.constraints.keys().collect();
        ids.extend(
            self.state
                .changes
                .keys()
                .filter(|k| !self.changes.constraints.contains_key(*k)),
        );
        ids.sort();
        ids.into_iter()
            .map(|id| {
                let (kind, files): (&'static str, &[String]) =
                    match self.changes.constraints.get(id) {
                        Some(Change::Added) => ("新增", &[]),
                        Some(Change::Removed) => ("删除", &[]),
                        Some(Change::Updated(files)) => ("更新", files),
                        None => ("文件没有改动", &[]),
                    };
                ChangeRow {
                    id,
                    kind,
                    files,
                    notes: self.state.changes.get(id).map(Vec::as_slice),
                }
            })
            .collect()
    }
    pub fn of(&self, outcome: Outcome) -> Vec<&Constraint> {
        self.constraints
            .iter()
            .filter(|r| self.state.results[&r.id].outcome == outcome)
            .collect()
    }
}

/// The report's first line: verdict, how much needs you, then the counts.
pub fn headline(r: &Report) -> String {
    let review = r.state.review.as_ref().expect("review checked before");
    format!(
        "{}｜要你决定 {}｜过 {} 跳过 {} 跑不了 {}｜临时测试 {}｜约束改动 {}",
        review.verdict,
        r.of(Outcome::Look).len() + r.of(Outcome::Error).len(),
        r.of(Outcome::Pass).len(),
        r.of(Outcome::Skip).len(),
        r.of(Outcome::Error).len(),
        r.state.temps.len(),
        r.change_rows().len()
    )
}

fn ev_note(n: usize) -> String {
    if n == 0 {
        String::new()
    } else {
        format!("（证据 {n} 份）")
    }
}

/// About one screen: what needs you first, then what was skipped or changed, then the review.
/// Evidence, temps and the full constraint list are in report.html.
fn render(r: &Report) -> String {
    let mut o = headline(r) + "\n";
    let look = r.of(Outcome::Look);
    let error = r.of(Outcome::Error);
    if !look.is_empty() || !error.is_empty() {
        o.push_str("\n要你决定\n");
        for (constraints, word) in [(&look, "要你看"), (&error, "跑不了")] {
            for constraint in constraints.iter() {
                let last = &r.state.results[&constraint.id];
                o.push_str(&format!(
                    "  {} {word}：{}{}\n",
                    constraint.id,
                    one_line(&last.text),
                    ev_note(last.evidence.len())
                ));
            }
        }
    }
    let skip = r.of(Outcome::Skip);
    if !skip.is_empty() {
        o.push_str("\n跳过\n");
        for constraint in &skip {
            o.push_str(&format!(
                "  {}：{}\n",
                constraint.id,
                one_line(&r.state.results[&constraint.id].text)
            ));
        }
    }
    let rows = r.change_rows();
    match &r.changes.base {
        None => o.push_str("\n约束改动：取不到默认分支，只列 agent 说明\n"),
        Some(b) if !rows.is_empty() => o.push_str(&format!("\n约束改动（相对 {b}）\n")),
        Some(_) => {}
    }
    for row in rows {
        let notes = row
            .notes
            .map(|n| n.iter().map(|t| one_line(t)).collect::<Vec<_>>().join("；"))
            .unwrap_or_else(|| "（无）".into());
        o.push_str(&format!("  {} {}：{notes}\n", row.id, row.what()));
    }
    let review = r.state.review.as_ref().expect("review checked before");
    // The text report shows the first paragraph of the review; the HTML has all of it.
    let first = review.text.trim().split("\n\n").next().unwrap_or("").trim();
    let more = if review.text.trim().contains("\n\n") {
        "（全文见网页）"
    } else {
        ""
    };
    o.push_str(&format!(
        "\n审视（{}）：{}{more}\n",
        review.verdict,
        one_line(first)
    ));
    o
}

/// Newlines folded so each item stays on one line.
fn one_line(t: &str) -> String {
    t.split_whitespace().collect::<Vec<_>>().join(" ")
}
