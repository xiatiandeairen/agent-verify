//! `av end`: refuse while records are missing, then write the report. The report only
//! shows what the agent recorded and what changed on disk; it concludes nothing.

use crate::constraints::{self, Constraint};
use crate::evidence;
use crate::run::{Code, Ended, Group, Outcome, Run, State, Step};
use crate::xdg::{self, Project};
use std::collections::BTreeMap;
use std::path::Path;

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
    /// How its files changed; None when there is only a note about it.
    pub change: Option<&'a Change>,
    pub notes: Option<&'a [String]>,
}

impl ChangeRow<'_> {
    /// 新增, 更新, 删除, or 文件没有改动 when there is only a note.
    pub fn kind(&self) -> &'static str {
        self.change.map_or("文件没有改动", Change::name)
    }

    /// Changed files relative to the constraint directory, for an update.
    pub fn files(&self) -> &[String] {
        match self.change {
            Some(Change::Updated(files)) => files,
            _ => &[],
        }
    }
}

/// One claim of the report with what backs it: a temporary test or a constraint.
pub struct Item<'a> {
    /// `T1`… for a temporary test, else the constraint id.
    pub id: String,
    /// None for a temporary test.
    pub constraint: Option<&'a Constraint>,
    pub text: &'a str,
    pub steps: &'a [Step],
    pub evidence: &'a [String],
    /// What the reviewer said its evidence does not carry.
    pub doubts: Vec<&'a str>,
    /// None for a temporary test.
    pub outcome: Option<Outcome>,
    /// What the user has to decide about a temporary test.
    pub ask: Option<&'a str>,
}

impl Item<'_> {
    /// What marks the item as the user's to decide: how its constraint came out, or 等你定.
    pub fn tag(&self) -> Option<&'static str> {
        match (self.outcome, self.ask) {
            (Some(o @ (Outcome::Look | Outcome::Error)), _) => Some(o.word()),
            (_, Some(_)) => Some("等你定"),
            _ => None,
        }
    }

    /// Where the item stands in the page.
    pub fn anchor(&self) -> String {
        match self.constraint {
            Some(c) => format!("c-{}", c.id),
            None => self.id.clone(),
        }
    }

    /// The user has to decide about it.
    pub fn asked(&self) -> bool {
        self.ask.is_some() || matches!(self.outcome, Some(Outcome::Look | Outcome::Error))
    }
}

/// One thing the user has to decide, as a row of 等你定.
pub struct AskRow {
    pub from: AskFrom,
    /// What to decide.
    pub what: String,
    /// What it is about.
    pub more: String,
    /// The anchor of where the page says more, when it does.
    pub at: Option<String>,
}

/// Where something to decide comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AskFrom {
    /// A constraint recorded as 要你看 or 跑不了.
    Constraint(Outcome),
    /// The n-th temporary test, marked for the user.
    Temp(usize),
    /// The n-th thing nobody verified, marked for the user.
    Gap(usize),
    /// What no check guards: accept it or have it verified.
    Unguarded,
}

impl AskFrom {
    pub fn word(self) -> &'static str {
        match self {
            AskFrom::Constraint(o) => o.word(),
            AskFrom::Temp(_) => "临时测试",
            AskFrom::Gap(_) => "没验证的",
            AskFrom::Unguarded => "接受或补验",
        }
    }

    /// The words of the link to where the page says more.
    pub fn link(self) -> String {
        match self {
            AskFrom::Constraint(_) => "看依据".into(),
            AskFrom::Temp(n) => format!("T{n}"),
            AskFrom::Gap(n) => format!("没验证 {n}"),
            AskFrom::Unguarded => "没验证的".into(),
        }
    }
}

/// What a record is called on one line: its first line, all of it when it is a single line.
pub fn title(text: &str) -> String {
    one_line(text.trim().lines().next().unwrap_or_default())
}

/// A title longer than this is no title: records made before titles were asked for are one long line.
const TITLE_CHARS: usize = 60;

/// The first line of a record is its short title, the rest says more. One long line is all body,
/// under the start of its first sentence.
pub fn head_body(text: &str) -> (String, &str) {
    let text = text.trim();
    match text.split_once('\n') {
        Some((head, body)) => (head.trim().to_string(), body.trim()),
        None if text.chars().count() > TITLE_CHARS => (shorten(text), text),
        None => (text.to_string(), ""),
    }
}

/// Constraint changes that say the same about each constraint.
pub struct ChangeNote {
    /// 新增, 更新, 删除, 文件没有改动; empty when nothing could be compared.
    pub kind: String,
    pub ids: Vec<String>,
    pub name: String,
    /// The requirement before and now, when it changed.
    pub requirement: Option<(String, String)>,
    pub what: Option<String>,
    pub why: Option<String>,
}

pub struct Report {
    pub project: String,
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
pub fn end(p: &Project, id: &str, title: Option<&str>) -> Result<Report, String> {
    if title.is_some_and(|t| t.trim().is_empty()) {
        return Err("没有结束：标题是空的，写一句这次做成了什么，或不带 --title".into());
    }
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
    run.file.title = title.map(one_line);
    let changes = constraint_changes(p);
    let needs_you = constraints
        .iter()
        .any(|r| matches!(state.results[&r.id].outcome, Outcome::Look | Outcome::Error));
    // The key is `<目录名>-<哈希>`, the same from every worktree.
    let project = p.key.rsplit_once('-').map_or(p.key.as_str(), |k| k.0);
    let mut rep = Report {
        project: project.to_string(),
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
            .map(|id| ChangeRow {
                id,
                change: self.changes.constraints.get(id),
                notes: self.state.changes.get(id).map(Vec::as_slice),
            })
            .collect()
    }
    /// What the change achieved, or whose verification this is.
    pub fn title(&self) -> String {
        match &self.run.file.title {
            Some(t) => t.clone(),
            None => format!("{} 的验证", self.project),
        }
    }

    fn doubts(&self, id: &str) -> Vec<&str> {
        self.state
            .review
            .iter()
            .flat_map(|r| &r.doubts)
            .filter(|d| d.on == id)
            .map(|d| d.text.as_str())
            .collect()
    }

    pub fn item<'a>(&'a self, c: &'a Constraint) -> Item<'a> {
        let last = &self.state.results[&c.id];
        Item {
            id: c.id.clone(),
            constraint: Some(c),
            text: &c.constraint,
            steps: &last.steps,
            evidence: &last.evidence,
            doubts: self.doubts(&c.id),
            outcome: Some(last.outcome),
            ask: None,
        }
    }

    /// 要你看 first, then 跑不了.
    pub fn asks(&self) -> Vec<Item<'_>> {
        let of = |o| self.of(o).into_iter().map(|c| self.item(c));
        of(Outcome::Look).chain(of(Outcome::Error)).collect()
    }

    /// What was not verified in one group, each with its number in the order recorded.
    pub fn gaps(&self, group: Group) -> Vec<(usize, &crate::run::Gap)> {
        let all = self.state.gaps.iter().enumerate();
        all.filter(|(_, g)| g.group == group)
            .map(|(n, g)| (n + 1, g))
            .collect()
    }

    /// Everything the user has to decide, in the order to read it: constraints an agent could not
    /// settle, temporary tests and gaps marked for the user, then the gaps nothing guards.
    pub fn ask_rows(&self) -> Vec<AskRow> {
        let mut rows: Vec<AskRow> = Vec::new();
        for i in self.asks() {
            let last = &self.state.results[&i.id];
            let shown = !i.steps.is_empty() || !i.evidence.is_empty();
            rows.push(AskRow {
                from: AskFrom::Constraint(last.outcome),
                what: name(i.text, &i.id),
                more: last.text.trim().to_string(),
                at: shown.then(|| i.anchor()),
            });
        }
        for (n, t) in self.state.temps.iter().enumerate() {
            if let Some(ask) = &t.ask {
                rows.push(AskRow {
                    from: AskFrom::Temp(n + 1),
                    what: one_line(ask),
                    more: title(&t.text),
                    at: Some(format!("T{}", n + 1)),
                });
            }
        }
        for (n, g) in self.gaps(Group::Ask) {
            rows.push(AskRow {
                from: AskFrom::Gap(n),
                what: one_line(&g.instead),
                more: title(&g.text),
                at: Some(format!("g{n}")),
            });
        }
        let open = self.gaps(Group::Open).len();
        if open > 0 {
            rows.push(AskRow {
                from: AskFrom::Unguarded,
                what: format!("{open} 处现在没有检查守着"),
                more: "接受就不用回；不接受的告诉 agent 补验哪几处".into(),
                at: Some("gaps".into()),
            });
        }
        rows
    }

    /// The claims to hold against their evidence: first the constraints the user has to look at,
    /// then temporary tests, then the constraints an agent went through one by one and passed.
    pub fn claims(&self) -> Vec<Item<'_>> {
        // One that could not run and shows nothing has nothing to hold against anything.
        let shown = |i: &Item| {
            i.outcome != Some(Outcome::Error) || !i.steps.is_empty() || !i.evidence.is_empty()
        };
        let asked = self.asks().into_iter().filter(shown);
        let temps = self.state.temps.iter().enumerate().map(|(n, t)| {
            let id = format!("T{}", n + 1);
            Item {
                doubts: self.doubts(&id),
                id,
                constraint: None,
                text: &t.text,
                steps: &t.steps,
                evidence: &t.evidence,
                outcome: None,
                ask: t.ask.as_deref(),
            }
        });
        let passed = self.of(Outcome::Pass);
        let judged = passed.into_iter().filter(|c| !c.required());
        asked
            .chain(temps)
            .chain(judged.map(|c| self.item(c)))
            .collect()
    }

    /// The passed constraints a machine decided, all in one batch.
    pub fn automatic(&self) -> Vec<Item<'_>> {
        let passed = self.of(Outcome::Pass);
        let decided = passed.into_iter().filter(|c| c.required());
        decided.map(|c| self.item(c)).collect()
    }

    /// Nothing backs the item, or some of what should is missing or blank. Whether evidence is
    /// good enough is for the reviewer to say.
    pub fn thin(&self, i: &Item) -> bool {
        let blank = |e: &String| is_blank(&self.run.dir, e);
        (i.steps.is_empty() && i.evidence.is_empty())
            || i.evidence.iter().any(blank)
            || i.steps
                .iter()
                .any(|s| s.evidence.as_ref().is_none_or(blank))
    }

    /// Doubts about a constraint that was deleted after the review: they have no item to stand by.
    pub fn stray_doubts(&self) -> Vec<&crate::run::Doubt> {
        let gone = |on: &str| on.contains('/') && !self.constraints.iter().any(|c| c.id == on);
        let doubts = self.state.review.iter().flat_map(|r| &r.doubts);
        doubts.filter(|d| gone(&d.on)).collect()
    }

    /// Where an item is in the page: by itself among the claims, else with the constraints.
    fn place(&self, id: &str) -> String {
        match self.claims().iter().find(|i| i.id == id) {
            Some(i) => i.anchor(),
            None if id.starts_with('T') => "claims".into(),
            None => "rules".into(),
        }
    }

    /// The second line, by what the reader has to do about it; what there is none of is left out.
    /// Each with the anchor of the page that says more.
    pub fn counts(&self) -> Vec<(String, String)> {
        let mut counts = vec![format!("过 {}", self.of(Outcome::Pass).len())];
        counts.extend(not_passed(|w| self.of(w).len()));
        // One that could not run needs no evidence, but the steps it lists do.
        let bare = |i: &Item| i.outcome == Some(Outcome::Error) && i.steps.is_empty();
        let claims = self.claims().into_iter().filter(|i| !bare(i));
        let backed = claims.chain(self.automatic());
        let thin: Vec<Item> = backed.filter(|i| self.thin(i)).collect();
        let doubted: std::collections::BTreeSet<&str> = self
            .state
            .review
            .iter()
            .flat_map(|r| r.doubts.iter().map(|d| d.on.as_str()))
            .collect();
        let all = self.constraints.len();
        [
            (
                "ask".to_string(),
                self.ask_rows().len(),
                "等你定 {} 件".to_string(),
            ),
            ("gaps".into(), self.state.gaps.len(), "没验证 {} 处".into()),
            (
                "rules".into(),
                1,
                format!("{all} 条约束：{}", counts.join("、")),
            ),
            (
                thin.first().map_or("claims".into(), |i| self.place(&i.id)),
                thin.len(),
                "证据不全 {} 项".into(),
            ),
            (
                doubted.first().map_or("claims".into(), |on| self.place(on)),
                doubted.len(),
                "审视说对不上 {} 项".into(),
            ),
        ]
        .into_iter()
        .filter(|(_, n, _)| *n > 0)
        .map(|(at, n, text)| (at, text.replace("{}", &n.to_string())))
        .collect()
    }

    pub fn of(&self, outcome: Outcome) -> Vec<&Constraint> {
        self.constraints
            .iter()
            .filter(|r| self.state.results[&r.id].outcome == outcome)
            .collect()
    }
}

/// A file with nothing in it, or a directory of only such files. Evidence that is gone counts too.
pub fn is_blank(dir: &Path, rel: &str) -> bool {
    let path = dir.join(rel);
    if path.is_dir() {
        let kids = std::fs::read_dir(&path).into_iter().flatten().flatten();
        return kids
            .map(|e| format!("{rel}/{}", e.file_name().to_string_lossy()))
            .all(|kid| is_blank(dir, &kid));
    }
    match std::fs::metadata(&path) {
        // Large enough to say something without reading it.
        Ok(m) if m.len() > 1024 => false,
        Ok(_) => std::fs::read(&path).map_or(true, |b| b.trim_ascii().is_empty()),
        Err(_) => true,
    }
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
pub fn name(requirement: &str, id: &str) -> String {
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
pub fn shorten(requirement: &str) -> String {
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
pub fn sentences(text: &str, pad: &str) -> String {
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

/// What backs a claim as a whole, by name: `（证据：a.png、b.log）`.
fn backing(r: &Report, i: &Item) -> String {
    const SHOWN: usize = 3;
    let names: Vec<String> = i
        .evidence
        .iter()
        .take(SHOWN)
        .map(|e| file_note(&r.run.dir, e))
        .collect();
    match i.evidence.len() {
        0 if i.steps.is_empty() => "（没留证据）".into(),
        0 => String::new(),
        n if n > SHOWN => format!("（证据：{} 等 {n} 份）", names.join("、")),
        _ => format!("（证据：{}）", names.join("、")),
    }
}

/// The name of a piece of evidence, and that it is blank when it is.
pub fn file_note(dir: &Path, rel: &str) -> String {
    let name = evidence::name(rel);
    if is_blank(dir, rel) {
        format!("{name} 是空的")
    } else {
        name.to_string()
    }
}

/// The evidence of a step by name, with the lines that were pointed at when they are shown.
fn step_note(dir: &Path, s: &Step) -> String {
    let Some(rel) = &s.evidence else {
        return "没留证据".into();
    };
    let name = file_note(dir, rel);
    match evidence::kind(dir, rel) {
        evidence::Kind::Text(text) => {
            let e = evidence::excerpt(&text, s.lines.as_deref());
            match e.pointed && !e.picked.is_empty() {
                true => format!("{name} {}", e.label()),
                false => name,
            }
        }
        _ => name,
    }
}

/// Each step on a line with its evidence, then what the reviewer holds against the claim.
fn steps_and_doubts(r: &Report, i: &Item) -> String {
    let mut o = String::new();
    for s in i.steps {
        let shown = step_note(&r.run.dir, s);
        o.push_str(&format!("   - {} → {shown}\n", one_line(&s.text)));
    }
    for d in &i.doubts {
        o.push_str(&format!("   审视：对不上，{}\n", one_line(d)));
    }
    o
}

/// The same sections in the same order as the page. Pictures and logs are named here and shown there.
fn render(r: &Report) -> String {
    let review = r.state.review.as_ref().expect("review checked before");
    let counts: Vec<String> = r.counts().into_iter().map(|c| c.1).collect();
    let mut o = format!("{}｜{}\n{}\n", review.verdict, r.title(), counts.join("｜"));
    let rows = r.ask_rows();
    if !rows.is_empty() {
        o.push_str(&format!("\n等你定 {} 件\n", rows.len()));
    }
    for (n, row) in rows.iter().enumerate() {
        // Which test or gap it is; a constraint is named in the row itself.
        let to = match row.from {
            AskFrom::Temp(_) | AskFrom::Gap(_) => format!("（{}）", row.from.link()),
            AskFrom::Constraint(_) | AskFrom::Unguarded => String::new(),
        };
        o.push_str(&format!(
            "{}. {}：{}{to}\n",
            n + 1,
            row.from.word(),
            row.what
        ));
        match row.from {
            // Advice is read sentence by sentence; the rest is one line.
            AskFrom::Constraint(_) => o.push_str(&sentences(&row.more, "   ")),
            _ => o.push_str(&format!("   {}\n", row.more)),
        }
    }

    if !review.because.is_empty() {
        o.push_str(&format!("\n{}\n", why_title(&review.verdict)));
        for b in &review.because {
            o.push_str(&format!("- {}\n", one_line(b)));
        }
    }

    if !r.state.gaps.is_empty() {
        o.push_str(&format!("\n没验证 {} 处\n", r.state.gaps.len()));
    }
    for group in Group::ALL {
        let gaps = r.gaps(group);
        if gaps.is_empty() {
            continue;
        }
        // One group is the plain list it always was.
        if gaps.len() < r.state.gaps.len() || group != Group::Open {
            o.push_str(&format!("{} {}\n", group.title(), gaps.len()));
        }
        for (n, g) in gaps {
            o.push_str(&format!(
                "- {n} {}；{}：{}\n",
                title(&g.text),
                group.second(),
                one_line(&g.instead)
            ));
        }
    }

    let claims = r.claims();
    if !claims.is_empty() {
        o.push_str(&format!("\n说法和证据 {} 项\n", claims.len()));
    }
    for i in &claims {
        let word = i.tag().map_or(String::new(), |t| format!("（{t}）"));
        let title = match i.constraint {
            Some(_) => format!("- {}", name(i.text, &i.id)),
            None => format!("{} {}", i.id, title(i.text)),
        };
        o.push_str(&format!(
            "{title}{word}{}\n{}",
            backing(r, i),
            steps_and_doubts(r, i)
        ));
    }

    let auto = r.automatic();
    let notes = change_notes(r);
    let skip = r.of(Outcome::Skip);
    o.push_str(&format!("\n长期约束 {} 条\n", r.constraints.len()));
    if !auto.is_empty() {
        let of = |kind: &str| {
            let n = auto
                .iter()
                .filter(|i| i.constraint.is_some_and(|c| c.kind == kind));
            (kind.to_string(), n.count())
        };
        let kinds: Vec<String> = [of("static"), of("test")]
            .into_iter()
            .filter(|(_, n)| *n > 0)
            .map(|(kind, n)| format!("{kind} {n}"))
            .collect();
        o.push_str(&format!("机器自动判的都过：{}\n", kinds.join("、")));
        let bare: Vec<&str> = auto
            .iter()
            .filter(|i| r.thin(i))
            .map(|i| i.id.as_str())
            .collect();
        if !bare.is_empty() {
            o.push_str(&format!(
                "- {} 条没留证据或证据是空的：{}\n",
                bare.len(),
                bare.join("、")
            ));
        }
        for i in auto
            .iter()
            .filter(|i| !i.doubts.is_empty() || !i.steps.is_empty())
        {
            o.push_str(&format!(
                "- {}\n{}",
                name(i.text, &i.id),
                steps_and_doubts(r, i)
            ));
        }
    }
    match &r.changes.base {
        Err(why) => o.push_str(&format!(
            "约束改动：没法对比（{}），只列 agent 说明\n",
            one_line(why)
        )),
        Ok(b) if !notes.is_empty() => {
            let n = notes.iter().map(|c| c.ids.len()).sum::<usize>();
            o.push_str(&format!("约束改动 {n} 条（相对 {b}）\n"));
        }
        Ok(_) => {}
    }
    for n in &notes {
        o.push_str(&change_text(n));
    }
    if !skip.is_empty() {
        o.push_str(&format!("跳过 {} 条\n", skip.len()));
    }
    for c in &skip {
        let why = one_line(&r.state.results[&c.id].text);
        let item = r.item(c);
        let backing = match item.evidence.is_empty() {
            true => String::new(),
            false => backing(r, &item),
        };
        o.push_str(&format!(
            "- {}：{why}{backing}\n{}",
            name(&c.constraint, &c.id),
            steps_and_doubts(r, &item)
        ));
    }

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
    for d in r.stray_doubts() {
        o.push_str(&format!("  对不上 {}：{}\n", d.on, one_line(&d.text)));
    }
    o.push_str(&format!(
        "\n网页：file://{}\n",
        crate::html::url(&page_of(r).to_string_lossy())
    ));
    o
}

/// The heading over the reviewer's reasons: a reservation, or a remark on a clean verdict.
pub fn why_title(verdict: &str) -> String {
    match verdict {
        "可信" => "审视者提醒的".into(),
        v => format!("为什么是{v}"),
    }
}

fn page_of(r: &Report) -> std::path::PathBuf {
    r.run.dir.join("report.html")
}

/// The changes, those that say the same about several constraints as one entry. A changed
/// requirement always stands alone.
pub fn change_notes(r: &Report) -> Vec<ChangeNote> {
    let mut out: Vec<ChangeNote> = Vec::new();
    for row in r.change_rows() {
        let one = change(r, &row);
        let same = out.iter_mut().find(|n| {
            n.requirement.is_none()
                && one.requirement.is_none()
                && n.kind == one.kind
                && n.what == one.what
                && n.why == one.why
                && n.why.is_some()
        });
        match same {
            Some(n) => {
                n.ids.extend(one.ids);
                n.name = n.ids.join("、");
            }
            None => out.push(one),
        }
    }
    out
}

fn change(r: &Report, row: &ChangeRow) -> ChangeNote {
    let now = r.constraints.iter().find(|c| c.id == row.id);
    let old = r.changes.before.get(row.id);
    let before = fields(old.map_or("", String::as_str));
    let was = before
        .get("constraint")
        .and_then(|v| v.as_str())
        .unwrap_or_default()
        .trim();
    let is = now.map_or(was, |c| c.constraint.trim());
    let edited = row.files().iter().any(|f| f == "constraint.yaml");
    let unreadable = edited && old.is_some() && was.is_empty();
    let reworded = edited && was != is;
    let what = (!row.files().is_empty() && !unreadable)
        .then(|| {
            let path = constraints::constraints_dir(&r.root)
                .join(row.id)
                .join("constraint.yaml");
            let after = if edited {
                fields(&std::fs::read_to_string(path).unwrap_or_default())
            } else {
                before.clone()
            };
            let parts = what_changed(&before, &after, row.files()).join("、");
            match (parts.is_empty(), was != is) {
                (false, true) => Some(format!("另改：{parts}")),
                (false, false) => Some(format!("要求没变，改了：{parts}")),
                (true, false) => Some("内容没变，只改了格式或注释".into()),
                (true, true) => None,
            }
        })
        .flatten();
    ChangeNote {
        // Without a base nobody compared the files: say neither changed nor unchanged.
        kind: match r.changes.base {
            Ok(_) => row.kind().into(),
            Err(_) => String::new(),
        },
        ids: vec![row.id.to_string()],
        name: if reworded {
            row.id.to_string()
        } else {
            name(is, row.id)
        },
        requirement: reworded.then(|| {
            let was = if unreadable {
                "读不出来，改动前的文件不是现在的格式"
            } else {
                was
            };
            (was.to_string(), is.to_string())
        }),
        what,
        why: row
            .notes
            .map(|n| n.iter().map(|t| one_line(t)).collect::<Vec<_>>().join("；")),
    }
}

fn change_text(n: &ChangeNote) -> String {
    let mut o = format!("- {} {}\n", n.kind, n.name).replace("-  ", "- ");
    if let Some((was, is)) = &n.requirement {
        for (word, text) in [("原", was), ("现", is)] {
            // Whole, not shortened: this is where a looser requirement shows.
            o.push_str(&format!("  {word}：{}\n", text.replace('\n', "\n    ")));
        }
    }
    if let Some(what) = &n.what {
        o.push_str(&format!("  {what}\n"));
    }
    o.push_str(&format!("  原因：{}\n", n.why.as_deref().unwrap_or("没写")));
    o
}

/// Newlines folded so each item stays on one line.
pub fn one_line(t: &str) -> String {
    t.split_whitespace().collect::<Vec<_>>().join(" ")
}
