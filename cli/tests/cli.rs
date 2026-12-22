//! `av` end to end on temporary git repositories, each with its own `XDG_STATE_HOME`.
//! Every command and every validation constraint has a case that passes and one that is refused.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};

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

/// A temporary project: a git repository with `.agents/verify/constraints/`.
struct Proj {
    base: PathBuf,
    root: PathBuf,
}

static N: AtomicUsize = AtomicUsize::new(0);

fn git(dir: &Path, args: &[&str]) {
    let mut c = Command::new("git");
    for (k, _) in std::env::vars_os() {
        if k.to_string_lossy().starts_with("GIT_") {
            c.env_remove(k);
        }
    }
    let o = c
        .current_dir(dir)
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
        .output()
        .unwrap();
    assert!(
        o.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&o.stderr)
    );
}

const CONSTRAINT: &str =
    "constraint: 列表按添加顺序显示\nwhy: 用户要按时间找\ntype: ui-test\ncommand: sh check.sh\n";

impl Proj {
    /// A repository on `branch` with constraints `a/one` and `a/two` committed.
    fn on(branch: &str) -> Proj {
        let base = std::env::temp_dir().join(format!(
            "av-cli-{}-{}",
            std::process::id(),
            N.fetch_add(1, Ordering::SeqCst)
        ));
        let _ = std::fs::remove_dir_all(&base);
        let root = base.join("repo");
        std::fs::create_dir_all(root.join(".agents/verify/constraints")).unwrap();
        std::fs::create_dir_all(base.join("state")).unwrap();
        let p = Proj { base, root };
        git(&p.root, &["init", "-q", "-b", branch]);
        p.constraint("a/one", CONSTRAINT);
        p.constraint("a/two", CONSTRAINT);
        p.write("README.md", "x\n");
        git(&p.root, &["add", "-A"]);
        git(&p.root, &["commit", "-q", "-m", "init"]);
        p
    }
    fn new() -> Proj {
        Proj::on("main")
    }
    fn write(&self, rel: &str, text: &str) {
        let p = self.root.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    }
    fn constraint(&self, id: &str, yaml: &str) {
        self.write(
            &format!(".agents/verify/constraints/{id}/constraint.yaml"),
            yaml,
        );
    }
    fn remove_constraint(&self, id: &str) {
        std::fs::remove_dir_all(self.root.join(".agents/verify/constraints").join(id)).unwrap();
    }
    /// A file outside the repository, for evidence.
    fn outside(&self, name: &str, text: &str) -> PathBuf {
        let p = self.base.join("ev").join(name);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(&p, text).unwrap();
        p
    }
    fn av(&self, args: &[&str]) -> Out {
        let o = Command::new(env!("CARGO_BIN_EXE_av"))
            .env("XDG_STATE_HOME", self.base.join("state"))
            .arg("--root")
            .arg(&self.root)
            .args(args)
            .output()
            .unwrap();
        Out {
            code: o.status.code().unwrap_or(-1),
            stdout: String::from_utf8_lossy(&o.stdout).to_string(),
            stderr: String::from_utf8_lossy(&o.stderr).to_string(),
        }
    }
    fn start(&self) -> String {
        let o = self.av(&["start"]);
        assert_eq!(o.code, 0, "{}", o.all());
        id_of(&o.stdout)
    }
    /// The run directory of `id`.
    fn run_dir(&self, id: &str) -> PathBuf {
        let projects = self.base.join("state/agent-verify");
        let key = std::fs::read_dir(&projects)
            .unwrap()
            .next()
            .unwrap()
            .unwrap()
            .path();
        key.join("runs").join(id)
    }
    fn ok(&self, args: &[&str]) -> Out {
        let o = self.av(args);
        assert_eq!(o.code, 0, "{args:?}: {}", o.all());
        o
    }
    fn refused(&self, args: &[&str]) -> Out {
        let o = self.av(args);
        assert_eq!(o.code, 3, "{args:?} should be refused: {}", o.all());
        o
    }
}

impl Drop for Proj {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.base);
    }
}

fn id_of(stdout: &str) -> String {
    let first = stdout.lines().next().unwrap();
    first
        .strip_prefix("执行 ")
        .and_then(|s| s.split('｜').next())
        .unwrap_or_else(|| panic!("no id in {first}"))
        .to_string()
}

// ---------- start ----------

#[test]
fn start_lists_constraints_sorted_with_their_fields() {
    let p = Proj::new();
    p.constraint(
        "0/first",
        "constraint: r\nwhy: w\ntype: human\nsetup: 截四端的图\nskip_when: 没碰界面\ngaps: [不看动画]\nexisting: 原有 3 处\n",
    );
    let o = p.ok(&["start"]);
    let first = o.stdout.lines().next().unwrap();
    let id = id_of(&o.stdout);
    assert!(
        id.len() == 7 && id.as_bytes()[4] == b'-' && id.ends_with("-01"),
        "{id}"
    );
    assert!(first.contains("｜代码 "), "{first}");
    assert!(first.ends_with("｜3 条约束"), "{first}");
    let a = o.stdout.find("0/first（human）").unwrap();
    let b = o.stdout.find("a/one（ui-test）").unwrap();
    let c = o.stdout.find("a/two（ui-test）").unwrap();
    assert!(a < b && b < c, "{}", o.stdout);
    assert!(o.stdout.contains("  setup: 截四端的图"), "{}", o.stdout);
    assert!(o.stdout.contains("  skip_when: 没碰界面"), "{}", o.stdout);
    assert!(o.stdout.contains("  command: sh check.sh"), "{}", o.stdout);
    assert!(!o.stdout.contains("existing"), "{}", o.stdout);
    let run: serde_json::Value =
        serde_json::from_slice(&std::fs::read(p.run_dir(&id).join("run.json")).unwrap()).unwrap();
    assert_eq!(run["constraints"].as_array().unwrap().len(), 3);
    assert_eq!(run["code"]["dirty"], true, "{run}");
    assert!(run["started"].is_string());
}

#[test]
fn start_shows_a_clean_tree_without_the_dirty_mark() {
    let p = Proj::new();
    let o = p.ok(&["start"]);
    assert!(!o.stdout.contains("未提交改动"), "{}", o.stdout);
    p.write("new.txt", "x");
    let o = p.ok(&["start"]);
    assert!(o.stdout.lines().next().unwrap().contains("+ 未提交改动"));
    assert!(id_of(&o.stdout).ends_with("-02"));
}

#[test]
fn u4_start_refuses_a_constraint_without_type_and_creates_nothing() {
    let p = Proj::new();
    p.constraint("a/bad", "constraint: r\nwhy: w\n");
    let o = p.refused(&["start"]);
    assert!(
        o.stderr.contains("a/bad/constraint.yaml：缺 type"),
        "{}",
        o.stderr
    );
    assert!(!p.base.join("state/agent-verify").exists());
}

#[test]
fn start_accepts_a_spec_review_constraint_without_command() {
    let p = Proj::new();
    p.constraint(
        "arch/scope",
        "constraint: r\nwhy: w\ntype: spec-review\nskip_when: 没碰 src/ui/\n",
    );
    let o = p.ok(&["start"]);
    assert!(
        o.stdout.contains("arch/scope（spec-review）"),
        "{}",
        o.stdout
    );
}

#[test]
fn start_reports_every_format_error() {
    let p = Proj::new();
    p.constraint("a/unknown", &format!("{CONSTRAINT}owner: me\n"));
    p.constraint("a/kind", "constraint: r\nwhy: w\ntype: smoke\ngaps: x\n");
    p.constraint("a/empty", "constraint: r\nwhy: ''\ntype: ui-test\n");
    p.constraint("a/old", "constraint: r\nwhy: w\ntype: lint\n");
    p.write(".agents/verify/constraints/a/nofile/check.sh", "true\n");
    p.write(".agents/verify/constraints/a/stray.yaml", CONSTRAINT);
    p.write(".agents/verify/constraints/top.yaml", CONSTRAINT);
    let o = p.refused(&["start"]);
    for want in [
        "a/unknown/constraint.yaml：未知字段 owner",
        "a/kind/constraint.yaml：type 是 smoke",
        "a/kind/constraint.yaml：gaps 要是字符串列表",
        "a/empty/constraint.yaml：why 是空的",
        "a/old/constraint.yaml：type 是 lint",
        "a/nofile：缺 constraint.yaml",
        "a/stray.yaml：不该有文件",
        "constraints/top.yaml：不该有文件",
    ] {
        assert!(o.stderr.contains(want), "missing {want}: {}", o.stderr);
    }
    assert!(o.stderr.contains("（8 处）"), "{}", o.stderr);
}

#[test]
fn concurrent_starts_get_distinct_ids() {
    let p = Proj::new();
    let kids: Vec<_> = (0..8)
        .map(|_| {
            Command::new(env!("CARGO_BIN_EXE_av"))
                .env("XDG_STATE_HOME", p.base.join("state"))
                .arg("--root")
                .arg(&p.root)
                .arg("start")
                .stdout(std::process::Stdio::piped())
                .spawn()
                .unwrap()
        })
        .collect();
    let mut ids: Vec<String> = kids
        .into_iter()
        .map(|k| {
            let o = k.wait_with_output().unwrap();
            assert!(o.status.success());
            id_of(&String::from_utf8_lossy(&o.stdout))
        })
        .collect();
    ids.sort();
    ids.dedup();
    assert_eq!(ids.len(), 8, "{ids:?}");
}

#[test]
fn no_dataset_is_refused() {
    let p = Proj::new();
    std::fs::remove_dir_all(p.root.join(".agents")).unwrap();
    p.refused(&["start"]);
}

// ---------- record ----------

#[test]
fn record_pass_appends_to_the_log() {
    let p = Proj::new();
    let id = p.start();
    let o = p.ok(&["record", &id, "a/one", "--pass"]);
    assert_eq!(o.stdout.trim(), "已登记 过：a/one");
    let log = std::fs::read_to_string(p.run_dir(&id).join("log.jsonl")).unwrap();
    let line: serde_json::Value = serde_json::from_str(log.lines().next().unwrap()).unwrap();
    assert_eq!(line["kind"], "result");
    assert_eq!(line["outcome"], "pass");
    assert!(line["at"].is_string());
}

#[test]
fn record_refuses_an_unknown_run() {
    let p = Proj::new();
    p.start();
    let o = p.refused(&["record", "0101-99", "a/one", "--pass"]);
    assert!(o.stderr.contains("没有执行 0101-99"), "{}", o.stderr);
    p.refused(&["record", "../x", "a/one", "--pass"]);
}

#[test]
fn record_refuses_an_ended_run() {
    let p = Proj::new();
    let id = p.start();
    p.ok(&["record", &id, "a/one", "a/two", "--pass"]);
    p.ok(&["review", &id, "可信", "看过"]);
    p.ok(&["end", &id]);
    let o = p.refused(&["record", &id, "a/one", "--pass"]);
    assert!(o.stderr.contains("已经结束"), "{}", o.stderr);
    p.refused(&["review", &id, "可信", "再看"]);
    p.refused(&["end", &id]);
}

#[test]
fn record_needs_exactly_one_result() {
    let p = Proj::new();
    let id = p.start();
    let o = p.refused(&["record", &id, "a/one"]);
    assert!(o.stderr.contains("正好一个"), "{}", o.stderr);
    p.refused(&["record", &id, "a/one", "--pass", "--skip", "理由"]);
    p.refused(&["record", &id, "a/one", "--pass", "--temp", "x"]);
    p.ok(&["record", &id, "a/one", "--skip", "理由"]);
}

#[test]
fn u3_skip_needs_a_reason() {
    let p = Proj::new();
    let id = p.start();
    p.refused(&["record", &id, "a/one", "--skip"]);
    let o = p.refused(&["record", &id, "a/one", "--skip", "  "]);
    assert!(o.stderr.contains("跳过的理由是空的"), "{}", o.stderr);
    assert!(!p.run_dir(&id).join("log.jsonl").exists());
    p.ok(&["record", &id, "a/one", "--skip", "没碰界面"]);
}

#[test]
fn skip_many_constraints_with_one_reason() {
    let p = Proj::new();
    p.constraint("b/three", CONSTRAINT);
    let id = p.start();
    let o = p.ok(&[
        "record",
        &id,
        "a/one",
        "a/two",
        "b/three",
        "--skip",
        "只改了文档",
    ]);
    assert!(o.stdout.contains("a/one、a/two、b/three"), "{}", o.stdout);
    p.ok(&["review", &id, "可信", "看过"]);
    let o = p.ok(&["end", &id]);
    assert!(o.stdout.contains("跳过 3"), "{}", o.stdout);
    for r in ["a/one", "a/two", "b/three"] {
        assert!(
            o.stdout.contains(&format!("  {r}：只改了文档")),
            "{}",
            o.stdout
        );
    }
}

#[test]
fn look_needs_advice() {
    let p = Proj::new();
    let id = p.start();
    let o = p.refused(&["record", &id, "a/one", "--look"]);
    assert!(o.stderr.contains("--advice"), "{}", o.stderr);
    p.refused(&["record", &id, "a/one", "--look", "--advice", ""]);
    p.refused(&["record", &id, "a/one", "--pass", "--advice", "x"]);
    p.ok(&[
        "record",
        &id,
        "a/one",
        "--look",
        "--advice",
        "看截图里的对齐",
    ]);
}

#[test]
fn error_needs_a_note() {
    let p = Proj::new();
    let id = p.start();
    let o = p.refused(&["record", &id, "a/one", "--error", ""]);
    assert!(o.stderr.contains("跑不了的说明是空的"), "{}", o.stderr);
    p.ok(&["record", &id, "a/one", "--error", "模拟器借不到"]);
}

#[test]
fn record_refuses_a_constraint_that_does_not_exist() {
    let p = Proj::new();
    let id = p.start();
    let o = p.refused(&["record", &id, "a/one", "a/nope", "--pass"]);
    assert!(o.stderr.contains("没有这些约束：a/nope"), "{}", o.stderr);
    p.refused(&["record", &id, "--pass"]);
    p.ok(&["record", &id, "a/one", "--pass"]);
}

#[test]
fn evidence_must_exist_and_is_copied() {
    let p = Proj::new();
    let id = p.start();
    let missing = p.base.join("nope.png");
    let o = p.refused(&[
        "record",
        &id,
        "a/one",
        "--pass",
        "--evidence",
        missing.to_str().unwrap(),
    ]);
    assert!(o.stderr.contains("证据不存在"), "{}", o.stderr);
    let a = p.outside("shot.png", "one");
    let b = p.base.join("other").join("shot.png");
    std::fs::create_dir_all(b.parent().unwrap()).unwrap();
    std::fs::write(&b, "two").unwrap();
    p.ok(&[
        "record",
        &id,
        "a/one",
        "--pass",
        "--evidence",
        a.to_str().unwrap(),
        "--evidence",
        b.to_str().unwrap(),
    ]);
    let ev = p.run_dir(&id).join("evidence");
    assert_eq!(std::fs::read_to_string(ev.join("shot.png")).unwrap(), "one");
    assert_eq!(
        std::fs::read_to_string(ev.join("2-shot.png")).unwrap(),
        "two"
    );
}

#[test]
fn temp_with_evidence() {
    let p = Proj::new();
    let id = p.start();
    p.refused(&["record", &id, "--temp", ""]);
    p.refused(&["record", &id, "a/one", "--temp", "x"]);
    let log = p.outside("logs/run.log", "ok");
    let dir = log.parent().unwrap();
    p.ok(&[
        "record",
        &id,
        "--temp",
        "旧数据升级后能打开",
        "--evidence",
        dir.to_str().unwrap(),
    ]);
    p.ok(&["record", &id, "a/one", "a/two", "--pass"]);
    p.ok(&["review", &id, "可信", "看过"]);
    let o = p.ok(&["end", &id, "--html"]);
    assert!(o.stdout.contains("｜临时测试 1｜"), "{}", o.stdout);
    let page = std::fs::read_to_string(p.run_dir(&id).join("report.html")).unwrap();
    assert!(page.contains("旧数据升级后能打开"), "{page}");
    assert!(
        page.contains("logs/run.log</summary><pre>ok</pre>"),
        "{page}"
    );
    let copied = p.run_dir(&id).join("evidence/logs");
    assert_eq!(
        std::fs::read_to_string(copied.join("run.log")).unwrap(),
        "ok"
    );
}

#[test]
fn change_checks_only_the_shape_of_the_constraint_id() {
    let p = Proj::new();
    let id = p.start();
    let o = p.refused(&["record", &id, "--change", "gone", "删了"]);
    assert!(o.stderr.contains("<领域>/<名字>"), "{}", o.stderr);
    p.refused(&["record", &id, "--change", "a/b/c", "删了"]);
    p.refused(&["record", &id, "--change", "a/gone", ""]);
    p.ok(&["record", &id, "--change", "a/gone", "需求取消了"]);
}

// ---------- review ----------

#[test]
fn review_needs_text() {
    let p = Proj::new();
    let id = p.start();
    let o = p.refused(&["review", &id, "可信", " "]);
    assert!(o.stderr.contains("审视说明是空的"), "{}", o.stderr);
    p.refused(&["review", "0101-99", "可信", "看过"]);
    let missing = p.base.join("nope.md");
    p.refused(&[
        "review",
        &id,
        "可信",
        "看过",
        "--evidence",
        missing.to_str().unwrap(),
    ]);
    let ev = p.outside("review.md", "notes");
    p.ok(&["review", &id, "不可信", "先写的"]);
    p.ok(&[
        "review",
        &id,
        "可信",
        "改动和约束对得上",
        "--evidence",
        ev.to_str().unwrap(),
    ]);
    p.ok(&["record", &id, "a/one", "a/two", "--pass"]);
    let o = p.ok(&["end", &id]);
    assert!(
        o.stdout.contains("审视（可信）：改动和约束对得上"),
        "{}",
        o.stdout
    );
    assert!(!o.stdout.contains("先写的"), "{}", o.stdout);
}

// ---------- end ----------

#[test]
fn end_writes_the_report_and_marks_the_run_ended() {
    let p = Proj::new();
    let id = p.start();
    p.ok(&["record", &id, "a/one", "a/two", "--pass"]);
    p.ok(&["review", &id, "可信", "看过"]);
    let o = p.ok(&["end", &id]);
    let head = o.stdout.lines().next().unwrap();
    assert_eq!(
        head,
        "可信｜要你决定 0｜过 2 跳过 0 跑不了 0｜临时测试 0｜约束改动 0"
    );
    assert!(!o.stdout.contains("\n要你决定\n"), "{}", o.stdout);
    let dir = p.run_dir(&id);
    assert_eq!(
        std::fs::read_to_string(dir.join("report.txt"))
            .unwrap()
            .trim_end(),
        o.stdout.trim_end()
    );
    assert!(!dir.join("report.html").exists());
    let run: serde_json::Value =
        serde_json::from_slice(&std::fs::read(dir.join("run.json")).unwrap()).unwrap();
    assert!(run["ended"]["at"].is_string(), "{run}");
}

#[test]
fn u1_end_lists_unrecorded_constraints() {
    let p = Proj::new();
    let id = p.start();
    p.ok(&["record", &id, "a/one", "--pass"]);
    p.ok(&["review", &id, "可信", "看过"]);
    let o = p.refused(&["end", &id]);
    assert!(o.stderr.contains("还有 1 条约束没登记"), "{}", o.stderr);
    assert!(o.stderr.contains("  a/two"), "{}", o.stderr);
    assert!(!p.run_dir(&id).join("report.txt").exists());
}

#[test]
fn end_requires_constraints_added_after_start() {
    let p = Proj::new();
    let id = p.start();
    p.ok(&["record", &id, "a/one", "a/two", "--pass"]);
    p.ok(&["review", &id, "可信", "看过"]);
    p.constraint("a/three", CONSTRAINT);
    let o = p.refused(&["end", &id]);
    assert!(o.stderr.contains("  a/three"), "{}", o.stderr);
}

#[test]
fn u2_end_needs_a_review() {
    let p = Proj::new();
    let id = p.start();
    p.ok(&["record", &id, "a/one", "a/two", "--pass"]);
    let o = p.refused(&["end", &id]);
    assert!(o.stderr.contains("还没有审视结论"), "{}", o.stderr);
    p.ok(&["review", &id, "可信", "看过"]);
    p.ok(&["end", &id]);
}

#[test]
fn end_refuses_format_errors() {
    let p = Proj::new();
    let id = p.start();
    p.ok(&["record", &id, "a/one", "a/two", "--pass"]);
    p.ok(&["review", &id, "可信", "看过"]);
    p.constraint("a/two", "constraint: r\nwhy: w\ntype: test\nextra: 1\n");
    let o = p.refused(&["end", &id]);
    assert!(o.stderr.contains("未知字段 extra"), "{}", o.stderr);
    p.constraint("a/two", CONSTRAINT);
    p.ok(&["end", &id]);
}

#[test]
fn u5_last_result_wins_and_repeats_are_listed() {
    let p = Proj::new();
    let id = p.start();
    p.ok(&["record", &id, "a/one", "--error", "环境没起来"]);
    p.ok(&["record", &id, "a/one", "--pass"]);
    p.ok(&["record", &id, "a/two", "--pass"]);
    p.ok(&["review", &id, "可信", "看过"]);
    let o = p.ok(&["end", &id, "--html"]);
    assert!(
        o.stdout.contains("｜过 2 跳过 0 跑不了 0｜"),
        "{}",
        o.stdout
    );
    let page = std::fs::read_to_string(p.run_dir(&id).join("report.html")).unwrap();
    assert_eq!(page.matches("中途登记 2 次").count(), 1, "{page}");
    assert!(!page.contains("中途登记 1 次"), "{page}");
}

#[test]
fn look_and_error_exit_2_and_ask_you() {
    let p = Proj::new();
    let id = p.start();
    let shot = p.outside("ui.png", "png");
    p.ok(&[
        "record",
        &id,
        "a/one",
        "--look",
        "--advice",
        "按钮颜色和设计稿不同，确认是否接受",
        "--evidence",
        shot.to_str().unwrap(),
    ]);
    p.ok(&[
        "record",
        &id,
        "a/two",
        "--error",
        "检查脚本引用了已删的文件",
    ]);
    p.ok(&["review", &id, "可信", "看过"]);
    let o = p.av(&["end", &id]);
    assert_eq!(o.code, 2, "{}", o.all());
    assert!(o.stdout.contains("｜要你决定 2｜"), "{}", o.stdout);
    assert!(o
        .stdout
        .contains("  a/one 要你看：按钮颜色和设计稿不同，确认是否接受（证据 1 份）"));
    assert!(o
        .stdout
        .contains("  a/two 跑不了：检查脚本引用了已删的文件"));
    assert!(
        o.stdout.contains("｜过 0 跳过 0 跑不了 1｜"),
        "{}",
        o.stdout
    );
}

#[test]
fn u6_constraint_changes_against_the_default_branch() {
    let p = Proj::new();
    p.constraint("b/keep", CONSTRAINT);
    git(&p.root, &["add", "-A"]);
    git(&p.root, &["commit", "-q", "-m", "more"]);
    git(&p.root, &["checkout", "-q", "-b", "work"]);
    // Committed on the branch, uncommitted and untracked changes all count.
    p.constraint("a/one", &format!("{CONSTRAINT}skip_when: 没碰列表\n"));
    p.write(".agents/verify/constraints/a/one/check.sh", "true\n");
    p.write(
        ".agents/verify/constraints/a/one/samples/detect.block.x.patch",
        "x\n",
    );
    p.write(
        ".agents/verify/constraints/a/one/samples/clean.pass.y.patch",
        "y\n",
    );
    git(&p.root, &["add", "-A"]);
    git(&p.root, &["commit", "-q", "-m", "edit"]);
    p.remove_constraint("a/two");
    p.constraint("c/new", CONSTRAINT);
    let id = p.start();
    p.ok(&["record", &id, "a/one", "b/keep", "c/new", "--pass"]);
    p.ok(&["record", &id, "--change", "a/two", "需求取消，约束删掉"]);
    p.ok(&["record", &id, "--change", "b/keep", "只是确认过"]);
    p.ok(&["review", &id, "可信", "看过"]);
    let o = p.ok(&["end", &id]);
    let s = &o.stdout;
    assert!(s.contains("约束改动（相对 main@"), "{s}");
    assert!(
        s.contains("  a/one 更新 check.sh、constraint.yaml、samples/（2 个）：（无）"),
        "{s}"
    );
    assert!(s.contains("  a/two 删除：需求取消，约束删掉"), "{s}");
    assert!(s.contains("  c/new 新增：（无）"), "{s}");
    assert!(s.contains("  b/keep 文件没有改动：只是确认过"), "{s}");
}

#[test]
fn constraint_changes_without_a_default_branch() {
    let p = Proj::on("trunk");
    let id = p.start();
    p.ok(&["record", &id, "a/one", "a/two", "--pass"]);
    p.ok(&["review", &id, "可信", "看过"]);
    let o = p.ok(&["end", &id]);
    assert!(
        o.stdout.contains("约束改动：取不到默认分支"),
        "{}",
        o.stdout
    );
}

#[test]
fn u9_html_is_written_and_its_path_printed_last() {
    let p = Proj::new();
    let id = p.start();
    let shot = p.outside("ui.png", "png");
    p.ok(&[
        "record",
        &id,
        "a/one",
        "a/two",
        "--pass",
        "--evidence",
        shot.to_str().unwrap(),
    ]);
    p.ok(&["review", &id, "可信", "<看过>"]);
    let o = p.ok(&["end", &id, "--html"]);
    let last = o.stdout.trim_end().lines().last().unwrap();
    let html = p.run_dir(&id).join("report.html");
    assert_eq!(last, html.to_string_lossy());
    let page = std::fs::read_to_string(&html).unwrap();
    assert!(page.contains("&lt;看过&gt;"), "{page}");
    assert!(
        page.contains("<img alt=\"ui.png\" src=\"data:image/png;base64,cG5n\">"),
        "{page}"
    );
}

#[test]
fn u11_constraints_deleted_after_start_are_not_required() {
    let p = Proj::new();
    let id = p.start();
    p.ok(&["record", &id, "a/one", "--pass"]);
    p.remove_constraint("a/two");
    p.ok(&["review", &id, "可信", "看过"]);
    let o = p.ok(&["end", &id]);
    assert!(
        o.stdout.contains("｜过 1 跳过 0 跑不了 0｜"),
        "{}",
        o.stdout
    );
    assert!(o.stdout.contains("  a/two 删除：（无）"), "{}", o.stdout);
}

#[test]
fn help_describes_exit_codes() {
    let p = Proj::new();
    for cmd in [
        vec!["--help"],
        vec!["start", "--help"],
        vec!["record", "--help"],
        vec!["review", "--help"],
        vec!["end", "--help"],
    ] {
        let o = p.ok(&cmd);
        assert!(o.stdout.contains("退出码"), "{cmd:?}: {}", o.stdout);
    }
}

// ---------- review verdict, report first line, html sections ----------

#[test]
fn a5_1_review_takes_one_of_three_verdicts_and_a_text() {
    let p = Proj::new();
    let id = p.start();
    for v in ["可信", "部分可信", "不可信"] {
        let o = p.ok(&["review", &id, v, "重跑了两条，结果一致"]);
        assert!(o.stdout.contains(v), "{}", o.stdout);
    }
    let log = std::fs::read_to_string(p.run_dir(&id).join("log.jsonl")).unwrap();
    let last: serde_json::Value = serde_json::from_str(log.lines().last().unwrap()).unwrap();
    assert_eq!(last["kind"], "review");
    assert_eq!(last["verdict"], "不可信");
    assert_eq!(last["text"], "重跑了两条，结果一致");
    let before = log.lines().count();

    let o = p.refused(&["review", &id]);
    assert!(o.stderr.contains("可信、部分可信、不可信"), "{}", o.stderr);
    let o = p.refused(&["review", &id, "还行", "看过"]);
    assert!(
        o.stderr.contains("还行") && o.stderr.contains("可信、部分可信、不可信"),
        "{}",
        o.stderr
    );
    let o = p.refused(&["review", &id, "可信", "  "]);
    assert!(o.stderr.contains("审视说明是空的"), "{}", o.stderr);
    let o = p.refused(&["review", &id, "可信"]);
    assert!(o.stderr.contains("审视说明是空的"), "{}", o.stderr);
    let log = std::fs::read_to_string(p.run_dir(&id).join("log.jsonl")).unwrap();
    assert_eq!(
        log.lines().count(),
        before,
        "refused reviews must not be logged"
    );
}

/// A run with one of each: look, error, skip, pass, temp, and a changed constraint.
fn mixed_run(p: &Proj) -> String {
    p.constraint("b/skip", CONSTRAINT);
    p.constraint("b/pass", CONSTRAINT);
    git(&p.root, &["add", "-A"]);
    git(&p.root, &["commit", "-q", "-m", "more"]);
    git(&p.root, &["checkout", "-q", "-b", "work"]);
    p.constraint("b/pass", &format!("{CONSTRAINT}skip_when: 没碰列表\n"));
    let id = p.start();
    let shot = p.outside("ui.png", "\u{89}PNG fake");
    let log = p.outside(
        "run.log",
        "$ sh check.sh\niOS driver not ready <in time>\nexit=2\n",
    );
    p.ok(&[
        "record",
        &id,
        "a/one",
        "--look",
        "--advice",
        "接受：行高多 4pt",
        "--evidence",
        shot.to_str().unwrap(),
    ]);
    p.ok(&[
        "record",
        &id,
        "a/two",
        "--error",
        "驱动没起来",
        "--evidence",
        log.to_str().unwrap(),
    ]);
    p.ok(&["record", &id, "b/skip", "--skip", "没碰添加流程"]);
    p.ok(&["record", &id, "b/pass", "--error", "第一次没起来"]);
    p.ok(&["record", &id, "b/pass", "--pass"]);
    p.ok(&["record", &id, "--temp", "回归测试修前失败修后通过"]);
    p.ok(&["record", &id, "--change", "b/pass", "加了 skip_when"]);
    p.ok(&["review", &id, "部分可信", "第一段\n\n第二段"]);
    id
}

#[test]
fn a6_1_end_first_line_has_the_verdict_and_the_counts() {
    let p = Proj::new();
    let id = mixed_run(&p);
    let o = p.av(&["end", &id]);
    assert_eq!(o.code, 2, "{}", o.all());
    let first = o.stdout.lines().next().unwrap();
    assert_eq!(
        first,
        "部分可信｜要你决定 2｜过 1 跳过 1 跑不了 1｜临时测试 1｜约束改动 1"
    );
    let s = &o.stdout;
    let decide = s.find("要你决定\n").expect(s);
    let look = s
        .find("a/one 要你看：接受：行高多 4pt（证据 1 份）")
        .expect(s);
    let err = s.find("a/two 跑不了：驱动没起来").expect(s);
    let skip = s.find("b/skip：没碰添加流程").expect(s);
    let change = s
        .find("b/pass 更新 constraint.yaml：加了 skip_when")
        .expect(s);
    let review = s.find("审视（部分可信）：第一段").expect(s);
    assert!(
        decide < look && look < err && err < skip && skip < change && change < review,
        "{s}"
    );
    let txt = std::fs::read_to_string(p.run_dir(&id).join("report.txt")).unwrap();
    assert_eq!(txt.lines().next().unwrap(), first);

    // A run with nothing to decide still starts with the same shape.
    let q = Proj::new();
    let id = q.start();
    q.ok(&["record", &id, "a/one", "a/two", "--pass"]);
    q.ok(&["review", &id, "可信", "看过"]);
    let o = q.ok(&["end", &id]);
    assert_eq!(
        o.stdout.lines().next().unwrap(),
        "可信｜要你决定 0｜过 2 跳过 0 跑不了 0｜临时测试 0｜约束改动 0"
    );
}

#[test]
fn a7_1_html_has_the_sections_in_order_with_evidence_inline() {
    let p = Proj::new();
    let id = mixed_run(&p);
    let o = p.av(&["end", &id, "--html"]);
    assert_eq!(o.code, 2, "{}", o.all());
    let html = p.run_dir(&id).join("report.html");
    assert_eq!(
        o.stdout.trim_end().lines().last().unwrap(),
        html.to_string_lossy()
    );
    let page = std::fs::read_to_string(&html).unwrap();
    assert!(page.starts_with("<!doctype html>"), "{page}");
    assert!(!page.contains("<script"), "{page}");
    let pos = |marker: &str| page.find(marker).unwrap_or_else(|| panic!("no {marker}"));
    let summary = pos("id=\"summary\"");
    let order = [
        pos("id=\"decide\""),
        pos("id=\"review\""),
        pos("id=\"constraints\""),
        pos("id=\"temps\""),
        pos("id=\"changes\""),
    ];
    assert!(summary < order[0], "{page}");
    assert!(order.windows(2).all(|w| w[0] < w[1]), "{order:?}");
    // The verdict is in the summary band.
    let band = &page[summary..order[0]];
    assert!(band.contains("部分可信"), "{band}");
    assert!(band.contains("要你决定 2"), "{band}");
    // Image evidence shows as an <img>; a text log is inlined in <details>.
    let decide = &page[order[0]..order[1]];
    assert!(decide.contains("<img"), "{decide}");
    assert!(decide.contains("<details>"), "{decide}");
    assert!(
        decide.contains("iOS driver not ready &lt;in time&gt;"),
        "{decide}"
    );
    // Review keeps paragraph breaks.
    let review = &page[order[1]..order[2]];
    assert!(
        review.contains("<p>第一段</p>") && review.contains("<p>第二段</p>"),
        "{review}"
    );
    // The constraint table counts repeated records.
    let constraints = &page[order[2]..order[3]];
    assert!(constraints.contains("中途登记 2 次"), "{constraints}");
    let changes = &page[order[4]..];
    assert!(changes.contains("加了 skip_when"), "{changes}");
    assert!(changes.contains("+skip_when: 没碰列表"), "{changes}");
}

#[test]
fn review_and_end_help_state_the_new_shapes() {
    let p = Proj::new();
    let o = p.ok(&["review", "--help"]);
    assert!(
        o.stdout.contains("<可信|部分可信|不可信> \"<说明>\""),
        "{}",
        o.stdout
    );
    let line = o
        .stdout
        .lines()
        .find(|l| l.starts_with("退出码："))
        .unwrap();
    assert!(line.contains("0 ") && line.contains("3 "), "{line}");
    let o = p.ok(&["end", "--help"]);
    assert!(
        o.stdout.contains(
            "<结论>｜要你决定 <N>｜过 <a> 跳过 <b> 跑不了 <c>｜临时测试 <t>｜约束改动 <k>"
        ),
        "{}",
        o.stdout
    );
    let line = o
        .stdout
        .lines()
        .find(|l| l.starts_with("退出码："))
        .unwrap();
    assert!(line.contains("2 ") && line.contains("3 "), "{line}");
}

#[test]
fn text_report_shows_the_first_review_paragraph_and_points_to_the_page() {
    let p = Proj::new();
    let id = p.start();
    p.ok(&["record", &id, "a/one", "a/two", "--pass"]);
    p.ok(&[
        "review",
        &id,
        "可信",
        "用例质量：没问题\n\n执行过程：没问题",
    ]);
    let s = p.ok(&["end", &id]).stdout;
    assert!(
        s.contains("审视（可信）：用例质量：没问题（全文见网页）"),
        "{s}"
    );
    assert!(!s.contains("执行过程：没问题"), "{s}");
}

const TEST_OK: &str =
    "constraint: r\nwhy: w\ntype: test\ntests: [av_a_counts_open, test_av_a_zero_when_done]\n";

#[test]
fn u6_1_test_with_a_list_and_tests_sh_starts() {
    let p = Proj::new();
    p.constraint("a/listed", TEST_OK);
    p.write(".agents/verify/tests.sh", "true\n");
    p.ok(&["start"]);
}

#[test]
fn u6_2_test_needs_tests() {
    let p = Proj::new();
    p.write(".agents/verify/tests.sh", "true\n");
    p.constraint("a/nolist", "constraint: r\nwhy: w\ntype: test\n");
    let o = p.refused(&["start"]);
    assert!(
        o.stderr
            .contains("a/nolist/constraint.yaml：test 要写 tests（点名的测试名列表）"),
        "{}",
        o.stderr
    );
}

#[test]
fn u6_3_test_does_not_take_command_or_setup() {
    let p = Proj::new();
    p.write(".agents/verify/tests.sh", "true\n");
    p.constraint("a/cmd", &format!("{TEST_OK}command: sh check.sh\n"));
    p.constraint("a/setup", &format!("{TEST_OK}setup: 先构建\n"));
    let o = p.refused(&["start"]);
    for id in ["a/cmd", "a/setup"] {
        assert!(
            o.stderr.contains(&format!(
                "{id}/constraint.yaml：test 不写 command、setup，测试命令写在 .agents/verify/tests.sh"
            )),
            "{}",
            o.stderr
        );
    }
}

#[test]
fn u6_4_tests_must_be_a_non_empty_list_of_names() {
    let p = Proj::new();
    p.write(".agents/verify/tests.sh", "true\n");
    p.constraint("a/empty", "constraint: r\nwhy: w\ntype: test\ntests: []\n");
    p.constraint(
        "a/text",
        "constraint: r\nwhy: w\ntype: test\ntests: av_a_b\n",
    );
    p.constraint(
        "a/number",
        "constraint: r\nwhy: w\ntype: test\ntests: [1]\n",
    );
    let o = p.refused(&["start"]);
    for id in ["a/empty", "a/text", "a/number"] {
        assert!(
            o.stderr
                .contains(&format!("{id}/constraint.yaml：tests 要是非空的测试名列表")),
            "{}",
            o.stderr
        );
    }
}

#[test]
fn u6_5_test_names_follow_the_naming_rule() {
    let p = Proj::new();
    p.write(".agents/verify/tests.sh", "true\n");
    p.constraint(
        "a/names",
        "constraint: r\nwhy: w\ntype: test\ntests: [counts_open, av_CountsOpen, av_a__b, av_, test_av_a_b, av_a_b_2]\n",
    );
    let o = p.refused(&["start"]);
    for bad in ["counts_open", "av_CountsOpen", "av_a__b", "av_ "] {
        assert!(
            o.stderr.contains(&format!("测试名 {}", bad.trim_end())),
            "missing {bad}: {}",
            o.stderr
        );
    }
    for good in ["test_av_a_b", "av_a_b_2"] {
        assert!(
            !o.stderr.contains(&format!("测试名 {good} ")),
            "{}",
            o.stderr
        );
    }
    assert!(o.stderr.contains("（4 处）"), "{}", o.stderr);
}

#[test]
fn u6_6_only_test_takes_tests() {
    let p = Proj::new();
    p.constraint(
        "a/static",
        "constraint: r\nwhy: w\ntype: static\ncommand: sh c.sh\ntests: [av_a_b]\n",
    );
    let o = p.refused(&["start"]);
    assert!(
        o.stderr
            .contains("a/static/constraint.yaml：只有 test 能写 tests"),
        "{}",
        o.stderr
    );
}

#[test]
fn u6_7_test_constraints_need_tests_sh() {
    let p = Proj::new();
    p.constraint("a/listed", TEST_OK);
    let o = p.refused(&["start"]);
    assert!(
        o.stderr
            .contains(".agents/verify/：有 test 约束，缺 tests.sh"),
        "{}",
        o.stderr
    );
    p.write(".agents/verify/tests.sh", "true\n");
    p.ok(&["start"]);
}

#[test]
fn u6_8_list_json_reads_what_start_reads() {
    let p = Proj::new();
    p.constraint("a/listed", TEST_OK);
    p.constraint(
        "a/static",
        "constraint: r\nwhy: w\ntype: static\ncommand: sh c.sh\nupdate_when: 规则改了\n",
    );
    p.write(".agents/verify/tests.sh", "true\n");
    let o = p.ok(&["list", "--json"]);
    let v: serde_json::Value = serde_json::from_str(&o.stdout).unwrap();
    let ids: Vec<&str> = v
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["id"].as_str().unwrap())
        .collect();
    assert_eq!(ids, ["a/listed", "a/one", "a/static", "a/two"]);
    let listed = &v[0];
    assert_eq!(listed["type"], "test");
    assert_eq!(listed["path"], ".agents/verify/constraints/a/listed");
    assert_eq!(
        listed["tests"],
        serde_json::json!(["av_a_counts_open", "test_av_a_zero_when_done"])
    );
    assert!(listed["command"].is_null() && listed["gaps"].is_null());
    assert_eq!(v[2]["command"], "sh c.sh");
    assert_eq!(v[2]["update_when"], "规则改了");
    assert!(v[2]["tests"].is_null());
    let s = p.ok(&["start"]);
    assert!(s.stdout.contains("｜4 条约束"), "{}", s.stdout);
}

#[test]
fn u6_8_list_refuses_format_errors_without_json() {
    let p = Proj::new();
    p.constraint("a/nolist", "constraint: r\nwhy: w\ntype: test\n");
    let o = p.refused(&["list", "--json"]);
    assert!(o.stdout.trim().is_empty(), "{}", o.stdout);
    assert!(o.stderr.contains("约束格式不对"), "{}", o.stderr);
}

#[test]
fn u9_start_groups_required_and_optional() {
    let p = Proj::new();
    p.constraint("a/listed", TEST_OK);
    p.constraint(
        "a/static",
        "constraint: r\nwhy: w\ntype: static\ncommand: sh c.sh\nskip_when: 没碰 x\n",
    );
    p.write(".agents/verify/tests.sh", "true\n");
    let o = p.ok(&["start"]);
    assert!(
        o.stdout
            .contains("必跑 2 条：static 1、test 1（名单共 2 个测试）"),
        "{}",
        o.stdout
    );
    assert!(
        o.stdout
            .contains("一次跑完：python3 -I <skill>/scripts/required.py --root "),
        "{}",
        o.stdout
    );
    assert!(
        o.stdout
            .contains("可选 2 条：逐条判 remove_when、update_when、skip_when"),
        "{}",
        o.stdout
    );
    // Required constraints are not listed one by one: their skip_when is never read.
    assert!(!o.stdout.contains("a/static（static）"), "{}", o.stdout);
    assert!(!o.stdout.contains("没碰 x"), "{}", o.stdout);
    assert!(o.stdout.contains("a/one（ui-test）"), "{}", o.stdout);
}

#[test]
fn u9_start_without_required_has_no_batch_line() {
    let p = Proj::new();
    let o = p.ok(&["start"]);
    assert!(!o.stdout.contains("必跑"), "{}", o.stdout);
}
