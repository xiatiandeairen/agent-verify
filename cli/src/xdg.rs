//! Where av keeps its records (XDG state), the project key, and plain git calls.

use crate::lang::{say, Lang};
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
    /// The git work tree it sits in; None when git knows nothing about it.
    pub top: Option<PathBuf>,
    /// `root` relative to `top`, `/`-separated, empty at the top.
    pub prefix: String,
    /// `<目录名>-<4 位短哈希>`: sha1(remote + prefix), or without a remote
    /// sha1(absolute git common dir + prefix). Either way every worktree of one
    /// repository gets the same key, so they share one run sequence. Without git,
    /// sha1(absolute root).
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
        // Looked up on disk, not concluded from a failing git: the key would change with it, and
        // the records already there would seem gone.
        if !root.ancestors().any(|d| d.join(".git").exists()) {
            let name = root.file_name().unwrap_or_default().to_string_lossy();
            return Ok(Project {
                key: format!("{name}-{}", short_hash(&root.to_string_lossy())),
                root,
                top: None,
                prefix: String::new(),
                av: "av".into(),
                bin: "av".into(),
            });
        }
        let top = git(&root, &["rev-parse", "--show-toplevel"])
            .map_err(|e| format!("{} 在 git 仓库里，但 git 用不了：{e}", root.display()))?;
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
        let hash = short_hash(&seed);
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
            top: Some(top),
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

fn short_hash(seed: &str) -> String {
    Sha1::digest(seed.as_bytes())
        .iter()
        .take(2)
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// Why nothing can be said about a project's code version or constraint changes.
pub fn no_git(lang: Lang) -> &'static str {
    lang.pick("不在 git 仓库里", "not in a git repository")
}

/// git run in `dir`, never in the directory av happens to be called from, and with the caller's
/// `GIT_*` variables removed, so a hook environment cannot point it at another repository.
pub fn git(dir: &Path, args: &[&str]) -> Result<String, String> {
    git_in(Lang::Zh, dir, args)
}

/// [`git`], with a failure put in words for the reader of `lang`.
pub fn git_in(lang: Lang, dir: &Path, args: &[&str]) -> Result<String, String> {
    let mut c = Command::new("git");
    c.current_dir(dir).stdin(Stdio::null()).args(args);
    for (k, _) in std::env::vars_os() {
        if k.to_string_lossy().starts_with("GIT_") {
            c.env_remove(k);
        }
    }
    let o = c
        .output()
        .map_err(|e| say!(lang, "git 跑不起来：{e}", "git does not run: {e}"))?;
    if o.status.success() {
        Ok(String::from_utf8_lossy(&o.stdout).to_string())
    } else {
        Err(say!(
            lang,
            "git {} 失败：{}",
            "git {} failed: {}",
            args.join(" "),
            String::from_utf8_lossy(&o.stderr).trim()
        ))
    }
}

/// Local RFC 3339 time with milliseconds, for records.
pub fn now() -> String {
    chrono::Local::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, false)
}
