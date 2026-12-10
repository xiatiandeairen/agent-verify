//! `av status` (design "命令", G1 G8): one screen of where every constraint stands, the
//! browser home page next to the acceptance reports, and one constraint in detail.
//!
//! Proof states come from `proof::status`; block counts from the verdicts of finished
//! acceptances in every work tree of the project (`accept::recorded_runs`). Nothing here
//! runs a check.

use crate::accept::{self, Level};
use crate::html::{esc, url, CSS};
use crate::proof::{self, ProofRecord, ProofState};
use crate::spec;
use crate::xdg::{Dirs, Project};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

/// "近 30 天".
pub const WINDOW_DAYS: u64 = 30;

/// Why a valid proof is marked as not yet vouched for by an acceptance.
pub const UNTRUSTED_NOTE: &str =
    "还没经过验收复核：这份证明不是验收自己证明或重跑过的（普通 av prove 写的，或手写的），下次验收会重跑一遍";

/// How false alarms are counted until there is a direct record of them.
pub const FALSE_ALARM_NOTE: &str =
    "近似：验收中给已有约束新增的不误报（clean）样例数；设计里用户认定误报后加一个不误拦样例，但也有别的原因加 clean 样例";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Proof {
    /// A record matches the current fingerprint.
    Valid,
    /// Valid, ui-test / e2e: detect and clean only (S5).
    Partial,
    /// Proved before, but something it depends on changed since.
    Stale,
    /// Never proved, or cannot be (`existing`, S7).
    Unproven,
    Human,
    /// The constraint file or its samples break the format rules.
    Invalid,
}

impl Proof {
    pub fn word(self) -> &'static str {
        match self {
            Proof::Valid => "证明有效",
            Proof::Partial => "部分证明",
            Proof::Stale => "证明作废",
            Proof::Unproven => "未证明",
            Proof::Human => "人看",
            Proof::Invalid => "格式不对",
        }
    }
    fn class(self) -> &'static str {
        match self {
            Proof::Valid | Proof::Partial => "met",
            Proof::Stale | Proof::Invalid => "notmet",
            Proof::Unproven => "look",
            Proof::Human => "notrun",
        }
    }
    /// Needs proving before it counts as guarded.
    pub fn open(self) -> bool {
        matches!(self, Proof::Stale | Proof::Unproven | Proof::Invalid)
    }
}

/// One sample dimension of a proof record.
#[derive(Debug, Clone, Serialize)]
pub struct Dim {
    pub dim: String,
    pub block: usize,
    pub pass: usize,
    pub gap: usize,
    /// Gap samples that the check blocks after all.
    pub gap_closed: usize,
}

fn dim_word(d: &str) -> &'static str {
    match d {
        "detect" => "会报错",
        "clean" => "不误报",
        "scope" => "范围对",
        "edge" => "边界",
        "bypass" => "绕不过去",
        _ => "",
    }
}

impl Dim {
    fn text(&self) -> String {
        let mut p = vec![];
        if self.block > 0 {
            p.push(format!("拦 {}", self.block));
        }
        if self.pass > 0 {
            p.push(format!("过 {}", self.pass));
        }
        if self.gap > 0 {
            p.push(format!(
                "已接受的缺口 {}（其中已补上 {}）",
                self.gap, self.gap_closed
            ));
        }
        format!(
            "{} {}：{} 个样例，全部符合期望：{}",
            dim_word(&self.dim),
            self.dim,
            self.block + self.pass + self.gap,
            p.join("，")
        )
    }
}

fn dims(rec: &ProofRecord) -> Vec<Dim> {
    let order = ["detect", "clean", "scope", "edge", "bypass"];
    let mut m: BTreeMap<String, Dim> = BTreeMap::new();
    for (name, got) in &rec.samples {
        let dim = name.split('.').next().unwrap_or("").to_string();
        let d = m.entry(dim.clone()).or_insert(Dim {
            dim,
            block: 0,
            pass: 0,
            gap: 0,
            gap_closed: 0,
        });
        match got.as_str() {
            "block" => d.block += 1,
            "pass" => d.pass += 1,
            g => {
                d.gap += 1;
                if g.contains("已补上") {
                    d.gap_closed += 1;
                }
            }
        }
    }
    let mut v: Vec<Dim> = m.into_values().collect();
    v.sort_by_key(|d| {
        (
            order
                .iter()
                .position(|o| *o == d.dim)
                .unwrap_or(order.len()),
            d.dim.clone(),
        )
    });
    v
}

#[derive(Debug, Clone, Serialize)]
pub struct Constraint {
    pub id: String,
    /// Empty when the constraint file is broken.
    pub verify: String,
    pub when: String,
    pub expect: String,
    pub proof: Proof,
    /// Why it is unproven, stale or broken.
    pub reasons: Vec<String>,
    /// A valid proof that no acceptance has produced or re-run (`trusted-proofs.json`):
    /// written by a plain `av prove`, or by hand. The next acceptance re-runs it.
    pub untrusted: bool,
    /// The valid record, or for a stale proof the last record of this constraint.
    pub proved_at: Option<String>,
    pub rounds: Option<usize>,
    pub tool_version: Option<String>,
    pub dims: Vec<Dim>,
    pub gaps: Vec<String>,
    pub existing: Option<String>,
    /// Finished acceptances whose verdict on this constraint was 没达到.
    pub blocked: usize,
    pub blocked_recent: usize,
    /// Approximation, see `FALSE_ALARM_NOTE`: `<样例>` names.
    pub false_alarms: Vec<String>,
    pub false_alarms_recent: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct ReportRef {
    pub req: String,
    pub round: u32,
    /// Work-tree directory under `runs/accept/`.
    pub workspace: String,
    pub workspace_root: Option<String>,
    pub finished: String,
    pub not_met: usize,
    pub look: usize,
    /// `report.html`, relative to the project's state directory (where `index.html` is).
    pub path: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct Status {
    pub project: String,
    pub total: usize,
    /// Every constraint with a machine check (not `human`, not broken).
    pub checked: usize,
    pub valid: usize,
    /// Of `valid`: proofs no acceptance has produced or re-run yet.
    pub untrusted: usize,
    pub partial: usize,
    pub stale: usize,
    pub unproven: usize,
    pub invalid: usize,
    pub human: usize,
    /// `gaps` entries over all constraints.
    pub gaps: usize,
    /// Constraints carrying `existing`.
    pub existing: usize,
    pub window_days: u64,
    pub blocked_recent: usize,
    pub false_alarms_recent: usize,
    pub false_alarm_note: &'static str,
    /// The (at most) three constraints blocked most often in the window.
    pub top_blocked: Vec<(String, usize)>,
    pub constraints: Vec<Constraint>,
    pub reports: Vec<ReportRef>,
    /// The home page.
    pub index: String,
}

impl Status {
    pub fn exit_code(&self) -> u8 {
        u8::from(self.stale + self.unproven + self.invalid > 0)
    }
}

/// The latest proof record of every constraint, current or not.
fn last_records(dirs: &Dirs, proj: &Project) -> BTreeMap<String, ProofRecord> {
    let mut m: BTreeMap<String, ProofRecord> = BTreeMap::new();
    let mut files: Vec<_> = std::fs::read_dir(dirs.proofs(proj))
        .map(|r| r.flatten().map(|e| e.path()).collect())
        .unwrap_or_default();
    files.sort();
    for f in files {
        let Some(rec) = std::fs::read_to_string(&f)
            .ok()
            .and_then(|t| serde_json::from_str::<ProofRecord>(&t).ok())
        else {
            continue;
        };
        if m.get(&rec.id).is_none_or(|o| o.proved_at < rec.proved_at) {
            m.insert(rec.id.clone(), rec);
        }
    }
    m
}

fn cutoff() -> String {
    let t = std::time::SystemTime::now() - std::time::Duration::from_secs(WINDOW_DAYS * 86_400);
    humantime::format_rfc3339_millis(t).to_string()
}

/// The proof records acceptances vouch for, and the project they belong to.
struct Trusted<'a> {
    proj: &'a Project,
    map: BTreeMap<String, String>,
}

fn constraint(
    root: &Path,
    dirs: &Dirs,
    id: &str,
    last: &BTreeMap<String, ProofRecord>,
    trusted: &Trusted,
) -> Constraint {
    let mut c = Constraint {
        id: id.to_string(),
        verify: String::new(),
        when: String::new(),
        expect: String::new(),
        proof: Proof::Invalid,
        reasons: vec![],
        untrusted: false,
        proved_at: None,
        rounds: None,
        tool_version: None,
        dims: vec![],
        gaps: vec![],
        existing: None,
        blocked: 0,
        blocked_recent: 0,
        false_alarms: vec![],
        false_alarms_recent: 0,
    };
    let s = match spec::load(root, id) {
        Ok(s) => s,
        Err(e) => {
            c.reasons = e;
            return c;
        }
    };
    c.verify = s.verify.clone();
    c.when = s.when.trim().to_string();
    c.expect = s.expect.trim().to_string();
    c.gaps = s.gaps.clone();
    c.existing = s.existing.as_ref().map(|e| e.trim().to_string());
    let use_rec = |c: &mut Constraint, r: &ProofRecord| {
        c.proved_at = Some(r.proved_at.clone());
        c.rounds = Some(r.rounds);
        c.tool_version = Some(format!("{} {}", r.runtime.tool, r.runtime.tool_version));
        c.dims = dims(r);
    };
    match proof::status(root, dirs, id) {
        Ok(ProofState::Proved(r)) => {
            c.proof = if r.partial {
                Proof::Partial
            } else {
                Proof::Valid
            };
            if r.partial {
                c.reasons
                    .push("ui-test、e2e 只证明会报错、不误报两维".into());
            }
            if !accept::is_trusted(dirs, trusted.proj, &trusted.map, &r.fp) {
                c.untrusted = true;
                c.reasons.push(UNTRUSTED_NOTE.into());
            }
            use_rec(&mut c, &r);
        }
        Ok(ProofState::Stale { .. }) => match last.get(id) {
            Some(r) => {
                c.proof = Proof::Stale;
                c.reasons.push(format!(
                    "上次证明之后约束文字、检查、检查专用配置、样例、env 或运行环境变了，要重新证明：av prove {id}"
                ));
                use_rec(&mut c, r);
            }
            None => {
                c.proof = Proof::Unproven;
                c.reasons.push(format!("没证明过：av prove {id}"));
            }
        },
        Ok(ProofState::Unproven(r)) => {
            c.proof = Proof::Unproven;
            c.reasons.push(r);
        }
        Ok(ProofState::Human) => c.proof = Proof::Human,
        Ok(ProofState::Invalid(e)) => c.reasons = e,
        Err(e) => c.reasons.push(e),
    }
    c
}

/// Everything `av status` shows, computed from the files as they are now.
pub fn compute(root: &Path, dirs: &Dirs) -> Result<Status, String> {
    let proj = Project::locate(root)?;
    let last = last_records(dirs, &proj);
    let trusted = Trusted {
        proj: &proj,
        map: accept::load_trusted(dirs, &proj),
    };
    let mut cons: Vec<Constraint> = accept::constraint_ids(&proj.root)
        .iter()
        .map(|id| constraint(&proj.root, dirs, id, &last, &trusted))
        .collect();
    let since = cutoff();
    let recent = |t: &str| t >= since.as_str();

    // Blocks, reports and false alarms from every finished acceptance, all work trees.
    let state_dir = dirs.state.join(&proj.key);
    let runs = accept::recorded_runs(dirs, &proj);
    let mut blocked: BTreeMap<String, (usize, usize)> = BTreeMap::new();
    let mut first_seen: BTreeMap<(String, String), String> = BTreeMap::new();
    let mut reports = Vec::new();
    for r in runs.iter() {
        let Some(fin) = r.run.finished.clone() else {
            continue;
        };
        let vs = accept::verdicts(&r.run);
        for v in vs.iter().filter(|v| v.level == Level::NotMet) {
            let e = blocked.entry(v.id.clone()).or_default();
            e.0 += 1;
            if recent(&fin) {
                e.1 += 1;
            }
        }
        let ch = &r.run.changes;
        if !ch.first {
            for x in &ch.samples_added {
                let Some((id, name)) = x.rsplit_once('/') else {
                    continue;
                };
                if name.starts_with("clean.") && !ch.added.iter().any(|a| a == id) {
                    let k = (id.to_string(), name.to_string());
                    if first_seen.get(&k).is_none_or(|t| fin < *t) {
                        first_seen.insert(k, fin.clone());
                    }
                }
            }
        }
        if r.dir.join("report.html").is_file() {
            let (not_met, look) = accept::conclusion(&r.run, &vs);
            let rel = r.dir.join("report.html");
            let rel = rel
                .strip_prefix(&state_dir)
                .unwrap_or(&rel)
                .to_string_lossy()
                .replace('\\', "/");
            reports.push(ReportRef {
                req: r.run.req.clone(),
                round: r.run.round,
                workspace: r.ws.clone(),
                workspace_root: r.ws_root.clone(),
                finished: fin.clone(),
                not_met,
                look,
                path: rel,
            });
        }
    }
    reports.sort_by(|a, b| (&a.req, &a.workspace, a.round).cmp(&(&b.req, &b.workspace, b.round)));
    for c in cons.iter_mut() {
        if let Some((all, rec)) = blocked.get(&c.id) {
            c.blocked = *all;
            c.blocked_recent = *rec;
        }
        for ((id, name), t) in &first_seen {
            if *id == c.id {
                c.false_alarms.push(name.clone());
                if recent(t) {
                    c.false_alarms_recent += 1;
                }
            }
        }
    }
    let count = |p: Proof| cons.iter().filter(|c| c.proof == p).count();
    let mut top: Vec<(String, usize)> = cons
        .iter()
        .filter(|c| c.blocked_recent > 0)
        .map(|c| (c.id.clone(), c.blocked_recent))
        .collect();
    top.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    top.truncate(3);
    Ok(Status {
        project: proj.key.clone(),
        total: cons.len(),
        checked: cons
            .iter()
            .filter(|c| !matches!(c.proof, Proof::Human | Proof::Invalid))
            .count(),
        valid: count(Proof::Valid) + count(Proof::Partial),
        untrusted: cons.iter().filter(|c| c.untrusted).count(),
        partial: count(Proof::Partial),
        stale: count(Proof::Stale),
        unproven: count(Proof::Unproven),
        invalid: count(Proof::Invalid),
        human: count(Proof::Human),
        gaps: cons.iter().map(|c| c.gaps.len()).sum(),
        existing: cons.iter().filter(|c| c.existing.is_some()).count(),
        window_days: WINDOW_DAYS,
        blocked_recent: cons.iter().map(|c| c.blocked_recent).sum(),
        false_alarms_recent: cons.iter().map(|c| c.false_alarms_recent).sum(),
        false_alarm_note: FALSE_ALARM_NOTE,
        top_blocked: top,
        constraints: cons,
        reports,
        index: state_dir.join("index.html").to_string_lossy().to_string(),
    })
}

/// The one screen. Same records, same text.
pub fn render(s: &Status) -> String {
    let mut o = String::new();
    o.push_str(&format!("{}　约束 {}\n", s.project, s.total));
    let mut guarded = format!(
        "有检查守着   {}　其中证明作废 {} 条、未证明 {} 条",
        s.checked, s.stale, s.unproven
    );
    if s.partial > 0 {
        guarded.push_str(&format!("；部分证明 {} 条（ui-test、e2e）", s.partial));
    }
    o.push_str(&format!("{guarded} ›\n"));
    o.push_str(&format!(
        "证明有效     {} 条，其中 {} 条还没经过验收复核\n",
        s.valid, s.untrusted
    ));
    if s.invalid > 0 {
        o.push_str(&format!("格式不对     {} 条，没算进上面 ›\n", s.invalid));
    }
    o.push_str(&format!("要你看       {}（human）\n", s.human));
    o.push_str(&format!(
        "已知缺口     {} ›　　现存违规 {} 条约束 ›\n",
        s.gaps, s.existing
    ));
    let mut line = format!(
        "近 {} 天     验收中被拦 {} 次，误报约 {} 次",
        s.window_days, s.blocked_recent, s.false_alarms_recent
    );
    if !s.top_blocked.is_empty() {
        line.push_str(&format!("　最常拦的 {} 条 ›", s.top_blocked.len()));
    }
    o.push_str(&line);
    o.push('\n');
    if !s.top_blocked.is_empty() {
        let names: Vec<String> = s
            .top_blocked
            .iter()
            .map(|(id, n)| format!("{id} {n} 次"))
            .collect();
        o.push_str(&format!("             {}\n", names.join("、")));
    }
    o
}

/// One constraint in detail.
pub fn render_one(c: &Constraint, window: u64) -> String {
    let mut o = String::new();
    o.push_str(&format!(
        "{}（{}）\n",
        c.id,
        if c.verify.is_empty() { "?" } else { &c.verify }
    ));
    if !c.when.is_empty() {
        o.push_str(&format!("情形：{}\n预期：{}\n", c.when, c.expect));
    }
    let mut line = format!("证明：{}", c.proof.word());
    match (c.proof, &c.proved_at) {
        (Proof::Valid | Proof::Partial, Some(t)) => line.push_str(&format!("，{t} 证明")),
        (Proof::Stale, Some(t)) => line.push_str(&format!("（上次证明 {t}）")),
        _ => {}
    }
    if let Some(n) = c.rounds {
        line.push_str(&format!("，整套连跑 {n} 次结果一致"));
    }
    if let Some(t) = &c.tool_version {
        line.push_str(&format!("，工具 {t}"));
    }
    o.push_str(&line);
    o.push('\n');
    for r in &c.reasons {
        o.push_str(&format!("  {r}\n"));
    }
    if !c.dims.is_empty() {
        o.push_str(if c.proof == Proof::Stale {
            "  上次证明的各维度（已作废）：\n"
        } else {
            "  各维度：\n"
        });
        for d in &c.dims {
            o.push_str(&format!("    {}\n", d.text()));
        }
    }
    if c.proof != Proof::Human {
        o.push_str(&format!("已知缺口：{} 条\n", c.gaps.len()));
        for g in &c.gaps {
            o.push_str(&format!("  {g}\n"));
        }
    }
    if let Some(e) = &c.existing {
        o.push_str(&format!("现存违规：{e}\n"));
    }
    o.push_str(&format!(
        "验收中被拦：累计 {} 次，近 {window} 天 {} 次\n",
        c.blocked, c.blocked_recent
    ));
    o.push_str(&format!(
        "误报：约 {} 次，近 {window} 天 {} 次（近似：按验收中给这条新增的不误报样例数估）\n",
        c.false_alarms.len(),
        c.false_alarms_recent
    ));
    for n in &c.false_alarms {
        o.push_str(&format!("  {n}\n"));
    }
    o
}

fn index_html(s: &Status) -> String {
    let mut o = String::new();
    o.push_str("<!doctype html><html lang=\"zh-CN\"><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width,initial-scale=1\">");
    o.push_str(&format!(
        "<title>状态 {}</title><style>{CSS}</style></head><body>",
        esc(&s.project)
    ));
    o.push_str(&format!("<h1>{}</h1>", esc(&s.project)));
    o.push_str(&format!("<pre class=\"summary\">{}</pre>", esc(&render(s))));
    o.push_str(&format!(
        "<p class=\"note\">误报：{}</p>",
        esc(FALSE_ALARM_NOTE)
    ));

    o.push_str(&format!("<h2 id=\"constraints\">约束（{}）</h2>", s.total));
    o.push_str("<table><tr><th>约束</th><th>验证方式</th><th>证明</th><th>缺口</th><th>被拦（累计 / 近 30 天）</th><th>误报（约）</th></tr>");
    for c in &s.constraints {
        let mut detail = String::new();
        if let Some(t) = &c.proved_at {
            detail.push_str(&format!(
                "<p class=\"note\">{} {}",
                if c.proof == Proof::Stale {
                    "上次证明"
                } else {
                    "证明于"
                },
                esc(t)
            ));
            if let Some(n) = c.rounds {
                detail.push_str(&format!("，整套连跑 {n} 次结果一致"));
            }
            if let Some(v) = &c.tool_version {
                detail.push_str(&format!("，工具 {}", esc(v)));
            }
            detail.push_str("</p>");
        }
        for r in &c.reasons {
            detail.push_str(&format!("<p class=\"note\">{}</p>", esc(r)));
        }
        if !c.dims.is_empty() {
            detail.push_str("<ul>");
            for d in &c.dims {
                detail.push_str(&format!("<li>{}</li>", esc(&d.text())));
            }
            detail.push_str("</ul>");
        }
        if let Some(e) = &c.existing {
            detail.push_str(&format!("<p><b>现存违规</b>：{}</p>", esc(e)));
        }
        if !c.gaps.is_empty() {
            detail.push_str(&format!(
                "<p><b>已知缺口</b>：{}</p>",
                esc(&c.gaps.join("；"))
            ));
        }
        if !c.false_alarms.is_empty() {
            detail.push_str(&format!(
                "<p><b>新增的不误报样例</b>：{}</p>",
                esc(&c.false_alarms.join("、"))
            ));
        }
        let word = if c.untrusted {
            format!("{}（未经验收复核）", c.proof.word())
        } else {
            c.proof.word().to_string()
        };
        let proof = if detail.is_empty() {
            format!("<span class=\"{}\">{word}</span>", c.proof.class())
        } else {
            format!(
                "<details><summary class=\"{}\">{word}</summary>{detail}</details>",
                c.proof.class()
            )
        };
        o.push_str(&format!(
            "<tr id=\"c-{}\"><td><b>{}</b><br><span class=\"note\">{} → {}</span></td><td>{}</td><td>{}</td><td>{}</td><td>{} / {}</td><td>{}</td></tr>",
            esc(&accept::sid(&c.id)),
            esc(&c.id),
            esc(&c.when),
            esc(&c.expect),
            esc(if c.verify.is_empty() { "?" } else { &c.verify }),
            proof,
            if c.proof == Proof::Human { "—".to_string() } else { c.gaps.len().to_string() },
            c.blocked,
            c.blocked_recent,
            c.false_alarms.len()
        ));
    }
    o.push_str("</table>");

    o.push_str(&format!(
        "<h2 id=\"reports\">验收报告（{}）</h2>",
        s.reports.len()
    ));
    if s.reports.is_empty() {
        o.push_str("<p>还没有出过报告。</p>");
    }
    let many_ws = s
        .reports
        .iter()
        .map(|r| &r.workspace)
        .collect::<BTreeSet<_>>()
        .len()
        > 1;
    let mut cur: Option<&str> = None;
    for r in &s.reports {
        if cur != Some(r.req.as_str()) {
            if cur.is_some() {
                o.push_str("</ul>");
            }
            o.push_str(&format!("<h3>{}</h3><ul>", esc(&r.req)));
            cur = Some(&r.req);
        }
        let concl = match (r.not_met, r.look) {
            (0, 0) => "<span class=\"met\">全部达到</span>".to_string(),
            (0, l) => format!("<span class=\"look\">没有没达到的；{l} 项要你看</span>"),
            (n, 0) => format!("<span class=\"notmet\">有 {n} 条没达到</span>"),
            (n, l) => format!("<span class=\"notmet\">有 {n} 条没达到；{l} 项要你看</span>"),
        };
        let ws = if many_ws {
            format!(
                " <span class=\"tag\">工作区 {}</span>",
                esc(r.workspace_root.as_deref().unwrap_or(&r.workspace))
            )
        } else {
            String::new()
        };
        o.push_str(&format!(
            "<li><a href=\"{}\">第 {} 轮</a> · {} · <span class=\"note\">{}</span>{ws}</li>",
            url(&r.path),
            r.round,
            concl,
            esc(&r.finished)
        ));
    }
    if cur.is_some() {
        o.push_str("</ul>");
    }
    o.push_str("</body></html>\n");
    o
}

/// Recompute and rewrite `index.html`; returns the status and the page's path.
pub fn refresh(root: &Path, dirs: &Dirs) -> Result<(Status, String), String> {
    let s = compute(root, dirs)?;
    let p = Path::new(&s.index).to_path_buf();
    if let Some(d) = p.parent() {
        std::fs::create_dir_all(d).map_err(|e| format!("{}：{e}", d.display()))?;
    }
    std::fs::write(&p, index_html(&s)).map_err(|e| format!("{}：{e}", p.display()))?;
    let path = s.index.clone();
    Ok((s, path))
}

/// `av status <约束>`: None when there is no such constraint.
pub fn one<'a>(s: &'a Status, arg: &str) -> Option<&'a Constraint> {
    let id = spec::normalize_id(arg);
    s.constraints.iter().find(|c| c.id == id)
}
