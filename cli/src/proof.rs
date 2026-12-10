//! Proof records and their fingerprints: whether a constraint's proof still holds (G7).

use crate::spec::{self, Spec};
use crate::xdg::{AvConfig, Dirs, Project};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::path::Path;
use std::process::{Command, Stdio};

/// Bumped whenever the fingerprint's inputs or encoding change; every old proof then
/// stops matching and has to be proved again.
pub const FP_VERSION: &str = "av-proof/1";

pub fn sha256_hex(b: &[u8]) -> String {
    Sha256::digest(b)
        .iter()
        .map(|x| format!("{x:02x}"))
        .collect()
}

/// Where and with what the check ran. Part of the fingerprint.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Runtime {
    pub os: String,
    pub arch: String,
    /// First word of `check`.
    pub tool: String,
    /// First line of `<tool> --version`; `script` when the tool is a file in the project
    /// (its content is already in `check_files`). Extension point: when a check needs more
    /// than this (the compiler behind a script, a device), this is where it goes.
    pub tool_version: String,
}

/// Environment a check sees: the machine-level variables that are set, then the
/// constraint's own `env` on top.
pub fn check_env(cfg: &AvConfig, spec: &Spec) -> BTreeMap<String, String> {
    let mut env = cfg.machine_values();
    env.extend(spec.env.clone());
    env
}

pub fn runtime(spec: &Spec, cwd: &Path, env: &BTreeMap<String, String>) -> Runtime {
    let first = spec
        .check
        .as_deref()
        .and_then(shlex::split)
        .and_then(|v| v.into_iter().next())
        .unwrap_or_default();
    let tool_version = if first.is_empty() {
        "unknown".to_string()
    } else if !first.starts_with('/') && first.contains('/') {
        "script".to_string()
    } else {
        match Command::new(&first)
            .arg("--version")
            .env_clear()
            .envs(env)
            .current_dir(cwd)
            .stdin(Stdio::null())
            .output()
        {
            Ok(o) if o.status.success() => {
                let text = format!(
                    "{}\n{}",
                    String::from_utf8_lossy(&o.stdout),
                    String::from_utf8_lossy(&o.stderr)
                );
                text.lines()
                    .map(str::trim)
                    .find(|l| !l.is_empty())
                    .unwrap_or("")
                    .to_string()
            }
            Ok(o) => format!(
                "unknown (exit {})",
                o.status
                    .code()
                    .map(|c| c.to_string())
                    .unwrap_or("signal".into())
            ),
            Err(e) => format!("unknown ({e})"),
        }
    };
    Runtime {
        os: std::env::consts::OS.into(),
        arch: std::env::consts::ARCH.into(),
        tool: first,
        tool_version,
    }
}

#[derive(Serialize)]
struct FpInput<'a> {
    version: &'a str,
    id: &'a str,
    verify: &'a str,
    when: &'a str,
    expect: &'a str,
    check: &'a str,
    block_exit: Vec<i32>,
    /// path → sha256, directories expanded to their files.
    check_files: BTreeMap<String, String>,
    /// sample file name → sha256 of the whole patch (fragments included).
    samples: BTreeMap<String, String>,
    env: &'a BTreeMap<String, String>,
    runtime: &'a Runtime,
}

/// Fingerprint of everything a proof depends on. Inputs: id, verify, when, expect,
/// check, block_exit, the content of check_files, every sample, env, runtime.
pub fn fingerprint(root: &Path, spec: &Spec, rt: &Runtime) -> Result<String, String> {
    let mut files = BTreeMap::new();
    for f in &spec.check_files {
        let p = root.join(f);
        if p.is_dir() {
            for ent in walkdir::WalkDir::new(&p)
                .sort_by_file_name()
                .into_iter()
                .filter_map(|e| e.ok())
            {
                if ent.file_type().is_file() {
                    let rel = ent
                        .path()
                        .strip_prefix(root)
                        .unwrap_or(ent.path())
                        .to_string_lossy()
                        .replace('\\', "/");
                    let b = std::fs::read(ent.path()).map_err(|e| format!("{rel}：{e}"))?;
                    files.insert(rel, sha256_hex(&b));
                }
            }
        } else {
            let b = std::fs::read(&p).map_err(|e| format!("check_files 里的 {f} 读不了：{e}"))?;
            files.insert(f.clone(), sha256_hex(&b));
        }
    }
    let samples = spec
        .samples
        .iter()
        .map(|s| (s.name.clone(), sha256_hex(s.text.as_bytes())))
        .collect();
    let mut block_exit = spec.block_exit.clone();
    block_exit.sort();
    block_exit.dedup();
    let input = FpInput {
        version: FP_VERSION,
        id: &spec.id,
        verify: &spec.verify,
        when: spec.when.trim(),
        expect: spec.expect.trim(),
        check: spec.check.as_deref().unwrap_or("").trim(),
        block_exit,
        check_files: files,
        samples,
        env: &spec.env,
        runtime: rt,
    };
    let json = serde_json::to_string(&input).map_err(|e| e.to_string())?;
    Ok(sha256_hex(json.as_bytes()))
}

/// What `prove` writes to `proofs/<fp>.json` when every sample matched in every round.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProofRecord {
    pub id: String,
    pub fp: String,
    pub fp_version: String,
    pub verify: String,
    /// ui-test / e2e: only detect and clean were proved.
    pub partial: bool,
    pub proved_at: String,
    pub rounds: usize,
    /// sample name → expectation it met (`block`, `pass`, or `gap` with what happened).
    pub samples: BTreeMap<String, String>,
    pub gaps: usize,
    pub runtime: Runtime,
    /// Machine-level variables passed to the check (recorded, not fingerprinted).
    pub machine_env: BTreeMap<String, String>,
    pub run: String,
}

#[derive(Debug, Clone)]
// One per constraint per command run: the size difference costs nothing worth a Box.
#[allow(clippy::large_enum_variant)]
pub enum ProofState {
    /// A record matches the current fingerprint.
    Proved(ProofRecord),
    /// No record for the current fingerprint: never proved, or something changed since.
    Stale { fp: String },
    /// Cannot be proved as it stands (`existing`, S7).
    Unproven(String),
    /// `verify: human`: no samples, no proof.
    Human,
    /// The constraint file or its samples break the format rules.
    Invalid(Vec<String>),
}

pub fn read_record(dirs: &Dirs, proj: &Project, fp: &str) -> Option<ProofRecord> {
    let t = std::fs::read_to_string(dirs.proofs(proj).join(format!("{fp}.json"))).ok()?;
    serde_json::from_str(&t).ok()
}

pub const EXISTING_REASON: &str =
    "带 existing：现存违规让检查不打样例时就拦，样例的结果分不出是谁造成的，还会假通过（S7）";

/// Is the proof of `id` still valid? Recomputes the fingerprint from the files as they
/// are now and looks for a matching record. For `accept` and `status`.
pub fn status(root: &Path, dirs: &Dirs, id: &str) -> Result<ProofState, String> {
    let spec = match spec::load(root, id) {
        Ok(s) => s,
        Err(e) => return Ok(ProofState::Invalid(e)),
    };
    if spec.is_human() {
        return Ok(ProofState::Human);
    }
    if spec.existing.is_some() {
        return Ok(ProofState::Unproven(EXISTING_REASON.into()));
    }
    let proj = Project::locate(root)?;
    let cfg = AvConfig::load(dirs)?;
    let env = check_env(&cfg, &spec);
    let rt = runtime(&spec, &proj.root, &env);
    let fp = fingerprint(&proj.root, &spec, &rt)?;
    match read_record(dirs, &proj, &fp) {
        Some(r) if r.fp == fp && r.id == spec.id && r.fp_version == FP_VERSION => {
            Ok(ProofState::Proved(r))
        }
        _ => Ok(ProofState::Stale { fp }),
    }
}
