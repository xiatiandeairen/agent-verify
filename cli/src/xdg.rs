//! Where av keeps its records (XDG state), the project key, and plain git calls.

use sha1::{Digest, Sha1};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// `<XDG_STATE_HOME or ~/.local/state>/agent-verify`.
pub fn state_home() -> PathBuf {
    let base = match std::env::var_os("XDG_STATE_HOME").map(PathBuf::from) {
        Some(p) if p.is_absolute() => p,
        _ => std::env::var_os("HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("/"))
            .join(".local/state"),
    };
    base.join("agent-verify")
}

/// `<state>/<项目>/runs/`: one directory per execution.
pub fn runs_dir(p: &Project) -> PathBuf {
    state_home().join(&p.key).join("runs")
}

/// The project the dataset belongs to.
#[derive(Debug, Clone)]
pub struct Project {
    /// The directory holding `.agents/verify/`.
    pub root: PathBuf,
    /// The git work tree it sits in.
    pub top: PathBuf,
    /// `root` relative to `top`, `/`-separated, empty at the top.
    pub prefix: String,
    /// `<目录名>-<4 位短哈希>`: sha1(remote + prefix), or without a remote
    /// sha1(absolute git common dir + prefix). Either way every worktree of one
    /// repository gets the same key, so they share one run sequence.
    pub key: String,
    /// How to call av for this project again, printed in front of every next step: `av`, plus
    /// `--root` when the current directory would not lead to it. Run ids repeat across projects,
    /// so a command without it could record into another one.
    pub av: String,
    /// The av that was called, without `--root`.
    pub bin: String,
}

impl Project {
    /// The batch script takes av from PATH; one called by path is named to it.
    pub fn with_av(&self) -> String {
        if self.bin == "av" {
            String::new()
        } else {
            format!(" --av {}", crate::edit::word_for_shell(&self.bin))
        }
    }

    pub fn locate(root: &Path) -> Result<Project, String> {
        let root = root
            .canonicalize()
            .map_err(|e| format!("{}：{e}", root.display()))?;
        let top = git(&root, &["rev-parse", "--show-toplevel"]).map_err(|_| {
            format!(
                "{} 不在 git 仓库里：av 用 git 认项目和代码版本",
                root.display()
            )
        })?;
        let top = PathBuf::from(top.trim())
            .canonicalize()
            .map_err(|e| e.to_string())?;
        let prefix = root
            .strip_prefix(&top)
            .map(|p| p.to_string_lossy().replace('\\', "/"))
            .unwrap_or_default();
        let remote = git(&root, &["remote", "get-url", "origin"])
            .ok()
            .or_else(|| {
                let first = git(&root, &["remote"])
                    .ok()?
                    .lines()
                    .next()?
                    .trim()
                    .to_string();
                git(&root, &["remote", "get-url", &first]).ok()
            });
        // The directory every worktree of the repository shares (`.git` of the main checkout).
        let common = git(
            &root,
            &["rev-parse", "--path-format=absolute", "--git-common-dir"],
        )
        .map_err(|e| format!("{}：找不到 git 目录：{e}", root.display()))?;
        let common = PathBuf::from(common.trim());
        let common = common.canonicalize().unwrap_or(common);
        let seed = match &remote {
            Some(r) => format!("{}{}", r.trim(), prefix),
            None => format!("{}{}", common.to_string_lossy(), prefix),
        };
        let hash: String = Sha1::digest(seed.as_bytes())
            .iter()
            .take(2)
            .map(|b| format!("{b:02x}"))
            .collect();
        // Name after the main checkout, so every worktree gets the same key.
        let name = if !prefix.is_empty() {
            prefix.rsplit('/').next().unwrap_or(&prefix).to_string()
        } else {
            Some(&common)
                .filter(|d| d.file_name().is_some_and(|n| n == ".git"))
                .and_then(|d| {
                    d.parent()
                        .and_then(|p| p.file_name())
                        .map(|n| n.to_string_lossy().to_string())
                })
                .unwrap_or_else(|| {
                    top.file_name()
                        .map(|n| n.to_string_lossy().to_string())
                        .unwrap_or_default()
                })
        };
        Ok(Project {
            key: format!("{name}-{hash}"),
            root,
            top,
            prefix,
            av: "av".into(),
            bin: "av".into(),
        })
    }
    /// A path relative to the project root, as seen from the git top.
    pub fn from_top(&self, rel: &str) -> String {
        if self.prefix.is_empty() {
            rel.to_string()
        } else {
            format!("{}/{}", self.prefix, rel)
        }
    }
}

/// git with the caller's `GIT_*` variables removed, so a hook environment cannot
/// point it at another repository.
pub fn git_cmd(dir: &Path) -> Command {
    let mut c = Command::new("git");
    c.current_dir(dir).stdin(Stdio::null());
    for (k, _) in std::env::vars_os() {
        if k.to_string_lossy().starts_with("GIT_") {
            c.env_remove(k);
        }
    }
    c.args([
        "-c",
        "user.name=av",
        "-c",
        "user.email=av@localhost",
        "-c",
        "commit.gpgsign=false",
        "-c",
        "core.hooksPath=/dev/null",
        "-c",
        "core.autocrlf=false",
    ]);
    c
}

pub fn git_bytes(dir: &Path, args: &[&str]) -> Result<Vec<u8>, String> {
    let o = git_cmd(dir)
        .args(args)
        .output()
        .map_err(|e| format!("git 跑不起来：{e}"))?;
    if o.status.success() {
        Ok(o.stdout)
    } else {
        Err(format!(
            "git {} 失败：{}",
            args.join(" "),
            String::from_utf8_lossy(&o.stderr).trim()
        ))
    }
}

pub fn git(dir: &Path, args: &[&str]) -> Result<String, String> {
    git_bytes(dir, args).map(|b| String::from_utf8_lossy(&b).to_string())
}

/// Local RFC 3339 time with milliseconds, for records.
pub fn now() -> String {
    chrono::Local::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, false)
}

/// The code version: short HEAD plus whether the work tree has uncommitted or untracked changes.
pub fn code_version(top: &Path) -> (String, bool) {
    let hash = git(top, &["rev-parse", "--short", "HEAD"])
        .map(|h| h.trim().to_string())
        .unwrap_or_else(|_| "（无提交）".into());
    let dirty = git(top, &["status", "--porcelain"])
        .map(|s| !s.trim().is_empty())
        .unwrap_or(false);
    (hash, dirty)
}
