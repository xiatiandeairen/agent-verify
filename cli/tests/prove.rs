//! The constraint format and `av prove`: each rule and each proving step gets a case
//! that should pass and one that should fail.

use agent_verify::proof::{self, ProofState};
use agent_verify::xdg::Dirs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};

static N: AtomicUsize = AtomicUsize::new(0);

const ID: &str = "demo/no-foo";

/// Blocks (exit 1) when `foo` appears under src/, sorted so the output is stable.
const CHECK: &str = r#"#!/bin/sh
hits=$(grep -rn foo src | sort)
if [ -n "$hits" ]; then
  echo "$hits"
  echo "no-foo: src 里出现了 foo"
  exit 1
fi
echo "no-foo: ok"
"#;

const SPEC: &str = "when: src 下的任何文件\nexpect: 不出现 foo\nwhy: foo 是废弃的叫法\nverify: script\ncheck: sh .agents/verify/checks/no-foo.sh\nblock_exit: [1]\ncheck_files: [.agents/verify/checks/no-foo.sh]\n";

struct Repo {
    /// The git top.
    top: PathBuf,
    /// The project root (holds .agents/verify); equals `top` unless made with `in_subdir`.
    root: PathBuf,
    xdg: PathBuf,
}

fn new_file(path: &str, line: &str) -> String {
    format!("diff --git a/{path} b/{path}\nnew file mode 100644\n--- /dev/null\n+++ b/{path}\n@@ -0,0 +1 @@\n+{line}\n")
}

fn edit_a(from: &str, to: &str) -> String {
    format!("diff --git a/src/a.txt b/src/a.txt\n--- a/src/a.txt\n+++ b/src/a.txt\n@@ -1 +1 @@\n-{from}\n+{to}\n")
}

impl Repo {
    fn bare() -> Repo {
        let base = std::env::temp_dir().join(format!(
            "av-prove-{}-{}",
            std::process::id(),
            N.fetch_add(1, Ordering::SeqCst)
        ));
        let _ = std::fs::remove_dir_all(&base);
        let top = base.join("repo");
        let xdg = base.join("xdg");
        std::fs::create_dir_all(&top).unwrap();
        std::fs::create_dir_all(&xdg).unwrap();
        Repo {
            root: top.clone(),
            top,
            xdg,
        }
    }
    fn new() -> Repo {
        Self::in_subdir("")
    }
    /// A git repo whose project root is `sub` (empty for the top).
    fn in_subdir(sub: &str) -> Repo {
        let mut r = Repo::bare();
        if !sub.is_empty() {
            r.root = r.top.join(sub);
        }
        r.git(&["init", "-q"]);
        r.w("src/a.txt", "ok\n");
        r.w(".gitignore", "target/\n");
        r.commit();
        r
    }
    fn w(&self, rel: &str, text: &str) {
        let p = self.root.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    }
    fn rm(&self, rel: &str) {
        let _ = std::fs::remove_file(self.root.join(rel));
    }
    fn git(&self, args: &[&str]) {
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
            .current_dir(&self.top)
            .output()
            .unwrap();
        assert!(
            o.status.success(),
            "git {args:?}: {}",
            String::from_utf8_lossy(&o.stderr)
        );
    }
    fn commit(&self) {
        self.git(&["add", "-A"]);
        self.git(&["commit", "-q", "--allow-empty", "-m", "x"]);
    }
    fn v(&self, rel: &str, text: &str) {
        self.w(&format!(".agents/verify/{rel}"), text);
    }
    fn sample(&self, name: &str, text: &str) {
        self.v(&format!("constraints/{ID}/{name}.patch"), text);
    }
    /// The standard constraint with one sample per expectation.
    fn standard(&self) {
        self.v("checks/no-foo.sh", CHECK);
        self.v(&format!("constraints/{ID}.yaml"), SPEC);
        self.sample(
            "detect.block.new-file",
            &format!("expect-output: src/b.txt\n{}", new_file("src/b.txt", "foo")),
        );
        self.sample("detect.block.edit", &edit_a("ok", "foo"));
        self.sample("clean.pass.bar", &new_file("src/b.txt", "bar"));
        self.sample("scope.pass.outside-src", &new_file("docs/x.txt", "foo"));
    }
    fn spec(&self, text: &str) {
        self.v(&format!("constraints/{ID}.yaml"), text);
    }
    fn cmd(&self) -> Command {
        let mut c = Command::new(env!("CARGO_BIN_EXE_av"));
        c.current_dir(&self.root)
            .env("XDG_CACHE_HOME", self.xdg.join("cache"))
            .env("XDG_STATE_HOME", self.xdg.join("state"))
            .env("XDG_CONFIG_HOME", self.xdg.join("config"));
        c
    }
    fn prove_with(&self, id: &str, f: impl FnOnce(&mut Command)) -> (i32, String) {
        let mut c = self.cmd();
        c.arg("--root").arg(&self.root).arg("prove").arg(id);
        f(&mut c);
        let o = c.output().unwrap();
        let mut s = String::from_utf8_lossy(&o.stdout).to_string();
        s.push_str(&String::from_utf8_lossy(&o.stderr));
        (o.status.code().unwrap_or(-1), s)
    }
    fn prove(&self) -> (i32, String) {
        self.prove_with(ID, |_| {})
    }
    fn dirs(&self) -> Dirs {
        Dirs {
            cache: self.xdg.join("cache/agent-verify"),
            state: self.xdg.join("state/agent-verify"),
            config: self.xdg.join("config/agent-verify"),
        }
    }
    fn status(&self) -> ProofState {
        proof::status(&self.root, &self.dirs(), ID).unwrap()
    }
    fn files_under(&self, p: &Path) -> Vec<PathBuf> {
        walkdir_files(p)
    }
}

fn walkdir_files(p: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    if let Ok(rd) = std::fs::read_dir(p) {
        for e in rd.flatten() {
            let path = e.path();
            if path.is_dir() {
                out.extend(walkdir_files(&path));
            } else {
                out.push(path);
            }
        }
    }
    out
}

impl Drop for Repo {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(self.top.parent().unwrap());
    }
}

fn ok(code: i32, out: &str) {
    assert_eq!(code, 0, "{out}");
}

// ---------- the whole thing ----------

#[test]
fn standard_constraint_is_proved_and_recorded() {
    let r = Repo::new();
    r.standard();
    let (c, o) = r.prove();
    ok(c, &o);
    assert!(o.starts_with("demo/no-foo：证明完成｜detect 2/2，clean 1/1，scope 1/1｜稳定（连跑 3 轮一致）｜缺口 0"), "{o}");
    // Proof in the cache, by fingerprint; run record in state.
    let proofs = r.files_under(&r.xdg.join("cache/agent-verify"));
    assert!(
        proofs
            .iter()
            .any(|p| p.to_string_lossy().contains("/proofs/")
                && p.extension().is_some_and(|e| e == "json")),
        "{proofs:?}"
    );
    let runs = r.files_under(&r.xdg.join("state/agent-verify"));
    assert!(
        runs.iter().any(|p| p.to_string_lossy().contains("/runs/")
            && p.to_string_lossy().contains("prove-demo--no-foo")),
        "{runs:?}"
    );
    // Same input, same output.
    let (c2, o2) = r.prove();
    ok(c2, &o2);
    assert_eq!(o.lines().next(), o2.lines().next());
    // Project key: directory name plus 4 hex digits.
    let keys: Vec<String> = std::fs::read_dir(r.xdg.join("cache/agent-verify"))
        .unwrap()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().to_string())
        .collect();
    assert_eq!(keys.len(), 1);
    assert!(
        keys[0].starts_with("repo-") && keys[0].len() == "repo-".len() + 4,
        "{keys:?}"
    );
}

#[test]
fn json_output() {
    let r = Repo::new();
    r.standard();
    let o = r
        .cmd()
        .arg("--root")
        .arg(&r.root)
        .arg("--json")
        .arg("prove")
        .arg(ID)
        .output()
        .unwrap();
    let v: serde_json::Value = serde_json::from_slice(&o.stdout).unwrap();
    assert_eq!(v["status"], "proved");
    assert_eq!(v["stable"], true);
}

// ---------- format ----------

#[test]
fn format_missing_required_fields() {
    let r = Repo::new();
    r.standard();
    r.spec(
        "expect: e\ncheck: sh x\nblock_exit: [1]\ncheck_files: [.agents/verify/checks/no-foo.sh]\n",
    );
    let (c, o) = r.prove();
    assert_eq!(c, 3, "{o}");
    for f in ["缺 when", "缺 why", "缺 verify"] {
        assert!(o.contains(f), "{f}: {o}");
    }
    assert!(!o.contains("缺 expect"), "{o}");
}

#[test]
fn format_verify_value() {
    let r = Repo::new();
    r.standard();
    r.spec(&SPEC.replace("verify: script", "verify: unit"));
    let (c, o) = r.prove();
    assert_eq!(c, 3, "{o}");
    assert!(o.contains("verify 取值不对：unit"), "{o}");
    // Every listed value is accepted (pass case for the others is the standard proof).
    for v in ["lint", "test"] {
        r.spec(&SPEC.replace("verify: script", &format!("verify: {v}")));
        let (c, o) = r.prove();
        ok(c, &o);
    }
}

#[test]
fn format_verify_build_is_refused() {
    let r = Repo::new();
    r.standard();
    // Compile-time boundaries are verified as lint/script (declaration) or test (must not compile).
    r.spec(&SPEC.replace("verify: script", "verify: build"));
    let (c, o) = r.prove();
    assert_eq!(c, 3, "{o}");
    assert!(o.contains("verify 不再有 build"), "{o}");
    for alt in ["lint", "script", "test"] {
        assert!(o.contains(alt), "suggests {alt}: {o}");
    }
    // The values it points to are accepted.
    for v in ["lint", "script", "test"] {
        r.spec(&SPEC.replace("verify: script", &format!("verify: {v}")));
        let (c, o) = r.prove();
        ok(c, &o);
    }
}

#[test]
fn format_unknown_field() {
    let r = Repo::new();
    r.standard();
    r.spec(&format!("{SPEC}owner: 张三\n"));
    let (c, o) = r.prove();
    assert_eq!(c, 3, "{o}");
    assert!(o.contains("格式不对") && o.contains("owner"), "{o}");
    // gaps and existing are known fields.
    r.spec(&format!("{SPEC}gaps: [经过别名]\n"));
    let (c, o) = r.prove();
    ok(c, &o);
}

#[test]
fn format_human_without_check_fields_is_fine() {
    let r = Repo::new();
    r.spec("when: 窄屏列表\nexpect: 标题不截断\nwhy: 用户靠标题区分\nverify: human\n");
    let (c, o) = r.prove();
    assert_eq!(c, 2, "{o}");
    assert!(
        o.contains("未证明") && o.contains("verify: human 由人看"),
        "{o}"
    );
    assert!(matches!(r.status(), ProofState::Human));
}

#[test]
fn format_human_with_check_fields_or_samples() {
    let r = Repo::new();
    r.v("checks/no-foo.sh", CHECK);
    r.spec(&SPEC.replace("verify: script", "verify: human"));
    let (c, o) = r.prove();
    assert_eq!(c, 3, "{o}");
    assert!(
        o.contains("verify: human 不能有检查类字段：check、block_exit、check_files"),
        "{o}"
    );
    r.spec("when: w\nexpect: e\nwhy: y\nverify: human\nenv: {A: b}\n");
    let (_, o) = r.prove();
    assert!(o.contains("不能有检查类字段：env"), "{o}");
    r.spec("when: w\nexpect: e\nwhy: y\nverify: human\n");
    r.sample("detect.block.x", &new_file("src/b.txt", "foo"));
    let (c, o) = r.prove();
    assert_eq!(c, 3, "{o}");
    assert!(o.contains("verify: human 不能有样例"), "{o}");
}

#[test]
fn format_non_human_needs_check_fields() {
    let r = Repo::new();
    r.standard();
    r.spec("when: w\nexpect: e\nwhy: y\nverify: lint\n");
    let (c, o) = r.prove();
    assert_eq!(c, 3, "{o}");
    for f in ["缺 check（", "缺 block_exit", "缺 check_files"] {
        assert!(o.contains(f), "{f}: {o}");
    }
    r.spec(
        "when: w\nexpect: e\nwhy: y\nverify: lint\ncheck: sh x\nblock_exit: []\ncheck_files: []\n",
    );
    let (_, o) = r.prove();
    assert!(
        o.contains("block_exit 不能为空") && o.contains("check_files 不能为空"),
        "{o}"
    );
}

#[test]
fn format_block_exit_values() {
    let r = Repo::new();
    r.standard();
    r.spec(&SPEC.replace("block_exit: [1]", "block_exit: [0, 300]"));
    let (c, o) = r.prove();
    assert_eq!(c, 3, "{o}");
    assert!(
        o.contains("block_exit 不能含 0") && o.contains("block_exit 取值不对：300"),
        "{o}"
    );
    r.spec(&SPEC.replace("block_exit: [1]", "block_exit: [1, 255]"));
    let (c, o) = r.prove();
    ok(c, &o);
}

#[test]
fn format_check_files_must_exist_inside_project() {
    let r = Repo::new();
    r.standard();
    r.spec(&SPEC.replace(
        "check_files: [.agents/verify/checks/no-foo.sh]",
        "check_files: [.agents/verify/checks/gone.sh, /etc/hosts, ../x]",
    ));
    let (c, o) = r.prove();
    assert_eq!(c, 3, "{o}");
    assert!(
        o.contains("check_files 里的文件不存在：.agents/verify/checks/gone.sh"),
        "{o}"
    );
    assert!(
        o.contains("check_files 要写项目内的相对路径：/etc/hosts"),
        "{o}"
    );
    assert!(o.contains("check_files 要写项目内的相对路径：../x"), "{o}");
    // A directory is fine.
    r.spec(&SPEC.replace(
        "check_files: [.agents/verify/checks/no-foo.sh]",
        "check_files: [./.agents/verify/checks/]",
    ));
    let (c, o) = r.prove();
    ok(c, &o);
}

#[test]
fn format_env_names_and_values() {
    let r = Repo::new();
    r.standard();
    r.spec(&format!(
        "{SPEC}env: {{\"1BAD\": x, \"A-B\": y, NESTED: [1]}}\n"
    ));
    let (c, o) = r.prove();
    assert_eq!(c, 3, "{o}");
    assert!(
        o.contains("env 变量名不对：1BAD") && o.contains("env 变量名不对：A-B"),
        "{o}"
    );
    assert!(o.contains("env 的 NESTED 要写成一个值"), "{o}");
    r.spec(&format!("{SPEC}env: {{SNAPSHOT_RECORD: 0, _X: \"y\"}}\n"));
    let (c, o) = r.prove();
    ok(c, &o);
}

#[test]
fn format_sample_names() {
    let r = Repo::new();
    r.standard();
    r.sample("sneaky.block.x", &new_file("src/c.txt", "foo"));
    r.sample("detect.maybe.x", &new_file("src/c.txt", "foo"));
    r.sample("detect.block", &new_file("src/c.txt", "foo"));
    r.v(&format!("constraints/{ID}/notes.txt"), "x");
    r.v(&format!("constraints/{ID}/sub/detect.block.y.patch"), "x");
    let (c, o) = r.prove();
    assert_eq!(c, 3, "{o}");
    assert!(o.contains("维度取值不对：sneaky"), "{o}");
    assert!(o.contains("期望取值不对：maybe"), "{o}");
    assert!(
        o.contains("detect.block.patch：样例名写成 <维度>.<期望>.<说明>.patch"),
        "{o}"
    );
    assert!(o.contains("notes.txt：样例目录里只放 .patch 文件"), "{o}");
    assert!(o.contains("sub：样例目录里只放 .patch 文件"), "{o}");
    // Every dimension and a dotted description are accepted.
    for f in ["sneaky.block.x", "detect.maybe.x", "detect.block"] {
        r.rm(&format!(".agents/verify/constraints/{ID}/{f}.patch"));
    }
    r.rm(&format!(".agents/verify/constraints/{ID}/notes.txt"));
    std::fs::remove_dir_all(r.root.join(format!(".agents/verify/constraints/{ID}/sub"))).unwrap();
    r.sample("edge.pass.foo.in.docs", &new_file("docs/y.txt", "foo"));
    r.sample("bypass.block.upper.dir", &new_file("src/deep/z.txt", "foo"));
    let (c, o) = r.prove();
    ok(c, &o);
    assert!(o.contains("edge 1/1，bypass 1/1"), "{o}");
}

#[test]
fn format_expect_output_needs_text() {
    let r = Repo::new();
    r.standard();
    r.sample(
        "detect.block.empty-frag",
        &format!("expect-output:\n{}", new_file("src/c.txt", "foo")),
    );
    let (c, o) = r.prove();
    assert_eq!(c, 3, "{o}");
    assert!(o.contains("expect-output: 后面要写片段"), "{o}");
}

#[test]
fn format_ui_test_proves_detect_and_clean_only() {
    let r = Repo::new();
    r.standard();
    r.rm(&format!(
        ".agents/verify/constraints/{ID}/scope.pass.outside-src.patch"
    ));
    r.spec(&SPEC.replace("verify: script", "verify: ui-test"));
    let (c, o) = r.prove();
    ok(c, &o);
    assert!(
        o.contains("证明完成（部分证明：只证明 detect、clean）"),
        "{o}"
    );
    r.sample("scope.pass.outside-src", &new_file("docs/x.txt", "foo"));
    r.spec(&SPEC.replace("verify: script", "verify: e2e"));
    let (c, o) = r.prove();
    assert_eq!(c, 3, "{o}");
    assert!(
        o.contains("verify: e2e 只证明 detect、clean 两维，不收 scope"),
        "{o}"
    );
}

#[test]
fn format_constraint_name() {
    let r = Repo::new();
    r.standard();
    let (c, o) = r.prove_with("no-foo", |_| {});
    assert_eq!(c, 3, "{o}");
    assert!(o.contains("约束名写成 <领域>/<名字>"), "{o}");
    let (c, o) = r.prove_with("demo/missing", |_| {});
    assert_eq!(c, 3, "{o}");
    assert!(o.contains("找不到约束 demo/missing"), "{o}");
    // The file path works too.
    let (c, o) = r.prove_with(".agents/verify/constraints/demo/no-foo.yaml", |_| {});
    ok(c, &o);
}

// ---------- proving steps ----------

#[test]
fn baseline_must_pass() {
    let r = Repo::new();
    r.standard();
    r.w("src/a.txt", "foo\n"); // already violating, uncommitted
    let (c, o) = r.prove();
    assert_eq!(c, 1, "{o}");
    assert!(
        o.contains("没通过｜基线（不打样例）不是过：实际 拦（退出码 1）"),
        "{o}"
    );
    assert!(o.contains("> src/a.txt:1:foo"), "{o}");
    assert!(matches!(r.status(), ProofState::Stale { .. }));
}

#[test]
fn existing_is_not_proved() {
    let r = Repo::new();
    r.standard();
    r.spec(&format!("{SPEC}existing: src/a.txt 的开头有 1 处 foo\n"));
    let (c, o) = r.prove();
    assert_eq!(c, 2, "{o}");
    assert!(
        o.contains("demo/no-foo：未证明") && o.contains("带 existing"),
        "{o}"
    );
    assert!(
        r.files_under(&r.xdg.join("cache")).is_empty(),
        "nothing ran"
    );
    assert!(matches!(r.status(), ProofState::Unproven(_)));
}

#[test]
fn block_exit_splits_pass_block_error() {
    let r = Repo::new();
    r.standard();
    // Exit 3 means "block" here; 2 is a broken check. block_exit lists 1 and 3, so a
    // code between two listed ones is still an error: membership, not a range.
    let check = CHECK.replace("exit 1", "exit 3") + "";
    let check = check.replacen(
        "hits=",
        "[ -f src/broken.txt ] && { echo \"no-foo: 配置坏了\"; exit 2; }\nhits=",
        1,
    );
    r.v("checks/no-foo.sh", &check);
    r.spec(&SPEC.replace("block_exit: [1]", "block_exit: [1, 3]"));
    let (c, o) = r.prove();
    ok(c, &o);
    r.sample("detect.block.broken", &new_file("src/broken.txt", "x"));
    let (c, o) = r.prove();
    assert_eq!(c, 1, "{o}");
    assert!(
        o.contains("detect.block.broken  期望 拦  实际 检查出错（退出码 2，不在 block_exit 里）"),
        "{o}"
    );
    assert!(o.contains("> no-foo: 配置坏了"), "{o}");
    assert!(o.contains("稳定：未测（第 1 轮已有不符）"), "{o}");
}

#[test]
fn block_needs_constraint_name_and_fragments() {
    let r = Repo::new();
    r.standard();
    // Fragment present: proved (standard set has `expect-output: src/b.txt`).
    let (c, o) = r.prove();
    ok(c, &o);
    // Fragment missing from the output.
    r.sample(
        "detect.block.wrong-frag",
        &format!(
            "expect-output: src/b.txt\nexpect-output: 没有这句\n{}",
            new_file("src/b.txt", "foo")
        ),
    );
    let (c, o) = r.prove();
    assert_eq!(c, 1, "{o}");
    assert!(
        o.contains("detect.block.wrong-frag  期望 拦  实际 拦（退出码 1），但输出里没有：没有这句"),
        "{o}"
    );
    r.rm(&format!(
        ".agents/verify/constraints/{ID}/detect.block.wrong-frag.patch"
    ));
    // Blocks for another reason: the output never names the constraint.
    r.v("checks/no-foo.sh", &CHECK.replace("no-foo: src", "src"));
    let (c, o) = r.prove();
    assert_eq!(c, 1, "{o}");
    assert!(o.contains("但输出里没有：no-foo"), "{o}");
}

#[test]
fn gap_samples_are_only_reported() {
    let r = Repo::new();
    r.standard();
    // Not blocked: reported, not a failure.
    r.sample("bypass.gap.uppercase", &new_file("src/c.txt", "FOO"));
    let (c, o) = r.prove();
    ok(c, &o);
    assert!(o.contains("缺口 1"), "{o}");
    assert!(o.contains("bypass.gap.uppercase  实际 过"), "{o}");
    assert!(!o.contains("缺口已补上"), "{o}");
    // Blocked now: still not a failure, with a hint that the gap is closed.
    r.v(
        "checks/no-foo.sh",
        &CHECK.replace("grep -rn foo", "grep -rni foo"),
    );
    let (c, o) = r.prove();
    ok(c, &o);
    assert!(o.contains("缺口 1，已补上 1"), "{o}");
    assert!(
        o.contains("bypass.gap.uppercase  实际 拦（退出码 1）：缺口已补上"),
        "{o}"
    );
}

#[test]
fn samples_touching_check_files_are_rejected() {
    let r = Repo::new();
    r.standard();
    // A config outside check_files that the tool would read: accepted.
    r.sample(
        "bypass.block.other-config",
        &format!("{}{}", new_file("src/.foo-ignore", "foo"), ""),
    );
    let (c, o) = r.prove();
    ok(c, &o);
    // Editing the check itself: rejected before anything runs.
    r.sample(
        "bypass.block.edit-check",
        "diff --git a/.agents/verify/checks/no-foo.sh b/.agents/verify/checks/no-foo.sh\n--- a/.agents/verify/checks/no-foo.sh\n+++ b/.agents/verify/checks/no-foo.sh\n@@ -1,2 +1,3 @@\n #!/bin/sh\n+exit 0\n hits=$(grep -rn foo src | sort)\n",
    );
    let (c, o) = r.prove();
    assert_eq!(c, 3, "{o}");
    assert!(o.contains("bypass.block.edit-check：样例改了 check_files 里的文件（.agents/verify/checks/no-foo.sh），拒收"), "{o}");
}

#[test]
fn rounds_must_agree() {
    let r = Repo::new();
    r.standard();
    let counter = r.xdg.join("counter");
    // Flips between pass and block from one round to the next when src/flaky.txt exists.
    let check = CHECK.replacen(
        "hits=",
        "if [ -f src/flaky.txt ]; then n=$(cat \"$CNT\" 2>/dev/null || echo 0); echo $((n+1)) > \"$CNT\"; if [ $((n % 2)) = 1 ]; then echo \"no-foo: flaky\"; exit 1; fi; fi\nhits=",
        1,
    );
    r.v("checks/no-foo.sh", &check);
    r.spec(&format!("{SPEC}env: {{CNT: \"{}\"}}\n", counter.display()));
    let (c, o) = r.prove();
    ok(c, &o);
    r.sample("clean.pass.flaky", &new_file("src/flaky.txt", "x"));
    let (c, o) = r.prove();
    assert_eq!(c, 1, "{o}");
    assert!(o.contains("不稳定（1 个样例各轮不一致）"), "{o}");
    assert!(
        o.contains("clean.pass.flaky  第 1 轮 过；第 2 轮 拦（退出码 1）；第 3 轮 过"),
        "{o}"
    );
}

#[test]
fn fingerprint_invalidates_proof() {
    let r = Repo::new();
    r.standard();
    let (c, o) = r.prove();
    ok(c, &o);
    let proved = |r: &Repo| matches!(r.status(), ProofState::Proved(_));
    assert!(proved(&r));
    // Things outside the fingerprint keep the proof.
    r.spec(&SPEC.replace("why: foo 是废弃的叫法", "why: 换个说法"));
    assert!(proved(&r), "why is not fingerprinted");
    r.w("src/other.txt", "unrelated\n");
    assert!(proved(&r), "code under check is not fingerprinted");
    r.spec(SPEC);

    type Step = Box<dyn Fn(&Repo)>;
    let changes: Vec<(&str, Step, Step)> = vec![
        (
            "when",
            Box::new(|r| r.spec(&SPEC.replace("when: src", "when: src 和 lib"))),
            Box::new(|r| r.spec(SPEC)),
        ),
        (
            "expect",
            Box::new(|r| r.spec(&SPEC.replace("expect: 不出现 foo", "expect: 不出现 foo 和 bar"))),
            Box::new(|r| r.spec(SPEC)),
        ),
        (
            "check",
            Box::new(|r| r.spec(&SPEC.replace("check: sh ", "check: /bin/sh "))),
            Box::new(|r| r.spec(SPEC)),
        ),
        (
            "block_exit",
            Box::new(|r| r.spec(&SPEC.replace("[1]", "[1, 4]"))),
            Box::new(|r| r.spec(SPEC)),
        ),
        (
            "env",
            Box::new(|r| r.spec(&format!("{SPEC}env: {{A: b}}\n"))),
            Box::new(|r| r.spec(SPEC)),
        ),
        (
            "check_files content",
            Box::new(|r| r.v("checks/no-foo.sh", &format!("{CHECK}# weaker\n"))),
            Box::new(|r| r.v("checks/no-foo.sh", CHECK)),
        ),
        (
            "sample edited",
            Box::new(|r| r.sample("clean.pass.bar", &new_file("src/b.txt", "baz"))),
            Box::new(|r| r.sample("clean.pass.bar", &new_file("src/b.txt", "bar"))),
        ),
        (
            "sample added",
            Box::new(|r| r.sample("clean.pass.qux", &new_file("src/q.txt", "qux"))),
            Box::new(|r| {
                r.rm(&format!(
                    ".agents/verify/constraints/{ID}/clean.pass.qux.patch"
                ))
            }),
        ),
    ];
    for (what, change, undo) in &changes {
        change(&r);
        assert!(
            matches!(r.status(), ProofState::Stale { .. }),
            "{what} should invalidate"
        );
        undo(&r);
        assert!(proved(&r), "{what} restored should match again");
    }
    // A record whose content does not match its fingerprint does not count.
    let ProofState::Proved(rec) = r.status() else {
        panic!()
    };
    let pfile = r
        .dirs()
        .cache
        .join(
            std::fs::read_dir(r.dirs().cache)
                .unwrap()
                .next()
                .unwrap()
                .unwrap()
                .file_name(),
        )
        .join("proofs")
        .join(format!("{}.json", rec.fp));
    let forged = std::fs::read_to_string(&pfile)
        .unwrap()
        .replace("\"id\": \"demo/no-foo\"", "\"id\": \"demo/other\"");
    std::fs::write(&pfile, forged).unwrap();
    assert!(matches!(r.status(), ProofState::Stale { .. }));
    // existing turns a proved constraint into unproven.
    r.spec(&format!("{SPEC}existing: 一处\n"));
    assert!(matches!(r.status(), ProofState::Unproven(_)));
}

#[test]
fn check_env_is_cleared() {
    let r = Repo::new();
    r.standard();
    // A variable that would switch the check off.
    r.v(
        "checks/no-foo.sh",
        &CHECK.replacen(
            "hits=",
            "[ \"$SKIP_NO_FOO\" = 1 ] && { echo skipped; exit 0; }\nhits=",
            1,
        ),
    );
    // Set in av's environment but not declared: the check never sees it.
    let (c, o) = r.prove_with(ID, |c| {
        c.env("SKIP_NO_FOO", "1");
    });
    ok(c, &o);
    // Declared in env: passed through, and the block samples stop blocking.
    r.spec(&format!("{SPEC}env: {{SKIP_NO_FOO: \"1\"}}\n"));
    let (c, o) = r.prove();
    assert_eq!(c, 1, "{o}");
    assert!(o.contains("detect.block.edit  期望 拦  实际 过"), "{o}");
}

#[test]
fn machine_env_comes_from_av_config() {
    let r = Repo::new();
    r.standard();
    r.v(
        "checks/no-foo.sh",
        &CHECK.replacen(
            "hits=",
            "[ -n \"$TOOL_HOME\" ] || { echo \"no tool\"; exit 2; }\nhits=",
            1,
        ),
    );
    // Not in the default machine list: baseline is a broken check.
    let (c, o) = r.prove_with(ID, |c| {
        c.env("TOOL_HOME", "/opt/tool");
    });
    assert_eq!(c, 1, "{o}");
    assert!(
        o.contains("基线（不打样例）不是过：实际 检查出错（退出码 2"),
        "{o}"
    );
    // Listed in av's XDG config: value taken from the environment.
    let cfg = r.xdg.join("config/agent-verify/config.yaml");
    std::fs::create_dir_all(cfg.parent().unwrap()).unwrap();
    std::fs::write(&cfg, "machine_env: [PATH, HOME, TOOL_HOME]\n").unwrap();
    let (c, o) = r.prove_with(ID, |c| {
        c.env("TOOL_HOME", "/opt/tool");
    });
    ok(c, &o);
    // A broken config is reported, nothing runs.
    std::fs::write(&cfg, "machine_envs: [PATH]\n").unwrap();
    let (c, o) = r.prove();
    assert_eq!(c, 3, "{o}");
    assert!(o.contains("config.yaml：格式不对"), "{o}");
}

#[test]
fn copy_is_head_plus_working_tree() {
    let r = Repo::new();
    // Nothing of .agents/verify is committed, and src/a.txt has an uncommitted edit
    // that a sample patches against.
    r.standard();
    r.w("src/a.txt", "fine\n");
    r.rm(&format!(
        ".agents/verify/constraints/{ID}/detect.block.edit.patch"
    ));
    r.sample("detect.block.edit-uncommitted", &edit_a("fine", "foo"));
    let (c, o) = r.prove();
    ok(c, &o);
    // The work tree is left alone.
    assert_eq!(
        std::fs::read_to_string(r.root.join("src/a.txt")).unwrap(),
        "fine\n"
    );
    // A sample written against the committed text no longer applies.
    r.sample("detect.block.edit-committed", &edit_a("ok", "foo"));
    let (c, o) = r.prove();
    assert_eq!(c, 1, "{o}");
    assert!(
        o.contains("detect.block.edit-committed  期望 拦  实际 补丁打不上"),
        "{o}"
    );
}

/// Everything of the work tree a user could lose: HEAD, the index, the unstaged diff,
/// and every untracked file with its content (ignored files left out).
fn work_tree_state(r: &Repo) -> String {
    let run = |args: &[&str]| {
        let o = Command::new("git")
            .args(args)
            .current_dir(&r.top)
            .output()
            .unwrap();
        assert!(o.status.success(), "git {args:?}");
        String::from_utf8_lossy(&o.stdout).to_string()
    };
    let mut s = run(&["rev-parse", "HEAD"]);
    s.push_str(&run(&["diff", "--cached", "--binary"]));
    s.push_str(&run(&["diff", "--binary"]));
    for f in run(&["ls-files", "--others", "--exclude-standard"]).lines() {
        s.push_str(f);
        s.push_str(&std::fs::read_to_string(r.top.join(f)).unwrap());
    }
    s
}

#[test]
fn prove_leaves_the_work_tree_as_it_was() {
    let r = Repo::new();
    r.w("README", "v1\n");
    r.commit();
    // The user's own state: an unstaged edit, a staged new file, an untracked file;
    // .agents/verify is untracked too.
    r.w("README", "v2\n");
    r.w("docs/staged.txt", "s\n");
    r.git(&["add", "docs/staged.txt"]);
    r.w("notes.txt", "mine\n");
    r.standard();
    let before = work_tree_state(&r);
    assert!(before.contains("notes.txt") && before.contains("docs/staged.txt"));
    let (c, o) = r.prove();
    ok(c, &o);
    assert_eq!(work_tree_state(&r), before, "prove changed the work tree");
    // A failing proof leaves it alone too.
    r.sample("detect.block.misses", &new_file("src/c.txt", "bar"));
    let before = work_tree_state(&r);
    let (c, o) = r.prove();
    assert_eq!(c, 1, "{o}");
    assert_eq!(
        work_tree_state(&r),
        before,
        "a failed prove changed the work tree"
    );
}

#[test]
fn copy_is_reset_between_samples_but_keeps_build_dirs() {
    let r = Repo::new();
    r.standard();
    // The check leaves an untracked file behind and a build artefact in target/.
    let check = CHECK.replacen(
        "hits=",
        "[ -f src/left.txt ] && { echo \"no-foo: leftover\"; exit 1; }\necho x > src/left.txt\nmkdir -p target && echo x >> target/build.log\nhits=",
        1,
    );
    r.v("checks/no-foo.sh", &check);
    let (c, o) = r.prove();
    ok(c, &o);
    let logs: Vec<PathBuf> = r
        .files_under(&r.xdg.join("cache"))
        .into_iter()
        .filter(|p| p.ends_with("target/build.log"))
        .collect();
    assert_eq!(logs.len(), 1, "build dir kept in the copy");
    let lines = std::fs::read_to_string(&logs[0]).unwrap().lines().count();
    assert!(lines >= 15, "target/ survives every reset: {lines}");
    // Without the reset, the leftover would block every sample after the first.
    let r2 = Repo::new();
    r2.standard();
    r2.v("checks/no-foo.sh", &check);
    r2.w("src/left.txt", "x\n");
    let (c, o) = r2.prove();
    assert_eq!(
        c, 1,
        "a leftover in the source itself is part of the baseline: {o}"
    );
}

#[test]
fn project_in_a_subdirectory() {
    let r = Repo::in_subdir("apps/web");
    r.standard();
    r.w("src/a.txt", "ok\n");
    r.commit();
    // Samples carry repo-relative paths, as `git diff` writes them.
    r.rm(&format!(
        ".agents/verify/constraints/{ID}/detect.block.edit.patch"
    ));
    for f in [
        "detect.block.new-file",
        "clean.pass.bar",
        "scope.pass.outside-src",
    ] {
        r.rm(&format!(".agents/verify/constraints/{ID}/{f}.patch"));
    }
    r.sample(
        "detect.block.new-file",
        &new_file("apps/web/src/b.txt", "foo"),
    );
    r.sample("clean.pass.bar", &new_file("apps/web/src/b.txt", "bar"));
    r.sample(
        "scope.pass.outside-project",
        &new_file("src/elsewhere.txt", "foo"),
    );
    let (c, o) = r.prove();
    ok(c, &o);
    let keys: Vec<String> = std::fs::read_dir(r.xdg.join("cache/agent-verify"))
        .unwrap()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().to_string())
        .collect();
    assert!(keys[0].starts_with("web-"), "{keys:?}");
    // check_files guarded at their repo-relative path.
    r.sample(
        "bypass.block.edit-check",
        "diff --git a/apps/web/.agents/verify/checks/no-foo.sh b/apps/web/.agents/verify/checks/no-foo.sh\n--- a/apps/web/.agents/verify/checks/no-foo.sh\n+++ b/apps/web/.agents/verify/checks/no-foo.sh\n@@ -1 +1,2 @@\n #!/bin/sh\n+exit 0\n",
    );
    let (c, o) = r.prove();
    assert_eq!(c, 3, "{o}");
    assert!(o.contains("拒收"), "{o}");
}

#[test]
fn one_proof_per_project_at_a_time() {
    let r = Repo::new();
    r.standard();
    let key = agent_verify::xdg::Project::locate(&r.root).unwrap().key;
    let dir = r.dirs().cache.join(key);
    std::fs::create_dir_all(&dir).unwrap();
    let held = std::fs::File::create(dir.join("prove.lock")).unwrap();
    held.lock().unwrap();
    let mut c = r.cmd();
    c.arg("--root").arg(&r.root).arg("prove").arg(ID);
    c.stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped());
    let mut child = c.spawn().unwrap();
    std::thread::sleep(std::time::Duration::from_millis(800));
    assert!(
        child.try_wait().unwrap().is_none(),
        "waits while another proof holds the lock"
    );
    held.unlock().unwrap();
    let o = child.wait_with_output().unwrap();
    let err = String::from_utf8_lossy(&o.stderr);
    assert_eq!(o.status.code(), Some(0), "{err}");
    assert!(err.contains("同一项目有另一个证明在跑"), "{err}");
}

/// The fingerprint is a format contract: changing its inputs or encoding invalidates
/// every proof, so it needs a new FP_VERSION. This pins the current one.
#[test]
fn fingerprint_is_pinned() {
    let r = Repo::new();
    r.standard();
    let spec = agent_verify::spec::load(&r.root, ID).unwrap();
    let rt = proof::Runtime {
        os: "macos".into(),
        arch: "aarch64".into(),
        tool: "sh".into(),
        tool_version: "v1".into(),
    };
    let fp = proof::fingerprint(&r.root, &spec, &rt).unwrap();
    assert_eq!(
        fp,
        "b98a7a5b0e3312c1f2eeb7e8634aafe56b05dacb06ccdd0f226c7d1bd38a8064"
    );
    // Surrounding whitespace is not part of the input: block scalars (trailing newline)
    // pin to the same value.
    r.spec(
        &SPEC
            .replace("when: src 下的任何文件\n", "when: |\n  src 下的任何文件\n")
            .replace("expect: 不出现 foo\n", "expect: |\n  不出现 foo\n")
            .replace(
                "check: sh .agents/verify/checks/no-foo.sh\n",
                "check: |\n  sh .agents/verify/checks/no-foo.sh\n",
            ),
    );
    let spec = agent_verify::spec::load(&r.root, ID).unwrap();
    assert!(spec.expect.ends_with('\n'), "{:?}", spec.expect);
    assert_eq!(proof::fingerprint(&r.root, &spec, &rt).unwrap(), fp);
}

#[test]
fn not_a_git_repo() {
    let r = Repo::bare();
    r.standard();
    let (c, o) = r.prove();
    assert_eq!(c, 3, "{o}");
    assert!(o.contains("不在 git 仓库里"), "{o}");
}

#[test]
fn needs_a_block_and_a_pass_sample() {
    let r = Repo::new();
    r.standard();
    for f in ["clean.pass.bar", "scope.pass.outside-src"] {
        r.rm(&format!(".agents/verify/constraints/{ID}/{f}.patch"));
    }
    let (c, o) = r.prove();
    assert_eq!(c, 3, "{o}");
    assert!(o.contains("样例不够"), "{o}");
}

#[test]
fn relative_root_proves_like_absolute() {
    let r = Repo::new();
    r.standard();
    r.commit();
    let parent = r.root.parent().unwrap();
    let name = r.root.file_name().unwrap();
    let o = r
        .cmd()
        .current_dir(parent)
        .arg("--root")
        .arg(name)
        .arg("prove")
        .arg(ID)
        .output()
        .unwrap();
    let out = format!(
        "{}{}",
        String::from_utf8_lossy(&o.stdout),
        String::from_utf8_lossy(&o.stderr)
    );
    ok(o.status.code().unwrap_or(-1), &out);
}

#[test]
fn waiting_for_the_lock_names_who_holds_it() {
    let r = Repo::new();
    r.standard();
    let (c, o) = r.prove();
    ok(c, &o);
    let lock_path = std::fs::read_dir(r.xdg.join("cache/agent-verify"))
        .unwrap()
        .flatten()
        .map(|e| e.path().join("prove.lock"))
        .find(|p| p.exists())
        .expect("prove.lock");
    let holder = std::fs::read_to_string(&lock_path).unwrap();
    assert!(holder.starts_with(&format!("{ID}，")), "{holder}");
    // Hold the lock as another proof would; the next prove waits and says for whom.
    std::fs::write(&lock_path, "demo/slow，2026-01-01T00:00:00Z 开始，进程 1").unwrap();
    let f = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(&lock_path)
        .unwrap();
    f.lock().unwrap();
    let mut c = r.cmd();
    c.arg("--root").arg(&r.root).arg("prove").arg(ID);
    c.stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped());
    let child = c.spawn().unwrap();
    std::thread::sleep(std::time::Duration::from_millis(1500));
    f.unlock().unwrap();
    let o = child.wait_with_output().unwrap();
    let err = String::from_utf8_lossy(&o.stderr);
    assert!(
        err.contains("另一个证明在跑（demo/slow，2026-01-01T00:00:00Z 开始，进程 1）"),
        "{err}"
    );
    assert_eq!(o.status.code(), Some(0), "{err}");
}
