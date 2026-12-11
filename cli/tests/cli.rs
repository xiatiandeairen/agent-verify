//! `av` end to end on temporary git repositories, each with its own `XDG_STATE_HOME`.
//! Every command and every validation rule has a case that passes and one that is refused.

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

const RULE: &str =
    "rule: 列表按添加顺序显示\nwhy: 用户要按时间找\ntype: unit\ncommand: sh check.sh\n";

impl Proj {
    /// A repository on `branch` with rules `a/one` and `a/two` committed.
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
        p.rule("a/one", RULE);
        p.rule("a/two", RULE);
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
    fn rule(&self, id: &str, yaml: &str) {
        self.write(&format!(".agents/verify/constraints/{id}/rule.yaml"), yaml);
    }
    fn remove_rule(&self, id: &str) {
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
fn start_lists_rules_sorted_with_their_fields() {
    let p = Proj::new();
    p.rule(
        "0/first",
        "rule: r\nwhy: w\ntype: human\nsetup: 截四端的图\nskip_when: 没碰界面\ngaps: [不看动画]\nexisting: 原有 3 处\n",
    );
    let o = p.ok(&["start"]);
    let first = o.stdout.lines().next().unwrap();
    let id = id_of(&o.stdout);
    assert!(
        id.len() == 7 && id.as_bytes()[4] == b'-' && id.ends_with("-01"),
        "{id}"
    );
    assert!(first.contains("｜代码 "), "{first}");
    assert!(first.ends_with("｜3 条规则"), "{first}");
    let a = o.stdout.find("0/first（human）").unwrap();
    let b = o.stdout.find("a/one（unit）").unwrap();
    let c = o.stdout.find("a/two（unit）").unwrap();
    assert!(a < b && b < c, "{}", o.stdout);
    assert!(o.stdout.contains("  setup: 截四端的图"), "{}", o.stdout);
    assert!(o.stdout.contains("  skip_when: 没碰界面"), "{}", o.stdout);
    assert!(o.stdout.contains("  command: sh check.sh"), "{}", o.stdout);
    assert!(!o.stdout.contains("existing"), "{}", o.stdout);
    let run: serde_json::Value =
        serde_json::from_slice(&std::fs::read(p.run_dir(&id).join("run.json")).unwrap()).unwrap();
    assert_eq!(run["rules"].as_array().unwrap().len(), 3);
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
fn u4_start_refuses_a_rule_without_type_and_creates_nothing() {
    let p = Proj::new();
    p.rule("a/bad", "rule: r\nwhy: w\n");
    let o = p.refused(&["start"]);
    assert!(
        o.stderr.contains("a/bad/rule.yaml：缺 type"),
        "{}",
        o.stderr
    );
    assert!(!p.base.join("state/agent-verify").exists());
}

#[test]
fn start_reports_every_format_error() {
    let p = Proj::new();
    p.rule("a/unknown", &format!("{RULE}owner: me\n"));
    p.rule("a/kind", "rule: r\nwhy: w\ntype: smoke\ngaps: x\n");
    p.rule("a/empty", "rule: r\nwhy: ''\ntype: unit\n");
    p.write(".agents/verify/constraints/a/nofile/check.sh", "true\n");
    p.write(".agents/verify/constraints/a/stray.yaml", RULE);
    p.write(".agents/verify/constraints/top.yaml", RULE);
    let o = p.refused(&["start"]);
    for want in [
        "a/unknown/rule.yaml：未知字段 owner",
        "a/kind/rule.yaml：type 是 smoke",
        "a/kind/rule.yaml：gaps 要是字符串列表",
        "a/empty/rule.yaml：why 是空的",
        "a/nofile：缺 rule.yaml",
        "a/stray.yaml：不该有文件",
        "constraints/top.yaml：不该有文件",
    ] {
        assert!(o.stderr.contains(want), "missing {want}: {}", o.stderr);
    }
    assert!(o.stderr.contains("（7 处）"), "{}", o.stderr);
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
    p.ok(&["review", &id, "看过"]);
    p.ok(&["end", &id]);
    let o = p.refused(&["record", &id, "a/one", "--pass"]);
    assert!(o.stderr.contains("已经结束"), "{}", o.stderr);
    p.refused(&["review", &id, "再看"]);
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
fn skip_many_rules_with_one_reason() {
    let p = Proj::new();
    p.rule("b/three", RULE);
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
    p.ok(&["review", &id, "看过"]);
    let o = p.ok(&["end", &id]);
    assert!(o.stdout.contains("跳过 3"), "{}", o.stdout);
    for r in ["a/one", "a/two", "b/three"] {
        assert!(
            o.stdout.contains(&format!("  跳过 {r}：只改了文档")),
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
fn record_refuses_a_rule_that_does_not_exist() {
    let p = Proj::new();
    let id = p.start();
    let o = p.refused(&["record", &id, "a/one", "a/nope", "--pass"]);
    assert!(o.stderr.contains("没有这些规则：a/nope"), "{}", o.stderr);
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
    p.ok(&["review", &id, "看过"]);
    let o = p.ok(&["end", &id]);
    assert!(o.stdout.contains("临时测试（1）"), "{}", o.stdout);
    assert!(o.stdout.contains("  旧数据升级后能打开"), "{}", o.stdout);
    let copied = p.run_dir(&id).join("evidence/logs");
    assert!(
        o.stdout
            .contains(&format!("    证据：{}", copied.to_string_lossy())),
        "{}",
        o.stdout
    );
    assert_eq!(
        std::fs::read_to_string(copied.join("run.log")).unwrap(),
        "ok"
    );
}

#[test]
fn change_checks_only_the_shape_of_the_rule_id() {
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
    let o = p.refused(&["review", &id, " "]);
    assert!(o.stderr.contains("审视结论是空的"), "{}", o.stderr);
    p.refused(&["review", "0101-99", "看过"]);
    let ev = p.outside("review.md", "notes");
    p.ok(&["review", &id, "先写的"]);
    p.ok(&[
        "review",
        &id,
        "改动和规则对得上",
        "--evidence",
        ev.to_str().unwrap(),
    ]);
    p.ok(&["record", &id, "a/one", "a/two", "--pass"]);
    let o = p.ok(&["end", &id]);
    assert!(o.stdout.contains("审视：改动和规则对得上"), "{}", o.stdout);
    assert!(!o.stdout.contains("先写的"), "{}", o.stdout);
}

// ---------- end ----------

#[test]
fn end_writes_the_report_and_marks_the_run_ended() {
    let p = Proj::new();
    let id = p.start();
    p.ok(&["record", &id, "a/one", "a/two", "--pass"]);
    p.ok(&["review", &id, "看过"]);
    let o = p.ok(&["end", &id]);
    let head = o.stdout.lines().next().unwrap();
    assert!(head.starts_with(&format!("执行 {id}｜2 条规则都已登记｜代码 ")));
    assert!(head.contains(" → "), "{head}");
    assert!(o.stdout.contains("要你决定（0）"), "{}", o.stdout);
    assert!(o.stdout.contains("过 2｜跳过 0｜要你看 0｜跑不了 0"));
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
fn u1_end_lists_unrecorded_rules() {
    let p = Proj::new();
    let id = p.start();
    p.ok(&["record", &id, "a/one", "--pass"]);
    p.ok(&["review", &id, "看过"]);
    let o = p.refused(&["end", &id]);
    assert!(o.stderr.contains("还有 1 条规则没登记"), "{}", o.stderr);
    assert!(o.stderr.contains("  a/two"), "{}", o.stderr);
    assert!(!p.run_dir(&id).join("report.txt").exists());
}

#[test]
fn end_requires_rules_added_after_start() {
    let p = Proj::new();
    let id = p.start();
    p.ok(&["record", &id, "a/one", "a/two", "--pass"]);
    p.ok(&["review", &id, "看过"]);
    p.rule("a/three", RULE);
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
    p.ok(&["review", &id, "看过"]);
    p.ok(&["end", &id]);
}

#[test]
fn end_refuses_format_errors() {
    let p = Proj::new();
    let id = p.start();
    p.ok(&["record", &id, "a/one", "a/two", "--pass"]);
    p.ok(&["review", &id, "看过"]);
    p.rule("a/two", "rule: r\nwhy: w\ntype: unit\nextra: 1\n");
    let o = p.refused(&["end", &id]);
    assert!(o.stderr.contains("未知字段 extra"), "{}", o.stderr);
    p.rule("a/two", RULE);
    p.ok(&["end", &id]);
}

#[test]
fn u5_last_result_wins_and_repeats_are_listed() {
    let p = Proj::new();
    let id = p.start();
    p.ok(&["record", &id, "a/one", "--error", "环境没起来"]);
    p.ok(&["record", &id, "a/one", "--pass"]);
    p.ok(&["record", &id, "a/two", "--pass"]);
    p.ok(&["review", &id, "看过"]);
    let o = p.ok(&["end", &id]);
    assert!(
        o.stdout.contains("过 2｜跳过 0｜要你看 0｜跑不了 0"),
        "{}",
        o.stdout
    );
    assert!(
        o.stdout.contains("中途多次登记\n  a/one 2 次"),
        "{}",
        o.stdout
    );
    assert!(!o.stdout.contains("a/two 1 次"), "{}", o.stdout);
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
    p.ok(&["review", &id, "看过"]);
    let o = p.av(&["end", &id]);
    assert_eq!(o.code, 2, "{}", o.all());
    assert!(o.stdout.contains("要你决定（2）"), "{}", o.stdout);
    assert!(o
        .stdout
        .contains("  a/one 要你看：按钮颜色和设计稿不同，确认是否接受"));
    assert!(o.stdout.contains("evidence/ui.png"), "{}", o.stdout);
    assert!(o
        .stdout
        .contains("  a/two 跑不了：检查脚本引用了已删的文件"));
    assert!(o.stdout.contains("过 0｜跳过 0｜要你看 1｜跑不了 1"));
}

#[test]
fn u6_rule_changes_against_the_default_branch() {
    let p = Proj::new();
    p.rule("b/keep", RULE);
    git(&p.root, &["add", "-A"]);
    git(&p.root, &["commit", "-q", "-m", "more"]);
    git(&p.root, &["checkout", "-q", "-b", "work"]);
    // Committed on the branch, uncommitted and untracked changes all count.
    p.rule("a/one", &format!("{RULE}skip_when: 没碰列表\n"));
    p.write(".agents/verify/constraints/a/one/check.sh", "true\n");
    git(&p.root, &["add", "-A"]);
    git(&p.root, &["commit", "-q", "-m", "edit"]);
    p.remove_rule("a/two");
    p.rule("c/new", RULE);
    let id = p.start();
    p.ok(&["record", &id, "a/one", "b/keep", "c/new", "--pass"]);
    p.ok(&["record", &id, "--change", "a/two", "需求取消，规则删掉"]);
    p.ok(&["record", &id, "--change", "b/keep", "只是确认过"]);
    p.ok(&["review", &id, "看过"]);
    let o = p.ok(&["end", &id]);
    let s = &o.stdout;
    assert!(s.contains("规则改动（相对 main@"), "{s}");
    assert!(
        s.contains("  a/one 更新 check.sh, rule.yaml\n    agent 说明：（无）"),
        "{s}"
    );
    assert!(
        s.contains("  a/two 删除\n    agent 说明：需求取消，规则删掉"),
        "{s}"
    );
    assert!(s.contains("  c/new 新增\n    agent 说明：（无）"), "{s}");
    assert!(
        s.contains("  b/keep 文件没有改动\n    agent 说明：只是确认过"),
        "{s}"
    );
}

#[test]
fn rule_changes_without_a_default_branch() {
    let p = Proj::on("trunk");
    let id = p.start();
    p.ok(&["record", &id, "a/one", "a/two", "--pass"]);
    p.ok(&["review", &id, "看过"]);
    let o = p.ok(&["end", &id]);
    assert!(
        o.stdout.contains("规则改动：取不到默认分支"),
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
    p.ok(&["review", &id, "<看过>"]);
    let o = p.ok(&["end", &id, "--html"]);
    let last = o.stdout.trim_end().lines().last().unwrap();
    let html = p.run_dir(&id).join("report.html");
    assert_eq!(last, html.to_string_lossy());
    let page = std::fs::read_to_string(&html).unwrap();
    assert!(page.contains("&lt;看过&gt;"), "{page}");
    assert!(page.contains("<img src=\"evidence/ui.png\""), "{page}");
}

#[test]
fn u11_rules_deleted_after_start_are_not_required() {
    let p = Proj::new();
    let id = p.start();
    p.ok(&["record", &id, "a/one", "--pass"]);
    p.remove_rule("a/two");
    p.ok(&["review", &id, "看过"]);
    let o = p.ok(&["end", &id]);
    assert!(o.stdout.contains("1 条规则都已登记"), "{}", o.stdout);
    assert!(o.stdout.contains("  a/two 删除"), "{}", o.stdout);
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
