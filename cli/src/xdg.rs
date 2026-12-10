//! Where av keeps what it computes (P3): XDG directories, the project key,
//! av's own machine config, and plain git calls.

use serde::Deserialize;
use sha1::{Digest, Sha1};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// av's base directories, each already ending in `agent-verify`.
#[derive(Debug, Clone)]
pub struct Dirs {
    pub cache: PathBuf,
    pub state: PathBuf,
    pub config: PathBuf,
}

fn xdg(var: &str, fallback: &str) -> PathBuf {
    match std::env::var_os(var).map(PathBuf::from) {
        Some(p) if p.is_absolute() => p,
        _ => {
            let home = std::env::var_os("HOME")
                .map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from("/"));
            home.join(fallback)
        }
    }
}

impl Dirs {
    pub fn from_env() -> Dirs {
        Dirs {
            cache: xdg("XDG_CACHE_HOME", ".cache").join("agent-verify"),
            state: xdg("XDG_STATE_HOME", ".local/state").join("agent-verify"),
            config: xdg("XDG_CONFIG_HOME", ".config").join("agent-verify"),
        }
    }
    /// `~/.cache/agent-verify/<项目>/`: proofs, the long-lived copy and the lock.
    pub fn project_cache(&self, p: &Project) -> PathBuf {
        self.cache.join(&p.key)
    }
    pub fn proofs(&self, p: &Project) -> PathBuf {
        self.project_cache(p).join("proofs")
    }
    pub fn runs(&self, p: &Project) -> PathBuf {
        self.state.join(&p.key).join("runs")
    }
}

/// `$XDG_DATA_HOME/agent-verify`: what the user keeps (approved evidence).
pub fn data_home() -> PathBuf {
    xdg("XDG_DATA_HOME", ".local/share").join("agent-verify")
}

/// `~/.local/share/agent-verify/<项目>/approved/`: evidence the user approved, one
/// directory per constraint.
pub fn approved(data: &Path, p: &Project) -> PathBuf {
    data.join(&p.key).join("approved")
}

/// Machine-level settings for av itself (`$XDG_CONFIG_HOME/agent-verify/config.yaml`).
/// Each field, when present, replaces the default list.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AvConfig {
    /// Variables passed to every check, values from the current environment:
    /// tool-chain locations and the like.
    #[serde(default = "default_machine_env")]
    pub machine_env: Vec<String>,
    /// `git clean -e` patterns kept between samples (build directories).
    #[serde(default = "default_keep")]
    pub keep: Vec<String>,
}

fn default_machine_env() -> Vec<String> {
    [
        "PATH",
        "HOME",
        "USER",
        "TMPDIR",
        "CARGO_HOME",
        "RUSTUP_HOME",
        "DEVELOPER_DIR",
        "JAVA_HOME",
        "ANDROID_HOME",
    ]
    .map(String::from)
    .to_vec()
}

fn default_keep() -> Vec<String> {
    [
        "target/",
        "node_modules/",
        ".build/",
        "build/",
        "DerivedData/",
        ".gradle/",
    ]
    .map(String::from)
    .to_vec()
}

impl Default for AvConfig {
    fn default() -> Self {
        AvConfig {
            machine_env: default_machine_env(),
            keep: default_keep(),
        }
    }
}

impl AvConfig {
    pub fn load(dirs: &Dirs) -> Result<AvConfig, String> {
        let p = dirs.config.join("config.yaml");
        if !p.exists() {
            return Ok(AvConfig::default());
        }
        let t = std::fs::read_to_string(&p).map_err(|e| format!("{}：读不了：{e}", p.display()))?;
        serde_yaml::from_str(&t).map_err(|e| format!("{}：格式不对：{e}", p.display()))
    }
    /// The machine-level variables that are set right now, with their values.
    pub fn machine_values(&self) -> BTreeMap<String, String> {
        self.machine_env
            .iter()
            .filter_map(|k| std::env::var(k).ok().map(|v| (k.clone(), v)))
            .collect()
    }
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
    /// repository gets the same key, so they share proofs.
    pub key: String,
}

impl Project {
    pub fn locate(root: &Path) -> Result<Project, String> {
        let root = root
            .canonicalize()
            .map_err(|e| format!("{}：{e}", root.display()))?;
        let top = git(&root, &["rev-parse", "--show-toplevel"])
            .map_err(|_| format!("{} 不在 git 仓库里：证明要从 HEAD 造副本", root.display()))?;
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

/// RFC 3339 time with milliseconds, for records.
pub fn now() -> String {
    humantime::format_rfc3339_millis(std::time::SystemTime::now()).to_string()
}
