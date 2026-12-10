//! `av` on the standard sample `examples/multi-sample`, end to end. The sample's code and
//! constraints are fixed and the conclusion of each is known in advance, so a failure here
//! means `av` broke, not the sample. Each test runs with its own XDG directories, so nothing
//! cached on this machine counts.
//!
//! - `multi_sample_proves` guards constraint `regress/sample-prove`.
//! - `multi_sample_accepts` guards constraint `regress/sample-accept`.
//!
//! The `ui-test` and `e2e` constraints need devices; they are checked by a temporary
//! verification during acceptance when device code changed (see AGENTS.md).
//! Needs `node` (todo/open-count) and `ast-grep` (apple/core-no-force-unwrap) on PATH.

use std::path::{Path, PathBuf};
use std::process::Command;

/// The constraints a machine proves without devices.
const CHEAP: [&str; 3] = [
    "arch/logic-no-ui",
    "todo/open-count",
    "apple/core-no-force-unwrap",
];
/// The constraints that need devices: not proved here.
const DEVICES: [&str; 2] = ["todo/done-survives-restart", "todo/add-at-end"];

struct Out {
    code: i32,
    stdout: String,
    stderr: String,
}

impl Out {
    fn all(&self) -> String {
        format!("{}{}", self.stdout, self.stderr)
    }
}

fn sample_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../examples/multi-sample")
}

fn xdg(name: &str) -> PathBuf {
    let p = std::env::temp_dir().join(format!("av-sample-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&p);
    std::fs::create_dir_all(&p).unwrap();
    p
}

fn av(xdg: &Path, root: &Path, args: &[&str]) -> Out {
    let o = Command::new(env!("CARGO_BIN_EXE_av"))
        .env("XDG_CACHE_HOME", xdg.join("cache"))
        .env("XDG_STATE_HOME", xdg.join("state"))
        .env("XDG_CONFIG_HOME", xdg.join("config"))
        .env("XDG_DATA_HOME", xdg.join("data"))
        .arg("--root")
        .arg(root)
        .args(args)
        .output()
        .unwrap();
    Out {
        code: o.status.code().unwrap_or(-1),
        stdout: String::from_utf8_lossy(&o.stdout).to_string(),
        stderr: String::from_utf8_lossy(&o.stderr).to_string(),
    }
}

fn git(dir: &Path, args: &[&str]) -> String {
    let o = Command::new("git")
        .args([
            "-c",
            "user.name=t",
            "-c",
            "user.email=t@t",
            "-c",
            "commit.gpgsign=false",
            "-c",
            "core.hooksPath=/dev/null",
        ])
        .args(args)
        .current_dir(dir)
        .output()
        .unwrap();
    assert!(
        o.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&o.stderr)
    );
    String::from_utf8_lossy(&o.stdout).to_string()
}

#[test]
fn multi_sample_proves() {
    let x = xdg("prove");
    let root = sample_dir();
    for id in CHEAP {
        let o = av(&x, &root, &["prove", id]);
        assert_eq!(o.code, 0, "av prove {id}:\n{}", o.all());
    }
    let o = av(&x, &root, &["prove", "todo/done-strikethrough"]);
    assert_eq!(o.code, 2, "human is not proved: {}", o.all());

    // Status: the cheap ones valid, human is human, the device ones only unproven (exit 1 for them).
    let o = av(&x, &root, &["status", "--json"]);
    let v: serde_json::Value =
        serde_json::from_str(&o.stdout).unwrap_or_else(|e| panic!("{e}: {}", o.all()));
    assert_eq!(v["total"], 6, "{}", o.stdout);
    for c in v["constraints"].as_array().unwrap() {
        let id = c["id"].as_str().unwrap();
        let want = if CHEAP.contains(&id) {
            "valid"
        } else if DEVICES.contains(&id) {
            "unproven"
        } else {
            "human"
        };
        assert_eq!(c["proof"], want, "{id}: {c}");
    }
    assert_eq!(
        o.code,
        1,
        "only the unproven device constraints should fail status: {}",
        o.all()
    );
    let _ = std::fs::remove_dir_all(&x);
}

/// A copy of the sample in a fresh git repository, at the same path below the git top
/// (sample patches name files from the git top).
fn sample_copy(base: &Path) -> PathBuf {
    let src = sample_dir();
    let top = base.join("repo");
    let root = top.join("examples/multi-sample");
    std::fs::create_dir_all(&root).unwrap();
    // Only files git would see: build outputs stay behind.
    let files = git(
        &src,
        &[
            "ls-files",
            "--cached",
            "--others",
            "--exclude-standard",
            "-z",
            ".",
        ],
    );
    for rel in files.split('\0').filter(|s| !s.is_empty()) {
        let from = src.join(rel);
        if !from.is_file() {
            continue; // deleted in the working tree
        }
        let to = root.join(rel);
        std::fs::create_dir_all(to.parent().unwrap()).unwrap();
        std::fs::copy(&from, &to).unwrap();
    }
    git(&top, &["init", "-q"]);
    git(&top, &["add", "-A"]);
    git(&top, &["commit", "-q", "-m", "sample"]);
    root
}

#[test]
fn multi_sample_accepts() {
    let x = xdg("accept");
    let root = sample_copy(&x);

    // Untouched sample: the cheap checks all pass, nothing is picked, all reached.
    let o = av(&x, &root, &["accept", "start", "untouched"]);
    assert_eq!(o.code, 0, "start on the untouched sample:\n{}", o.all());
    let o = av(&x, &root, &["accept", "finish"]);
    assert_eq!(o.code, 0, "finish on the untouched sample:\n{}", o.all());

    // Count done items too: todo/open-count, and only it, is not reached.
    let f = root.join("web/todo.mjs");
    let code = std::fs::read_to_string(&f).unwrap();
    let broken = code.replace("items.filter((i) => !i.done).length", "items.length");
    assert_ne!(
        code, broken,
        "web/todo.mjs no longer has the line this test breaks"
    );
    std::fs::write(&f, broken).unwrap();
    let o = av(&x, &root, &["accept", "start", "count-broken"]);
    assert_eq!(o.code, 1, "start with the count broken:\n{}", o.all());
    let o = av(&x, &root, &["accept", "finish", "--json"]);
    assert_eq!(o.code, 1, "finish with the count broken:\n{}", o.all());
    let v: serde_json::Value =
        serde_json::from_str(&o.stdout).unwrap_or_else(|e| panic!("{e}: {}", o.all()));
    assert_eq!(v["status"], "not-met", "{v}");
    assert_eq!(not_reached(&v), ["todo/open-count"], "{v}");
    let _ = std::fs::remove_dir_all(&x);
}

/// Ids of the constraints the report marks as not reached.
fn not_reached(v: &serde_json::Value) -> Vec<String> {
    let mut out: Vec<String> = v["verdicts"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|c| c["level"] == "not-met")
        .map(|c| c["id"].as_str().unwrap().to_string())
        .collect();
    out.sort();
    out
}
