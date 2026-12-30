//! `av end`: refuse while records are missing, then write the report. The report only
//! shows what the agent recorded and what changed on disk; it concludes nothing.

use crate::constraints::{self, Constraint};
use crate::evidence;
use crate::lang::{say, Lang};
use crate::run::{Code, Ended, Outcome, Run, State, Step};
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
    pub fn name(&self, lang: Lang) -> &'static str {
        match self {
            Change::Added => lang.pick("新增", "added"),
            Change::Updated(_) => lang.pick("更新", "changed"),
            Change::Removed => lang.pick("删除", "removed"),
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
    pub fn kind(&self, lang: Lang) -> &'static str {
        self.change
            .map_or(lang.pick("文件没有改动", "files unchanged"), |c| {
                c.name(lang)
            })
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
}

impl Item<'_> {
    /// How its constraint came out when that is the user's to look at: 要你看, 跑不了.
    pub fn tag(&self, lang: Lang) -> Option<&'static str> {
        match self.outcome {
            Some(o @ (Outcome::Look | Outcome::Error)) => Some(o.word(lang)),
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
}

/// One constraint the user has to look at, as a row of 等你定.
pub struct AskRow {
    /// 要你看 or 跑不了.
    pub word: &'static str,
    /// The constraint, by the start of its requirement and its id.
    pub what: String,
    /// The advice, or why it could not run.
    pub more: String,
    /// The anchor of where the page shows what backs it, when something does.
    pub at: Option<String>,
}

/// What a record is called on one line: its first line.
pub fn title(text: &str) -> String {
    one_line(text.trim().lines().next().unwrap_or_default())
}

/// The first line of a record is its title, the rest says more.
pub fn head_body(text: &str) -> (&str, &str) {
    let text = text.trim();
    match text.split_once('\n') {
        Some((head, body)) => (head.trim(), body.trim()),
        None => (text, ""),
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
pub fn constraint_changes(p: &Project, lang: Lang) -> Changes {
    compare(p, lang).unwrap_or_else(|why| Changes {
        base: Err(why),
        constraints: BTreeMap::new(),
        diffs: BTreeMap::new(),
        before: BTreeMap::new(),
    })
}

fn compare(p: &Project, lang: Lang) -> Result<Changes, String> {
    let top = p.top.as_ref().ok_or(xdg::no_git(lang))?;
    let mut why = lang
        .pick("取不到默认分支", "no default branch found")
        .to_string();
    let found = ["origin/HEAD", "main", "master"].iter().find_map(|b| {
        xdg::git(top, &["rev-parse", "-q", "--verify", b]).ok()?;
        match xdg::git_in(lang, top, &["merge-base", "HEAD", b]) {
            Ok(h) => Some((b.to_string(), h.trim().to_string())),
            Err(e) => {
                why = say!(
                    lang,
                    "和 {b} 没有共同的提交，或 git 出错：{}",
                    "no commit in common with {b}, or git failed: {}",
                    e.trim_end_matches(['：', ':', ' '])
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
    let t = xdg::git_in(
        lang,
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
    let t = xdg::git_in(
        lang,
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
            xdg::git_in(lang, top, &["diff", "--no-color", &base, "--", &yaml])?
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
    let lang = run.file.lang;
    run.file.ended = Some(Ended {
        at: xdg::now(),
        code: Code::now(p, lang),
    });
    run.file.title = title.map(one_line);
    let changes = constraint_changes(p, lang);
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
    // The page first: a report.txt that links to it must not exist without it. The agent works on
    // the page afterwards; the copy stays as recorded, to start over from and to compare with.
    let page = crate::html::render(&rep);
    for (path, text) in [
        (rep.run.dir.join("report.recorded.html"), page.clone()),
        (page_of(&rep), page),
        (rep.run.dir.join("report.txt"), rep.text.clone()),
    ] {
        std::fs::write(&path, text)
            .map_err(|e| format!("没有结束，报告写不进 {}：{e}", path.display()))?;
    }
    rep.run.save()?;
    Ok(rep)
}

impl Report {
    /// What the user reads this run in.
    pub fn lang(&self) -> Lang {
        self.run.file.lang
    }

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
            None => say!(self.lang(), "{} 的验证", "Verification of {}", self.project),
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
        }
    }

    /// 要你看 first, then 跑不了.
    pub fn asks(&self) -> Vec<Item<'_>> {
        let of = |o| self.of(o).into_iter().map(|c| self.item(c));
        of(Outcome::Look).chain(of(Outcome::Error)).collect()
    }

    /// The constraints the user has to look at: what an agent could not settle or could not run.
    pub fn ask_rows(&self) -> Vec<AskRow> {
        self.asks()
            .into_iter()
            .map(|i| {
                let last = &self.state.results[&i.id];
                let shown = !i.steps.is_empty() || !i.evidence.is_empty();
                AskRow {
                    word: last.outcome.word(self.lang()),
                    what: name(i.text, &i.id, self.lang()),
                    more: last.text.trim().to_string(),
                    at: shown.then(|| i.anchor()),
                }
            })
            .collect()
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
        let lang = self.lang();
        let mut counts = vec![format!(
            "{} {}",
            Outcome::Pass.word(lang),
            self.of(Outcome::Pass).len()
        )];
        counts.extend(not_passed(lang, |w| self.of(w).len()));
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
        let rules = say!(
            lang,
            "{} 条约束：{}",
            "Constraints: {} ({})",
            self.constraints.len(),
            lang.list(&counts)
        );
        [
            (
                "ask".to_string(),
                self.ask_rows().len(),
                lang.pick("等你定 {} 件", "For you to decide: {}"),
            ),
            (
                "gaps".into(),
                self.state.gaps.len(),
                lang.pick("没验证 {} 处", "Not verified: {}"),
            ),
            ("rules".into(), 1, rules.as_str()),
            (
                thin.first().map_or("claims".into(), |i| self.place(&i.id)),
                thin.len(),
                lang.pick("证据不全 {} 项", "Incomplete evidence: {}"),
            ),
            (
                doubted.first().map_or("claims".into(), |on| self.place(on)),
                doubted.len(),
                lang.pick("审视说对不上 {} 项", "Disputed by the reviewer: {}"),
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
pub fn not_passed(lang: Lang, count: impl Fn(Outcome) -> usize) -> Vec<String> {
    [Outcome::Look, Outcome::Error, Outcome::Skip]
        .into_iter()
        .map(|w| (w.word(lang), count(w)))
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

/// [`pauses`] in a text that may be English too: its marks also stand inside names and numbers
/// (`report.html`, `3.5`), so they count only before a space or at the end, and a full stop not after
/// a list number or an abbreviation (`1. Open`, `e.g. Safari`) nor before a small letter.
fn stops(text: &str, zh: &[char], en: &[char], lang: Lang) -> Vec<usize> {
    if lang == Lang::Zh {
        return pauses(text, zh);
    }
    let ends = |at: &usize| {
        let (before, after) = text.split_at(*at);
        let mark = before.chars().next_back().unwrap_or_default();
        if zh.contains(&mark) || after.is_empty() {
            return true;
        }
        let word = before.trim_end_matches('.').split_whitespace().next_back();
        let word = word.unwrap_or_default().trim_start_matches(['(', '“']);
        let number = word.len() <= 2 && word.chars().all(|c| c.is_ascii_digit());
        let short = word == "vs" || (word.contains('.') && word.split('.').all(|w| w.len() == 1));
        let small = after.trim_start().starts_with(char::is_lowercase);
        after.starts_with(char::is_whitespace) && !(mark == '.' && (number || short || small))
    };
    let mut out = pauses(text, &[zh, en].concat());
    out.retain(ends);
    out
}

/// What to recognise a constraint by: the start of its requirement, then its id.
pub fn name(requirement: &str, id: &str, lang: Lang) -> String {
    let short = shorten(requirement, lang);
    if short.is_empty() {
        id.to_string()
    } else {
        say!(lang, "{short}（{id}）", "{short} ({id})")
    }
}

/// A Chinese character is as wide as two Latin ones.
const fn name_chars(lang: Lang) -> usize {
    match lang {
        Lang::Zh => 40,
        Lang::En => 80,
    }
}

/// The first sentence, at most [`name_chars`] of it: cut at a pause in the second half if there is
/// one, else between words. `…` whenever something is left out.
pub fn shorten(requirement: &str, lang: Lang) -> String {
    let (ends, marks): (&[char], &[char]) = match lang {
        Lang::Zh => (&['。', '；'], &['，', '：', '、', ',']),
        Lang::En => (&['。', '；', '.', ';'], &['，', '：', '、', ',', ':', ';']),
    };
    let most = name_chars(lang);
    let text = requirement.trim();
    let line = text.lines().next().unwrap_or_default().trim_end();
    let end = stops(line, &['。', '；'], &['.', ';'], lang)
        .first()
        .copied();
    let first = line[..end.unwrap_or(line.len())].trim_end_matches(ends);
    let Some((end, next)) = first.char_indices().nth(most) else {
        let all = text.trim_end_matches(ends).len() == first.len();
        return format!("{first}{}", if all { "" } else { "…" });
    };
    let head = &first[..end];
    let half = first.char_indices().nth(most / 2).map_or(0, |c| c.0);
    let word = |c: char| c.is_ascii_alphanumeric();
    let pause = stops(head, &['，', '：', '、', ','], &[':', ';'], lang).pop();
    let cut = match pause {
        Some(at) if at > half => head[..at].trim_end_matches(marks),
        _ if word(next) && !head.trim_end_matches(word).is_empty() => head.trim_end_matches(word),
        _ => head,
    };
    format!("{}…", cut.trim_end())
}

/// One sentence per line, each `pad` in: long advice stays readable in a terminal.
pub fn sentences(text: &str, pad: &str, lang: Lang) -> String {
    let mut o = String::new();
    for line in text.lines().map(one_line).filter(|l| !l.is_empty()) {
        let mut from = 0;
        for at in stops(&line, &['。', '？', '！'], &['.', '?', '!'], lang) {
            // A note right after the full stop still belongs to the sentence, as does `？！`.
            let rest = &line[at..];
            if rest.starts_with(['（', '。', '？', '！'])
                || (lang == Lang::En && rest.trim_start().starts_with('('))
            {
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

/// An item of a constraint as an English report names it. `av set` asks for it in Chinese.
fn item_en(key: &str) -> &str {
    match key {
        "constraint" => "requirement",
        "why" => "reason",
        "command" => "check command",
        "setup" => "how to set up the scene",
        "skip_when" => "when to skip",
        "update_when" => "when to update",
        "remove_when" => "when to remove",
        "gaps" => "what the check misses",
        "existing" => "existing violations",
        key => key,
    }
}

/// What a changed constraint says differently, in the words `av set` uses, then its other files.
fn what_changed(
    before: &serde_yaml::Mapping,
    now: &serde_yaml::Mapping,
    files: &[String],
    lang: Lang,
) -> Vec<String> {
    let differs = |key: &str| before.get(key) != now.get(key);
    let mut out: Vec<String> = Vec::new();
    if differs("type") {
        out.push(lang.pick("类型", "type").into());
    }
    out.extend(
        constraints::ITEMS
            .iter()
            .filter(|i| i.key != "constraint" && differs(i.key))
            .map(|i| lang.pick(i.label, item_en(i.key)).to_string()),
    );
    let samples = files.iter().filter(|f| f.starts_with("samples/")).count();
    for f in files {
        match f.as_str() {
            "constraint.yaml" => {}
            "check.sh" => out.push(lang.pick("检查脚本", "check script").into()),
            f if f.starts_with("samples/") => {}
            f => out.push(f.to_string()),
        }
    }
    if samples > 0 {
        out.push(say!(lang, "样例（{samples} 个）", "samples ({samples})"));
    }
    out
}

/// What backs a claim as a whole, by name: `（证据：a.png、b.log）`.
fn backing(r: &Report, i: &Item) -> String {
    let lang = r.lang();
    const SHOWN: usize = 3;
    let names: Vec<String> = i
        .evidence
        .iter()
        .take(SHOWN)
        .map(|e| file_note(&r.run.dir, e, lang))
        .collect();
    match i.evidence.len() {
        0 if i.steps.is_empty() => lang.pick("（没留证据）", " (no evidence kept)").into(),
        0 => String::new(),
        n if n > SHOWN => say!(
            lang,
            "（证据：{} 等 {n} 份）",
            " (evidence: {} and more, {n} in all)",
            lang.list(&names)
        ),
        _ => say!(lang, "（证据：{}）", " (evidence: {})", lang.list(&names)),
    }
}

/// The name of a piece of evidence, and that it is blank when it is.
pub fn file_note(dir: &Path, rel: &str, lang: Lang) -> String {
    let name = evidence::name(rel);
    if is_blank(dir, rel) {
        say!(lang, "{name} 是空的", "{name} is empty")
    } else {
        name.to_string()
    }
}

/// Said wherever a claim has nothing to show; the agent leaves it on the page.
pub fn no_evidence(lang: Lang) -> &'static str {
    lang.pick("没留证据", "No evidence kept")
}

/// The evidence of a step by name.
fn step_note(dir: &Path, s: &Step, lang: Lang) -> String {
    match &s.evidence {
        Some(rel) => file_note(dir, rel, lang),
        None => no_evidence(lang).into(),
    }
}

/// Each step on a line with its evidence, then what the reviewer holds against the claim.
fn steps_and_doubts(r: &Report, i: &Item) -> String {
    let mut o = String::new();
    for s in i.steps {
        let shown = step_note(&r.run.dir, s, r.lang());
        o.push_str(&format!("   - {} → {shown}\n", one_line(&s.text)));
    }
    for d in &i.doubts {
        o.push_str(&say!(
            r.lang(),
            "   审视：对不上，{}\n",
            "   Disputed by the reviewer: {}\n",
            one_line(d)
        ));
    }
    o
}

/// The same sections in the same order as the page. Pictures and logs are named here and shown there.
fn render(r: &Report) -> String {
    let lang = r.lang();
    let bar = lang.pick("｜", " | ");
    let verdict = crate::run::verdict_word(
        &r.state
            .review
            .as_ref()
            .expect("review checked before")
            .verdict,
        lang,
    );
    let review = r.state.review.as_ref().expect("review checked before");
    let counts: Vec<String> = r.counts().into_iter().map(|c| c.1).collect();
    let mut o = format!("{verdict}{bar}{}\n{}\n", r.title(), counts.join(bar));
    let rows = r.ask_rows();
    if !rows.is_empty() {
        o.push_str(&say!(
            lang,
            "\n等你定 {} 件\n",
            "\nFor you to decide: {}\n",
            rows.len()
        ));
    }
    for (n, row) in rows.iter().enumerate() {
        o.push_str(&say!(
            lang,
            "{}. {}：{}\n",
            "{}. {}: {}\n",
            n + 1,
            row.word,
            row.what
        ));
        o.push_str(&sentences(&row.more, "   ", lang));
    }

    if !r.state.gaps.is_empty() {
        o.push_str(&say!(
            lang,
            "\n没验证 {} 处\n",
            "\nNot verified: {}\n",
            r.state.gaps.len()
        ));
    }
    for (what, instead) in &r.state.gaps {
        o.push_str(&say!(
            lang,
            "- {}；现在靠：{}\n",
            "- {}; for now relying on: {}\n",
            title(what),
            one_line(instead)
        ));
    }

    let claims = r.claims();
    if !claims.is_empty() {
        o.push_str(&say!(
            lang,
            "\n说法和证据 {} 项\n",
            "\nClaims and evidence: {}\n",
            claims.len()
        ));
    }
    for i in &claims {
        let word = i
            .tag(lang)
            .map_or(String::new(), |t| say!(lang, "（{t}）", " ({t})"));
        let title = match i.constraint {
            Some(_) => format!("- {}", name(i.text, &i.id, lang)),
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
    o.push_str(&say!(
        lang,
        "\n长期约束 {} 条\n",
        "\nConstraints: {}\n",
        r.constraints.len()
    ));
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
        o.push_str(&say!(
            lang,
            "机器自动判的都过：{}\n",
            "Decided by a machine, all passed: {}\n",
            lang.list(&kinds)
        ));
        let bare: Vec<&str> = auto
            .iter()
            .filter(|i| r.thin(i))
            .map(|i| i.id.as_str())
            .collect();
        if !bare.is_empty() {
            o.push_str(&say!(
                lang,
                "- {} 条没留证据或证据是空的：{}\n",
                "- No evidence kept, or it is empty: {} ({})\n",
                bare.len(),
                lang.list(&bare)
            ));
        }
        for i in auto
            .iter()
            .filter(|i| !i.doubts.is_empty() || !i.steps.is_empty())
        {
            o.push_str(&format!(
                "- {}\n{}",
                name(i.text, &i.id, lang),
                steps_and_doubts(r, i)
            ));
        }
    }
    match &r.changes.base {
        Err(why) => o.push_str(&say!(
            lang,
            "约束改动：没法对比（{}），只列 agent 说明\n",
            "Constraint changes: nothing to compare with ({}), only what the agent noted\n",
            one_line(why)
        )),
        Ok(b) if !notes.is_empty() => {
            let n = notes.iter().map(|c| c.ids.len()).sum::<usize>();
            o.push_str(&say!(
                lang,
                "约束改动 {n} 条（相对 {b}）\n",
                "Constraint changes: {n} (against {b})\n"
            ));
        }
        Ok(_) => {}
    }
    for n in &notes {
        o.push_str(&change_text(n, lang));
    }
    if !skip.is_empty() {
        o.push_str(&say!(lang, "跳过 {} 条\n", "Skipped: {}\n", skip.len()));
    }
    for c in &skip {
        let why = one_line(&r.state.results[&c.id].text);
        let item = r.item(c);
        let backing = match item.evidence.is_empty() {
            true => String::new(),
            false => backing(r, &item),
        };
        o.push_str(&say!(
            lang,
            "- {}：{why}{backing}\n{}",
            "- {}: {why}{backing}\n{}",
            name(&c.constraint, &c.id, lang),
            steps_and_doubts(r, &item)
        ));
    }

    // The text report shows the first paragraph of the review; the HTML has all of it.
    let first = review.text.trim().split("\n\n").next().unwrap_or("").trim();
    let more = if review.text.trim().contains("\n\n") {
        lang.pick("（全文见网页）", " (in full on the page)")
    } else {
        ""
    };
    o.push_str(&say!(
        lang,
        "\n审视：{}\n{}",
        "\nReview: {}\n{}",
        verdict,
        sentences(&format!("{first}{more}"), "  ", lang)
    ));
    for d in r.stray_doubts() {
        o.push_str(&say!(
            lang,
            "  对不上 {}：{}\n",
            "  Disputed {}: {}\n",
            d.on,
            one_line(&d.text)
        ));
    }
    o.push_str(&say!(
        lang,
        "\n网页：file://{}\n",
        "\nPage: file://{}\n",
        crate::html::url(&page_of(r).to_string_lossy())
    ));
    o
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
                n.name = r.lang().list(&n.ids);
            }
            None => out.push(one),
        }
    }
    out
}

fn change(r: &Report, row: &ChangeRow) -> ChangeNote {
    let lang = r.lang();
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
            let parts = lang.list(&what_changed(&before, &after, row.files(), lang));
            match (parts.is_empty(), was != is) {
                (false, true) => Some(say!(lang, "另改：{parts}", "Also changed: {parts}")),
                (false, false) => Some(say!(
                    lang,
                    "要求没变，改了：{parts}",
                    "Same requirement; changed: {parts}"
                )),
                (true, false) => {
                    let text = lang.pick(
                        "内容没变，只改了格式或注释",
                        "Same content; only formatting or comments changed",
                    );
                    Some(text.into())
                }
                (true, true) => None,
            }
        })
        .flatten();
    ChangeNote {
        // Without a base nobody compared the files: say neither changed nor unchanged.
        kind: match r.changes.base {
            Ok(_) => say!(lang, "{}", "{}:", row.kind(lang)),
            Err(_) => String::new(),
        },
        ids: vec![row.id.to_string()],
        name: if reworded {
            row.id.to_string()
        } else {
            name(is, row.id, lang)
        },
        requirement: reworded.then(|| {
            let was = if unreadable {
                lang.pick(
                    "读不出来，改动前的文件不是现在的格式",
                    "unreadable: the earlier file is not in the current format",
                )
            } else {
                was
            };
            (was.to_string(), is.to_string())
        }),
        what,
        why: row.notes.map(|n| {
            n.iter()
                .map(|t| one_line(t))
                .collect::<Vec<_>>()
                .join(lang.pick("；", "; "))
        }),
    }
}

fn change_text(n: &ChangeNote, lang: Lang) -> String {
    let mut o = format!("- {} {}\n", n.kind, n.name).replace("-  ", "- ");
    if let Some((was, is)) = &n.requirement {
        for (word, text) in [
            (lang.pick("原", "Before"), was),
            (lang.pick("现", "Now"), is),
        ] {
            // Whole, not shortened: this is where a looser requirement shows.
            o.push_str(&say!(
                lang,
                "  {word}：{}\n",
                "  {word}: {}\n",
                text.replace('\n', "\n    ")
            ));
        }
    }
    if let Some(what) = &n.what {
        o.push_str(&format!("  {what}\n"));
    }
    o.push_str(&say!(
        lang,
        "  原因：{}\n",
        "  Why: {}\n",
        n.why.as_deref().unwrap_or(lang.pick("没写", "not given"))
    ));
    o
}

/// Newlines folded so each item stays on one line.
pub fn one_line(t: &str) -> String {
    t.split_whitespace().collect::<Vec<_>>().join(" ")
}
