//! `av accept start / attach / temp / finish / approve` (design "验收", "验收报告").
//!
//! One acceptance is named by its requirement; each `start` under the same name is one
//! more round. Everything a round produces lives in XDG state, apart per work tree so
//! that worktrees of one repository can accept at the same time:
//! `runs/accept/<工作区>/reqs/<需求名>/<轮次>/` holds `run.json`, the check logs, the
//! evidence, the 临时验证 logs and evidence (`logs/temp-<n>.log`, `temp/<n>/`), a
//! snapshot of the constraints, and the report. Proofs, the list of proofs
//! this flow trusts, and approved evidence stay shared by the project. The conclusion of
//! every constraint is computed from the recorded results by `verdict`; nothing here
//! judges on its own.

use crate::html;
use crate::proof::{self, ProofState};
use crate::prove::{self, Outcome};
use crate::spec::{self, Spec};
use crate::xdg::{self, git, git_bytes, now, AvConfig, Dirs, Project};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

/// Run in full, first.
pub const CHEAP: [&str; 3] = ["lint", "test", "script"];
/// Run only when the acceptance session picks them.
pub const COSTLY: [&str; 2] = ["ui-test", "e2e"];

// ---------- records ----------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Res {
    Pass,
    Block,
    Error,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CheckRun {
    pub res: Res,
    pub exit: Option<i32>,
    /// "过", "拦（退出码 1）", "检查出错（…）".
    pub detail: String,
    /// First non-empty lines of the output.
    pub snippet: Vec<String>,
    /// Full output, relative to the run directory.
    pub log: String,
    pub secs: f64,
}

/// What the proof review at the start of an acceptance found.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum Review {
    /// A valid proof that an earlier acceptance produced or already re-ran.
    Reused,
    /// Re-proved now and passed.
    Proved,
    /// Re-proved now and failed (sample mismatch, baseline, instability).
    Failed { lines: Vec<String> },
    /// Could not be proved: format or preconditions.
    Invalid { lines: Vec<String> },
    /// The code as it is now makes the check block or error without any sample
    /// (the proof's baseline), so the samples cannot be judged. The workspace check
    /// itself reports the violation; the proof is redone in a later round.
    Deferred { lines: Vec<String> },
    /// Every mismatch is a sample patch that no longer applies to the code as it is
    /// now: the samples need updating by whoever writes them, then a new proof.
    Unapplied { lines: Vec<String> },
    /// `existing` (S7): not proved.
    Unproven,
    /// `verify: human`: nothing to prove.
    Human,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Item {
    pub id: String,
    /// Empty when the constraint file is broken.
    pub verify: String,
    pub when: String,
    pub expect: String,
    pub why: String,
    pub existing: Option<String>,
    pub gaps: usize,
    /// Format problems; the constraint did not run.
    pub invalid: Vec<String>,
    pub review: Option<Review>,
    /// Picked this time (ui-test, e2e, human).
    pub selected: bool,
    pub check: Option<CheckRun>,
}

impl Item {
    fn is_cheap(&self) -> bool {
        CHEAP.contains(&self.verify.as_str())
    }
    fn is_costly(&self) -> bool {
        COSTLY.contains(&self.verify.as_str())
    }
    fn is_human(&self) -> bool {
        self.verify == "human"
    }
    /// Blocked with `existing`: waits for the acceptance session's judgement.
    fn needs_judgement(&self) -> bool {
        self.existing.is_some() && self.check.as_ref().is_some_and(|c| c.res == Res::Block)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Existing {
    /// Every blocked violation is one the `existing` summary already lists.
    Old,
    /// At least one is new.
    New,
}

/// The acceptance session's call on a blocked `existing` constraint (S7). Marked as
/// the agent's in the report.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Judgement {
    pub existing: Existing,
    pub note: String,
}

/// One `approve`: the program cannot tell whether the user really said "行", so every
/// approval is listed in the next report (design "约束或检查被改").
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Approval {
    pub id: String,
    pub at: String,
    /// The acceptance whose evidence was approved.
    pub req: String,
    pub round: u32,
    pub files: Vec<String>,
    /// Root of the work tree it was approved from.
    pub workspace: String,
}

/// Constraint files that differ from the last finished acceptance.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Changes {
    /// No earlier finished acceptance: everything counts as added.
    pub first: bool,
    pub added: Vec<String>,
    pub removed: Vec<String>,
    /// `when`, `expect`, `why`, `verify`, `check`, `block_exit`, `check_files`, `env`.
    pub text: Vec<String>,
    pub gaps: Vec<String>,
    pub existing: Vec<String>,
    /// `<约束>/<样例>`.
    pub samples_added: Vec<String>,
    pub samples_changed: Vec<String>,
    pub samples_removed: Vec<String>,
    /// Every differing file, relative to `constraints/`.
    pub files: Vec<String>,
    /// Evidence approved since the baseline finished (every approval when there is none).
    #[serde(default)]
    pub approvals: Vec<Approval>,
}

impl Changes {
    fn none(&self) -> bool {
        self.files.is_empty() && self.approvals.is_empty()
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RunRef {
    pub req: String,
    pub round: u32,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Counts {
    /// Constraints carrying `existing`.
    pub existing: usize,
    /// `gaps` entries over all constraints.
    pub gaps: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AcceptRun {
    pub req: String,
    pub round: u32,
    pub started: String,
    pub picks: Vec<String>,
    pub all: bool,
    pub reason: Option<String>,
    pub items: Vec<Item>,
    /// A cheap check blocked or a proof failed: costly checks and evidence were skipped.
    pub stopped: bool,
    /// The last finished acceptance this one is compared with.
    pub baseline: Option<RunRef>,
    pub changes: Changes,
    /// New or changed since the baseline: "这次需求".
    pub this_req: Vec<String>,
    pub counts: Counts,
    /// Hash of the work tree when the checks were done; `finish` refuses if it moved.
    pub workspace: String,
    /// Constraint → evidence file names (under `evidence/<约束>/`).
    pub evidence: BTreeMap<String, Vec<String>>,
    pub judgements: BTreeMap<String, Judgement>,
    /// 临时验证 recorded with `av accept temp`, in order.
    #[serde(default)]
    pub temps: Vec<Temp>,
    pub finished: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum TempRes {
    /// The command exited 0.
    Pass,
    /// Any other exit, a signal, or a command that could not start.
    Fail,
    /// Evidence for the user to look at.
    Look,
}

/// One 临时验证 (skill/accept.md): something this delivery has to verify that is not
/// registered as a constraint, so it has no proof and lives only in this round.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Temp {
    /// 1-based, in the order recorded.
    pub n: u32,
    /// What it verifies.
    pub what: String,
    pub res: TempRes,
    /// "过", "没过（退出码 1）", "人看".
    pub detail: String,
    /// The command as run (shell-quoted); None for evidence.
    pub command: Option<String>,
    pub exit: Option<i32>,
    /// First non-empty lines of the output.
    pub snippet: Vec<String>,
    /// Full output, relative to the run directory.
    pub log: Option<String>,
    pub secs: Option<f64>,
    /// The evidence file, relative to the run directory.
    pub evidence: Option<String>,
}

/// How a 临时验证 is verified.
pub enum TempHow {
    /// argv, run like a check (cleared environment, project root).
    Command(Vec<String>),
    Evidence(PathBuf),
}

// ---------- verdicts ----------

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Level {
    /// Not picked, or skipped because the acceptance stopped.
    NotRun,
    Met,
    /// 要你看: `human`, a check that errored, a proof or constraint that could not run.
    Look,
    NotMet,
}

impl Level {
    pub fn word(self) -> &'static str {
        match self {
            Level::NotRun => "没跑",
            Level::Met => "达到",
            Level::Look => "要你看",
            Level::NotMet => "没达到",
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct Verdict {
    pub id: String,
    pub level: Level,
    pub reasons: Vec<String>,
    /// Rests on the acceptance session's `existing` judgement (P2's one exception).
    pub by_agent: bool,
}

/// The rules: a block is 没达到; `human` and a check error are 要你看; the rest is 达到.
/// A failed re-proof counts as a block, a proof that cannot run as an error.
pub fn verdict(run: &AcceptRun, it: &Item) -> Verdict {
    let mut v = Verdict {
        id: it.id.clone(),
        level: Level::NotRun,
        reasons: vec![],
        by_agent: false,
    };
    let raise = |v: &mut Verdict, l: Level, r: String| {
        v.level = v.level.max(l);
        v.reasons.push(r);
    };
    if !it.invalid.is_empty() {
        raise(&mut v, Level::Look, "约束格式不对".into());
    }
    match &it.review {
        Some(Review::Failed { .. }) => raise(&mut v, Level::NotMet, "证明没通过".into()),
        Some(Review::Invalid { .. }) => raise(&mut v, Level::Look, "证明跑不了".into()),
        // Normally the check blocks too and decides; if it does not, someone has to look.
        Some(Review::Deferred { .. }) => raise(
            &mut v,
            Level::Look,
            "证明推迟：不打样例时检查就过不了".into(),
        ),
        Some(Review::Unapplied { .. }) => raise(
            &mut v,
            Level::Look,
            "样例打不上现在的代码，证明没法做".into(),
        ),
        _ => {}
    }
    if it.is_human() && it.selected && !run.stopped {
        raise(&mut v, Level::Look, "人看".into());
    }
    if let Some(c) = &it.check {
        match c.res {
            Res::Pass => raise(&mut v, Level::Met, "检查过".into()),
            Res::Error => raise(&mut v, Level::Look, c.detail.clone()),
            Res::Block if it.existing.is_some() => match run.judgements.get(&it.id) {
                Some(j) if j.existing == Existing::Old => {
                    v.by_agent = true;
                    raise(
                        &mut v,
                        Level::Met,
                        format!("检查拦了，agent 判为全是原有违规：{}", j.note),
                    );
                }
                Some(j) => {
                    v.by_agent = true;
                    raise(
                        &mut v,
                        Level::NotMet,
                        format!("检查拦了，agent 判为有新增违规：{}", j.note),
                    );
                }
                None => raise(
                    &mut v,
                    Level::Look,
                    "检查拦了，带 existing，还没判断是否全是原有".into(),
                ),
            },
            Res::Block => raise(&mut v, Level::NotMet, c.detail.clone()),
        }
    }
    v
}

pub fn verdicts(run: &AcceptRun) -> Vec<Verdict> {
    run.items.iter().map(|it| verdict(run, it)).collect()
}

/// (没达到, 要你看) over constraints and 临时验证 together: a 临时验证 that did not
/// pass is 没达到, one with evidence is 要你看.
pub fn conclusion(run: &AcceptRun, vs: &[Verdict]) -> (usize, usize) {
    let t = |r: TempRes| run.temps.iter().filter(|x| x.res == r).count();
    (
        vs.iter().filter(|v| v.level == Level::NotMet).count() + t(TempRes::Fail),
        vs.iter().filter(|v| v.level == Level::Look).count() + t(TempRes::Look),
    )
}

// ---------- places ----------

/// Paths of one project's acceptances, seen from one work tree.
pub struct Places {
    pub proj: Project,
    pub dirs: Dirs,
    /// `$XDG_DATA_HOME/agent-verify`.
    pub data: PathBuf,
    /// This work tree's directory name under `runs/accept/` (`workspace_dir`).
    pub ws: String,
}

/// `<项目根目录名>-<sha1(项目根绝对路径) 前 8 位>`: one directory of acceptance records
/// per work tree, so two worktrees of one repository never share `current.json`.
pub fn workspace_dir(proj: &Project) -> String {
    use sha1::{Digest, Sha1};
    let h: String = Sha1::digest(proj.root.to_string_lossy().as_bytes())
        .iter()
        .take(4)
        .map(|b| format!("{b:02x}"))
        .collect();
    let name = proj
        .root
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default();
    format!("{}-{h}", dir_name(&name))
}

/// `runs/accept/` of a project: one directory per work tree, plus the shared
/// `trusted-proofs.json`.
pub fn accept_root(dirs: &Dirs, proj: &Project) -> PathBuf {
    dirs.runs(proj).join("accept")
}

/// `trusted-proofs.json`: fingerprint → sha256 of the proof record that an acceptance
/// produced or re-ran itself. Shared by every work tree of the project, like the proofs
/// it vouches for.
fn trusted_file(dirs: &Dirs, proj: &Project) -> PathBuf {
    accept_root(dirs, proj).join("trusted-proofs.json")
}

pub fn load_trusted(dirs: &Dirs, proj: &Project) -> BTreeMap<String, String> {
    std::fs::read_to_string(trusted_file(dirs, proj))
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default()
}

/// Has an acceptance produced or re-run the proof record stored under `fp`, exactly as
/// it is now? A record written by hand or by a plain `av prove` since has not.
pub fn is_trusted(
    dirs: &Dirs,
    proj: &Project,
    trusted: &BTreeMap<String, String>,
    fp: &str,
) -> bool {
    std::fs::read(dirs.proofs(proj).join(format!("{fp}.json")))
        .is_ok_and(|b| trusted.get(fp) == Some(&proof::sha256_hex(&b)))
}

/// `$XDG_DATA_HOME/agent-verify/<项目>/approvals.json`.
pub fn approvals_file(data: &Path, proj: &Project) -> PathBuf {
    data.join(&proj.key).join("approvals.json")
}

pub fn load_approvals(data: &Path, proj: &Project) -> Vec<Approval> {
    std::fs::read_to_string(approvals_file(data, proj))
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default()
}

impl Places {
    pub fn new(root: &Path, dirs: &Dirs, data: &Path) -> Result<Places, String> {
        let proj = Project::locate(root)?;
        let ws = workspace_dir(&proj);
        Ok(Places {
            proj,
            dirs: dirs.clone(),
            data: data.to_path_buf(),
            ws,
        })
    }
    fn base(&self) -> PathBuf {
        accept_root(&self.dirs, &self.proj).join(&self.ws)
    }
    fn req_dir(&self, req: &str) -> PathBuf {
        self.base().join("reqs").join(dir_name(req))
    }
    pub fn run_dir(&self, r: &RunRef) -> PathBuf {
        self.req_dir(&r.req).join(r.round.to_string())
    }
    fn current_file(&self) -> PathBuf {
        self.base().join("current.json")
    }
    fn last_finish_file(&self) -> PathBuf {
        self.base().join("last-finish.json")
    }
    fn trusted_file(&self) -> PathBuf {
        trusted_file(&self.dirs, &self.proj)
    }
    pub fn approved(&self) -> PathBuf {
        xdg::approved(&self.data, &self.proj)
    }
    fn constraints(&self) -> PathBuf {
        self.proj
            .root
            .join(".agents")
            .join("verify")
            .join("constraints")
    }
    pub fn load_run(&self, r: &RunRef) -> Result<AcceptRun, String> {
        let p = self.run_dir(r).join("run.json");
        let t = std::fs::read_to_string(&p).map_err(|e| format!("{}：{e}", p.display()))?;
        serde_json::from_str(&t).map_err(|e| format!("{}：格式不对：{e}", p.display()))
    }
    fn save_run(&self, run: &AcceptRun) -> Result<(), String> {
        let d = self.run_dir(&RunRef {
            req: run.req.clone(),
            round: run.round,
        });
        write(
            &d.join("run.json"),
            serde_json::to_string_pretty(run)
                .unwrap_or_default()
                .as_bytes(),
        )
    }
    fn read_ref(&self, p: &Path) -> Option<RunRef> {
        serde_json::from_str(&std::fs::read_to_string(p).ok()?).ok()
    }
    fn current(&self) -> Result<(RunRef, AcceptRun), String> {
        let r = self
            .read_ref(&self.current_file())
            .ok_or("没有进行中的验收：先 av accept start <需求名>")?;
        let run = self.load_run(&r)?;
        Ok((r, run))
    }
}

/// One acceptance round on record, from any work tree of the project.
pub struct Recorded {
    /// Work-tree directory name under `runs/accept/`.
    pub ws: String,
    /// The work tree's root as recorded in `workspace.json`.
    pub ws_root: Option<String>,
    pub dir: PathBuf,
    pub run: AcceptRun,
}

/// Every acceptance round of the project, all work trees together; sorted by work tree,
/// requirement directory and round. Records that do not parse are skipped.
pub fn recorded_runs(dirs: &Dirs, proj: &Project) -> Vec<Recorded> {
    let sorted = |p: &Path| {
        let mut v: Vec<PathBuf> = std::fs::read_dir(p)
            .map(|r| {
                r.flatten()
                    .map(|e| e.path())
                    .filter(|p| p.is_dir())
                    .collect()
            })
            .unwrap_or_default();
        v.sort();
        v
    };
    let mut out = Vec::new();
    for ws in sorted(&accept_root(dirs, proj)) {
        let reqs = ws.join("reqs");
        if !reqs.is_dir() {
            continue;
        }
        let name = ws
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default();
        let ws_root = std::fs::read_to_string(ws.join("workspace.json"))
            .ok()
            .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
            .and_then(|v| v.get("root").and_then(|r| r.as_str()).map(String::from));
        for req in sorted(&reqs) {
            let mut rounds: Vec<(u32, PathBuf)> = sorted(&req)
                .into_iter()
                .filter_map(|d| {
                    d.file_name()?
                        .to_string_lossy()
                        .parse::<u32>()
                        .ok()
                        .map(|n| (n, d.clone()))
                })
                .collect();
            rounds.sort();
            for (_, d) in rounds {
                let run = std::fs::read_to_string(d.join("run.json"))
                    .ok()
                    .and_then(|t| serde_json::from_str::<AcceptRun>(&t).ok());
                if let Some(run) = run {
                    out.push(Recorded {
                        ws: name.clone(),
                        ws_root: ws_root.clone(),
                        dir: d,
                        run,
                    });
                }
            }
        }
    }
    out
}

/// A requirement name as a directory name.
fn dir_name(req: &str) -> String {
    let s: String = req
        .trim()
        .chars()
        .map(|c| {
            if c == '/' || c == '\\' || c.is_control() {
                '-'
            } else {
                c
            }
        })
        .collect();
    if s.starts_with('.') {
        format!("_{s}")
    } else {
        s
    }
}

pub fn sid(id: &str) -> String {
    id.replace('/', "--")
}

fn write(p: &Path, b: &[u8]) -> Result<(), String> {
    if let Some(d) = p.parent() {
        std::fs::create_dir_all(d).map_err(|e| format!("{}：{e}", d.display()))?;
    }
    std::fs::write(p, b).map_err(|e| format!("{}：{e}", p.display()))
}

// ---------- constraints, snapshots, changes ----------

/// `<领域>/<名字>` of every constraint file, sorted.
pub fn constraint_ids(root: &Path) -> Vec<String> {
    let base = root.join(".agents").join("verify").join("constraints");
    let mut ids = Vec::new();
    let sorted = |p: &Path| {
        let mut v: Vec<_> = std::fs::read_dir(p)
            .map(|r| r.flatten().collect())
            .unwrap_or_else(|_| Vec::new());
        v.sort_by_key(|e: &std::fs::DirEntry| e.file_name());
        v
    };
    for dom in sorted(&base) {
        let dn = dom.file_name().to_string_lossy().to_string();
        if dn.starts_with('.') || !dom.path().is_dir() {
            continue;
        }
        for f in sorted(&dom.path()) {
            let n = f.file_name().to_string_lossy().to_string();
            if let Some(stem) = n.strip_suffix(".yaml") {
                if !n.starts_with('.') && f.path().is_file() {
                    ids.push(format!("{dn}/{stem}"));
                }
            }
        }
    }
    ids
}

/// Every file under `dir`, relative path → bytes.
fn files_of(dir: &Path) -> BTreeMap<String, Vec<u8>> {
    let mut m = BTreeMap::new();
    for e in walkdir::WalkDir::new(dir)
        .sort_by_file_name()
        .into_iter()
        .flatten()
    {
        if e.file_type().is_file() {
            let rel = e
                .path()
                .strip_prefix(dir)
                .unwrap_or(e.path())
                .to_string_lossy()
                .replace('\\', "/");
            if let Ok(b) = std::fs::read(e.path()) {
                m.insert(rel, b);
            }
        }
    }
    m
}

fn copy_tree(files: &BTreeMap<String, Vec<u8>>, to: &Path) -> Result<(), String> {
    for (rel, b) in files {
        write(&to.join(rel), b)?;
    }
    Ok(())
}

enum Kind {
    Constraint(String),
    Sample(String, String),
    Other,
}

fn kind(rel: &str) -> Kind {
    let parts: Vec<&str> = rel.split('/').collect();
    match parts.as_slice() {
        [d, f] if f.ends_with(".yaml") => {
            Kind::Constraint(format!("{d}/{}", f.trim_end_matches(".yaml")))
        }
        [d, n, f] if f.ends_with(".patch") => {
            Kind::Sample(format!("{d}/{n}"), f.trim_end_matches(".patch").to_string())
        }
        _ => Kind::Other,
    }
}

/// The yaml as a mapping, split into (`gaps`, `existing`, everything else).
fn fields(b: &[u8]) -> Option<(serde_yaml::Value, serde_yaml::Value, serde_yaml::Mapping)> {
    let v: serde_yaml::Value = serde_yaml::from_slice(b).ok()?;
    let mut m = v.as_mapping()?.clone();
    let g = m.remove("gaps").unwrap_or(serde_yaml::Value::Null);
    let e = m.remove("existing").unwrap_or(serde_yaml::Value::Null);
    Some((g, e, m))
}

pub fn changes(
    old: Option<&BTreeMap<String, Vec<u8>>>,
    new: &BTreeMap<String, Vec<u8>>,
) -> Changes {
    let empty = BTreeMap::new();
    let mut c = Changes {
        first: old.is_none(),
        ..Default::default()
    };
    let old = old.unwrap_or(&empty);
    let paths: BTreeSet<&String> = old.keys().chain(new.keys()).collect();
    for p in paths {
        let (a, b) = (old.get(p), new.get(p));
        if a == b {
            continue;
        }
        c.files.push(p.clone());
        match kind(p) {
            Kind::Constraint(id) => match (a, b) {
                (None, _) => c.added.push(id),
                (_, None) => c.removed.push(id),
                (Some(a), Some(b)) => match (fields(a), fields(b)) {
                    (Some((ga, ea, ra)), Some((gb, eb, rb))) => {
                        if ra != rb {
                            c.text.push(id.clone());
                        }
                        if ga != gb {
                            c.gaps.push(id.clone());
                        }
                        if ea != eb {
                            c.existing.push(id);
                        }
                    }
                    _ => c.text.push(id),
                },
            },
            Kind::Sample(id, s) => match (a, b) {
                (None, _) => c.samples_added.push(format!("{id}/{s}")),
                (_, None) => c.samples_removed.push(format!("{id}/{s}")),
                _ => c.samples_changed.push(format!("{id}/{s}")),
            },
            Kind::Other => {}
        }
    }
    c
}

fn touched_ids(c: &Changes) -> BTreeSet<String> {
    let mut s: BTreeSet<String> = c
        .added
        .iter()
        .chain(&c.text)
        .chain(&c.gaps)
        .chain(&c.existing)
        .cloned()
        .collect();
    for x in c
        .samples_added
        .iter()
        .chain(&c.samples_changed)
        .chain(&c.samples_removed)
    {
        if let Some((id, _)) = x.rsplit_once('/') {
            s.insert(id.to_string());
        }
    }
    s
}

/// Hash of the work tree as git sees it: HEAD, the diff against it, untracked files.
/// Ignored files (build output) do not count.
fn workspace_state(proj: &Project) -> Result<String, String> {
    let top = &proj.top;
    let mut buf = Vec::new();
    match git(top, &["rev-parse", "-q", "--verify", "HEAD"]) {
        Ok(h) => {
            buf.extend_from_slice(h.trim().as_bytes());
            buf.extend(git_bytes(
                top,
                &["diff", "HEAD", "--binary", "--no-color", "--no-ext-diff"],
            )?);
        }
        Err(_) => {
            let out = git_bytes(top, &["ls-files", "-z", "--cached"])?;
            for raw in out.split(|b| *b == 0).filter(|s| !s.is_empty()) {
                buf.extend_from_slice(raw);
                buf.extend(
                    proof::sha256_hex(
                        &std::fs::read(top.join(String::from_utf8_lossy(raw).as_ref()))
                            .unwrap_or_default(),
                    )
                    .bytes(),
                );
            }
        }
    }
    let out = git_bytes(top, &["ls-files", "-z", "--others", "--exclude-standard"])?;
    for raw in out.split(|b| *b == 0).filter(|s| !s.is_empty()) {
        buf.push(0);
        buf.extend_from_slice(raw);
        let p = top.join(String::from_utf8_lossy(raw).as_ref());
        buf.extend(proof::sha256_hex(&std::fs::read(&p).unwrap_or_default()).bytes());
    }
    Ok(proof::sha256_hex(&buf))
}

// ---------- start ----------

pub struct StartArgs {
    pub req: String,
    pub picks: Vec<String>,
    pub all: bool,
    pub reason: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum StartStatus {
    /// Everything ran without a block or an error; continue with evidence and finish.
    Continue,
    /// A cheap check blocked or a proof failed; stopped before the costly checks.
    Blocked,
    /// No block, but a check (or proof) could not run.
    Errored,
}

impl StartStatus {
    pub fn exit_code(self) -> u8 {
        match self {
            StartStatus::Continue => 0,
            StartStatus::Blocked => 1,
            StartStatus::Errored => 2,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct StartOut {
    pub status: StartStatus,
    pub run: AcceptRun,
    pub text: String,
    pub run_dir: String,
}

fn item_of(root: &Path, id: &str) -> (Item, Option<Spec>) {
    match spec::load(root, id) {
        Ok(s) => (
            Item {
                id: s.id.clone(),
                verify: s.verify.clone(),
                when: s.when.trim().to_string(),
                expect: s.expect.trim().to_string(),
                why: s.why.trim().to_string(),
                existing: s.existing.as_ref().map(|e| e.trim().to_string()),
                gaps: s.gaps.len(),
                invalid: vec![],
                review: None,
                selected: false,
                check: None,
            },
            Some(s),
        ),
        Err(e) => (
            Item {
                id: id.to_string(),
                verify: String::new(),
                when: String::new(),
                expect: String::new(),
                why: String::new(),
                existing: None,
                gaps: 0,
                invalid: e,
                review: None,
                selected: false,
                check: None,
            },
            None,
        ),
    }
}

/// Step 1: re-prove what is new, changed (fingerprint), stale, or whose proof record
/// this acceptance flow has not produced or verified itself (a record written by hand,
/// or by a plain `av prove` since, is re-run: U3).
fn review(pl: &Places, spec: &Spec, trusted: &mut BTreeMap<String, String>) -> Review {
    let root = &pl.proj.root;
    let mut claimed: Option<PathBuf> = None;
    match proof::status(root, &pl.dirs, &spec.id) {
        Ok(ProofState::Proved(rec)) => {
            if is_trusted(&pl.dirs, &pl.proj, trusted, &rec.fp) {
                return Review::Reused;
            }
            claimed = Some(pl.dirs.proofs(&pl.proj).join(format!("{}.json", rec.fp)));
        }
        Ok(ProofState::Unproven(_)) => return Review::Unproven,
        Ok(ProofState::Human) => return Review::Human,
        Ok(ProofState::Invalid(e)) => return Review::Invalid { lines: e },
        Err(e) => return Review::Invalid { lines: vec![e] },
        Ok(ProofState::Stale { .. }) => {}
    }
    let rep = prove::prove(root, &pl.dirs, &spec.id);
    match rep.status {
        prove::Status::Proved => {
            if let (Some(fp), Some(pf)) = (&rep.fp, &rep.proof_file) {
                if let Ok(b) = std::fs::read(pf) {
                    trusted.insert(fp.clone(), proof::sha256_hex(&b));
                }
            }
            Review::Proved
        }
        // Not evidence against the record either way: leave it alone.
        prove::Status::Failed if rep.baseline.is_some() => Review::Deferred {
            lines: prove::render(&rep).lines().map(String::from).collect(),
        },
        prove::Status::Failed
            if !rep.mismatches.is_empty()
                && rep.unstable.is_empty()
                && rep
                    .mismatches
                    .iter()
                    .all(|m| m.actual == prove::describe_apply_failed()) =>
        {
            Review::Unapplied {
                lines: prove::render(&rep).lines().map(String::from).collect(),
            }
        }
        prove::Status::Failed => {
            // The record that claimed this fingerprint was proved is contradicted: drop it,
            // so it cannot pass for a valid proof anywhere else (G7).
            if let Some(f) = claimed {
                let _ = std::fs::remove_file(f);
            }
            Review::Failed {
                lines: prove::render(&rep).lines().map(String::from).collect(),
            }
        }
        _ => Review::Invalid {
            lines: rep.reasons.clone(),
        },
    }
}

fn run_one(pl: &Places, cfg: &AvConfig, spec: &Spec, run_dir: &Path) -> CheckRun {
    let env = proof::check_env(cfg, spec);
    let r = prove::run_check(spec, &pl.proj.root, &env, &[]);
    let res = match r.outcome {
        Outcome::Pass => Res::Pass,
        Outcome::Block => Res::Block,
        _ => Res::Error,
    };
    let log = format!("logs/{}.log", sid(&spec.id));
    let _ = write(&run_dir.join(&log), r.output.as_bytes());
    CheckRun {
        res,
        exit: r.exit,
        detail: prove::describe(&r, &[]),
        snippet: prove::snippet(&r.output),
        log,
        secs: r.secs,
    }
}

pub fn start(pl: &Places, args: &StartArgs) -> Result<StartOut, String> {
    let req = args.req.trim().to_string();
    if req.is_empty() || dir_name(&req) == "." || dir_name(&req) == ".." {
        return Err("需求名不能为空".into());
    }
    let cfg = AvConfig::load(&pl.dirs)?;
    let root = pl.proj.root.clone();
    let ids = constraint_ids(&root);
    if ids.is_empty() {
        return Err("没有约束：.agents/verify/constraints/<领域>/<名字>.yaml".into());
    }
    let mut items = Vec::new();
    let mut specs: BTreeMap<String, Spec> = BTreeMap::new();
    for id in &ids {
        let (it, s) = item_of(&root, id);
        if let Some(s) = s {
            specs.insert(s.id.clone(), s);
        }
        items.push(it);
    }

    // Picks: only ui-test, e2e, human; each must exist and be well-formed.
    let mut picks: Vec<String> = Vec::new();
    let mut errs = Vec::new();
    for p in &args.picks {
        let id = spec::normalize_id(p);
        match items.iter().find(|i| i.id == id) {
            None => errs.push(format!("--pick {p}：没有这条约束")),
            Some(i) if !i.invalid.is_empty() => {
                errs.push(format!("--pick {p}：约束格式不对，先修好"))
            }
            Some(i) if !(i.is_costly() || i.is_human()) => errs.push(format!(
                "--pick {p}：verify: {} 是便宜的检查，本来就全跑；只挑 ui-test、e2e、human",
                i.verify
            )),
            Some(_) => {
                if !picks.contains(&id) {
                    picks.push(id)
                }
            }
        }
    }
    let reason = args
        .reason
        .as_ref()
        .map(|r| r.trim().to_string())
        .filter(|r| !r.is_empty());
    if (!picks.is_empty() || args.all) && reason.is_none() {
        errs.push("选了贵的检查或 human，要用 --reason 写一句为什么选这些（进报告）".into());
    }
    if !errs.is_empty() {
        return Err(errs.join("\n"));
    }
    for it in items.iter_mut() {
        it.selected = picks.contains(&it.id) || (args.all && it.is_costly());
    }

    // Round, run directory, baseline.
    let round = std::fs::read_dir(pl.req_dir(&req))
        .map(|r| {
            r.flatten()
                .filter(|e| e.file_name().to_string_lossy().parse::<u32>().is_ok())
                .count() as u32
        })
        .unwrap_or(0)
        + 1;
    let me = RunRef {
        req: req.clone(),
        round,
    };
    let run_dir = pl.run_dir(&me);
    let _ = std::fs::remove_dir_all(&run_dir);
    std::fs::create_dir_all(&run_dir).map_err(|e| format!("{}：{e}", run_dir.display()))?;
    write(
        &pl.base().join("workspace.json"),
        serde_json::json!({"root": pl.proj.root.to_string_lossy()})
            .to_string()
            .as_bytes(),
    )?;
    // Rounds before a pass never reach the user, so every round of one requirement is
    // compared with what was there before its first round.
    let baseline = match round {
        1 => pl.read_ref(&pl.last_finish_file()),
        _ => pl
            .load_run(&RunRef {
                req: req.clone(),
                round: round - 1,
            })
            .ok()
            .and_then(|p| p.baseline),
    }
    .filter(|b| pl.run_dir(b).join("snapshot").is_dir());
    let live = files_of(&pl.constraints());
    copy_tree(&live, &run_dir.join("snapshot"))?;
    let old = baseline
        .as_ref()
        .map(|b| files_of(&pl.run_dir(b).join("snapshot")));
    let mut ch = changes(old.as_ref(), &live);
    let since = baseline
        .as_ref()
        .and_then(|b| pl.load_run(b).ok())
        .and_then(|r| r.finished);
    ch.approvals = load_approvals(&pl.data, &pl.proj)
        .into_iter()
        .filter(|a| since.as_ref().is_none_or(|t| a.at.as_str() > t.as_str()))
        .collect();
    let touched = touched_ids(&ch);
    let this_req: Vec<String> = ids
        .iter()
        .filter(|i| touched.contains(*i))
        .cloned()
        .collect();

    // 1. Proof review, only for what runs this time: every cheap check, and the ui-test
    // and e2e that were picked. The others are neither proved nor reported (`status` shows them).
    let mut trusted = load_trusted(&pl.dirs, &pl.proj);
    for it in items.iter_mut() {
        if it.is_costly() && !it.selected {
            continue;
        }
        if let Some(s) = specs.get(&it.id) {
            it.review = Some(if s.is_human() {
                Review::Human
            } else if s.existing.is_some() {
                Review::Unproven
            } else {
                review(pl, s, &mut trusted)
            });
        }
    }
    write(
        &pl.trusted_file(),
        serde_json::to_string_pretty(&trusted)
            .unwrap_or_default()
            .as_bytes(),
    )?;

    // 2. Every cheap check, in the work tree.
    for it in items.iter_mut() {
        if it.is_cheap() {
            if let Some(s) = specs.get(&it.id) {
                it.check = Some(run_one(pl, &cfg, s, &run_dir));
            }
        }
    }
    let stopped = items.iter().any(|i| {
        matches!(i.review, Some(Review::Failed { .. }))
            || (i.existing.is_none() && i.check.as_ref().is_some_and(|c| c.res == Res::Block))
    });

    // 3. The picked costly checks.
    if !stopped {
        for it in items.iter_mut() {
            if it.is_costly() && it.selected {
                if let Some(s) = specs.get(&it.id) {
                    it.check = Some(run_one(pl, &cfg, s, &run_dir));
                }
            }
        }
    }

    let counts = Counts {
        existing: items.iter().filter(|i| i.existing.is_some()).count(),
        gaps: items.iter().map(|i| i.gaps).sum(),
    };
    let run = AcceptRun {
        req,
        round,
        started: now(),
        picks,
        all: args.all,
        reason,
        items,
        stopped,
        baseline,
        changes: ch,
        this_req,
        counts,
        workspace: workspace_state(&pl.proj)?,
        evidence: BTreeMap::new(),
        judgements: BTreeMap::new(),
        temps: Vec::new(),
        finished: None,
    };
    pl.save_run(&run)?;
    write(
        &pl.current_file(),
        serde_json::to_string(&me).unwrap_or_default().as_bytes(),
    )?;

    let errored = run.items.iter().any(|i| {
        !i.invalid.is_empty()
            || matches!(
                i.review,
                Some(Review::Invalid { .. }) | Some(Review::Unapplied { .. })
            )
            || i.check.as_ref().is_some_and(|c| c.res == Res::Error)
    });
    let status = if stopped {
        StartStatus::Blocked
    } else if errored {
        StartStatus::Errored
    } else {
        StartStatus::Continue
    };
    let text = render_start(&run);
    Ok(StartOut {
        status,
        run,
        text,
        run_dir: run_dir.to_string_lossy().to_string(),
    })
}

fn push_quote(out: &mut String, lines: &[String], indent: &str, max: usize) {
    for l in lines.iter().take(max) {
        out.push_str(&format!("{indent}> {l}\n"));
    }
}

fn failure_block(out: &mut String, it: &Item) {
    let c = it.check.as_ref();
    out.push_str(&format!("  拦 {}（{}）\n", it.id, it.verify));
    out.push_str(&format!(
        "    情形：{}\n    预期：{}\n    为什么有这条：{}\n",
        it.when, it.expect, it.why
    ));
    if let Some(c) = c {
        out.push_str(&format!("    检查：{}\n", c.detail));
        push_quote(out, &c.snippet, "    ", 5);
    }
}

fn tally(items: &[&Item]) -> (usize, usize, usize, usize) {
    let mut t = (0, 0, 0, 0); // pass, block, error, not run
    for i in items {
        match i.check.as_ref().map(|c| c.res) {
            Some(Res::Pass) => t.0 += 1,
            Some(Res::Block) => t.1 += 1,
            Some(Res::Error) => t.2 += 1,
            None => t.3 += 1,
        }
    }
    t
}

pub fn render_start(run: &AcceptRun) -> String {
    let mut o = String::new();
    o.push_str(&format!("验收开始：{}（第 {} 轮）\n", run.req, run.round));
    let invalid: Vec<&Item> = run.items.iter().filter(|i| !i.invalid.is_empty()).collect();
    for i in &invalid {
        o.push_str(&format!("约束格式不对：{}（没跑，归要你看）\n", i.id));
        for e in i.invalid.iter().take(3) {
            o.push_str(&format!("  {e}\n"));
        }
    }

    // Proof review.
    let count = |f: &dyn Fn(&Review) -> bool| {
        run.items
            .iter()
            .filter(|i| i.review.as_ref().is_some_and(f))
            .count()
    };
    let (proved, failed, inval) = (
        count(&|r| *r == Review::Proved),
        count(&|r| matches!(r, Review::Failed { .. })),
        count(&|r| matches!(r, Review::Invalid { .. })),
    );
    let reused = count(&|r| *r == Review::Reused);
    let deferred = count(&|r| matches!(r, Review::Deferred { .. }));
    let unapplied = count(&|r| matches!(r, Review::Unapplied { .. }));
    let unproven = count(&|r| *r == Review::Unproven);
    let mut parts = vec![];
    let redone = proved + failed + inval + unapplied + deferred;
    if redone > 0 {
        let mut sub = vec![format!("通过 {proved}")];
        if failed > 0 {
            sub.push(format!("没通过 {failed}"));
        }
        if unapplied > 0 {
            sub.push(format!("样例打不上 {unapplied}"));
        }
        if deferred > 0 {
            sub.push(format!(
                "推迟 {deferred}：现在的代码不打样例就过不了，先看下面的检查"
            ));
        }
        if inval > 0 {
            sub.push(format!("跑不了 {inval}"));
        }
        parts.push(format!("重新证明 {redone} 条（{}）", sub.join("，")));
    }
    if reused > 0 {
        parts.push(format!("沿用 {reused} 条"));
    }
    if unproven > 0 {
        parts.push(format!("不证明 {unproven} 条（带 existing）"));
    }
    o.push_str(&format!(
        "复核证明：{}\n",
        if parts.is_empty() {
            "没有要证明的".into()
        } else {
            parts.join("，")
        }
    ));
    for i in &run.items {
        match &i.review {
            Some(Review::Failed { lines }) => {
                o.push_str(&format!("  没通过 {}：样例的结果和期望不符\n", i.id));
                for l in lines.iter().take(6) {
                    o.push_str(&format!("    {l}\n"));
                }
            }
            Some(Review::Unapplied { lines }) => {
                o.push_str(&format!(
                    "  样例打不上 {}：样例是对旧代码写的，要由出样例的会话按现在的代码更新后重新证明（写代码的 agent 不改样例）\n",
                    i.id
                ));
                for l in lines.iter().skip(1).take(4) {
                    o.push_str(&format!("    {l}\n"));
                }
            }
            Some(Review::Invalid { lines }) => {
                o.push_str(&format!("  跑不了 {}\n", i.id));
                for l in lines.iter().take(3) {
                    o.push_str(&format!("    {l}\n"));
                }
            }
            _ => {}
        }
    }

    // Cheap checks.
    let cheap: Vec<&Item> = run.items.iter().filter(|i| i.is_cheap()).collect();
    let (p, b, e, _) = tally(&cheap);
    let pending: Vec<&&Item> = cheap.iter().filter(|i| i.needs_judgement()).collect();
    let hard_block = b - pending.len();
    let mut line = format!(
        "便宜的检查（全跑）：{} 条，过 {p}，拦 {hard_block}，出错 {e}",
        cheap.len()
    );
    if !pending.is_empty() {
        line.push_str(&format!("，带 existing 被拦 {}（待判断）", pending.len()));
    }
    o.push_str(&line);
    o.push('\n');
    for i in &cheap {
        let Some(c) = &i.check else { continue };
        if c.res == Res::Block && i.existing.is_none() {
            failure_block(&mut o, i);
        } else if c.res == Res::Error {
            o.push_str(&format!("  出错 {}（{}）：{}\n", i.id, i.verify, c.detail));
            push_quote(&mut o, &c.snippet, "    ", 3);
        }
    }
    if run.stopped {
        o.push_str("有拦，验收停在这里：贵的检查和取证没跑。\n");
        o.push_str("你不能改这条约束和检查（也不能改它的样例和证明）。只有四种做法：认账，改代码后重新 av accept start；\n");
        o.push_str("认为约束过时，上交用户；认为检查误报，上交用户；想绕过去会被\"绕不过去\"的样例和证明作废拦住。\n");
    }
    if !pending.is_empty() {
        o.push_str("待判断（带 existing 的检查拦了）：对照 existing 的文字，判断拦下的是否全是原来就有的\n");
        for i in &pending {
            o.push_str(&format!(
                "  {}\n    existing：{}\n",
                i.id,
                i.existing.as_deref().unwrap_or("")
            ));
            if let Some(c) = &i.check {
                push_quote(&mut o, &c.snippet, "    ", 5);
            }
        }
        o.push_str("  提交判断：av accept attach <约束> --existing old|new --note \"<一句理由>\"（报告里标明是 agent 判的）\n");
    }

    // Costly checks and human.
    let costly: Vec<&Item> = run.items.iter().filter(|i| i.is_costly()).collect();
    let picked: Vec<&Item> = costly.iter().filter(|i| i.selected).copied().collect();
    if !run.stopped {
        let skipped = costly.len() - picked.len();
        if picked.is_empty() {
            o.push_str(&format!(
                "贵的检查（按需选）：没选，{} 条都没跑\n",
                costly.len()
            ));
        } else {
            let (p, b, e, _) = tally(&picked);
            o.push_str(&format!(
                "贵的检查（按需选）：选了 {} 条，过 {p}，拦 {b}，出错 {e}；没选 {skipped} 条\n",
                picked.len()
            ));
            for i in &picked {
                let Some(c) = &i.check else { continue };
                if c.res == Res::Block && i.existing.is_none() {
                    failure_block(&mut o, i);
                } else if c.res == Res::Error {
                    o.push_str(&format!("  出错 {}（{}）：{}\n", i.id, i.verify, c.detail));
                    push_quote(&mut o, &c.snippet, "    ", 3);
                }
            }
        }
        let humans: Vec<&Item> = run
            .items
            .iter()
            .filter(|i| i.is_human() && i.selected)
            .collect();
        if !humans.is_empty() {
            o.push_str("要取证据（human）：照情形取，证据要能对照预期直接看\n");
            for i in &humans {
                o.push_str(&format!(
                    "  {}\n    情形：{}\n    预期：{}\n",
                    i.id, i.when, i.expect
                ));
            }
            o.push_str("  附证据：av accept attach <约束> <文件>\n");
        }
    }
    o.push_str("下一步：av accept finish\n");
    o
}

// ---------- attach ----------

pub fn attach_file(pl: &Places, arg: &str, file: &Path) -> Result<String, String> {
    let (r, mut run) = pl.current()?;
    if run.finished.is_some() {
        return Err(format!(
            "验收「{}」第 {} 轮已经出了报告；要再附证据，重新 av accept start",
            run.req, run.round
        ));
    }
    let id = spec::normalize_id(arg);
    let it = run
        .items
        .iter()
        .find(|i| i.id == id)
        .ok_or(format!("这次验收里没有约束 {id}"))?;
    if !it.selected {
        return Err(format!(
            "{id} 这次没被选中：只给 --pick 选中的 human、ui-test、e2e 附证据"
        ));
    }
    if !file.is_file() {
        return Err(format!("{}：不是文件", file.display()));
    }
    let name = file
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .ok_or("文件名不对")?;
    let dst = pl.run_dir(&r).join("evidence").join(sid(&id)).join(&name);
    let b = std::fs::read(file).map_err(|e| format!("{}：{e}", file.display()))?;
    write(&dst, &b)?;
    let list = run.evidence.entry(id.clone()).or_default();
    if !list.contains(&name) {
        list.push(name.clone());
        list.sort();
    }
    let n = list.len();
    pl.save_run(&run)?;
    Ok(format!("已附证据 {id}：{name}（这条共 {n} 个）"))
}

pub fn judge(pl: &Places, arg: &str, existing: Existing, note: &str) -> Result<String, String> {
    let (_, mut run) = pl.current()?;
    if run.finished.is_some() {
        return Err(format!(
            "验收「{}」第 {} 轮已经出了报告",
            run.req, run.round
        ));
    }
    let id = spec::normalize_id(arg);
    let it = run
        .items
        .iter()
        .find(|i| i.id == id)
        .ok_or(format!("这次验收里没有约束 {id}"))?;
    if !it.needs_judgement() {
        return Err(format!(
            "{id} 不待判断：只有带 existing、检查又拦了的约束要判断"
        ));
    }
    let note = note.trim();
    if note.is_empty() {
        return Err("--note 写一句理由".into());
    }
    run.judgements.insert(
        id.clone(),
        Judgement {
            existing,
            note: note.to_string(),
        },
    );
    pl.save_run(&run)?;
    let w = match existing {
        Existing::Old => "全是原有违规",
        Existing::New => "有新增违规",
    };
    Ok(format!("已记录判断 {id}：{w}（报告里标明是 agent 判的）"))
}

// ---------- temp ----------

/// Record one 临时验证 in the round in progress. A command runs like a check: in the
/// project root, with the environment cleared down to the machine-level variables; exit 0
/// is 过, anything else 没过. Its result goes into the conclusion at `finish`, not into
/// this call's success. Evidence is stored and goes to 要你看.
pub fn temp(pl: &Places, what: &str, how: TempHow) -> Result<(Temp, String), String> {
    let (r, mut run) = pl.current()?;
    if run.finished.is_some() {
        return Err(format!(
            "验收「{}」第 {} 轮已经出了报告；要再记临时验证，重新 av accept start",
            run.req, run.round
        ));
    }
    let what = what.trim();
    if what.is_empty() {
        return Err("描述不能为空：写一句这条临时验证验证什么".into());
    }
    let n = run.temps.len() as u32 + 1;
    let run_dir = pl.run_dir(&r);
    let mut warn = None;
    let t = match how {
        TempHow::Command(argv) => {
            if argv.is_empty() {
                return Err("-- 后面写要跑的命令".into());
            }
            let cmd = shlex::try_join(argv.iter().map(String::as_str))
                .map_err(|e| format!("命令里有写不进 shell 的字符：{e}"))?;
            let cfg = AvConfig::load(&pl.dirs)?;
            let out = prove::run_command(&cmd, &[], &pl.proj.root, &cfg.machine_values(), &[]);
            let log = format!("logs/temp-{n}.log");
            write(&run_dir.join(&log), out.output.as_bytes())?;
            let (res, detail) = match (out.outcome, out.exit) {
                (Outcome::Pass, _) => (TempRes::Pass, "过".to_string()),
                (_, Some(c)) => (TempRes::Fail, format!("没过（退出码 {c}）")),
                (_, None) => (TempRes::Fail, "没过（被信号终止或跑不起来）".to_string()),
            };
            if workspace_state(&pl.proj)? != run.workspace {
                warn = Some(
                    "注意：工作区和 start 时不一样了（这条命令或别的改动在工作区里写了未被忽略的文件），finish 会拒绝出报告；让命令把输出写到工作区外或被忽略的目录，再重新 av accept start",
                );
            }
            Temp {
                n,
                what: what.to_string(),
                res,
                detail,
                command: Some(cmd),
                exit: out.exit,
                snippet: prove::snippet(&out.output),
                log: Some(log),
                secs: Some(out.secs),
                evidence: None,
            }
        }
        TempHow::Evidence(file) => {
            if !file.is_file() {
                return Err(format!("{}：不是文件", file.display()));
            }
            let name = file
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .ok_or("文件名不对")?;
            let rel = format!("temp/{n}/{name}");
            let b = std::fs::read(&file).map_err(|e| format!("{}：{e}", file.display()))?;
            write(&run_dir.join(&rel), &b)?;
            Temp {
                n,
                what: what.to_string(),
                res: TempRes::Look,
                detail: "人看".into(),
                command: None,
                exit: None,
                snippet: vec![],
                log: None,
                secs: None,
                evidence: Some(rel),
            }
        }
    };
    run.temps.push(t.clone());
    pl.save_run(&run)?;
    let mut o = match t.res {
        TempRes::Look => format!(
            "已记下临时验证 {n}「{}」：证据 {}，归要你看\n",
            t.what,
            t.evidence
                .as_deref()
                .and_then(|e| e.rsplit('/').next())
                .unwrap_or("")
        ),
        _ => format!("已记下临时验证 {n}「{}」：{}\n", t.what, t.detail),
    };
    if t.res == TempRes::Fail {
        push_quote(&mut o, &t.snippet, "  ", 3);
        o.push_str("  没过会让这次验收的结论是\"没达到\"\n");
    }
    if let Some(w) = warn {
        o.push_str(w);
        o.push('\n');
    }
    Ok((t, o.trim_end().to_string()))
}

// ---------- finish ----------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum FinishStatus {
    /// Nothing unmet, nothing for the user to look at.
    Met,
    NotMet,
    /// Nothing unmet, something for the user to look at.
    Look,
}

impl FinishStatus {
    pub fn exit_code(self) -> u8 {
        match self {
            FinishStatus::Met => 0,
            FinishStatus::NotMet => 1,
            FinishStatus::Look => 2,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct FinishOut {
    pub status: FinishStatus,
    pub verdicts: Vec<Verdict>,
    /// 临时验证 of this round.
    pub temps: Vec<Temp>,
    pub summary: String,
    pub html: String,
    /// The status home page, refreshed with this report; None when it could not be written.
    pub index: Option<String>,
}

pub fn finish(pl: &Places) -> Result<FinishOut, String> {
    let (me, mut run) = pl.current()?;
    if run.finished.is_some() {
        return Err(format!(
            "验收「{}」第 {} 轮已经出了报告；要重新验收，av accept start",
            run.req, run.round
        ));
    }
    let run_dir = pl.run_dir(&me);
    let mut errs = Vec::new();
    if files_of(&pl.constraints()) != files_of(&run_dir.join("snapshot")) {
        errs.push(
            "start 之后约束或样例改了：结果不对应现在的约束，重新 av accept start".to_string(),
        );
    }
    if workspace_state(&pl.proj)? != run.workspace {
        let mut e =
            "start 之后工作区改了（含未跟踪文件）：检查结果不对应现在的代码，重新 av accept start。证据文件放在仓库外或被忽略的目录"
                .to_string();
        if run.temps.iter().any(|t| t.command.is_some()) {
            e.push_str(
                "；临时验证的命令在工作区里写了文件也算，让命令把输出写到工作区外或被忽略的目录",
            );
        }
        errs.push(e);
    }
    let pending: Vec<&str> = run
        .items
        .iter()
        .filter(|i| i.needs_judgement() && !run.judgements.contains_key(&i.id))
        .map(|i| i.id.as_str())
        .collect();
    if !pending.is_empty() {
        errs.push(format!(
            "带 existing 被拦、还没判断：{}。用 av accept attach <约束> --existing old|new --note \"<理由>\"",
            pending.join("、")
        ));
    }
    if !run.stopped {
        let missing: Vec<&str> = run
            .items
            .iter()
            .filter(|i| {
                i.is_human() && i.selected && run.evidence.get(&i.id).is_none_or(|v| v.is_empty())
            })
            .map(|i| i.id.as_str())
            .collect();
        if !missing.is_empty() {
            errs.push(format!(
                "选中的 human 没附证据：{}。用 av accept attach <约束> <文件>",
                missing.join("、")
            ));
        }
    }
    if !errs.is_empty() {
        return Err(format!(
            "不出报告：\n{}",
            errs.iter()
                .map(|e| format!("  {e}"))
                .collect::<Vec<_>>()
                .join("\n")
        ));
    }

    let prev = if run.round > 1 {
        pl.load_run(&RunRef {
            req: run.req.clone(),
            round: run.round - 1,
        })
        .ok()
    } else {
        None
    };
    let base = run.baseline.as_ref().and_then(|b| pl.load_run(b).ok());
    let base_dir = run
        .baseline
        .as_ref()
        .map(|b| pl.run_dir(b).join("snapshot"));
    let ev = html::compare_evidence(&run_dir, &pl.approved(), &run);
    let vs = verdicts(&run);
    let summary = render_summary(&run, &vs, prev.as_ref(), base.as_ref(), &ev);
    run.finished = Some(now());
    let page = html::render(&html::Page {
        run: &run,
        verdicts: &vs,
        prev: prev.as_ref(),
        base: base.as_ref(),
        base_snapshot: base_dir.as_deref(),
        run_dir: &run_dir,
        evidence: &ev,
        summary: &summary,
    });
    let html_file = run_dir.join("report.html");
    write(&html_file, page.as_bytes())?;
    write(&run_dir.join("report.txt"), summary.as_bytes())?;
    pl.save_run(&run)?;
    write(
        &pl.last_finish_file(),
        serde_json::to_string(&me).unwrap_or_default().as_bytes(),
    )?;
    let status = match conclusion(&run, &vs) {
        (n, _) if n > 0 => FinishStatus::NotMet,
        (_, l) if l > 0 => FinishStatus::Look,
        _ => FinishStatus::Met,
    };
    let index = crate::status::refresh(&pl.proj.root, &pl.dirs)
        .ok()
        .map(|(_, p)| p);
    Ok(FinishOut {
        status,
        verdicts: vs,
        temps: run.temps.clone(),
        summary,
        html: html_file.to_string_lossy().to_string(),
        index,
    })
}

fn short(s: &str, n: usize) -> String {
    let one = s.split_whitespace().collect::<Vec<_>>().join(" ");
    if one.chars().count() > n {
        format!("{}…", one.chars().take(n).collect::<String>())
    } else {
        one
    }
}

fn join_nonzero(parts: &[(&str, usize)], unit: &str) -> Vec<String> {
    parts
        .iter()
        .filter(|(_, n)| *n > 0)
        .map(|(w, n)| format!("{w} {n} {unit}"))
        .collect()
}

/// The one-screen summary. Only counts, names and recorded text: same run, same output.
pub fn render_summary(
    run: &AcceptRun,
    vs: &[Verdict],
    prev: Option<&AcceptRun>,
    base: Option<&AcceptRun>,
    ev: &[html::EvFile],
) -> String {
    let mut o = String::new();
    let by: BTreeMap<&str, &Verdict> = vs.iter().map(|v| (v.id.as_str(), v)).collect();
    let item = |id: &str| run.items.iter().find(|i| i.id == id);
    let look: Vec<&Verdict> = vs.iter().filter(|v| v.level == Level::Look).collect();
    let temp_look: Vec<&Temp> = run
        .temps
        .iter()
        .filter(|t| t.res == TempRes::Look)
        .collect();
    let (not_met, look_n) = conclusion(run, vs);

    o.push_str(&format!("验收：{}\n", run.req));
    o.push_str(&format!(
        "结论：{}；{}\n",
        if not_met > 0 {
            format!("有 {not_met} 条没达到")
        } else {
            "没有没达到的".into()
        },
        if look_n == 0 {
            "没有要你看的".into()
        } else {
            format!("{look_n} 项要你看")
        }
    ));
    match prev {
        None if run.round == 1 => o.push_str("第 1 轮验收\n"),
        None => o.push_str(&format!(
            "第 {} 轮验收（第 {} 轮的记录读不到）\n",
            run.round,
            run.round - 1
        )),
        Some(p) => {
            let pv = verdicts(p);
            let failed: Vec<&Verdict> = pv.iter().filter(|v| v.level == Level::NotMet).collect();
            let temp_failed = p.temps.iter().filter(|t| t.res == TempRes::Fail).count();
            if failed.is_empty() && temp_failed == 0 {
                o.push_str(&format!(
                    "第 {} 轮验收。第 {} 轮没有没达到的\n",
                    run.round, p.round
                ));
            } else if failed.is_empty() {
                o.push_str(&format!(
                    "第 {} 轮验收。第 {} 轮临时验证没过 {temp_failed} 条\n",
                    run.round, p.round
                ));
            } else {
                let list: Vec<String> = failed
                    .iter()
                    .map(|v| {
                        let now = match by.get(v.id.as_str()).map(|x| x.level) {
                            Some(Level::NotMet) => "这轮仍没达到",
                            Some(Level::Met) => "已改",
                            Some(Level::Look) => "这轮要你看",
                            _ => "这轮没跑",
                        };
                        let exp = p
                            .items
                            .iter()
                            .find(|i| i.id == v.id)
                            .map(|i| short(&i.expect, 30))
                            .unwrap_or_default();
                        format!("{}「{exp}」，{now}", v.id)
                    })
                    .collect();
                let temps = if temp_failed > 0 {
                    format!("；临时验证没过 {temp_failed} 条")
                } else {
                    String::new()
                };
                o.push_str(&format!(
                    "第 {} 轮验收。第 {} 轮有 {} 条没达到：{}{temps}\n",
                    run.round,
                    p.round,
                    failed.len(),
                    list.join("；")
                ));
            }
        }
    }

    // 要你看.
    if look_n > 0 {
        o.push_str(&format!("\n━ 要你看（{look_n}）\n"));
        for v in &look {
            let Some(i) = item(&v.id) else { continue };
            if !i.invalid.is_empty() {
                o.push_str(&format!("  {} 的约束格式不对\n", i.id));
                o.push_str(&format!(
                    "    原因：{}\n",
                    short(&i.invalid.join("；"), 120)
                ));
            } else if let Some(Review::Invalid { lines }) = &i.review {
                o.push_str(&format!("  {} 的证明跑不了\n", i.id));
                o.push_str(&format!("    原因：{}\n", short(&lines.join("；"), 120)));
            } else if let Some(Review::Unapplied { .. }) = &i.review {
                o.push_str(&format!("  {} 的样例打不上现在的代码，证明没法做\n", i.id));
                o.push_str("    要出样例的会话按现在的代码更新样例，再重新证明 ›\n");
            } else if let (Some(Review::Deferred { lines }), true) = (
                &i.review,
                i.check.as_ref().is_none_or(|c| c.res == Res::Pass),
            ) {
                o.push_str(&format!(
                    "  {} 的证明没法做：不打样例时检查就过不了\n",
                    i.id
                ));
                let quoted: Vec<String> = lines
                    .iter()
                    .filter_map(|l| l.trim_start().strip_prefix("> "))
                    .map(String::from)
                    .collect();
                if let Some(first) = lines.first() {
                    o.push_str(&format!(
                        "    原因：{}\n",
                        first.split('｜').nth(1).unwrap_or(first)
                    ));
                }
                push_quote(&mut o, &quoted, "    ", 2);
            } else if i.is_human() {
                let mine: Vec<&html::EvFile> = ev.iter().filter(|e| e.id == i.id).collect();
                let cnt = |s: html::EvState| mine.iter().filter(|e| e.state == s).count();
                o.push_str(&format!("  {}：人看\n", i.id));
                o.push_str(&format!("    看什么：{}\n", short(&i.expect, 80)));
                let parts: Vec<String> = [
                    ("相同", cnt(html::EvState::Same)),
                    ("不同", cnt(html::EvState::Differ)),
                    ("没有参照", cnt(html::EvState::NoRef)),
                    ("上次认可有、这次没附", cnt(html::EvState::Missing)),
                ]
                .iter()
                .filter(|(_, n)| *n > 0)
                .map(|(w, n)| format!("{w} {n}"))
                .collect();
                let n = mine
                    .iter()
                    .filter(|e| e.state != html::EvState::Missing)
                    .count();
                o.push_str(&format!(
                    "    证据：{n} 个，和上次认可的比：{} ›\n",
                    parts.join("，")
                ));
            } else if let Some(c) = i.check.as_ref().filter(|c| c.res == Res::Error) {
                o.push_str(&format!("  {} 的检查跑不起来\n", i.id));
                o.push_str(&format!("    原因：{}\n", c.detail));
                push_quote(&mut o, &c.snippet, "    ", 2);
                o.push_str("    证据：日志 ›\n");
            } else {
                o.push_str(&format!("  {}：{}\n", i.id, v.reasons.join("；")));
            }
        }
        for t in &temp_look {
            o.push_str(&format!(
                "  临时验证 {}「{}」：人看\n",
                t.n,
                short(&t.what, 60)
            ));
            let name = t
                .evidence
                .as_deref()
                .and_then(|e| e.rsplit('/').next())
                .unwrap_or("");
            o.push_str(&format!("    证据：{name} ›\n"));
        }
    }
    o.push('\n');

    // 这次需求.
    let mut lv = BTreeMap::new();
    for id in &run.this_req {
        if let Some(v) = by.get(id.as_str()) {
            *lv.entry(v.level).or_insert(0usize) += 1;
        }
    }
    let g = |l: Level| lv.get(&l).copied().unwrap_or(0);
    let req_parts: Vec<String> = [Level::Met, Level::NotMet, Level::Look, Level::NotRun]
        .iter()
        .filter(|l| g(**l) > 0)
        .map(|l| format!("{} {}", l.word(), g(*l)))
        .collect();
    if run.this_req.is_empty() {
        o.push_str("━ 这次需求（0 条约束）     上次验收以来没有新增或改过的约束\n");
    } else {
        o.push_str(&format!(
            "━ 这次需求（{} 条约束）     {}    清单 ›\n",
            run.this_req.len(),
            req_parts.join("，")
        ));
    }

    // 临时验证.
    if run.temps.is_empty() {
        o.push_str("━ 临时验证                无\n");
    } else {
        let t = |r: TempRes| run.temps.iter().filter(|x| x.res == r).count();
        o.push_str(&format!(
            "━ 临时验证                {} 条：过 {}，没过 {}，要你看 {} ›\n",
            run.temps.len(),
            t(TempRes::Pass),
            t(TempRes::Fail),
            t(TempRes::Look)
        ));
        for x in run.temps.iter().filter(|x| x.res == TempRes::Fail) {
            o.push_str(&format!(
                "  临时验证 {}「{}」：{}\n",
                x.n,
                short(&x.what, 60),
                x.detail
            ));
            o.push_str(&format!(
                "    命令：{}\n",
                short(x.command.as_deref().unwrap_or(""), 100)
            ));
            push_quote(&mut o, &x.snippet, "    ", 3);
        }
    }

    // 便宜的检查.
    let unmet_block = |o: &mut String, i: &Item, v: &Verdict| {
        o.push_str(&format!(
            "  没达到 {}（{}）：{} → {}\n",
            i.id,
            i.verify,
            short(&i.when, 40),
            short(&i.expect, 40)
        ));
        o.push_str(&format!("    为什么有这条：{}\n", short(&i.why, 80)));
        if v.by_agent {
            o.push_str(&format!(
                "    {}（agent 判的）\n",
                v.reasons.last().cloned().unwrap_or_default()
            ));
        }
        if let Some(c) = &i.check {
            push_quote(o, &c.snippet, "    ", 3);
        }
    };
    let cheap: Vec<&Item> = run.items.iter().filter(|i| i.is_cheap()).collect();
    let (p, b, e, _) = tally(&cheap);
    let judged: Vec<&&Item> = cheap.iter().filter(|i| i.needs_judgement()).collect();
    if b == 0 && e == 0 {
        o.push_str(&format!(
            "━ 便宜的检查（全跑）       {} 条，全部通过\n",
            cheap.len()
        ));
    } else {
        let mut line = format!(
            "━ 便宜的检查（全跑）       {} 条：过 {p}，拦 {}，出错 {e}",
            cheap.len(),
            b - judged.len()
        );
        if !judged.is_empty() {
            let old = judged
                .iter()
                .filter(|i| {
                    run.judgements
                        .get(&i.id)
                        .is_some_and(|j| j.existing == Existing::Old)
                })
                .count();
            line.push_str(&format!(
                "；带 existing 被拦 {} 条，agent 判为全是原有 {old}、有新增 {}",
                judged.len(),
                judged.len() - old
            ));
        }
        o.push_str(&line);
        o.push('\n');
        if run.stopped {
            o.push_str("  有拦，验收停在便宜的检查：贵的检查和取证没跑\n");
        }
    }
    for i in &cheap {
        if let Some(v) = by.get(i.id.as_str()) {
            if v.level == Level::NotMet && i.check.as_ref().is_some_and(|c| c.res == Res::Block) {
                unmet_block(&mut o, i, v);
            }
        }
    }

    // 贵的检查.
    let pool: Vec<&Item> = run
        .items
        .iter()
        .filter(|i| i.is_costly() || i.is_human())
        .collect();
    let picked: Vec<&Item> = pool.iter().filter(|i| i.selected).copied().collect();
    let unpicked = pool.len() - picked.len();
    if picked.is_empty() {
        o.push_str(&format!(
            "━ 贵的检查（按需选）       没选，{unpicked} 条都没跑\n"
        ));
    } else {
        let machine: Vec<&Item> = picked.iter().filter(|i| i.is_costly()).copied().collect();
        let humans = picked.len() - machine.len();
        let mut what = vec![];
        if !machine.is_empty() {
            if run.stopped {
                what.push(format!(
                    "ui-test/e2e {} 条没跑（便宜的检查有拦）",
                    machine.len()
                ));
            } else {
                let (p, b, e, _) = tally(&machine);
                what.push(format!(
                    "ui-test/e2e {} 条，过 {p}，拦 {b}，出错 {e}",
                    machine.len()
                ));
            }
        }
        if humans > 0 {
            what.push(format!(
                "human {humans} 条{}",
                if run.stopped {
                    "没取证"
                } else {
                    "（见要你看）"
                }
            ));
        }
        o.push_str(&format!(
            "━ 贵的检查（按需选）       选了 {} 条：{}。没选 {unpicked} 条\n",
            picked.len(),
            what.join("；")
        ));
        let ids: Vec<&str> = picked.iter().map(|i| i.id.as_str()).collect();
        o.push_str(&format!("  选了：{}\n", ids.join("、")));
        o.push_str(&format!(
            "  为什么：{}\n",
            run.reason.as_deref().unwrap_or("（没写）")
        ));
        for i in &machine {
            if let Some(v) = by.get(i.id.as_str()) {
                if v.level == Level::NotMet && i.check.as_ref().is_some_and(|c| c.res == Res::Block)
                {
                    unmet_block(&mut o, i, v);
                }
            }
        }
    }

    // 考题改动.
    let c = &run.changes;
    let mut parts = vec![];
    parts.extend(join_nonzero(
        &[
            ("约束新增", c.added.len()),
            ("约束删了", c.removed.len()),
            ("约束文字改了", c.text.len()),
            ("gaps 改了", c.gaps.len()),
            ("existing 改了", c.existing.len()),
        ],
        "条",
    ));
    parts.extend(join_nonzero(
        &[
            ("样例新增", c.samples_added.len()),
            ("样例改了", c.samples_changed.len()),
            ("样例删了", c.samples_removed.len()),
        ],
        "个",
    ));
    parts.extend(join_nonzero(&[("认可证据", c.approvals.len())], "次"));
    let mut line = if c.first {
        format!(
            "首次验收，没有上一次可比：{}",
            if parts.is_empty() {
                "没有约束".into()
            } else {
                parts.join("，")
            }
        )
    } else if c.none() {
        "没有改动".to_string()
    } else {
        parts.join("，")
    };
    let rv = |f: &dyn Fn(&Review) -> bool| {
        run.items
            .iter()
            .filter(|i| i.review.as_ref().is_some_and(f))
            .count()
    };
    let rd = rv(&|r| matches!(r, Review::Deferred { .. }));
    let (rp, rf, ri, ru) = (
        rv(&|r| *r == Review::Proved),
        rv(&|r| matches!(r, Review::Failed { .. })),
        rv(&|r| matches!(r, Review::Invalid { .. })),
        rv(&|r| matches!(r, Review::Unapplied { .. })),
    );
    if rp + rf + ri + ru + rd > 0 {
        let mut sub = vec![format!("通过 {rp}")];
        if rf > 0 {
            sub.push(format!("没通过 {rf}"));
        }
        if ru > 0 {
            sub.push(format!("样例打不上 {ru}"));
        }
        if rd > 0 {
            sub.push(format!("推迟 {rd}"));
        }
        if ri > 0 {
            sub.push(format!("跑不了 {ri}"));
        }
        line.push_str(&format!(
            "；重新证明 {} 条：{}",
            rp + rf + ri + ru + rd,
            sub.join("，")
        ));
    } else {
        line.push_str("；证明全部沿用");
    }
    if !run.judgements.is_empty() {
        line.push_str(&format!("；agent 判断 {} 项", run.judgements.len()));
    }
    o.push_str(&format!("━ 考题改动                {line}    明细 ›\n"));
    for i in &run.items {
        if let Some(Review::Failed { lines }) = &i.review {
            o.push_str(&format!(
                "  没达到 {}：证明没通过，样例的结果和期望不符\n",
                i.id
            ));
            for l in lines.iter().skip(1).take(4) {
                o.push_str(&format!("    {l}\n"));
            }
        }
    }
    for (id, j) in &run.judgements {
        let w = match j.existing {
            Existing::Old => "全是原有违规",
            Existing::New => "有新增违规",
        };
        o.push_str(&format!("  agent 判的 {id}：{w}：{}\n", short(&j.note, 80)));
    }
    for a in &c.approvals {
        o.push_str(&format!("  {}\n", approval_line(a)));
    }

    // 家底变化.
    let now = &run.counts;
    match base {
        Some(b) => o.push_str(&format!(
            "━ 家底变化                现存违规 {} → {} 条约束，已知缺口 {} → {}\n",
            b.counts.existing, now.existing, b.counts.gaps, now.gaps
        )),
        None => o.push_str(&format!(
            "━ 家底变化                现存违规 {} 条约束，已知缺口 {}（没有上一份报告可比）\n",
            now.existing, now.gaps
        )),
    }
    o
}

/// "认可了 <约束> 的证据：<日期>，「需求」第 n 轮的 k 个文件（由 agent 执行，确认不了是用户本人说的"行"）".
pub fn approval_line(a: &Approval) -> String {
    format!(
        "认可了 {} 的证据：{}，「{}」第 {} 轮的 {} 个文件（agent 执行的认可，程序确认不了是用户本人说的\"行\"）",
        a.id,
        a.at.get(..10).unwrap_or(&a.at),
        a.req,
        a.round,
        a.files.len()
    )
}

// ---------- approve ----------

/// The user said "行": this round's evidence for `ids` becomes the reference next time.
pub fn approve(pl: &Places, ids: &[String]) -> Result<String, String> {
    let (me, run) = pl.current()?;
    if run.finished.is_none() {
        return Err("这次验收还没出报告：先 av accept finish，用户看过报告再认可".into());
    }
    let mut out = Vec::new();
    let mut todo = Vec::new();
    for a in ids {
        let id = spec::normalize_id(a);
        match run.evidence.get(&id).filter(|v| !v.is_empty()) {
            None => return Err(format!("{id} 在这次验收里没有证据，没什么可认可的")),
            Some(files) => todo.push((id, files.clone())),
        }
    }
    let src = pl.run_dir(&me).join("evidence");
    let mut log = load_approvals(&pl.data, &pl.proj);
    for (id, files) in todo {
        let dst = pl.approved().join(sid(&id));
        let _ = std::fs::remove_dir_all(&dst);
        for f in &files {
            let b =
                std::fs::read(src.join(sid(&id)).join(f)).map_err(|e| format!("{id}/{f}：{e}"))?;
            write(&dst.join(f), &b)?;
        }
        log.push(Approval {
            id: id.clone(),
            at: now(),
            req: run.req.clone(),
            round: run.round,
            files: files.clone(),
            workspace: pl.proj.root.to_string_lossy().to_string(),
        });
        // Written per constraint, so an approval that took effect is never missing from the log.
        write(
            &approvals_file(&pl.data, &pl.proj),
            serde_json::to_string_pretty(&log)
                .unwrap_or_default()
                .as_bytes(),
        )?;
        out.push(format!(
            "已认可 {id}：{} 个文件，下次验收以它为参照；下一份报告的\"考题改动\"会列出这次认可",
            files.len()
        ));
    }
    Ok(out.join("\n"))
}
