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
    /// e.g. `origin/HEAD@abc1234`, or why nothing could be compared.
    pub base: Result<String, String>,
    pub constraints: BTreeMap<String, Change>,
    /// The diff of each changed constraint's `constraint.yaml` against the base, when git has one.
    pub diffs: BTreeMap<String, String>,
    /// The text of each changed constraint's `constraint.yaml` at the base, when it had one.
    pub before: BTreeMap<String, String>,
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
    pub root: std::path::PathBuf,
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
/// When that is impossible `base` says why: it must not read as "nothing changed".
pub fn constraint_changes(p: &Project) -> Changes {
    compare(p).unwrap_or_else(|why| Changes {
        base: Err(why),
        constraints: BTreeMap::new(),
        diffs: BTreeMap::new(),
        before: BTreeMap::new(),
    })
}

fn compare(p: &Project) -> Result<Changes, String> {
    let top = p.top.as_ref().ok_or(xdg::NO_GIT)?;
    let mut why = "取不到默认分支".to_string();
    let found = ["origin/HEAD", "main", "master"].iter().find_map(|b| {
        xdg::git(top, &["rev-parse", "-q", "--verify", b]).ok()?;
        match xdg::git(top, &["merge-base", "HEAD", b]) {
            Ok(h) => Some((b.to_string(), h.trim().to_string())),
            Err(e) => {
                why = format!(
                    "和 {b} 没有共同的提交，或 git 出错：{}",
                    e.trim_end_matches('：')
                );
                None
            }
        }
    });
    let (name, base) = found.ok_or(why)?;
    let short = xdg::git(top, &["rev-parse", "--short", &base])
        .map(|s| s.trim().to_string())
        .unwrap_or_else(|_| base.chars().take(7).collect());
    let mut out = Changes {
        base: Ok(format!("{name}@{short}")),
        constraints: BTreeMap::new(),
        diffs: BTreeMap::new(),
        before: BTreeMap::new(),
    };
    let dir = p.from_top(".agents/verify/constraints");
    let mut touched: Vec<(String, bool)> = Vec::new();
    let mut untracked = std::collections::BTreeSet::new();
    let t = xdg::git(
        top,
        &[
            "diff",
            "--no-renames",
            "--name-status",
            "-z",
            &base,
            "--",
            &dir,
        ],
    )?;
    let parts: Vec<&str> = t.split('\0').filter(|s| !s.is_empty()).collect();
    for pair in parts.chunks(2) {
        if let [status, path] = pair {
            touched.push((path.to_string(), status.starts_with('A')));
        }
    }
    let t = xdg::git(
        top,
        &[
            "ls-files",
            "-z",
            "--others",
            "--exclude-standard",
            "--",
            &dir,
        ],
    )?;
    for path in t.split('\0').filter(|s| !s.is_empty()) {
        // Already there as deleted: in the base, dropped from the index, written again.
        if !touched.iter().any(|(known, _)| known == path) {
            touched.push((path.to_string(), true));
        }
        untracked.insert(path.to_string());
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
        if let Ok(t) = xdg::git(top, &["show", &format!("{base}:{yaml}")]) {
            out.before.insert(id.clone(), t);
        }
        let diff = if untracked.contains(&yaml) {
            // git diff does not see its text: show all of the old file and all of the new one.
            let now = std::fs::read_to_string(cdir.join(id).join("constraint.yaml"));
            let lines = |sign: &str, t: &str| -> String {
                t.lines().map(|l| format!("{sign}{l}\n")).collect()
            };
            lines("-", out.before.get(id).map_or("", String::as_str))
                + &lines("+", &now.unwrap_or_default())
        } else {
            xdg::git(top, &["diff", "--no-color", &base, "--", &yaml])?
        };
        if !diff.trim().is_empty() {
            out.diffs.insert(id.clone(), diff);
        }
    }
    Ok(out)
}

/// `av end`: returns the report, or the reason it refuses (exit 3).
pub fn end(p: &Project, id: &str) -> Result<Report, String> {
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
        root: p.root.clone(),
        run,
        state,
        constraints,
        changes,
        text: String::new(),
        needs_you,
    };
    rep.text = render(&rep);
    // The page first: a report.txt that links to it must not exist without it.
    for (path, text) in [
        (page_of(&rep), crate::html::render(&rep)),
        (rep.run.dir.join("report.txt"), rep.text.clone()),
    ] {
        std::fs::write(&path, text)
            .map_err(|e| format!("没有结束，报告写不进 {}：{e}", path.display()))?;
    }
    rep.run.save()?;
    Ok(rep)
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

/// The report's first line: verdict, then the results; they add up to all constraints.
pub fn headline(r: &Report) -> String {
    let review = r.state.review.as_ref().expect("review checked before");
    let mut counts = vec![format!("过 {}", r.of(Outcome::Pass).len())];
    counts.extend(not_passed(|w| r.of(w).len()));
    format!(
        "{}｜{} 条约束：{}",
        review.verdict,
        r.constraints.len(),
        counts.join("、")
    )
}

/// `要你看 1`, `跑不了 1`, `跳过 2`, without the ones there are none of.
pub fn not_passed(count: impl Fn(Outcome) -> usize) -> Vec<String> {
    [
        ("要你看", Outcome::Look),
        ("跑不了", Outcome::Error),
        ("跳过", Outcome::Skip),
    ]
    .into_iter()
    .map(|(word, w)| (word, count(w)))
    .filter(|(_, n)| *n > 0)
    .map(|(word, n)| format!("{word} {n}"))
    .collect()
}

/// Byte positions right after each character of `stops` that is outside brackets and quotes.
fn pauses(text: &str, stops: &[char]) -> Vec<usize> {
    let mut depth = 0i32;
    let mut out = Vec::new();
    for (at, c) in text.char_indices() {
        match c {
            '（' | '“' | '「' | '(' => depth += 1,
            '）' | '”' | '」' | ')' => depth -= 1,
            c if depth <= 0 && stops.contains(&c) => out.push(at + c.len_utf8()),
            _ => {}
        }
    }
    out
}

/// What to recognise a constraint by: the start of its requirement, then its id.
fn name(requirement: &str, id: &str) -> String {
    let short = shorten(requirement);
    if short.is_empty() {
        id.to_string()
    } else {
        format!("{short}（{id}）")
    }
}

const NAME_CHARS: usize = 40;

/// The first sentence, at most `NAME_CHARS` of it: cut at a pause in the second half if there is
/// one, else between words. `…` whenever something is left out.
fn shorten(requirement: &str) -> String {
    let text = requirement.trim();
    let line = text.lines().next().unwrap_or_default().trim_end();
    let end = pauses(line, &['。', '；']).first().copied();
    let first = line[..end.unwrap_or(line.len())].trim_end_matches(['。', '；']);
    let Some((end, next)) = first.char_indices().nth(NAME_CHARS) else {
        let all = text.trim_end_matches(['。', '；']).len() == first.len();
        return format!("{first}{}", if all { "" } else { "…" });
    };
    let head = &first[..end];
    let half = first.char_indices().nth(NAME_CHARS / 2).map_or(0, |c| c.0);
    let word = |c: char| c.is_ascii_alphanumeric();
    let pause = pauses(head, &['，', '：', '、', ',']).pop();
    let cut = match pause {
        Some(at) if at > half => head[..at].trim_end_matches(['，', '：', '、', ',']),
        _ if word(next) && !head.trim_end_matches(word).is_empty() => head.trim_end_matches(word),
        _ => head,
    };
    format!("{}…", cut.trim_end())
}

/// One sentence per line, each `pad` in: long advice stays readable in a terminal.
fn sentences(text: &str, pad: &str) -> String {
    let mut o = String::new();
    for line in text.lines().map(one_line).filter(|l| !l.is_empty()) {
        let mut from = 0;
        for at in pauses(&line, &['。', '？', '！']) {
            // A note right after the full stop still belongs to the sentence, as does `？！`.
            if line[at..].starts_with(['（', '。', '？', '！']) {
                continue;
            }
            o.push_str(&format!("{pad}{}\n", line[from..at].trim()));
            from = at;
        }
        if !line[from..].trim().is_empty() {
            o.push_str(&format!("{pad}{}\n", line[from..].trim()));
        }
    }
    o
}

fn fields(yaml: &str) -> serde_yaml::Mapping {
    serde_yaml::from_str(yaml).unwrap_or_default()
}

/// What a changed constraint says differently, in the words `av set` uses, then its other files.
fn what_changed(
    before: &serde_yaml::Mapping,
    now: &serde_yaml::Mapping,
    files: &[String],
) -> Vec<String> {
    let differs = |key: &str| before.get(key) != now.get(key);
    let mut out: Vec<String> = Vec::new();
    if differs("type") {
        out.push("类型".into());
    }
    out.extend(
        constraints::ITEMS
            .iter()
            .filter(|i| i.key != "constraint" && differs(i.key))
            .map(|i| i.label.to_string()),
    );
    let samples = files.iter().filter(|f| f.starts_with("samples/")).count();
    for f in files {
        match f.as_str() {
            "constraint.yaml" => {}
            "check.sh" => out.push("检查脚本".into()),
            f if f.starts_with("samples/") => {}
            f => out.push(f.to_string()),
        }
    }
    if samples > 0 {
        out.push(format!("样例（{samples} 个）"));
    }
    out
}

/// What needs the user first, then what changed, was tried once or was skipped, then the review.
/// Evidence and the full constraint list are in report.html.
fn render(r: &Report) -> String {
    let mut o = headline(r) + "\n";
    let title = |c: &Constraint| name(&c.constraint, &c.id);
    let ask: Vec<(&Constraint, &str)> = r
        .of(Outcome::Look)
        .into_iter()
        .map(|c| (c, "要你看"))
        .chain(r.of(Outcome::Error).into_iter().map(|c| (c, "跑不了")))
        .collect();
    if !ask.is_empty() {
        o.push_str(&format!("\n要你决定 {} 件\n", ask.len()));
    }
    for (n, (c, word)) in ask.iter().enumerate() {
        let last = &r.state.results[&c.id];
        o.push_str(&format!(
            "{}. {}{word}{}\n{}",
            n + 1,
            title(c),
            ev_note(last.evidence.len()),
            sentences(&last.text, "   ")
        ));
    }

    let rows = r.change_rows();
    match &r.changes.base {
        Err(why) => o.push_str(&format!(
            "\n约束改动：没法对比（{}），只列 agent 说明\n",
            one_line(why)
        )),
        Ok(b) if !rows.is_empty() => {
            o.push_str(&format!("\n约束改动 {} 条（相对 {b}）\n", rows.len()));
        }
        Ok(_) => {}
    }
    for row in rows {
        o.push_str(&change(r, &row));
    }

    if !r.state.temps.is_empty() {
        o.push_str(&format!("\n临时测试 {} 条\n", r.state.temps.len()));
        for t in &r.state.temps {
            o.push_str(&format!("- {}\n", one_line(&t.text)));
        }
    }

    let skip = r.of(Outcome::Skip);
    if !skip.is_empty() {
        o.push_str(&format!("\n跳过 {} 条\n", skip.len()));
        for c in &skip {
            let why = one_line(&r.state.results[&c.id].text);
            o.push_str(&format!("- {}：{why}\n", title(c)));
        }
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
        "\n审视：{}\n{}",
        review.verdict,
        sentences(&format!("{first}{more}"), "  ")
    ));
    o.push_str(&format!(
        "\n网页：file://{}\n",
        crate::html::url(&page_of(r).to_string_lossy())
    ));
    o
}

fn page_of(r: &Report) -> std::path::PathBuf {
    r.run.dir.join("report.html")
}

fn change(r: &Report, row: &ChangeRow) -> String {
    let now = r.constraints.iter().find(|c| c.id == row.id);
    let old = r.changes.before.get(row.id);
    let before = fields(old.map_or("", String::as_str));
    let was = before
        .get("constraint")
        .and_then(|v| v.as_str())
        .unwrap_or_default()
        .trim();
    let is = now.map_or(was, |c| c.constraint.trim());
    let edited = row.files.iter().any(|f| f == "constraint.yaml");
    let unreadable = edited && old.is_some() && was.is_empty();
    // Without a base nobody compared the files: say neither changed nor unchanged.
    let kind = match r.changes.base {
        Ok(_) => format!("{} ", row.kind),
        Err(_) => String::new(),
    };
    let mut o = String::new();
    if edited && was != is {
        o.push_str(&format!("- {kind}{}\n", row.id));
        let was = if unreadable {
            "读不出来，改动前的文件不是现在的格式"
        } else {
            was
        };
        for (word, text) in [("原", was), ("现", is)] {
            // Whole, not shortened: this is where a looser requirement shows.
            o.push_str(&format!("  {word}：{}\n", text.replace('\n', "\n    ")));
        }
    } else {
        o.push_str(&format!("- {kind}{}\n", name(is, row.id)));
    }
    if !row.files.is_empty() && !unreadable {
        let path = constraints::constraints_dir(&r.root)
            .join(row.id)
            .join("constraint.yaml");
        let after = if edited {
            fields(&std::fs::read_to_string(path).unwrap_or_default())
        } else {
            before.clone()
        };
        let parts = what_changed(&before, &after, row.files).join("、");
        match (parts.is_empty(), was != is) {
            (false, true) => o.push_str(&format!("  另改：{parts}\n")),
            (false, false) => o.push_str(&format!("  要求没变，改了：{parts}\n")),
            (true, false) => o.push_str("  内容没变，只改了格式或注释\n"),
            (true, true) => {}
        }
    }
    let why = row
        .notes
        .map(|n| n.iter().map(|t| one_line(t)).collect::<Vec<_>>().join("；"))
        .unwrap_or_else(|| "没写".into());
    o.push_str(&format!("  原因：{why}\n"));
    o
}

fn ev_note(n: usize) -> String {
    if n == 0 {
        String::new()
    } else {
        format!("（证据 {n} 份）")
    }
}

/// Newlines folded so each item stays on one line.
fn one_line(t: &str) -> String {
    t.split_whitespace().collect::<Vec<_>>().join(" ")
}
