//! `av prove <约束>`: apply every sample to a copy of the project, run the check,
//! compare with the expectation; three rounds; record the proof when all match.

use crate::proof::{self, ProofRecord, Runtime};
use crate::spec::{self, Sample, Spec};
use crate::xdg::{git, git_bytes, git_cmd, now, AvConfig, Dirs, Project};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::SystemTime;

pub const ROUNDS: usize = 3;
/// Output kept per run in the run record.
const KEEP_OUTPUT: usize = 20_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Outcome {
    Pass,
    Block,
    /// Non-zero exit outside `block_exit`, or killed by a signal.
    Error,
    /// The sample's patch did not apply to the baseline.
    ApplyFailed,
}

#[derive(Debug, Clone, Serialize)]
pub struct Run {
    pub outcome: Outcome,
    pub exit: Option<i32>,
    /// One entry per required fragment: the constraint name first, then each `expect-output:`.
    pub found: Vec<bool>,
    pub output: String,
    pub secs: f64,
}

impl Run {
    fn signature(&self) -> (Outcome, Vec<bool>) {
        (self.outcome, self.found.clone())
    }
    fn all_found(&self) -> bool {
        self.found.iter().all(|f| *f)
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct Mismatch {
    pub sample: String,
    pub expect: String,
    pub actual: String,
    pub output: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Unstable {
    pub sample: String,
    /// What each round judged.
    pub rounds: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Gap {
    pub sample: String,
    pub actual: String,
    /// Blocked with every fragment present: the accepted gap is closed now.
    pub closed: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Status {
    /// Every sample matched, in every round.
    Proved,
    /// Baseline not passing, a sample not matching, or rounds disagreeing.
    Failed,
    /// `existing` (S7) or `human`: nothing to prove.
    Unproven,
    /// Format or precondition broken; nothing ran.
    Invalid,
}

impl Status {
    pub fn exit_code(self) -> u8 {
        match self {
            Status::Proved => 0,
            Status::Failed => 1,
            Status::Unproven => 2,
            Status::Invalid => 3,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct Report {
    pub id: String,
    pub status: Status,
    /// Why it is unproven or invalid, or what failed first.
    pub reasons: Vec<String>,
    pub partial: bool,
    /// Baseline (no sample applied) when it was not a pass.
    pub baseline: Option<Mismatch>,
    /// dimension → (matched, total), gap samples excluded.
    pub dims: BTreeMap<String, (usize, usize)>,
    pub rounds_run: usize,
    /// None when stability was not measured (stopped after round 1).
    pub stable: Option<bool>,
    pub mismatches: Vec<Mismatch>,
    pub unstable: Vec<Unstable>,
    pub gaps: Vec<Gap>,
    pub fp: Option<String>,
    pub proof_file: Option<String>,
    pub run_file: Option<String>,
}

impl Report {
    fn new(id: &str, status: Status, reasons: Vec<String>) -> Report {
        Report {
            id: id.to_string(),
            status,
            reasons,
            partial: false,
            baseline: None,
            dims: BTreeMap::new(),
            rounds_run: 0,
            stable: None,
            mismatches: vec![],
            unstable: vec![],
            gaps: vec![],
            fp: None,
            proof_file: None,
            run_file: None,
        }
    }
}

// ---------- the copy ----------

fn special_state(copy: &Path) {
    let g = copy.join(".git");
    for f in [
        "MERGE_HEAD",
        "CHERRY_PICK_HEAD",
        "REVERT_HEAD",
        "BISECT_LOG",
        "index.lock",
    ] {
        let _ = std::fs::remove_file(g.join(f));
    }
    for d in ["rebase-merge", "rebase-apply", "sequencer"] {
        let _ = std::fs::remove_dir_all(g.join(d));
    }
}

fn clean(copy: &Path, keep: &[String]) -> Result<(), String> {
    let mut args = vec!["clean", "-ffdxq"];
    for k in keep {
        args.push("-e");
        args.push(k);
    }
    git(copy, &args).map(|_| ())
}

/// Back to the baseline: drop the sample, untracked files and leftovers except build dirs.
pub fn reset(copy: &Path, base: &str, keep: &[String]) -> Result<(), String> {
    special_state(copy);
    git(copy, &["reset", "-q", "--hard", base])?;
    clean(copy, keep)
}

/// Files of HEAD plus the working tree (untracked but not ignored included), relative
/// to the git top; plus everything under `.agents/verify` even if ignored.
fn source_files(proj: &Project) -> Result<Vec<String>, String> {
    let out = git_bytes(
        &proj.top,
        &[
            "ls-files",
            "-z",
            "--cached",
            "--others",
            "--exclude-standard",
        ],
    )?;
    let mut set = BTreeSet::new();
    for raw in out.split(|b| *b == 0).filter(|s| !s.is_empty()) {
        let rel = String::from_utf8_lossy(raw).to_string();
        let abs = proj.top.join(&rel);
        let Ok(md) = std::fs::symlink_metadata(&abs) else {
            continue;
        }; // deleted in the work tree
        if md.is_dir() {
            // A submodule: take its working files, not its .git.
            for ent in walkdir::WalkDir::new(&abs)
                .into_iter()
                .filter_entry(|e| e.file_name() != ".git")
                .filter_map(|e| e.ok())
            {
                if !ent.file_type().is_dir() {
                    set.insert(
                        ent.path()
                            .strip_prefix(&proj.top)
                            .unwrap()
                            .to_string_lossy()
                            .replace('\\', "/"),
                    );
                }
            }
        } else {
            set.insert(rel);
        }
    }
    let verify = proj.root.join(".agents").join("verify");
    for ent in walkdir::WalkDir::new(&verify)
        .into_iter()
        .filter_map(|e| e.ok())
    {
        if !ent.file_type().is_dir() {
            set.insert(
                ent.path()
                    .strip_prefix(&proj.top)
                    .unwrap()
                    .to_string_lossy()
                    .replace('\\', "/"),
            );
        }
    }
    Ok(set.into_iter().collect())
}

#[cfg(unix)]
fn mode_of(md: &std::fs::Metadata) -> u32 {
    use std::os::unix::fs::PermissionsExt;
    md.permissions().mode() & 0o777
}

/// Copy one file only when it differs, so unchanged files keep their mtime and
/// incremental builds in the copy stay warm.
fn sync_file(src: &Path, dst: &Path) -> Result<(), String> {
    let err = |e: std::io::Error| format!("{}：{e}", dst.display());
    let smd = std::fs::symlink_metadata(src).map_err(err)?;
    let dmd = std::fs::symlink_metadata(dst).ok();
    if smd.file_type().is_symlink() {
        let target = std::fs::read_link(src).map_err(err)?;
        if dmd.as_ref().is_some_and(|m| m.file_type().is_symlink())
            && std::fs::read_link(dst).ok() == Some(target.clone())
        {
            return Ok(());
        }
        remove_any(dst);
        if let Some(p) = dst.parent() {
            std::fs::create_dir_all(p).map_err(err)?;
        }
        #[cfg(unix)]
        std::os::unix::fs::symlink(&target, dst).map_err(err)?;
        return Ok(());
    }
    let bytes = std::fs::read(src).map_err(err)?;
    if let Some(m) = &dmd {
        if m.is_file()
            && mode_of(m) == mode_of(&smd)
            && std::fs::read(dst).ok().as_deref() == Some(&bytes[..])
        {
            return Ok(());
        }
        remove_any(dst);
    }
    if let Some(p) = dst.parent() {
        std::fs::create_dir_all(p).map_err(err)?;
    }
    std::fs::write(dst, &bytes).map_err(err)?;
    std::fs::set_permissions(dst, smd.permissions()).map_err(err)?;
    Ok(())
}

fn remove_any(p: &Path) {
    match std::fs::symlink_metadata(p) {
        Ok(m) if m.is_dir() => {
            let _ = std::fs::remove_dir_all(p);
        }
        Ok(_) => {
            let _ = std::fs::remove_file(p);
        }
        Err(_) => {}
    }
}

/// Bring the long-lived copy to HEAD + working tree and commit it as the baseline.
/// Returns the baseline commit.
pub fn prepare_copy(proj: &Project, copy: &Path, keep: &[String]) -> Result<String, String> {
    let files = source_files(proj)?;
    if !copy.join(".git").exists() {
        std::fs::create_dir_all(copy).map_err(|e| format!("{}：{e}", copy.display()))?;
        git(copy, &["init", "-q"])?;
    }
    special_state(copy);
    if git(copy, &["rev-parse", "-q", "--verify", "HEAD"]).is_ok() {
        git(copy, &["reset", "-q", "--hard", "HEAD"])?;
    }
    clean(copy, keep)?;
    let wanted: BTreeSet<&str> = files.iter().map(String::as_str).collect();
    let old = git_bytes(copy, &["ls-files", "-z"])?;
    for raw in old.split(|b| *b == 0).filter(|s| !s.is_empty()) {
        let rel = String::from_utf8_lossy(raw).to_string();
        if !wanted.contains(rel.as_str()) {
            let p = copy.join(&rel);
            remove_any(&p);
            let mut d = p.parent();
            while let Some(dir) = d {
                if dir == copy || std::fs::remove_dir(dir).is_err() {
                    break;
                }
                d = dir.parent();
            }
        }
    }
    for f in &files {
        sync_file(&proj.top.join(f), &copy.join(f))?;
    }
    // Stage exactly this list: unstage everything, then add each path (forced, in case it is ignored).
    git(
        copy,
        &["rm", "-r", "-q", "--cached", "--ignore-unmatch", "."],
    )?;
    let list = copy.join(".git").join("av-files");
    let mut body = Vec::new();
    for f in &files {
        body.extend_from_slice(f.as_bytes());
        body.push(0);
    }
    std::fs::write(&list, body).map_err(|e| e.to_string())?;
    if !files.is_empty() {
        git(
            copy,
            &[
                "add",
                "-f",
                "--pathspec-from-file",
                list.to_str().unwrap(),
                "--pathspec-file-nul",
            ],
        )?;
    }
    git(
        copy,
        &[
            "commit",
            "-q",
            "--no-verify",
            "--allow-empty",
            "-m",
            "av baseline",
        ],
    )?;
    Ok(git(copy, &["rev-parse", "HEAD"])?.trim().to_string())
}

/// Paths a patch touches (relative to the git top), without applying it.
pub fn touched(top: &Path, patch: &Path) -> Result<Vec<String>, String> {
    let out = git_bytes(top, &["apply", "--numstat", "-z", patch.to_str().unwrap()])?;
    let toks: Vec<String> = out
        .split(|b| *b == 0)
        .map(|s| String::from_utf8_lossy(s).to_string())
        .collect();
    let mut paths = Vec::new();
    let mut i = 0;
    while i < toks.len() {
        let t = &toks[i];
        if t.is_empty() {
            i += 1;
            continue;
        }
        let mut it = t.splitn(3, '\t');
        let (_, _, p) = (it.next(), it.next(), it.next().unwrap_or(""));
        if p.is_empty() {
            // Rename or copy: source and destination follow.
            paths.extend(toks.get(i + 1).cloned());
            paths.extend(toks.get(i + 2).cloned());
            i += 3;
        } else {
            paths.push(p.to_string());
            i += 1;
        }
    }
    Ok(paths)
}

// ---------- running ----------

pub fn run_check(
    spec: &Spec,
    cwd: &Path,
    env: &BTreeMap<String, String>,
    needles: &[String],
) -> Run {
    run_command(
        spec.check.as_deref().unwrap_or(""),
        &spec.block_exit,
        cwd,
        env,
        needles,
    )
}

/// Run one shell command the way every check runs: `/bin/sh -c`, the environment
/// cleared down to `env`, stdin closed, stderr folded into stdout. Exit 0 is a pass,
/// an exit in `block_exit` a block, anything else an error.
pub fn run_command(
    command: &str,
    block_exit: &[i32],
    cwd: &Path,
    env: &BTreeMap<String, String>,
    needles: &[String],
) -> Run {
    // Wall-clock time, so a machine that slept during the check shows the time that really passed.
    let t = SystemTime::now();
    // `exec 2>&1` keeps stdout and stderr in the order the check wrote them.
    let script = format!("exec 2>&1\n{command}");
    let res = Command::new("/bin/sh")
        .arg("-c")
        .arg(script)
        .env_clear()
        .envs(env)
        .current_dir(cwd)
        .stdin(Stdio::null())
        .output();
    let secs = t.elapsed().map(|d| d.as_secs_f64()).unwrap_or(0.0);
    match res {
        Err(e) => Run {
            outcome: Outcome::Error,
            exit: None,
            found: vec![false; needles.len()],
            output: format!("检查跑不起来：{e}"),
            secs,
        },
        Ok(o) => {
            let mut output = String::from_utf8_lossy(&o.stdout).to_string();
            output.push_str(&String::from_utf8_lossy(&o.stderr));
            let exit = o.status.code();
            let outcome = match exit {
                Some(0) => Outcome::Pass,
                Some(c) if block_exit.contains(&c) => Outcome::Block,
                _ => Outcome::Error,
            };
            let found = needles
                .iter()
                .map(|n| output.contains(n.as_str()))
                .collect();
            Run {
                outcome,
                exit,
                found,
                output,
                secs,
            }
        }
    }
}

fn needles(spec: &Spec, s: Option<&Sample>) -> Vec<String> {
    let mut v = vec![spec.name.clone()];
    if let Some(s) = s {
        v.extend(s.fragments.iter().cloned());
    }
    v
}

pub fn describe(r: &Run, needles: &[String]) -> String {
    match r.outcome {
        Outcome::Pass => "过".into(),
        Outcome::Block => {
            let missing: Vec<&str> = needles
                .iter()
                .zip(&r.found)
                .filter(|(_, f)| !**f)
                .map(|(n, _)| n.as_str())
                .collect();
            if missing.is_empty() {
                format!("拦（退出码 {}）", r.exit.unwrap_or(-1))
            } else {
                format!(
                    "拦（退出码 {}），但输出里没有：{}",
                    r.exit.unwrap_or(-1),
                    missing.join("、")
                )
            }
        }
        Outcome::Error => match r.exit {
            Some(c) => format!("检查出错（退出码 {c}，不在 block_exit 里）"),
            None => "检查出错（被信号终止或跑不起来）".into(),
        },
        Outcome::ApplyFailed => describe_apply_failed().into(),
    }
}

/// What `describe` says for a sample patch that did not apply.
pub fn describe_apply_failed() -> &'static str {
    "补丁打不上"
}

pub fn snippet(out: &str) -> Vec<String> {
    let lines: Vec<String> = out
        .lines()
        .map(str::trim_end)
        .filter(|l| !l.trim().is_empty())
        .take(5)
        .map(|l| l.chars().take(200).collect())
        .collect();
    if lines.is_empty() {
        vec!["（无输出）".into()]
    } else {
        lines
    }
}

fn matches(s: &Sample, r: &Run) -> bool {
    match s.expect.as_str() {
        "block" => r.outcome == Outcome::Block && r.all_found(),
        "pass" => r.outcome == Outcome::Pass,
        _ => true, // gap: only reported
    }
}

fn expect_word(e: &str) -> &'static str {
    match e {
        "block" => "拦",
        "pass" => "过",
        _ => "缺口",
    }
}

#[derive(Serialize)]
struct RoundRecord {
    baseline: Run,
    samples: BTreeMap<String, Run>,
}

#[derive(Serialize)]
struct RunRecord<'a> {
    kind: &'static str,
    id: &'a str,
    started: String,
    finished: String,
    copy: String,
    baseline_commit: String,
    fp: &'a str,
    runtime: &'a Runtime,
    env_names: Vec<String>,
    rounds: &'a [RoundRecord],
    result: &'a Report,
}

fn truncate(mut r: Run) -> Run {
    if r.output.len() > KEEP_OUTPUT {
        let mut cut = KEEP_OUTPUT;
        while !r.output.is_char_boundary(cut) {
            cut -= 1;
        }
        r.output.truncate(cut);
        r.output.push_str("\n…（截断）");
    }
    r
}

fn sanitize(id: &str) -> String {
    id.replace('/', "--")
}

/// Static preconditions before anything runs: enough samples, none touching check_files.
fn preconditions(proj: &Project, spec: &Spec) -> Vec<String> {
    let mut errs = Vec::new();
    if !spec.samples.iter().any(|s| s.expect == "block")
        || !spec.samples.iter().any(|s| s.expect == "pass")
    {
        errs.push(format!(
            "样例不够：至少要一个 .block. 和一个 .pass. 样例（放在 .agents/verify/constraints/{}/）",
            spec.id
        ));
    }
    let guarded: Vec<String> = spec.check_files.iter().map(|f| proj.from_top(f)).collect();
    for s in &spec.samples {
        match touched(&proj.top, &s.path) {
            Err(e) => errs.push(format!("{}：补丁读不了：{e}", s.name)),
            Ok(paths) => {
                let hit: Vec<&String> = paths
                    .iter()
                    .filter(|p| {
                        guarded
                            .iter()
                            .any(|g| *p == g || p.starts_with(&format!("{g}/")))
                    })
                    .collect();
                if !hit.is_empty() {
                    errs.push(format!(
                        "{}：样例改了 check_files 里的文件（{}），拒收。改检查本身由指纹作废来挡；\"改配置\"类样例只针对 check_files 以外的配置",
                        s.name,
                        hit.iter().map(|s| s.as_str()).collect::<Vec<_>>().join("、")
                    ));
                }
            }
        }
    }
    errs
}

pub fn prove(root: &Path, dirs: &Dirs, arg: &str) -> Report {
    let id = spec::normalize_id(arg);
    let spec = match spec::load(root, arg) {
        Ok(s) => s,
        Err(e) => return Report::new(&id, Status::Invalid, e),
    };
    if spec.is_human() {
        return Report::new(
            &spec.id,
            Status::Unproven,
            vec!["verify: human 由人看，没有样例和证明".into()],
        );
    }
    if spec.existing.is_some() {
        return Report::new(
            &spec.id,
            Status::Unproven,
            vec![proof::EXISTING_REASON.into()],
        );
    }
    let proj = match Project::locate(root) {
        Ok(p) => p,
        Err(e) => return Report::new(&spec.id, Status::Invalid, vec![e]),
    };
    let cfg = match AvConfig::load(dirs) {
        Ok(c) => c,
        Err(e) => return Report::new(&spec.id, Status::Invalid, vec![e]),
    };
    let pre = preconditions(&proj, &spec);
    if !pre.is_empty() {
        return Report::new(&spec.id, Status::Invalid, pre);
    }

    // One proof per project at a time: the copy is shared.
    let pcache = dirs.project_cache(&proj);
    if let Err(e) = std::fs::create_dir_all(&pcache) {
        return Report::new(
            &spec.id,
            Status::Invalid,
            vec![format!("{}：{e}", pcache.display())],
        );
    }
    // The lock file also says who holds it, so a waiting caller knows what it waits for.
    let lock_path = pcache.join("prove.lock");
    let mut lock = match std::fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(&lock_path)
    {
        Ok(f) => f,
        Err(e) => {
            return Report::new(
                &spec.id,
                Status::Invalid,
                vec![format!("锁文件建不了：{e}")],
            )
        }
    };
    if lock.try_lock().is_err() {
        let holder = std::fs::read_to_string(&lock_path).unwrap_or_default();
        let holder = holder.trim();
        if holder.is_empty() {
            eprintln!("同一项目有另一个证明在跑，等它结束……");
        } else {
            eprintln!("同一项目有另一个证明在跑（{holder}），等它结束……");
        }
        if let Err(e) = lock.lock() {
            return Report::new(&spec.id, Status::Invalid, vec![format!("拿不到锁：{e}")]);
        }
    }
    {
        use std::io::{Seek, Write};
        let _ = lock.set_len(0);
        let _ = lock.rewind();
        let _ = write!(
            lock,
            "{}，{} 开始，进程 {}",
            spec.id,
            now(),
            std::process::id()
        );
    }

    let started = now();
    let copy_top = pcache.join("copy");
    let base = match prepare_copy(&proj, &copy_top, &cfg.keep) {
        Ok(b) => b,
        Err(e) => {
            return Report::new(
                &spec.id,
                Status::Invalid,
                vec![format!("副本准备失败：{e}")],
            )
        }
    };
    let copy_root: PathBuf = if proj.prefix.is_empty() {
        copy_top.clone()
    } else {
        copy_top.join(&proj.prefix)
    };
    let env = proof::check_env(&cfg, &spec);
    let rt = proof::runtime(&spec, &copy_root, &env);
    // Fingerprint the inputs as they are in the copy: exactly what is being proved.
    let fp = match proof::fingerprint(&copy_root, &spec, &rt) {
        Ok(f) => f,
        Err(e) => return Report::new(&spec.id, Status::Invalid, vec![e]),
    };

    let mut rep = Report::new(&spec.id, Status::Failed, vec![]);
    rep.partial = spec.is_partial();
    rep.fp = Some(fp.clone());
    let mut rounds: Vec<RoundRecord> = Vec::new();

    'rounds: for round in 0..ROUNDS {
        if let Err(e) = reset(&copy_top, &base, &cfg.keep) {
            rep.status = Status::Invalid;
            rep.reasons.push(format!("副本重置失败：{e}"));
            break;
        }
        let bn = needles(&spec, None);
        let baseline = run_check(&spec, &copy_root, &env, &bn);
        if baseline.outcome != Outcome::Pass {
            rep.baseline = Some(Mismatch {
                sample: "基线（不打样例）".into(),
                expect: "过".into(),
                actual: describe(&baseline, &bn),
                output: snippet(&baseline.output),
            });
            rep.reasons.push(format!("第 {} 轮基线不是过", round + 1));
            rounds.push(RoundRecord {
                baseline: truncate(baseline),
                samples: BTreeMap::new(),
            });
            rep.rounds_run = round + 1;
            break 'rounds;
        }
        let mut results = BTreeMap::new();
        for s in &spec.samples {
            if let Err(e) = reset(&copy_top, &base, &cfg.keep) {
                rep.status = Status::Invalid;
                rep.reasons.push(format!("副本重置失败：{e}"));
                break 'rounds;
            }
            let n = needles(&spec, Some(s));
            let applied = git_cmd(&copy_top)
                .args(["apply", "--whitespace=nowarn", s.path.to_str().unwrap()])
                .output();
            let r = match applied {
                Ok(o) if o.status.success() => run_check(&spec, &copy_root, &env, &n),
                Ok(o) => Run {
                    outcome: Outcome::ApplyFailed,
                    exit: None,
                    found: vec![false; n.len()],
                    output: String::from_utf8_lossy(&o.stderr).to_string(),
                    secs: 0.0,
                },
                Err(e) => Run {
                    outcome: Outcome::ApplyFailed,
                    exit: None,
                    found: vec![false; n.len()],
                    output: e.to_string(),
                    secs: 0.0,
                },
            };
            results.insert(s.name.clone(), r);
        }
        rep.rounds_run = round + 1;
        rounds.push(RoundRecord {
            baseline,
            samples: results,
        });
        // A mismatch already decides the result; skip the remaining rounds.
        let last = rounds.last().unwrap();
        if round == 0
            && spec
                .samples
                .iter()
                .any(|s| !matches(s, &last.samples[&s.name]))
        {
            break;
        }
    }
    let _ = reset(&copy_top, &base, &cfg.keep);

    if rep.status != Status::Invalid && rep.baseline.is_none() && !rounds.is_empty() {
        let first = &rounds[0];
        for s in &spec.samples {
            let r = &first.samples[&s.name];
            let n = needles(&spec, Some(s));
            if s.expect == "gap" {
                let closed = r.outcome == Outcome::Block && r.all_found();
                rep.gaps.push(Gap {
                    sample: s.name.clone(),
                    actual: describe(r, &n),
                    closed,
                });
                continue;
            }
            let e = rep.dims.entry(s.dim.clone()).or_insert((0, 0));
            e.1 += 1;
            if matches(s, r) {
                e.0 += 1;
            } else {
                rep.mismatches.push(Mismatch {
                    sample: s.name.clone(),
                    expect: expect_word(&s.expect).into(),
                    actual: describe(r, &n),
                    output: snippet(&r.output),
                });
            }
        }
        if rounds.len() == ROUNDS {
            for s in &spec.samples {
                let sigs: Vec<_> = rounds
                    .iter()
                    .map(|rd| rd.samples[&s.name].signature())
                    .collect();
                if sigs.iter().any(|g| *g != sigs[0]) {
                    let n = needles(&spec, Some(s));
                    rep.unstable.push(Unstable {
                        sample: s.name.clone(),
                        rounds: rounds
                            .iter()
                            .map(|rd| describe(&rd.samples[&s.name], &n))
                            .collect(),
                    });
                }
            }
            rep.stable = Some(rep.unstable.is_empty());
        }
        if rep.mismatches.is_empty() && rep.stable == Some(true) {
            rep.status = Status::Proved;
        }
    }

    // Records: proof in cache (only when proved), run in state (always).
    let run_dir = dirs.runs(&proj);
    let run_file = run_dir.join(format!(
        "{}-prove-{}.json",
        started.replace(':', ""),
        sanitize(&spec.id)
    ));
    if rep.status == Status::Proved {
        let rec = ProofRecord {
            id: spec.id.clone(),
            fp: fp.clone(),
            fp_version: proof::FP_VERSION.into(),
            verify: spec.verify.clone(),
            partial: spec.is_partial(),
            proved_at: now(),
            rounds: ROUNDS,
            samples: spec
                .samples
                .iter()
                .map(|s| {
                    let r = &rounds[0].samples[&s.name];
                    let v = if s.expect == "gap" {
                        format!(
                            "gap: {}",
                            if r.outcome == Outcome::Block && r.all_found() {
                                "已补上"
                            } else {
                                "未拦"
                            }
                        )
                    } else {
                        s.expect.clone()
                    };
                    (s.name.clone(), v)
                })
                .collect(),
            gaps: rep.gaps.len(),
            runtime: rt.clone(),
            machine_env: cfg.machine_values(),
            run: run_file.to_string_lossy().to_string(),
        };
        let pdir = dirs.proofs(&proj);
        let pfile = pdir.join(format!("{fp}.json"));
        let written = std::fs::create_dir_all(&pdir).and_then(|_| {
            std::fs::write(
                &pfile,
                serde_json::to_string_pretty(&rec).unwrap_or_default(),
            )
        });
        match written {
            Ok(_) => rep.proof_file = Some(pfile.to_string_lossy().to_string()),
            Err(e) => {
                rep.status = Status::Invalid;
                rep.reasons.push(format!("证明记录写不了：{e}"));
            }
        }
    }
    rep.run_file = Some(run_file.to_string_lossy().to_string());
    let rounds: Vec<RoundRecord> = rounds
        .into_iter()
        .map(|r| RoundRecord {
            baseline: truncate(r.baseline),
            samples: r
                .samples
                .into_iter()
                .map(|(k, v)| (k, truncate(v)))
                .collect(),
        })
        .collect();
    let record = RunRecord {
        kind: "prove",
        id: &spec.id,
        started,
        finished: now(),
        copy: copy_top.to_string_lossy().to_string(),
        baseline_commit: base,
        fp: &fp,
        runtime: &rt,
        env_names: env.keys().cloned().collect(),
        rounds: &rounds,
        result: &rep,
    };
    if std::fs::create_dir_all(&run_dir)
        .and_then(|_| {
            std::fs::write(
                &run_file,
                serde_json::to_string_pretty(&record).unwrap_or_default(),
            )
        })
        .is_err()
    {
        rep.run_file = None;
    }
    rep
}

/// One summary line, then the samples that did not match.
pub fn render(r: &Report) -> String {
    let mut out = String::new();
    let head = match r.status {
        Status::Proved if r.partial => "证明完成（部分证明：只证明 detect、clean）",
        Status::Proved => "证明完成",
        Status::Failed => "没通过",
        Status::Unproven => "未证明",
        Status::Invalid => "没跑：格式或前提不对",
    };
    let mut parts = vec![format!("{}：{head}", r.id)];
    if matches!(r.status, Status::Proved | Status::Failed) {
        if let Some(b) = &r.baseline {
            parts.push(format!("基线（不打样例）不是过：实际 {}", b.actual));
        } else {
            let dims: Vec<String> = spec::DIMS
                .iter()
                .filter_map(|d| r.dims.get(*d).map(|(m, t)| format!("{d} {m}/{t}")))
                .collect();
            parts.push(if dims.is_empty() {
                "没有 block/pass 样例".into()
            } else {
                dims.join("，")
            });
            parts.push(match r.stable {
                Some(true) => format!("稳定（连跑 {ROUNDS} 轮一致）"),
                Some(false) => format!("不稳定（{} 个样例各轮不一致）", r.unstable.len()),
                None => "稳定：未测（第 1 轮已有不符）".into(),
            });
            let closed = r.gaps.iter().filter(|g| g.closed).count();
            parts.push(format!(
                "缺口 {}{}",
                r.gaps.len(),
                if closed > 0 {
                    format!("，已补上 {closed}")
                } else {
                    String::new()
                }
            ));
        }
    }
    out.push_str(&parts.join("｜"));
    out.push('\n');
    if matches!(r.status, Status::Unproven | Status::Invalid) {
        for x in &r.reasons {
            out.push_str(&format!("  {x}\n"));
        }
    }
    if let Some(b) = &r.baseline {
        for l in &b.output {
            out.push_str(&format!("    > {l}\n"));
        }
    }
    if !r.mismatches.is_empty() {
        out.push_str("不符：\n");
        for m in &r.mismatches {
            out.push_str(&format!(
                "  {}  期望 {}  实际 {}\n",
                m.sample, m.expect, m.actual
            ));
            for l in &m.output {
                out.push_str(&format!("    > {l}\n"));
            }
        }
    }
    if !r.unstable.is_empty() {
        out.push_str("不稳定：\n");
        for u in &r.unstable {
            let rs: Vec<String> = u
                .rounds
                .iter()
                .enumerate()
                .map(|(i, x)| format!("第 {} 轮 {x}", i + 1))
                .collect();
            out.push_str(&format!("  {}  {}\n", u.sample, rs.join("；")));
        }
    }
    if !r.gaps.is_empty() {
        out.push_str("缺口（照跑、只报告）：\n");
        for g in &r.gaps {
            if g.closed {
                out.push_str(&format!(
                    "  {}  实际 {}：缺口已补上，可以改成 block 样例并从 gaps 删掉\n",
                    g.sample, g.actual
                ));
            } else {
                out.push_str(&format!("  {}  实际 {}\n", g.sample, g.actual));
            }
        }
    }
    out
}
