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
    "constraint: 列表按添加顺序显示\nwhy: 用户要按时间找\ntype: device-flow\ncommand: sh check.sh\ngaps:\n- 不看动画\n";

impl Proj {
    /// The same project in a directory git knows nothing about.
    fn without_git() -> Proj {
        let p = Proj::new();
        std::fs::remove_dir_all(p.root.join(".git")).unwrap();
        p
    }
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
        self.av_in(&self.root, args)
    }
    /// av on another project, with the same records directory.
    fn av_in(&self, root: &Path, args: &[&str]) -> Out {
        let o = Command::new(env!("CARGO_BIN_EXE_av"))
            .env("XDG_STATE_HOME", self.base.join("state"))
            .current_dir(root)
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
        "constraint: r\nwhy: w\ntype: human\nsetup: 截四端的图\nskip_when: 没碰界面\ngaps: [不看动画]\n",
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
    let b = o.stdout.find("a/one（device-flow）").unwrap();
    let c = o.stdout.find("a/two（device-flow）").unwrap();
    assert!(a < b && b < c, "{}", o.stdout);
    assert!(o.stdout.contains("  造场景：截四端的图"), "{}", o.stdout);
    assert!(o.stdout.contains("  可跳过：没碰界面"), "{}", o.stdout);
    assert!(o.stdout.contains("  照做：跑 sh check.sh"), "{}", o.stdout);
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

/// A type that was renamed is refused by name everywhere it can be given, and `av set` alone
/// gets the old constraint going again.
#[test]
fn the_old_name_of_device_flow_is_refused_and_can_be_fixed_with_set() {
    let p = Proj::new();
    let new = p.refused(&["set", "a/new", "--type", "ui-test"]);
    assert!(
        new.stderr.contains("ui-test 已改名为 device-flow"),
        "{}",
        new.stderr
    );
    p.constraint(
        "a/old",
        "constraint: r\nwhy: w\ntype: ui-test\ncommand: sh x.sh\ngaps: [g]\n",
    );
    let o = p.refused(&["start"]);
    assert!(
        o.stderr
            .contains("a/old/constraint.yaml：type 是 ui-test，ui-test 已改名为 device-flow"),
        "{}",
        o.stderr
    );
    let shown = p.ok(&["set", "a/old"]).stdout;
    assert!(
        shown.contains("存的类型是 ui-test，已改名为 device-flow"),
        "{shown}"
    );
    assert!(
        shown.contains("set a/old --type device-flow --fill"),
        "{shown}"
    );
    let o = p.refused(&["sample", "a/old"]);
    assert!(
        o.stderr.contains("set a/old --type device-flow 看"),
        "{}",
        o.stderr
    );
    assert!(!o.stderr.contains("/dev/null"), "{}", o.stderr);
    let o = p.fill(&["set", "a/old", "--type", "device-flow"], "");
    assert_eq!(o.code, 0, "{}", o.all());
    let o = p.ok(&["start"]);
    assert!(o.stdout.contains("a/old（device-flow）"), "{}", o.stdout);
    assert!(o.stdout.contains("照做：跑 sh x.sh"), "{}", o.stdout);
}

/// A render that names a command is decided by it; one that does not is judged from what was
/// drawn, so nothing sends the agent to a check script that does not exist.
#[test]
fn render_runs_its_command_or_is_judged_from_what_was_drawn() {
    let p = Proj::new();
    let asked = p.ok(&["set", "a/look", "--type", "render"]).stdout;
    assert!(asked.contains("造场景（必答）：怎么渲染"), "{asked}");
    assert!(
        asked.contains("检查命令（可选）：渲染完机器就能判对错的"),
        "{asked}"
    );
    let look = "要求：深色下看得清\n为什么：w\n造场景：跑 LookTests\n拦不住的：g\n";
    let o = p.fill(&["set", "a/look", "--type", "render"], look);
    assert_eq!(o.code, 0, "{}", o.all());
    assert!(!o.stdout.contains("check.sh"), "{}", o.stdout);
    let o = p.fill(
        &["set", "a/tap", "--type", "render"],
        "要求：点了变完成\n为什么：w\n造场景：跑 TapTests\n检查命令：sh tap.sh\n拦不住的：g\n",
    );
    assert_eq!(o.code, 0, "{}", o.all());
    assert!(o.stdout.contains("sh tap.sh"), "{}", o.stdout);
    assert!(p.json("a/look")["command"].is_null());
    // A check script left from another type would silently stop running.
    p.write(".agents/verify/constraints/a/look/check.sh", "true\n");
    let o = p.fill(&["set", "a/look"], "该更新：x\n");
    assert!(o.stdout.contains("目录里留着检查脚本"), "{}", o.stdout);
    let o = p.ok(&["start"]).stdout;
    let (_, rest) = o.split_once("a/look（render）").unwrap();
    let (look, tap) = rest.split_once("a/tap（render）").unwrap();
    assert!(look.contains("照做：按造场景渲染"), "{look}");
    assert!(look.contains("画不出来算检查出错"), "{look}");
    assert!(tap.contains("照做：跑 sh tap.sh"), "{tap}");
}

#[test]
fn a_render_without_setup_or_with_tests_is_not_saved() {
    let p = Proj::new();
    for (form, want) in [
        ("要求：r\n为什么：w\n", "缺「造场景」：怎么渲染"),
        (
            "要求：r\n为什么：w\n造场景：s\n测试：av_a_b\n",
            "render 不用「测试」",
        ),
    ] {
        let o = p.fill(&["set", "a/r", "--type", "render"], form);
        assert_eq!(o.code, 3, "{}", o.all());
        assert!(o.stderr.contains(want), "want {want}: {}", o.stderr);
    }
    assert!(!p.root.join(".agents/verify/constraints/a/r").exists());
}

#[test]
fn start_reports_every_format_error() {
    let p = Proj::new();
    p.constraint("a/unknown", &format!("{CONSTRAINT}owner: me\n"));
    p.constraint("a/kind", "constraint: r\nwhy: w\ntype: smoke\ngaps: x\n");
    p.constraint("a/empty", "constraint: r\nwhy: ''\ntype: device-flow\n");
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
    assert_eq!(o.stdout.lines().next(), Some("已登记 过：a/one"));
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
            o.stdout.contains(&format!("（{r}）：只改了文档\n")),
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
    let o = p.ok(&["end", &id]);
    assert!(
        o.stdout
            .contains("\n说法和证据 3 项\nT1 旧数据升级后能打开（证据：logs）\n"),
        "{}",
        o.stdout
    );
    let page = std::fs::read_to_string(p.run_dir(&id).join("report.html")).unwrap();
    assert!(page.contains("旧数据升级后能打开"), "{page}");
    assert!(page.contains("logs/run.log"), "{page}");
    assert!(page.contains("href=\"evidence/logs/run.log\""), "{page}");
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
        o.stdout.contains("审视：可信\n  改动和约束对得上"),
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
    let mut head = o.stdout.lines();
    assert_eq!(head.next().unwrap(), "可信｜repo 的验证");
    assert_eq!(head.next().unwrap(), "2 条约束：过 2｜证据不全 2 项");
    assert!(!o.stdout.contains("要你定"), "{}", o.stdout);
    let dir = p.run_dir(&id);
    assert_eq!(
        std::fs::read_to_string(dir.join("report.txt"))
            .unwrap()
            .trim_end(),
        o.stdout.trim_end()
    );
    let link = format!("网页：file://{}", dir.join("report.html").display());
    assert_eq!(o.stdout.trim_end().lines().last().unwrap(), link);
    assert!(dir.join("report.html").is_file());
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
    let o = p.ok(&["end", &id]);
    assert!(o.stdout.contains("\n2 条约束：过 2｜"), "{}", o.stdout);
    let page = std::fs::read_to_string(p.run_dir(&id).join("report.html")).unwrap();
    assert_eq!(page.matches("登记了 2 次").count(), 1, "{page}");
    assert!(!page.contains("登记了 1 次"), "{page}");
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
    assert!(o.stdout.contains("\n等你定 2 件\n"), "{}", o.stdout);
    assert!(o.stdout.contains(
        "1. 要你看：列表按添加顺序显示（a/one）\n   按钮颜色和设计稿不同，确认是否接受\n"
    ));
    assert!(o
        .stdout
        .contains("2. 跑不了：列表按添加顺序显示（a/two）\n   检查脚本引用了已删的文件\n"));
    // What it shows stands with the claims; one that could not run and shows nothing has no claim.
    assert!(o
        .stdout
        .contains("说法和证据 1 项\n- 列表按添加顺序显示（a/one）（要你看）（证据：ui.png）\n"));
    assert!(
        o.stdout
            .contains("\n等你定 2 件｜2 条约束：过 0、要你看 1、跑不了 1\n"),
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
    // Told before the review, while it can still be recorded: `end` closes the run.
    let o = p.ok(&["record", &id, "a/one", "b/keep", "c/new", "--pass"]);
    let s = &o.stdout;
    assert!(s.contains("3 条约束改过还没写原因"), "{s}");
    assert!(s.contains("  c/new 新增\n"), "{s}");
    assert!(
        s.contains(&format!("record {id} --change <约束> \"<为什么>\"")),
        "{s}"
    );
    let o = p.ok(&["record", &id, "--change", "a/two", "需求取消，约束删掉"]);
    assert!(!o.stdout.contains("  a/two"), "{}", o.stdout);
    p.ok(&["record", &id, "--change", "b/keep", "只是确认过"]);
    p.ok(&["review", &id, "可信", "看过"]);
    let o = p.ok(&["end", &id]);
    let s = &o.stdout;
    assert!(s.contains("约束改动 4 条（相对 main@"), "{s}");
    assert!(
        s.contains("- 更新 列表按添加顺序显示（a/one）\n  要求没变，改了：可跳过、检查脚本、样例（2 个）\n  原因：没写\n"),
        "{s}"
    );
    assert!(
        s.contains("- 删除 列表按添加顺序显示（a/two）\n  原因：需求取消，约束删掉\n"),
        "{s}"
    );
    assert!(
        s.contains("- 新增 列表按添加顺序显示（c/new）\n  原因：没写\n"),
        "{s}"
    );
    assert!(
        s.contains("- 文件没有改动 列表按添加顺序显示（b/keep）\n  原因：只是确认过\n"),
        "{s}"
    );
}

#[test]
fn constraint_changes_without_a_default_branch() {
    let p = Proj::on("trunk");
    let id = p.start();
    p.ok(&["record", &id, "a/one", "a/two", "--pass"]);
    p.ok(&["review", &id, "可信", "看过"]);
    let o = p.ok(&["end", &id]);
    assert!(
        o.stdout
            .contains("约束改动：没法对比（取不到默认分支），只列 agent 说明"),
        "{}",
        o.stdout
    );
}

/// The HTML of a run that recorded everything and ended.
fn ended_page(p: &Proj, ids: &[&str]) -> (String, String) {
    let id = p.start();
    let mut args = vec!["record", &id];
    args.extend(ids);
    args.push("--pass");
    p.ok(&args);
    p.ok(&["review", &id, "可信", "看过"]);
    let o = p.ok(&["end", &id]);
    let html = std::fs::read_to_string(p.run_dir(&id).join("report.html")).unwrap();
    (o.stdout, html)
}

#[test]
fn a_project_without_git_goes_from_a_new_constraint_to_the_report() {
    let p = Proj::without_git();
    let o = p.fill(
        &["set", "c/new", "--type", "human"],
        "要求：r\n为什么：w\n拦不住的：g\n",
    );
    assert_eq!(o.code, 0, "{}", o.all());
    let o = p.ok(&["start"]);
    assert!(
        o.stdout
            .contains("｜代码 没有版本信息（不在 git 仓库里）｜3 条约束"),
        "{}",
        o.stdout
    );
    let (text, html) = ended_page(&p, &["a/one", "a/two", "c/new"]);
    assert!(
        text.contains("约束改动：没法对比（不在 git 仓库里），只列 agent 说明"),
        "{text}"
    );
    assert!(html.contains("没法对比（不在 git 仓库里）"), "{html}");
    assert!(html.contains("没有版本信息（不在 git 仓库里）"), "{html}");
}

/// The first constraint may land in the wrong directory: the way back it prints has to work.
#[cfg(unix)]
#[test]
fn the_command_to_undo_a_first_constraint_works_as_printed() {
    let p = Proj::without_git();
    std::fs::remove_dir_all(p.root.join(".agents")).unwrap();
    let o = p.fill(
        &["set", "c/new", "--type", "human"],
        "要求：r\n为什么：w\n拦不住的：g\n",
    );
    let undo = o
        .stdout
        .split_once("就先删掉它（")
        .and_then(|(_, t)| t.split_once("），再加"))
        .unwrap_or_else(|| panic!("{}", o.all()))
        .0;
    let done = Command::new("sh")
        .args(["-c", undo])
        .current_dir(&p.root)
        .output()
        .unwrap();
    assert!(done.status.success(), "{undo}: {done:?}");
    assert!(!p.root.join(".agents/verify/constraints/c").exists());
}

/// The key comes from the path: stable for one directory, different for a copy elsewhere.
#[test]
fn projects_without_git_are_told_apart_by_their_path() {
    let p = Proj::without_git();
    let copy = p.base.join("other/repo");
    std::fs::create_dir_all(copy.join(".agents/verify/constraints")).unwrap();
    let keys = || {
        std::fs::read_dir(p.base.join("state/agent-verify"))
            .map(|d| d.count())
            .unwrap_or(0)
    };
    p.start();
    p.start();
    assert_eq!(keys(), 1);
    let o = p.av_in(&copy, &["start"]);
    assert_eq!(o.code, 0, "{}", o.all());
    assert_eq!(keys(), 2);
}

/// Taking another key because git broke would hide the records already there.
#[test]
fn a_repository_git_cannot_read_is_refused_not_taken_for_a_plain_directory() {
    let p = Proj::new();
    std::fs::remove_file(p.root.join(".git/HEAD")).unwrap();
    let o = p.refused(&["start"]);
    assert!(o.stderr.contains("git 用不了"), "{}", o.stderr);
}

/// "Could not look" must not read as "nothing changed".
#[test]
fn a_failed_comparison_says_so() {
    let p = Proj::new();
    git(&p.root, &["checkout", "-q", "-b", "work"]);
    p.constraint("a/one", &format!("{CONSTRAINT}skip_when: 没碰列表\n"));
    p.write(".git/index", "broken");
    let (text, html) = ended_page(&p, &["a/one", "a/two"]);
    assert!(text.contains("约束改动：没法对比（git diff "), "{text}");
    assert!(html.contains("查不到有没有未提交的改动"), "{html}");
}

#[test]
fn a_comparison_git_refuses_is_not_a_missing_default_branch() {
    let p = Proj::new();
    git(&p.root, &["checkout", "-q", "--orphan", "work"]);
    git(&p.root, &["commit", "-q", "-m", "unrelated"]);
    let (text, _) = ended_page(&p, &["a/one", "a/two"]);
    assert!(
        text.contains("约束改动：没法对比（和 main 没有共同的提交，或 git 出错：git merge-base HEAD main 失败），"),
        "{text}"
    );
}

/// Nothing above says where the project starts, so it is the directory av is called in.
#[test]
fn a_new_project_without_git_needs_no_root() {
    let p = Proj::without_git();
    std::fs::remove_dir_all(p.root.join(".agents")).unwrap();
    let av = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_av"))
            .env("XDG_STATE_HOME", p.base.join("state"))
            .current_dir(&p.root)
            .args(args)
            .output()
            .unwrap()
    };
    for args in [vec!["list"], vec!["set", "c/new", "--type", "human"]] {
        let o = av(&args);
        assert!(o.status.success(), "{args:?}: {o:?}");
    }
    assert_eq!(av(&["start"]).status.code(), Some(3));
}

#[test]
fn worktrees_of_a_repository_share_one_project() {
    let p = Proj::new();
    let tree = p.base.join("tree");
    git(
        &p.root,
        &[
            "worktree",
            "add",
            "-q",
            "-b",
            "work",
            &tree.to_string_lossy(),
        ],
    );
    let first = p.start();
    let o = p.av_in(&tree, &["start"]);
    assert_eq!(o.code, 0, "{}", o.all());
    assert_ne!(first, id_of(&o.stdout));
    assert!(p.run_dir(&id_of(&o.stdout)).is_dir());
}

#[test]
fn u9_html_is_written_and_the_report_ends_with_its_link() {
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
    let o = p.ok(&["end", &id]);
    let last = o.stdout.trim_end().lines().last().unwrap();
    let html = p.run_dir(&id).join("report.html");
    assert_eq!(last, format!("网页：file://{}", html.display()));
    let page = std::fs::read_to_string(&html).unwrap();
    assert!(page.contains("&lt;看过&gt;"), "{page}");
    assert!(
        page.contains("<img alt=\"ui.png\" src=\"evidence/ui.png\">"),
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
    assert!(o.stdout.contains("\n1 条约束：过 1｜"), "{}", o.stdout);
    assert!(
        o.stdout
            .contains("- 删除 列表按添加顺序显示（a/two）\n  原因：没写\n"),
        "{}",
        o.stdout
    );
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
    assert_eq!(first, "部分可信｜repo 的验证");
    assert_eq!(
        o.stdout.lines().nth(1).unwrap(),
        "等你定 2 件｜4 条约束：过 1、要你看 1、跑不了 1、跳过 1｜证据不全 2 项"
    );
    let s = &o.stdout;
    // What needs the user first, then the claims, then the constraints: what changed, was
    // skipped; then the review.
    let at: Vec<usize> = [
        "\n等你定 2 件\n",
        "（a/one）\n   接受：行高多 4pt\n",
        "（a/two）\n   驱动没起来\n",
        "说法和证据 4 项\n",
        "（a/one）（要你看）（证据：ui.png）\n",
        "（a/two）（跑不了）（证据：run.log）\n",
        "T1 回归测试修前失败修后通过（没留证据）\n",
        "（b/pass）（没留证据）\n",
        "长期约束 4 条\n",
        "约束改动 1 条",
        "  要求没变，改了：可跳过\n  原因：加了 skip_when\n",
        "跳过 1 条\n",
        "（b/skip）：没碰添加流程\n",
        "审视：部分可信\n  第一段（全文见网页）\n",
    ]
    .iter()
    .map(|w| s.find(w).unwrap_or_else(|| panic!("{w}\n---\n{s}")))
    .collect();
    assert!(at.is_sorted(), "{at:?} {s}");
    let txt = std::fs::read_to_string(p.run_dir(&id).join("report.txt")).unwrap();
    assert_eq!(txt.lines().next().unwrap(), first);

    // A run with nothing to decide still starts with the same shape.
    let q = Proj::new();
    let id = q.start();
    q.ok(&["record", &id, "a/one", "a/two", "--pass"]);
    q.ok(&["review", &id, "可信", "看过"]);
    let o = q.ok(&["end", &id]);
    assert_eq!(o.stdout.lines().next().unwrap(), "可信｜repo 的验证");
}

#[test]
fn a_page_that_cannot_be_written_leaves_the_run_open() {
    let p = Proj::new();
    let id = p.start();
    p.ok(&["record", &id, "a/one", "a/two", "--pass"]);
    p.ok(&["review", &id, "可信", "看过"]);
    let page = p.run_dir(&id).join("report.html");
    std::fs::create_dir(&page).unwrap();
    let o = p.refused(&["end", &id]);
    assert!(o.stderr.contains("没有结束"), "{}", o.stderr);
    assert!(!p.run_dir(&id).join("report.txt").exists());
    std::fs::remove_dir(&page).unwrap();
    p.ok(&["end", &id]);
}

#[test]
fn a7_1_html_has_the_sections_in_order_with_evidence_inline() {
    let p = Proj::new();
    let id = mixed_run(&p);
    let o = p.av(&["end", &id]);
    assert_eq!(o.code, 2, "{}", o.all());
    let html = p.run_dir(&id).join("report.html");
    assert_eq!(
        o.stdout.trim_end().lines().last().unwrap(),
        format!("网页：file://{}", html.display())
    );
    let page = std::fs::read_to_string(&html).unwrap();
    assert!(page.starts_with("<!doctype html>"), "{page}");
    assert!(!page.contains("<script"), "{page}");
    let page = &page[page.find("<body").unwrap()..];
    let pos = |marker: &str| page.find(marker).unwrap_or_else(|| panic!("no {marker}"));
    let order = [
        pos("id=\"top\""),
        pos("id=\"ask\""),
        pos("id=\"claims\""),
        pos("id=\"rules\""),
        pos("id=\"review\""),
    ];
    assert!(order.is_sorted(), "{order:?}");
    let part = |n: usize| &page[order[n]..order.get(n + 1).copied().unwrap_or(page.len())];
    assert!(
        part(0).contains("部分可信") && part(0).contains("<a href=\"#ask\">等你定</a>"),
        "{}",
        part(0)
    );
    // What is to decide is a few lines; the picture and the log stand with the claim they back,
    // linked from where they were kept.
    assert!(!part(1).contains("<img"), "{}", part(1));
    assert!(part(1).contains("看依据"), "{}", part(1));
    assert!(part(2).contains("src=\"evidence/ui.png\""), "{}", part(2));
    assert!(part(2).contains("href=\"evidence/run.log\""), "{}", part(2));
    assert!(
        !page.contains("iOS driver not ready"),
        "the log is not copied in"
    );
    let rule = part(3);
    assert!(rule.contains("登记了 2 次"), "{rule}");
    assert!(rule.contains("没碰添加流程"), "{rule}");
    assert!(rule.contains("加了 skip_when"), "{rule}");
    assert!(rule.contains("+skip_when: 没碰列表"), "{rule}");
    // Review keeps paragraph breaks.
    assert!(
        part(4).contains("<p>第一段</p>") && part(4).contains("<p>第二段</p>"),
        "{}",
        part(4)
    );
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
        o.stdout
            .contains("<N> 条约束：过 <a>、要你看 <b>、跑不了 <c>、跳过 <d>"),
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
        s.contains("审视：可信\n  用例质量：没问题（全文见网页）\n"),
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
            .contains("a/nolist/constraint.yaml：缺「测试」（tests）"),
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
    for (id, item) in [
        ("a/cmd", "「检查命令」（command）"),
        ("a/setup", "「造场景」（setup）"),
    ] {
        assert!(
            o.stderr
                .contains(&format!("{id}/constraint.yaml：test 不用{item}")),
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
            .contains("a/static/constraint.yaml：static 不用「测试」（tests）"),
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
        "constraint: r\nwhy: w\ntype: static\ncommand: sh c.sh\nupdate_when: 换了 x\n",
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
        o.stdout.contains("可选 2 条：每条都要登记，不能不管"),
        "{}",
        o.stdout
    );
    // Required constraints are not listed one by one.
    assert!(!o.stdout.contains("a/static（static）"), "{}", o.stdout);
    assert!(!o.stdout.contains("换了 x"), "{}", o.stdout);
    assert!(o.stdout.contains("a/one（device-flow）"), "{}", o.stdout);
}

#[test]
fn u9_start_without_required_has_no_batch_line() {
    let p = Proj::new();
    let o = p.ok(&["start"]);
    assert!(!o.stdout.contains("一次跑完"), "{}", o.stdout);
}

// ---------- set, sample, remove, list: writing constraints without knowing how they are stored ----------

impl Proj {
    /// `av set … --fill` with `form` on standard input.
    fn fill(&self, args: &[&str], form: &str) -> Out {
        self.pipe(&self.root, args, form)
    }
    fn pipe(&self, root: &Path, args: &[&str], form: &str) -> Out {
        use std::io::Write;
        let mut c = Command::new(env!("CARGO_BIN_EXE_av"))
            .current_dir(root)
            .env("XDG_STATE_HOME", self.base.join("state"))
            .arg("--root")
            .arg(root)
            .args(args)
            .arg("--fill")
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        // The process may refuse before reading: a closed pipe is not a test failure.
        let _ = c.stdin.take().unwrap().write_all(form.as_bytes());
        let o = c.wait_with_output().unwrap();
        Out {
            code: o.status.code().unwrap_or(-1),
            stdout: String::from_utf8_lossy(&o.stdout).to_string(),
            stderr: String::from_utf8_lossy(&o.stderr).to_string(),
        }
    }
    fn yaml(&self, id: &str) -> String {
        std::fs::read_to_string(
            self.root
                .join(format!(".agents/verify/constraints/{id}/constraint.yaml")),
        )
        .unwrap()
    }
    fn json(&self, id: &str) -> serde_json::Value {
        let o = self.ok(&["list", "--json"]);
        let v: serde_json::Value = serde_json::from_str(&o.stdout).unwrap();
        v.as_array()
            .unwrap()
            .iter()
            .find(|c| c["id"] == id)
            .unwrap()
            .clone()
    }
}

#[test]
fn set_asks_only_what_the_type_needs_and_saves_nothing() {
    let p = Proj::new();
    let o = p.ok(&["set", "a/new", "--type", "spec-review"]);
    for want in [
        "要求（必答）",
        "为什么（必答）",
        "可跳过（必答）",
        "该更新（可选）",
        "av set a/new --type spec-review --fill",
    ] {
        assert!(o.stdout.contains(want), "missing {want}: {}", o.stdout);
    }
    for no in ["检查命令", "造场景", "测试（", "现存违规"] {
        assert!(!o.stdout.contains(no), "{no}: {}", o.stdout);
    }
    assert!(!p.root.join(".agents/verify/constraints/a/new").exists());
}

#[test]
fn set_creates_a_static_constraint_and_says_where_the_check_goes() {
    let p = Proj::new();
    let o = p.fill(
        &["set", "ui/no-storage", "--type", "static"],
        "要求：界面层：不碰存储\n为什么：键名只在一处维护\n拦不住的：g\n",
    );
    assert_eq!(o.code, 0, "{}", o.all());
    let script = ".agents/verify/constraints/ui/no-storage/check.sh";
    let shown = p.root.canonicalize().unwrap().join(script);
    assert!(
        o.stdout.contains(&shown.display().to_string()),
        "{}",
        o.stdout
    );
    assert!(o.stdout.contains("av sample ui/no-storage"), "{}", o.stdout);
    // Stored relative to the project, so another clone can run it.
    assert_eq!(p.json("ui/no-storage")["command"], format!("sh {script}"));
    p.ok(&["start"]);
}

#[test]
fn saving_needs_what_the_check_misses_and_files_stored_without_it_still_run() {
    let p = Proj::new();
    for kind in KINDS {
        let asked = p.ok(&["set", "a/new", "--type", kind]).stdout;
        assert!(asked.contains("拦不住的（必答）"), "{kind}: {asked}");
    }
    let new = ["set", "a/new", "--type", "static"];
    let o = p.fill(&new, "要求：r\n为什么：w\n");
    assert_eq!(o.code, 3, "{}", o.all());
    assert!(o.stderr.contains("缺「拦不住的」"), "{}", o.stderr);
    assert!(!p.root.join(".agents/verify/constraints/a/new").exists());
    let o = p.fill(&new, "要求：r\n为什么：w\n拦不住的：\n- 拼出来的名字\n");
    assert_eq!(o.code, 0, "{}", o.all());

    // Stored before this was asked for: read as before, asked for at the next change.
    let old = CONSTRAINT.replace("gaps:\n- 不看动画\n", "");
    p.constraint("a/one", &old);
    p.ok(&["list"]);
    p.ok(&["start"]);
    let shown = p.ok(&["set", "a/one"]).stdout;
    assert!(shown.contains("拦不住的（必答）"), "{shown}");
    let command = shown.split("\n保存：").nth(1).unwrap();
    assert!(command.contains("拦不住的：…"), "{command}");
    let o = p.fill(&["set", "a/one"], "该更新：x\n");
    assert_eq!(o.code, 3, "{}", o.all());
    assert!(o.stderr.contains("缺「拦不住的」"), "{}", o.stderr);
    assert_eq!(p.yaml("a/one"), old);
    let o = p.fill(&["set", "a/one"], "该更新：x\n拦不住的：查过改名和换行\n");
    assert_eq!(o.code, 0, "{}", o.all());
    // A bullet with nothing after it is no answer, given or stored.
    let o = p.fill(
        &["set", "a/b", "--type", "static"],
        "要求：r\n为什么：w\n拦不住的：\n- \n",
    );
    assert!(o.stderr.contains("缺「拦不住的」"), "{}", o.all());
    p.constraint("a/blank", &format!("{old}gaps: []\n"));
    let shown = p.ok(&["set", "a/blank"]).stdout;
    assert!(shown.contains("拦不住的（必答）"), "{shown}");
    // Once answered it cannot be emptied.
    let o = p.fill(&["set", "a/one"], "拦不住的：\n");
    assert_eq!(o.code, 3, "{}", o.all());
}

#[test]
fn u2_editing_one_answer_keeps_the_others() {
    let p = Proj::new();
    let yaml = "type: device-flow\nremove_when: 不再有列表\nconstraint: \"列表: 按添加顺序\"\nwhy: >-\n  第一行\n  第二行\ncommand: 'sh check.sh'\nupdate_when: 旧条件\ngaps: [g]\n";
    p.constraint("a/one", yaml);
    let before = p.json("a/one");
    let o = p.fill(&["set", "a/one"], "该更新：新条件\n");
    assert_eq!(o.code, 0, "{}", o.all());
    let mut want = before.clone();
    want["update_when"] = "新条件".into();
    assert_eq!(p.json("a/one"), want);
    assert!(
        o.stdout.contains("旧条件") && o.stdout.contains("新条件"),
        "{}",
        o.stdout
    );
    // Written once in the stored order, the next edit touches only its own line.
    let first = p.yaml("a/one");
    p.fill(&["set", "a/one"], "该更新：再改\n");
    assert_eq!(p.yaml("a/one"), first.replace("新条件", "再改"));
}

#[test]
fn u2_1_editing_a_multi_line_answer_stays_in_its_block() {
    let p = Proj::new();
    let yaml =
        "constraint: r\nwhy: |-\n  一\n  二\ntype: device-flow\ncommand: sh check.sh\ngaps:\n- g\n";
    p.constraint("a/one", yaml);
    let o = p.fill(&["set", "a/one"], "为什么：\n  三\n  状态：四\n  五\n");
    assert_eq!(o.code, 0, "{}", o.all());
    assert_eq!(
        p.yaml("a/one"),
        yaml.replace("  一\n  二\n", "  三\n  状态：四\n  五\n")
    );
}

#[test]
fn u2_2_an_empty_answer_removes_an_optional_one_and_never_a_required_one() {
    let p = Proj::new();
    p.constraint("a/one", &format!("{CONSTRAINT}update_when: 旧条件\n"));
    p.fill(&["set", "a/one"], "该更新：\n");
    assert_eq!(p.yaml("a/one"), CONSTRAINT);
    let o = p.fill(&["set", "a/one"], "为什么：\n");
    assert_eq!(o.code, 3, "{}", o.all());
    assert!(o.stderr.contains("缺「为什么」"), "{}", o.stderr);
    assert_eq!(p.yaml("a/one"), CONSTRAINT);
}

#[test]
fn u3_every_problem_is_reported_at_once_and_nothing_is_saved() {
    let p = Proj::new();
    let o = p.fill(
        &["set", "a/new", "--type", "static"],
        "要求：r\n可跳过：没碰 x\n为啥：w\n",
    );
    assert_eq!(o.code, 3, "{}", o.all());
    assert!(o.stderr.contains("static 不用「可跳过」"), "{}", o.stderr);
    assert!(o.stderr.contains("缺「为什么」"), "{}", o.stderr);
    assert!(o.stderr.contains("认不出「为啥」"), "{}", o.stderr);
    assert!(!p.root.join(".agents/verify/constraints/a/new").exists());
}

/// The table the user approved: M must, O may, N not used. Order: static, test, render,
/// device-flow, spec-review, e2e, human.
const TABLE: [(&str, &str, &str); 10] = [
    ("要求", "constraint", "MMMMMMM"),
    ("为什么", "why", "MMMMMMM"),
    ("检查命令", "command", "ONOONNN"),
    ("测试", "tests", "NMNNNNN"),
    ("造场景", "setup", "NNMONOO"),
    ("可跳过", "skip_when", "NNOOMOO"),
    ("该更新", "update_when", "OOOOOOO"),
    ("该删除", "remove_when", "OOOOOOO"),
    ("拦不住的", "gaps", "OOOOOOO"),
    ("现存违规", "existing", "ONNNNNN"),
];
const KINDS: [&str; 7] = [
    "static",
    "test",
    "render",
    "device-flow",
    "spec-review",
    "e2e",
    "human",
];

#[test]
fn u3_1_and_u3_2_every_cell_of_the_table_holds_for_hand_written_files() {
    let p = Proj::new();
    p.write(".agents/verify/tests.sh", "true\n");
    let line = |key: &str| match key {
        "tests" => "tests: [av_a_b]\n".to_string(),
        "gaps" => "gaps: [g]\n".to_string(),
        _ => format!("{key}: v\n"),
    };
    for (n, kind) in KINDS.iter().enumerate() {
        let need = |row: &(&str, &str, &str)| row.2.as_bytes()[n];
        let base: Vec<&str> = TABLE
            .iter()
            .filter(|r| need(r) == b'M')
            .map(|r| r.1)
            .collect();
        for row in &TABLE {
            let keys: Vec<&str> = match need(row) {
                b'M' => base.iter().copied().filter(|k| *k != row.1).collect(),
                _ => base.iter().copied().chain([row.1]).collect(),
            };
            let yaml: String =
                format!("type: {kind}\n") + &keys.iter().map(|k| line(k)).collect::<String>();
            p.constraint("t/x", &yaml);
            let o = p.av(&["start"]);
            let want = match need(row) {
                b'M' => format!("缺「{}」（{}）", row.0, row.1),
                b'N' => format!("{kind} 不用「{}」（{}）", row.0, row.1),
                _ => {
                    assert_eq!(o.code, 0, "{kind} may take {}: {}", row.1, o.all());
                    continue;
                }
            };
            assert_eq!(o.code, 3, "{kind} {}: {}", row.1, o.all());
            assert!(o.stderr.contains(&want), "want {want}: {}", o.stderr);
            assert!(o.stderr.contains("（1 处）"), "{}", o.stderr);
        }
    }
}

#[test]
fn u3_3_a_mistyped_name_does_not_create_a_constraint() {
    let p = Proj::new();
    for o in [
        p.fill(&["set", "a/oen"], "该更新：x\n"),
        p.av(&["set", "a/oen"]),
    ] {
        assert_eq!(o.code, 3, "{}", o.all());
        assert!(o.stderr.contains("没有这条约束：a/oen"), "{}", o.stderr);
        assert!(o.stderr.contains("--type"), "{}", o.stderr);
    }
    assert!(!p.root.join(".agents/verify/constraints/a/oen").exists());
    let o = p.av(&["set", "../x/y", "--type", "static"]);
    assert_eq!(o.code, 3, "{}", o.all());
    let o = p.av(&["set", "a/x y", "--type", "static"]);
    assert_eq!(o.code, 3, "{}", o.all());
}

#[test]
fn u4_answers_come_back_exactly_as_written() {
    let p = Proj::new();
    let why = "不用 `UserDefaults`，$HOME 和 \"引号\"、'单引号' 都在\n# 井号: 冒号加空格\n  - 缩进的一行\n最后一行 \\n 不转义";
    let form = format!(
        "要求：调 `av set`：不展开 $(date)\n为什么：\n{}\n拦不住的：\n  - 用 `eval`: 拼出来\n  - 第二种\n",
        why.lines().map(|l| format!("  {l}\n")).collect::<String>()
    );
    let o = p.fill(&["set", "a/raw", "--type", "e2e"], &form);
    assert_eq!(o.code, 0, "{}", o.all());
    let c = p.json("a/raw");
    assert_eq!(c["constraint"], "调 `av set`：不展开 $(date)");
    assert_eq!(c["why"], why);
    assert_eq!(
        c["gaps"],
        serde_json::json!(["用 `eval`: 拼出来", "第二种"])
    );
    // What `av set` shows can be handed straight back.
    let shown = p.ok(&["set", "a/raw"]).stdout;
    let body = shown.split("\n\n").nth(1).unwrap();
    let before = p.yaml("a/raw");
    let o = p.fill(&["set", "a/raw"], body);
    assert_eq!(o.code, 0, "{}", o.all());
    assert_eq!(p.yaml("a/raw"), before);
}

#[test]
fn set_takes_a_custom_command_and_can_go_back_to_the_own_script() {
    let p = Proj::new();
    p.fill(
        &["set", "a/c", "--type", "static"],
        "要求：r\n为什么：w\n检查命令：python3 -I scripts/x.py\n拦不住的：g\n",
    );
    assert_eq!(p.json("a/c")["command"], "python3 -I scripts/x.py");
    p.fill(&["set", "a/c"], "检查命令：\n");
    assert_eq!(
        p.json("a/c")["command"],
        "sh .agents/verify/constraints/a/c/check.sh"
    );
}

#[test]
fn set_works_while_another_constraint_is_broken() {
    let p = Proj::new();
    p.constraint("old/kind", "constraint: r\nwhy: w\ntype: lint\ngaps: [g]\n");
    let o = p.fill(&["set", "a/one"], "该更新：x\n");
    assert_eq!(o.code, 0, "{}", o.all());
    // The broken one can be repaired the same way.
    let o = p.fill(&["set", "old/kind", "--type", "static"], "该更新：x\n");
    assert_eq!(o.code, 0, "{}", o.all());
    p.ok(&["start"]);
}

#[test]
fn set_test_names_the_entry_the_project_still_lacks() {
    let p = Proj::new();
    let form = "要求：r\n为什么：w\n测试：av_a_b、av_a_c\n拦不住的：g\n";
    let o = p.fill(&["set", "a/t", "--type", "test"], form);
    assert_eq!(o.code, 0, "{}", o.all());
    assert!(
        o.stdout.contains("tests.sh")
            && o.stdout.contains("record=")
            && o.stdout.contains("弄坏一次编译"),
        "{}",
        o.stdout
    );
    p.write(".agents/verify/tests.sh", "true\n");
    let o = p.fill(&["set", "a/u", "--type", "test"], form);
    assert!(!o.stdout.contains("record="), "{}", o.stdout);
    assert_eq!(
        p.json("a/t")["tests"],
        serde_json::json!(["av_a_b", "av_a_c"])
    );
    let o = p.fill(
        &["set", "a/v", "--type", "test"],
        "要求：r\n为什么：w\n测试：countsOpen\n",
    );
    assert_eq!(o.code, 3, "{}", o.all());
}

#[test]
fn fill_without_any_answer_is_refused() {
    let p = Proj::new();
    let o = p.fill(&["set", "a/one"], "\n");
    assert_eq!(o.code, 3, "{}", o.all());
    assert!(o.stderr.contains("没有收到内容"), "{}", o.stderr);
}

#[test]
fn list_shows_what_deciding_needs() {
    let p = Proj::new();
    p.constraint(
        "a/one",
        &format!("{CONSTRAINT}update_when: 排序改了\nremove_when: 没有列表了\n"),
    );
    let o = p.ok(&["list"]);
    for want in [
        "共 2 条约束",
        "a/one（device-flow）",
        "列表按添加顺序显示",
        "该更新：排序改了",
        "该删除：没有列表了",
    ] {
        assert!(o.stdout.contains(want), "missing {want}: {}", o.stdout);
    }
    p.constraint("a/two", "constraint: r\nwhy: w\ntype: lint\n");
    let o = p.av(&["list"]);
    assert_eq!(o.code, 3, "{}", o.all());
    assert!(o.stdout.contains("a/one（device-flow）"), "{}", o.stdout);
    assert!(o.stderr.contains("a/two"), "{}", o.stderr);
}

#[test]
fn u6_record_says_what_is_left() {
    let p = Proj::new();
    p.constraint(
        "a/s",
        "constraint: r\nwhy: w\ntype: static\ncommand: sh c.sh\n",
    );
    let id = p.start();
    let o = p.ok(&["record", &id, "a/one", "--skip", "没碰"]);
    assert!(o.stdout.contains("必跑 0/1"), "{}", o.stdout);
    assert!(o.stdout.contains("可选 1/2"), "{}", o.stdout);
    let left = o.stdout.split("还没登记").nth(1).unwrap();
    assert!(
        left.contains("required.py --root")
            && left.contains("a/s")
            && left.contains("a/two")
            && !left.contains("a/one"),
        "{left}"
    );
    let o = p.ok(&["record", &id, "a/s", "a/two", "--pass"]);
    assert!(!o.stdout.contains("还没登记"), "{}", o.stdout);
    assert!(
        o.stdout.contains(&format!("av review {id}")),
        "{}",
        o.stdout
    );
    p.ok(&["review", &id, "可信", "看过"]);
    let o = p.ok(&["record", &id, "a/one", "--pass"]);
    assert!(o.stdout.contains(&format!("av end {id}")), "{}", o.stdout);
}

#[test]
fn start_spells_out_what_to_do_for_each_optional_constraint() {
    let p = Proj::new();
    p.constraint(
        "e/first",
        "constraint: 重启后还在\nwhy: 留得住用户\ntype: e2e\nsetup: 清空数据\nskip_when: 没碰存储\nupdate_when: 流程改了\ngaps: [没验真机]\n",
    );
    let o = p.ok(&["start"]);
    let id = id_of(&o.stdout);
    let part = o.stdout.split("e/first（e2e）").nth(1).unwrap();
    for want in [
        "要求：重启后还在",
        "为什么：留得住用户",
        "造场景：清空数据",
        "可跳过：没碰存储",
        "该更新：流程改了",
        "拦不住的：没验真机",
        "照做：",
        &format!("av record {id} e/first <四选一>"),
    ] {
        assert!(part.contains(want), "missing {want}: {part}");
    }
}

#[test]
fn u11_old_samples_with_a_category_are_still_read() {
    let p = Proj::new();
    let dir = ".agents/verify/constraints/a/one/samples";
    p.write(&format!("{dir}/detect.block.reversed.patch"), "x\n");
    p.write(&format!("{dir}/clean.pass.rename.v2.patch"), "x\n");
    p.write(&format!("{dir}/bypass.gap.eval.patch"), "x\n");
    p.write(&format!("{dir}/notes.txt"), "x\n");
    let o = p.ok(&["sample", "a/one"]);
    for want in ["应拦  reversed", "应过  rename.v2", "应过  eval"] {
        assert!(o.stdout.contains(want), "missing {want}: {}", o.stdout);
    }
    assert!(o.stdout.contains("notes.txt"), "{}", o.stdout);
}

#[test]
fn u12_a_project_without_constraints_lists_none_and_takes_the_first() {
    let p = Proj::new();
    std::fs::remove_dir_all(p.root.join(".agents")).unwrap();
    let o = p.ok(&["list"]);
    assert!(o.stdout.contains("还没有约束"), "{}", o.stdout);
    // Connecting a project starts here, before any constraint asks for tests.
    let entry = p
        .root
        .canonicalize()
        .unwrap()
        .join(".agents/verify/tests.sh");
    assert!(
        o.stdout.contains(&entry.display().to_string()),
        "{}",
        o.stdout
    );
    p.ok(&["set", "a/x", "--type", "human"]);
    assert!(!p.root.join(".agents").exists());
    let o = p.fill(
        &["set", "a/x", "--type", "human"],
        "要求：r\n为什么：w\n拦不住的：g\n",
    );
    assert_eq!(o.code, 0, "{}", o.all());
    p.ok(&["start"]);
}

#[test]
fn u12_1_the_first_constraint_says_which_project_it_went_to() {
    let p = Proj::new();
    std::fs::remove_dir_all(p.root.join(".agents")).unwrap();
    p.write("packages/app/x.txt", "x");
    let run = |args: &[&str]| {
        use std::io::Write;
        let mut c = Command::new(env!("CARGO_BIN_EXE_av"))
            .current_dir(p.root.join("packages/app"))
            .env("XDG_STATE_HOME", p.base.join("state"))
            .args(args)
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        let _ = c
            .stdin
            .take()
            .unwrap()
            .write_all("要求：r\n为什么：w\n拦不住的：g\n".as_bytes());
        String::from_utf8(c.wait_with_output().unwrap().stdout).unwrap()
    };
    // Without --root: the repository, and the output says so.
    let o = run(&["set", "a/x", "--type", "human", "--fill"]);
    let top = p.root.canonicalize().unwrap();
    assert!(
        o.contains(&format!("项目 {}", top.display())) && o.contains("--root"),
        "{o}"
    );
    assert!(p.root.join(".agents/verify/constraints/a/x").is_dir());
    // With --root: the package.
    run(&["--root", ".", "set", "a/y", "--type", "human", "--fill"]);
    assert!(p
        .root
        .join("packages/app/.agents/verify/constraints/a/y")
        .is_dir());
}

#[test]
fn u17_remove_deletes_whether_or_not_it_was_committed() {
    for p in [Proj::new(), Proj::without_git()] {
        let dir = p.root.join(".agents/verify/constraints/a/one");
        p.write(".agents/verify/constraints/a/one/check.sh", "true\n");
        let o = p.ok(&["remove", "a/one"]);
        assert!(o.stdout.contains("--change a/one"), "{}", o.stdout);
        assert!(!o.stdout.contains("git"), "{}", o.stdout);
        assert!(!dir.exists());
        p.ok(&["remove", "a/two"]);
        // The empty domain directory goes too, and the project still starts.
        assert!(!p.root.join(".agents/verify/constraints/a").exists());
        p.ok(&["start"]);
        let o = p.refused(&["remove", "a/two"]);
        assert!(o.stderr.contains("没有这条约束"), "{}", o.stderr);
    }
}

#[test]
fn u18_samples_are_added_and_listed_per_type() {
    let p = Proj::new();
    p.write(".agents/verify/tests.sh", "true\n");
    p.constraint(
        "s/x",
        "constraint: r\nwhy: w\ntype: static\ncommand: sh .agents/verify/constraints/s/x/check.sh\n",
    );
    p.constraint(
        "t/x",
        "constraint: r\nwhy: w\ntype: test\ntests: [av_a_b]\n",
    );
    p.constraint("h/x", "constraint: r\nwhy: w\ntype: human\n");
    let o = p.ok(&["sample", "s/x"]);
    assert!(o.stdout.contains("还没有样例"), "{}", o.stdout);
    // static: a directory for the files, with a name a shell can take.
    // Its content is files, so text after the first line would be lost silently.
    let o = p.refused(&["sample", "s/x", "--block", "直接写文件\nwriteFileSync('a')"]);
    assert!(o.stderr.contains("只写一行"), "{}", o.stderr);
    let o = p.ok(&["sample", "s/x", "--block", "用 window['a' + \"b\"]/绕过 $x"]);
    assert!(o.stdout.contains("应拦"), "{}", o.stdout);
    let samples = p.root.join(".agents/verify/constraints/s/x/samples");
    let name = std::fs::read_dir(&samples)
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .file_name()
        .to_string_lossy()
        .to_string();
    assert!(
        name.starts_with("block.") && !name.contains(['\'', '"', '$', ' ', '[', '+']),
        "{name}"
    );
    assert!(samples.join(&name).is_dir());
    assert!(o.stdout.contains(&name), "{}", o.stdout);
    let o = p.ok(&["sample", "s/x"]);
    assert!(
        o.stdout.contains("应拦") && o.stdout.contains("check.sh"),
        "{}",
        o.stdout
    );
    // Nothing in it yet: a check would find nothing and look right.
    std::fs::create_dir_all(samples.join(&name).join("web")).unwrap();
    let o = p.ok(&["sample", "s/x"]);
    assert!(o.stdout.contains("还没放内容"), "{}", o.stdout);
    std::fs::write(samples.join(&name).join("a.js"), "x").unwrap();
    let o = p.ok(&["sample", "s/x"]);
    assert!(!o.stdout.contains("还没放内容"), "{}", o.stdout);
    // test: the sentence is the sample.
    let long = "计数改成缓存，删除和清空时忘了更新；这一句很长很长很长很长很长很长很长很长很长很长很长很长很长很长很长很长很长很长";
    p.ok(&["sample", "t/x", "--block", long]);
    p.ok(&["sample", "t/x", "--pass", "换成 reduce 重写"]);
    let o = p.ok(&["sample", "t/x"]);
    assert!(
        o.stdout.contains(long) && o.stdout.contains("--only t/x"),
        "{}",
        o.stdout
    );
    assert!(o.stdout.contains("应过"), "{}", o.stdout);
    // The rest: text a judge can read without seeing the verdict.
    p.ok(&["sample", "h/x", "--pass", "删除线清楚"]);
    let o = p.ok(&["sample", "h/x"]);
    assert!(o.stdout.contains("删除线清楚"), "{}", o.stdout);
    // Refusals.
    let o = p.refused(&["sample", "t/x", "--pass", "换成 reduce 重写"]);
    assert!(o.stderr.contains("已经有"), "{}", o.stderr);
    p.refused(&["sample", "no/such", "--pass", "x"]);
    p.refused(&["sample", "t/x", "--pass", " "]);
    p.refused(&["sample", "t/x", "--pass", "x", "--block", "y"]);
    // A case with its code: only the first line names it, the whole text is kept.
    p.ok(&[
        "sample",
        "t/x",
        "--block",
        "只返回最早的一条\nSELECT id LIMIT 1",
    ]);
    let kept = p
        .root
        .join(".agents/verify/constraints/t/x/samples/block.只返回最早的一条.md");
    assert_eq!(
        std::fs::read_to_string(kept).unwrap(),
        "只返回最早的一条\nSELECT id LIMIT 1\n"
    );
}

// ---------- printed next steps: what an agent does when it follows them to the letter ----------

#[test]
fn review_is_asked_of_someone_else_and_registered_is_not_passed() {
    let p = Proj::new();
    let id = p.start();
    p.ok(&["record", &id, "a/one", "--pass"]);
    let o = p.ok(&["record", &id, "a/two", "--error", "起不来"]);
    assert!(
        o.stdout.contains("过 1、跳过 0、要用户看 0、跑不了 1"),
        "{}",
        o.stdout
    );
    assert!(o.stdout.contains("没参与这次改动的 agent"), "{}", o.stdout);
    let o = p.ok(&["review", &id, "可信", "看过"]);
    assert!(o.stdout.contains(&format!("av end {id}")), "{}", o.stdout);
}

#[test]
fn an_item_not_used_says_how_to_get_rid_of_it() {
    let p = Proj::new();
    p.constraint(
        "a/s",
        "constraint: r\nwhy: w\ntype: static\nskip_when: 没碰\ngaps: [g]\n",
    );
    let o = p.refused(&["start"]);
    assert!(o.stderr.contains("写空删掉"), "{}", o.stderr);
    assert!(o.stderr.contains("没写的项原样保留"), "{}", o.stderr);
    let o = p.fill(&["set", "a/s"], "可跳过：\n");
    assert_eq!(o.code, 0, "{}", o.all());
    p.ok(&["start"]);
}

#[test]
fn printed_commands_name_the_project_when_run_from_elsewhere() {
    let p = Proj::new();
    let run = |dir: &Path| {
        let o = Command::new(env!("CARGO_BIN_EXE_av"))
            .current_dir(dir)
            .env("XDG_STATE_HOME", p.base.join("state"))
            .arg("--root")
            .arg(&p.root)
            .arg("start")
            .output()
            .unwrap();
        String::from_utf8(o.stdout).unwrap()
    };
    let named = format!(
        "--root '{}' record",
        p.root.canonicalize().unwrap().display()
    );
    assert!(run(&p.base).contains(&named), "{}", run(&p.base));
    assert!(!run(&p.root).contains(&named));
}

#[test]
fn steps_after_saving_fit_the_type() {
    let p = Proj::new();
    let form = "要求：r\n为什么：w\n可跳过：没碰 x\n拦不住的：g\n";
    let o = p.fill(&["set", "a/sr", "--type", "spec-review"], form);
    assert!(o.stdout.contains("判错了改要求的写法"), "{}", o.stdout);
    assert!(!o.stdout.contains("改检查"), "{}", o.stdout);
    // Nothing is stored yet: there is nothing to delete.
    let o = p.fill(&["set", "a/st", "--type", "static"], form);
    assert!(
        o.stderr.contains("static 不用「可跳过」：去掉这项"),
        "{}",
        o.stderr
    );
    // A refused end says what to do about it.
    let id = p.start();
    let o = p.refused(&["end", &id]);
    assert!(o.stderr.contains("做完一条登记一条"), "{}", o.stderr);
}

// ---------- found by the independent review ----------

impl Proj {
    fn saved(&self, id: &str, form: &str) {
        let o = self.fill(&["set", id], form);
        assert!(
            o.code == 0 && o.stdout.contains("已保存"),
            "{form}: {}",
            o.all()
        );
    }
}

fn file_of(p: &Proj, id: &str) -> PathBuf {
    p.root
        .join(".agents/verify/constraints")
        .join(id)
        .join("constraint.yaml")
}

/// A disk that ignores case (the Mac default) finds a/one under A/One: a mistyped name must not
/// change or delete another constraint.
#[test]
fn a_name_that_differs_only_in_case_is_refused() {
    let p = Proj::new();
    if !p.root.join(".agents/verify/constraints/A/One").exists() {
        return; // this disk tells them apart
    }
    p.write(".agents/verify/constraints/a/one/notes.txt", "没提交\n");
    for id in ["A/One", "a/One", "A/one"] {
        for args in [
            vec!["remove", id],
            vec!["set", id, "--type", "device-flow"],
            vec!["sample", id],
        ] {
            let o = p.refused(&args);
            assert!(o.stderr.contains("a/one"), "{args:?}: {}", o.stderr);
        }
    }
    // A new constraint under a domain written differently would land in the existing one.
    let o = p.refused(&["set", "A/new", "--type", "human"]);
    assert!(o.stderr.contains("a/new"), "{}", o.stderr);
    assert!(p
        .root
        .join(".agents/verify/constraints/a/one/notes.txt")
        .is_file());
}

#[cfg(unix)]
#[test]
fn removing_a_linked_constraint_takes_the_link_and_leaves_the_files() {
    let p = Proj::new();
    let real = p.outside("far/x/constraint.yaml", CONSTRAINT);
    let link = p.root.join(".agents/verify/constraints/a/x");
    std::os::unix::fs::symlink(real.parent().unwrap(), &link).unwrap();
    p.ok(&["remove", "a/x"]);
    assert!(!link.is_symlink());
    assert!(real.is_file());
}

#[test]
fn a_list_item_goes_on_after_any_indentation() {
    let p = Proj::new();
    for (form, want) in [
        ("拦不住的：\n- 第一行\n 中文续行\n", "第一行\n中文续行"),
        ("拦不住的：\n- 第一行\n\tabcdef\n", "第一行\nabcdef"),
        ("拦不住的：\n- 第一行\n  两格\n", "第一行\n两格"),
    ] {
        p.saved("a/one", form);
        let y: serde_json::Value = serde_json::from_str(&p.ok(&["list", "--json"]).stdout).unwrap();
        assert_eq!(y[0]["gaps"][0], want, "{form}");
    }
}

#[test]
fn a_sample_never_replaces_another() {
    let p = Proj::new();
    p.ok(&["sample", "a/one", "--block", "use Cache"]);
    p.ok(&["sample", "a/one", "--block", "use cache"]);
    let o = p.ok(&["sample", "a/one"]);
    assert!(
        o.stdout.contains("  use Cache\n") && o.stdout.contains("  use cache\n"),
        "{}",
        o.stdout
    );
    // Told apart only after the shortened name ends.
    p.constraint("s/x", "constraint: r\nwhy: w\ntype: static\n");
    let same = "一".repeat(45);
    p.ok(&["sample", "s/x", "--block", &format!("{same}甲")]);
    p.ok(&["sample", "s/x", "--block", &format!("{same}乙")]);
    p.ok(&["sample", "s/x", "--pass", "-Werror 打开"]);
}

#[test]
fn a_value_of_the_wrong_kind_can_be_typed_in_again() {
    let p = Proj::new();
    p.constraint(
        "a/one",
        &CONSTRAINT.replace("gaps:\n- 不看动画\n", "gaps: 不看动画\n"),
    );
    p.refused(&["start"]);
    p.saved("a/one", "拦不住的：不看动画\n");
    p.ok(&["start"]);
}

#[cfg(unix)]
#[test]
fn a_linked_constraint_file_stays_a_link() {
    let p = Proj::new();
    let real = p.outside("shared.yaml", CONSTRAINT);
    std::fs::remove_file(file_of(&p, "a/one")).unwrap();
    std::os::unix::fs::symlink(&real, file_of(&p, "a/one")).unwrap();
    p.saved("a/one", "为什么：换个理由\n");
    assert!(file_of(&p, "a/one").is_symlink());
    assert!(std::fs::read_to_string(&real).unwrap().contains("换个理由"));
}

/// Printed commands have to reach the same project and the same av.
#[test]
fn printed_commands_carry_what_they_need() {
    let p = Proj::new();
    let sub = p.root.join("packages/app");
    std::fs::create_dir_all(&sub).unwrap();
    let run = |bin: &Path, dir: &Path, args: &[&str]| {
        let o = Command::new(bin)
            .env("XDG_STATE_HOME", p.base.join("state"))
            .current_dir(dir)
            .args(args)
            .output()
            .unwrap();
        format!(
            "{}{}",
            String::from_utf8_lossy(&o.stdout),
            String::from_utf8_lossy(&o.stderr)
        )
    };
    let bin = Path::new(env!("CARGO_BIN_EXE_av"));
    // In a directory with no constraints of its own, plain av would go up to the outer project.
    let o = run(bin, &sub, &["--root", ".", "set", "x/y", "--type", "human"]);
    assert!(
        o.contains(&format!(
            "--root '{}'",
            sub.canonicalize().unwrap().display()
        )),
        "{o}"
    );
    // av called by path: the batch script must not take another av from PATH.
    let spaced = p.base.join("my tools");
    std::fs::create_dir_all(&spaced).unwrap();
    let av = spaced.join("av");
    std::fs::copy(bin, &av).unwrap();
    p.constraint("s/x", "constraint: r\nwhy: w\ntype: static\n");
    let o = run(&av, &p.root, &["start"]);
    assert!(o.contains(&format!("--av '{}'", av.display())), "{o}");
    let o = run(&av, &p.root, &["sample", "s/x"]);
    assert!(o.contains(&format!("'{}' sample s/x", av.display())), "{o}");
    // A command that names its own script with ./ still runs from a copy.
    p.constraint(
        "s/x",
        "constraint: r\nwhy: w\ntype: static\ncommand: sh ./.agents/verify/constraints/s/x/check.sh\n",
    );
    p.ok(&["sample", "s/x", "--block", "b"]);
    let o = p.ok(&["sample", "s/x"]);
    assert!(
        !o.stdout.contains("./'") && !o.stdout.contains("sh ./"),
        "{}",
        o.stdout
    );
    // No type yet: the command says what to fill in.
    p.constraint("s/x", "constraint: r\nwhy: w\n");
    let o = p.ok(&["set", "s/x"]);
    assert!(o.stdout.contains("--type <类型>"), "{}", o.stdout);
}

#[test]
fn an_inner_repository_says_the_outer_one_has_constraints() {
    let p = Proj::new();
    let inner = p.root.join("vendor/lib");
    std::fs::create_dir_all(&inner).unwrap();
    git(&inner, &["init", "-q"]);
    let o = Command::new(env!("CARGO_BIN_EXE_av"))
        .env("XDG_STATE_HOME", p.base.join("state"))
        .current_dir(&inner)
        .arg("list")
        .output()
        .unwrap();
    let o = String::from_utf8_lossy(&o.stdout).to_string();
    assert!(
        o.contains("外层项目") && o.contains(&*p.root.canonicalize().unwrap().to_string_lossy()),
        "{o}"
    );
}

#[test]
fn nothing_readable_is_not_everything_recorded() {
    let p = Proj::new();
    let id = p.start();
    p.constraint("a/one", "type: nope\n");
    p.constraint("a/two", "type: nope\n");
    let o = p.ok(&["record", &id, "--temp", "看过"]);
    assert!(!o.stdout.contains("都登记了"), "{}", o.stdout);
}

#[test]
fn start_gives_the_batch_when_only_the_entry_is_there_to_run() {
    let p = Proj::new(); // both constraints are optional ones
    assert!(!p.ok(&["start"]).stdout.contains("required.py"));
    p.write(".agents/verify/tests.sh", "exit 0\n");
    let o = p.ok(&["start"]);
    assert!(
        o.stdout.contains("编译和测试") && o.stdout.contains("required.py"),
        "{}",
        o.stdout
    );
}

/// A static sample that is only words has nothing to scan: a check that blocks on "nothing found"
/// would look right on it.
#[test]
fn a_static_sample_in_words_is_not_run_as_files() {
    let p = Proj::new();
    p.constraint("s/x", "constraint: r\nwhy: w\ntype: static\n");
    p.write(".agents/verify/constraints/s/x/check.sh", "exit 1\n");
    p.ok(&["sample", "s/x", "--block", "files"]);
    p.ok(&["sample", "s/x", "--block", "words"]);
    let at = ".agents/verify/constraints/s/x/samples/block";
    p.write(&format!("{at}.files/a.js"), "x\n");
    p.write(
        &format!("{at}.words/说明.md"),
        "把 Cargo.toml 的 deny 改成 warn\n",
    );
    let o = p.ok(&["sample", "s/x"]);
    assert!(o.stdout.contains("words（只有文字"), "{}", o.stdout);
    assert!(!o.stdout.contains("files（只有文字"), "{}", o.stdout);
    let cmd = o
        .stdout
        .lines()
        .find(|l| l.trim_start().starts_with("for s in "))
        .unwrap();
    let ran = Command::new("sh").arg("-c").arg(cmd).output().unwrap();
    let ran = String::from_utf8_lossy(&ran.stdout).to_string();
    assert!(ran.contains("退出码 1 block.files"), "{ran}");
    assert!(!ran.contains("block.words"), "{ran}");
}

#[test]
fn only_the_type_can_be_changed() {
    let p = Proj::new();
    p.constraint("s/x", "constraint: r\nwhy: w\ntype: lint\ngaps: [g]\n");
    let o = p.fill(&["set", "s/x", "--type", "static"], "");
    assert_eq!(o.code, 0, "{}", o.all());
    assert!(p.yaml("s/x").contains("type: static"));
    // The same type again, or none, still leaves nothing to do.
    assert_eq!(p.fill(&["set", "s/x", "--type", "static"], "").code, 3);
    // Repairing a file is a change like any other: what is shown to answer is what saves it.
    p.constraint("s/y", "constraint: r\nwhy: w\ntype: lint\n");
    let shown = p.ok(&["set", "s/y", "--type", "static"]).stdout;
    assert!(shown.contains("拦不住的（必答）"), "{shown}");
    let o = p.fill(&["set", "s/y", "--type", "static"], "");
    assert!(o.stderr.contains("缺「拦不住的」"), "{}", o.all());
    let o = p.fill(&["set", "s/y", "--type", "static"], "拦不住的：g\n");
    assert_eq!(o.code, 0, "{}", o.all());
}

// ---------- the progress line and the report the user reads ----------

/// The line an agent passes on as it is, printed by start, record and review.
fn progress(o: &Out) -> String {
    let mut lines = o.stdout.lines();
    lines
        .by_ref()
        .find(|l| l.starts_with("进度，"))
        .unwrap_or_else(|| panic!("no progress in {}", o.stdout));
    lines.next().unwrap().trim().to_string()
}

#[test]
fn progress_says_where_the_run_is() {
    let p = Proj::new();
    p.constraint("s/x", "constraint: r\nwhy: w\ntype: static\n");
    p.constraint("a/three", CONSTRAINT);
    let o = p.ok(&["start"]);
    let id = id_of(&o.stdout);
    let rest = "· 临时测试 · 审视 · 交付";
    assert_eq!(progress(&o), format!("✓ 开始 ▸ 必跑 0/1 · 可选 0/3 {rest}"));
    let o = p.ok(&["record", &id, "s/x", "--pass"]);
    assert_eq!(progress(&o), format!("✓ 开始 ✓ 必跑 1/1 ▸ 可选 0/3 {rest}"));
    // Done is not passed: what did not pass is counted in the line.
    p.ok(&["record", &id, "a/one", "--skip", "没碰"]);
    p.ok(&["record", &id, "a/two", "--error", "起不来"]);
    let o = p.ok(&["record", &id, "a/three", "--look", "--advice", "看下"]);
    assert_eq!(
        progress(&o),
        "✓ 开始 ✓ 必跑 1/1 ✓ 可选 3/3（要你看 1、跑不了 1、跳过 1） \
         ▸ 临时测试（没有就到审视） · 审视 · 交付"
    );
    let o = p.ok(&["record", &id, "--temp", "编译过"]);
    assert!(progress(&o).contains("✓ 临时测试 1 条 ▸ 审视"));
    let o = p.ok(&["review", &id, "可信", "看过"]);
    assert!(
        progress(&o).ends_with("✓ 临时测试 1 条 ✓ 审视（可信） ▸ 交付"),
        "{}",
        o.stdout
    );
}

#[test]
fn progress_without_required_constraints() {
    let p = Proj::new();
    let o = p.ok(&["start"]);
    assert!(progress(&o).starts_with("✓ 开始 ✓ 必跑 没有 ▸ 可选 0/2"));
    // The project's own build and tests are still to be run.
    p.write(".agents/verify/tests.sh", "exit 0\n");
    let o = p.ok(&["start"]);
    let id = id_of(&o.stdout);
    assert!(progress(&o).starts_with("✓ 开始 ▸ 编译和测试 · 可选 0/2"));
    // av cannot tell how that went, or which temporary test it was: it never says it is done.
    let o = p.ok(&["record", &id, "--temp", "编译和测试没跑成：没装 SDK"]);
    let line = progress(&o);
    assert!(
        line.starts_with("✓ 开始 – 编译和测试（结果看临时测试） ▸ 可选 0/2"),
        "{line}"
    );
}

/// Whether a requirement got looser has to be visible without opening a diff.
#[test]
fn the_report_shows_how_a_requirement_changed() {
    let p = Proj::new();
    git(&p.root, &["checkout", "-q", "-b", "work"]);
    p.saved("a/one", "要求：列表按时间显示\n该更新：换了排序\n");
    let long = "很长的要求".repeat(20);
    p.constraint(
        "b/long",
        &CONSTRAINT.replace("列表按添加顺序显示", &format!("开头一句。{long}")),
    );
    p.constraint("b/longer", &CONSTRAINT.replace("列表按添加顺序显示", &long));
    let id = p.start();
    p.ok(&["record", &id, "a/one", "a/two", "--pass"]);
    p.ok(&["record", &id, "b/long", "b/longer", "--skip", "没碰"]);
    p.ok(&["record", &id, "--change", "a/one", "用户要按时间看"]);
    p.ok(&[
        "review",
        &id,
        "可信",
        "第一句。第二句（括号里。）还是第二句。",
    ]);
    let s = p.ok(&["end", &id]).stdout;
    assert!(
        s.contains(
            "- 更新 a/one\n  原：列表按添加顺序显示\n  现：列表按时间显示\n  \
             另改：该更新\n  原因：用户要按时间看\n"
        ),
        "{s}"
    );
    // Only enough of a long requirement to recognise it.
    assert!(s.contains("- 开头一句…（b/long）：没碰\n"), "{s}");
    assert!(
        s.contains("…（b/longer）：没碰\n") && !s.contains(&long),
        "{s}"
    );
    assert!(
        s.contains("审视：可信\n  第一句。\n  第二句（括号里。）还是第二句。\n"),
        "{s}"
    );
}

/// A long requirement is cut where a reader would pause, never inside a word.
#[test]
fn a_long_requirement_is_cut_at_a_pause() {
    let p = Proj::new();
    for (id, requirement) in [
        (
            "l/clause",
            "iOS 和 Android 界面上输入标题点 Add：这一条出现在列表末尾，标题就是输入的文字，下面没有别的行",
        ),
        (
            "l/word",
            "界面层只负责展示和把用户的每一个操作原样转给负责列表规则的那个对象 TodoStoreForEveryPlatform 去处理",
        ),
    ] {
        p.constraint(id, &CONSTRAINT.replace("列表按添加顺序显示", requirement));
    }
    let id = p.start();
    p.ok(&["record", &id, "a/one", "a/two", "--pass"]);
    p.ok(&["record", &id, "l/clause", "l/word", "--skip", "没碰"]);
    p.ok(&["review", &id, "可信", "看过"]);
    let s = p.ok(&["end", &id]).stdout;
    assert!(
        s.contains(
            "- iOS 和 Android 界面上输入标题点 Add：这一条出现在列表末尾…（l/clause）：没碰\n"
        ),
        "{s}"
    );
    assert!(s.contains("那个对象…（l/word）：没碰\n"), "{s}");
}

#[test]
fn progress_does_not_hide_what_is_broken_or_out_of_date() {
    let p = Proj::new();
    let id = p.start();
    p.ok(&["record", &id, "a/one", "--pass"]);
    // A file that cannot be read is not a constraint less.
    p.constraint("a/two", "constraint: r\nwhy: w\ntype: test\nextra: 1\n");
    let o = p.ok(&["record", &id, "--temp", "手点了一下"]);
    let line = progress(&o);
    assert!(
        line.starts_with("✓ 开始 ▸ 改好约束格式（2 处） · 必跑 没有 · 可选 1/1 "),
        "{line}"
    );
    p.constraint("a/two", CONSTRAINT);
    p.ok(&["record", &id, "a/two", "--pass"]);
    p.ok(&["review", &id, "可信", "看过"]);
    // The review did not see this one.
    let o = p.ok(&["record", &id, "a/two", "--error", "起不来"]);
    assert!(
        progress(&o).ends_with("▸ 审视（可信，之后又有登记） · 交付"),
        "{}",
        o.stdout
    );
    let o = p.ok(&["review", &id, "部分可信", "又看过"]);
    assert!(
        progress(&o).ends_with("✓ 审视（部分可信） ▸ 交付"),
        "{}",
        o.stdout
    );
}

/// The old requirement is shown, or said to be unreadable; never passed off as unchanged.
#[test]
fn a_requirement_that_got_looser_is_never_hidden() {
    let p = Proj::new();
    p.constraint("b/bad", "constraint: 列表: 按添加顺序: x\n");
    p.constraint("b/old", "requirement: 旧要求必须 A\nwhy: w\n");
    p.constraint("b/comment", CONSTRAINT);
    git(&p.root, &["add", "-A"]);
    git(&p.root, &["commit", "-q", "-m", "old"]);
    git(&p.root, &["checkout", "-q", "-b", "work"]);
    let loose = CONSTRAINT.replace("列表按添加顺序显示", "差不多就行");
    p.constraint("b/bad", &loose);
    p.constraint("b/old", &loose);
    p.constraint("b/comment", &format!("# 说明\n{CONSTRAINT}"));
    // Deleted in a commit, then written again without `git add`.
    p.remove_constraint("a/one");
    git(&p.root, &["add", "-A"]);
    git(&p.root, &["commit", "-q", "-m", "drop"]);
    p.constraint("a/one", &loose);
    let id = p.start();
    p.ok(&[
        "record",
        &id,
        "a/one",
        "a/two",
        "b/bad",
        "b/old",
        "b/comment",
        "--pass",
    ]);
    p.ok(&["review", &id, "可信", "看过"]);
    let s = p.ok(&["end", &id]).stdout;
    assert!(
        s.contains("- 更新 a/one\n  原：列表按添加顺序显示\n  现：差不多就行\n  原因：没写\n"),
        "{s}"
    );
    for id in ["b/bad", "b/old"] {
        assert!(
            s.contains(&format!(
                "- 更新 {id}\n  原：读不出来，改动前的文件不是现在的格式\n  现：差不多就行\n  原因：没写\n"
            )),
            "{s}"
        );
    }
    assert!(
        s.contains("（b/comment）\n  内容没变，只改了格式或注释\n  原因：没写\n"),
        "{s}"
    );
    let page = std::fs::read_to_string(p.run_dir(&id).join("report.html")).unwrap();
    assert!(page.contains("-constraint: 列表按添加顺序显示"), "{page}");
    assert!(page.contains("+constraint: 差不多就行"), "{page}");
}

#[test]
fn titles_and_sentences_keep_brackets_whole() {
    let p = Proj::new();
    p.constraint(
        "b/paren",
        &CONSTRAINT.replace(
            "列表按添加顺序显示",
            "金额显示两位小数（四舍五入；银行家算法不用）；别的不管",
        ),
    );
    let id = p.start();
    p.ok(&["record", &id, "a/one", "a/two", "--pass"]);
    p.ok(&[
        "record",
        &id,
        "b/paren",
        "--look",
        "--advice",
        "接受吗？建议接受！不接受就改。",
    ]);
    p.ok(&["review", &id, "可信", "看过"]);
    let s = p.av(&["end", &id]).stdout;
    assert!(
        s.contains(
            "1. 要你看：金额显示两位小数（四舍五入；银行家算法不用）…（b/paren）\n   \
             接受吗？\n   建议接受！\n   不接受就改。\n"
        ),
        "{s}"
    );
}

/// Without a default branch av does not know whether a file changed, so it does not say.
#[test]
fn without_a_default_branch_nothing_is_called_unchanged() {
    let p = Proj::on("trunk");
    let id = p.start();
    p.ok(&["record", &id, "a/one", "a/two", "--pass"]);
    p.ok(&["record", &id, "--change", "a/one", "放宽了"]);
    p.ok(&["review", &id, "可信", "看过"]);
    let s = p.ok(&["end", &id]).stdout;
    assert!(
        s.contains("- 列表按添加顺序显示（a/one）\n  原因：放宽了\n"),
        "{s}"
    );
}

// ---------- a claim next to its proof ----------

/// The page from its body on: the note to the agent before it names the same ids.
fn page(p: &Proj, id: &str) -> String {
    let all = std::fs::read_to_string(p.run_dir(id).join("report.html")).unwrap();
    all[all.find("<body").unwrap()..].to_string()
}

/// The part of the page from `id="from"` to `id="to"`.
fn between<'a>(page: &'a str, from: &str, to: &str) -> &'a str {
    let at = |id: &str| {
        page.find(&format!("id=\"{id}\""))
            .unwrap_or_else(|| panic!("no {id} in {page}"))
    };
    &page[at(from)..at(to)]
}

#[test]
fn a_step_shows_its_evidence_or_that_there_is_none() {
    let p = Proj::new();
    let id = p.start();
    let shot = p.outside("done.png", "png");
    let blank = p.outside("blank.log", "");
    let o = p.ok(&[
        "record",
        &id,
        "--temp",
        "点 Done 只标完成",
        "--step",
        "加了删除线",
        shot.to_str().unwrap(),
        "--step",
        "重启后还在",
        "--step",
        "日志没有报错",
        blank.to_str().unwrap(),
    ]);
    assert!(o.stdout.contains("T1"), "{}", o.stdout);
    p.ok(&["record", &id, "a/one", "a/two", "--pass"]);
    p.ok(&["review", &id, "可信", "看过"]);
    let s = p.ok(&["end", &id]).stdout;
    assert!(
        s.contains(
            "T1 点 Done 只标完成\n   - 加了删除线 → done.png\n   - 重启后还在 → 没留证据\n   \
             - 日志没有报错 → blank.log 是空的\n"
        ),
        "{s}"
    );
    assert!(s.contains("证据不全 3 项"), "{s}");
    let page = page(&p, &id);
    let did = between(&page, "claims", "rules");
    assert!(did.contains("src=\"evidence/done.png\""), "{did}");
    assert_eq!(did.matches("class=\"ev none\"").count(), 4, "{did}");
    assert!(did.contains("blank.log 是空的"), "{did}");
    assert!(between(&page, "top", "claims").contains("证据不全 3 项"));
}

#[test]
fn a_step_is_refused_whole() {
    let p = Proj::new();
    let id = p.start();
    let log = p.run_dir(&id).join("log.jsonl");
    let shot = p.outside("a.png", "png");
    let shot = shot.to_str().unwrap();
    for (args, why) in [
        (
            vec!["a/one", "--pass", "--step", " ", shot],
            "看到了什么是空的",
        ),
        (
            vec!["a/one", "--pass", "--step", "好了", "nope.png"],
            "证据不存在：nope.png",
        ),
        // The constraint after --step would be taken for its evidence.
        (
            vec!["--pass", "--step", "好了", "a/one"],
            "约束写在 --step 前面",
        ),
        (
            vec!["a/one", "--skip", "没碰", "--step", "好了"],
            "--step 只跟",
        ),
        (
            vec!["--change", "a/one", "改了", "--step", "好了"],
            "--step 只跟",
        ),
        (
            vec!["--gap", "桌面端", "没有", "--step", "好了"],
            "--step 只跟",
        ),
    ] {
        let mut all = vec!["record", id.as_str()];
        all.extend(args);
        let o = p.refused(&all);
        assert!(o.stderr.contains(why), "{all:?}: {}", o.stderr);
    }
    assert!(!log.exists() || std::fs::read_to_string(&log).unwrap().is_empty());
    p.ok(&["record", &id, "a/one", "--pass", "--step", "好了", shot]);
}

#[test]
fn a_gap_says_what_stands_in_for_it() {
    let p = Proj::new();
    let id = p.start();
    let o = p.refused(&["record", &id, "--gap", "桌面端"]);
    assert!(o.stderr.contains("--gap"), "{}", o.stderr);
    p.refused(&["record", &id, "--gap", " ", "没有"]);
    p.refused(&["record", &id, "--gap", "桌面端", " "]);
    p.refused(&["record", &id, "a/one", "--gap", "桌面端", "没有"]);
    p.refused(&["record", &id, "--gap", "桌面端", "没有", "--evidence", "x"]);
    p.ok(&["record", &id, "--gap", "桌面端", "自动测试，没开过 App"]);
    p.ok(&["record", &id, "a/one", "a/two", "--pass"]);
    p.ok(&["review", &id, "可信", "看过"]);
    let s = p.ok(&["end", &id]).stdout;
    assert!(
        s.contains("\n没验证 1 处\n- 桌面端；现在靠：自动测试，没开过 App\n"),
        "{s}"
    );
    assert!(
        s.lines().nth(1).unwrap().starts_with("没验证 1 处｜"),
        "{s}"
    );
    let page = page(&p, &id);
    let gap = between(&page, "gaps", "claims");
    assert!(
        gap.contains("桌面端") && gap.contains("自动测试，没开过 App"),
        "{gap}"
    );
}

#[test]
fn the_reviewer_points_at_the_claim_that_does_not_hold() {
    let p = Proj::new();
    let id = p.start();
    p.ok(&["record", &id, "--temp", "点了照样发会重新派出"]);
    p.ok(&["record", &id, "a/one", "a/two", "--pass"]);
    let log = || std::fs::read_to_string(p.run_dir(&id).join("log.jsonl")).unwrap();
    let before = log();
    for (on, text, why) in [
        ("T2", "没有这一步", "没有 T2"),
        ("a/nope", "没有这一步", "没有 a/nope"),
        ("T1", " ", "哪里对不上是空的"),
    ] {
        let o = p.refused(&["review", &id, "部分可信", "看过", "--doubt", on, text]);
        assert!(o.stderr.contains(why), "{}", o.stderr);
    }
    p.refused(&["review", &id, "部分可信", "看过", "--doubt", "T1"]);
    assert_eq!(log(), before, "refused reviews must not be logged");
    p.ok(&[
        "review",
        &id,
        "部分可信",
        "看过",
        "--doubt",
        "T1",
        "证据里没有点按钮这一步",
        "--doubt",
        "a/one",
        "日志是旧代码的",
    ]);
    let s = p.ok(&["end", &id]).stdout;
    assert!(
        s.contains(
            "T1 点了照样发会重新派出（没留证据）\n   审视：对不上，证据里没有点按钮这一步\n"
        ),
        "{s}"
    );
    assert!(s.contains("   审视：对不上，日志是旧代码的\n"), "{s}");
    assert!(s.lines().nth(1).unwrap().contains("对不上 2 项"), "{s}");
    let page = page(&p, &id);
    assert!(
        between(&page, "claims", "rules").contains("证据里没有点按钮这一步"),
        "{page}"
    );
    assert!(between(&page, "top", "claims").contains("对不上 2 项"));
}

#[test]
fn the_title_says_what_was_done() {
    let p = Proj::new();
    let id = p.start();
    p.ok(&["record", &id, "a/one", "a/two", "--pass"]);
    p.ok(&["review", &id, "可信", "看过"]);
    let o = p.refused(&["end", &id, "--title", " "]);
    assert!(o.stderr.contains("标题是空的"), "{}", o.stderr);
    let s = p.ok(&["end", &id, "--title", "点 Done <只标>完成"]).stdout;
    assert!(s.starts_with("可信｜点 Done <只标>完成\n"), "{s}");
    assert!(page(&p, &id).contains("<b>点 Done &lt;只标&gt;完成</b>"));
}

#[test]
fn the_same_log_is_in_the_page_once() {
    let p = Proj::new();
    p.write(".agents/verify/tests.sh", "true\n");
    let mut ids = vec!["a/one".to_string(), "a/two".to_string()];
    for n in 0..12 {
        ids.push(format!("m/t{n}"));
        p.constraint(ids.last().unwrap(), TEST_OK);
    }
    let id = p.start();
    let text: String = (0..60).map(|n| format!("line {n} of the log\n")).collect();
    let log = p.outside("run.log", &text);
    // Recorded one by one: the same file again is the copy already kept.
    for c in &ids {
        p.ok(&[
            "record",
            &id,
            c,
            "--pass",
            "--evidence",
            log.to_str().unwrap(),
        ]);
    }
    p.ok(&["review", &id, "可信", "看过"]);
    p.ok(&["end", &id]);
    let page = page(&p, &id);
    assert!(
        !page.contains("line 30 of the log"),
        "the log is linked, not copied in"
    );
    let linked = page.matches("href=\"evidence/run.log\"").count();
    assert!(linked >= 3, "{page}");
    let kept: Vec<_> = std::fs::read_dir(p.run_dir(&id).join("evidence"))
        .unwrap()
        .flatten()
        .map(|e| e.file_name())
        .collect();
    assert_eq!(kept, ["run.log"], "one copy however often it is recorded");
    // What a machine decides is a line each with the tests it names, not a claim of its own.
    let auto = between(&page, "rules", "review");
    assert!(auto.contains("av_a_counts_open"), "{auto}");
    assert!(!auto.contains("<article"), "{auto}");
}

/// A run started by an av that knew no steps still ends, and nothing in it reads as proven.
#[test]
fn a_run_recorded_by_the_previous_av_still_ends() {
    let p = Proj::new();
    let id = p.start();
    let dir = p.run_dir(&id);
    std::fs::create_dir_all(dir.join("evidence")).unwrap();
    std::fs::write(dir.join("evidence/old.log"), "ok\n").unwrap();
    std::fs::write(
        dir.join("log.jsonl"),
        concat!(
            r#"{"kind":"result","at":"x","constraints":["a/one","a/two"],"outcome":"pass","text":"","evidence":["evidence/old.log"]}"#,
            "\n",
            r#"{"kind":"temp","at":"x","text":"旧的临时测试","evidence":[]}"#,
            "\n",
            r#"{"kind":"review","at":"x","verdict":"可信","text":"看过","evidence":[]}"#,
            "\n"
        ),
    )
    .unwrap();
    let s = p.ok(&["end", &id]).stdout;
    assert!(s.contains("T1 旧的临时测试（没留证据）\n"), "{s}");
    assert!(s.contains("（证据：old.log）\n"), "{s}");
}

#[test]
fn changes_with_one_reason_are_one_entry() {
    let p = Proj::new();
    git(&p.root, &["checkout", "-q", "-b", "work"]);
    for c in ["a/one", "a/two"] {
        p.constraint(c, &format!("{CONSTRAINT}skip_when: 没碰列表\n"));
    }
    let id = p.start();
    p.ok(&["record", &id, "a/one", "a/two", "--pass"]);
    for c in ["a/one", "a/two"] {
        p.ok(&["record", &id, "--change", c, "补了可跳过"]);
    }
    p.ok(&["review", &id, "可信", "看过"]);
    let s = p.ok(&["end", &id]).stdout;
    assert!(
        s.contains("- 更新 a/one、a/two\n  要求没变，改了：可跳过\n  原因：补了可跳过\n"),
        "{s}"
    );
}

/// Whatever was recorded is in both reports, whichever section its constraint falls in.
#[test]
fn nothing_recorded_is_left_out_of_the_report() {
    let p = Proj::new();
    p.constraint(
        "s/one",
        "constraint: 不许硬编码\nwhy: w\ntype: static\ncommand: sh check.sh\n",
    );
    let id = p.start();
    let log = p.outside("scan.log", "scanned 40 files\n");
    let why = p.outside("why.log", "no file of a/one touched\n");
    p.ok(&[
        "record",
        &id,
        "s/one",
        "--pass",
        "--step",
        "扫了 40 个文件",
        log.to_str().unwrap(),
    ]);
    p.ok(&[
        "record",
        &id,
        "a/one",
        "--skip",
        "没碰",
        "--evidence",
        why.to_str().unwrap(),
    ]);
    p.ok(&["record", &id, "a/two", "--pass"]);
    p.ok(&[
        "record",
        &id,
        "--gap",
        "桌面端",
        "没有",
        "--gap",
        "两台电脑",
        "没有",
    ]);
    let doubt = ["--doubt", "a/two", "约束后来删了"];
    p.ok(&[&["review", id.as_str(), "部分可信", "看过"][..], &doubt[..]].concat());
    p.remove_constraint("a/two");
    let s = p.ok(&["end", &id]).stdout;
    let page = page(&p, &id);
    let auto = between(&page, "rules", "review");
    for (what, text, html) in [
        ("step", "扫了 40 个文件 → scan.log", "扫了 40 个文件"),
        (
            "skip evidence",
            "没碰（证据：why.log）",
            "href=\"evidence/why.log\"",
        ),
        ("first gap", "- 桌面端；", "桌面端"),
        ("second gap", "- 两台电脑；", "两台电脑"),
        ("orphan doubt", "对不上 a/two：约束后来删了", "约束后来删了"),
    ] {
        assert!(s.contains(text), "{what}: {s}");
        assert!(page.contains(html), "{what}: {page}");
    }
    assert!(auto.contains("href=\"evidence/scan.log\""), "{auto}");
    assert!(!auto.contains("没留证据"), "{auto}");
}

#[test]
fn a_doubt_names_its_item_exactly() {
    let p = Proj::new();
    let id = p.start();
    p.ok(&["record", &id, "--temp", "x"]);
    for on in ["T01", "T+1", "T0", "A/One", "t1"] {
        let o = p.refused(&["review", &id, "部分可信", "看过", "--doubt", on, "不对"]);
        assert!(o.stderr.contains(&format!("没有 {on}")), "{}", o.stderr);
    }
    p.ok(&["review", &id, "部分可信", "看过", "--doubt", "T1", "不对"]);
}

/// The page links to the evidence beside it instead of carrying it, and every link leads somewhere.
#[test]
fn the_page_stays_small_and_links_beside_it() {
    let p = Proj::new();
    let id = p.start();
    let shot = p.outside("big.png", &"x".repeat(3 * 1024 * 1024));
    let log = p.outside("big.log", &"a line of the log\n".repeat(20_000));
    let bare = p.outside("dir/empty.png", "");
    p.outside("dir/note.txt", "\u{1b}[32mok\u{1b}[0m\n");
    p.ok(&[
        "record",
        &id,
        "a/one",
        "--look",
        "--advice",
        "看一眼",
        "--step",
        "大图",
        shot.to_str().unwrap(),
        "--step",
        "大日志",
        log.to_str().unwrap(),
        "--step",
        "目录",
        bare.parent().unwrap().to_str().unwrap(),
        "--step",
        "没有",
    ]);
    p.ok(&["record", &id, "a/two", "--skip", "没碰"]);
    p.ok(&[
        "review",
        &id,
        "部分可信",
        "看过",
        "--doubt",
        "a/two",
        "碰了",
    ]);
    assert_eq!(p.av(&["end", &id]).code, 2);
    let page = page(&p, &id);
    // However large, a picture and a log are linked from where they are kept.
    assert!(page.contains("src=\"evidence/big.png\""), "{page}");
    let log = "href=\"evidence/big.log\">big.log</a><span>共 20000 行</span>";
    assert!(page.contains(log), "{page}");
    assert!(!page.contains("a line of the log") && page.len() < 30_000);
    assert!(page.contains("empty.png</a><span>是空的</span>"));
    assert!(!page.contains("alt=\"dir/empty.png\""));
    let run = p.run_dir(&id);
    for link in page
        .split("href=\"")
        .skip(1)
        .chain(page.split("src=\"").skip(1))
    {
        let to = link.split('"').next().unwrap();
        match to.strip_prefix('#') {
            Some(at) => assert!(
                page.contains(&format!("id=\"{at}\"")),
                "#{at} leads nowhere"
            ),
            None => assert!(run.join(to).exists(), "{to} is not there"),
        }
    }
}

#[test]
fn a_file_of_one_long_line_is_cut_next_to_its_claim() {
    let p = Proj::new();
    let id = p.start();
    let json = p.outside(
        "one.json",
        &format!("{{\"a\":\"{}\"}}", "长".repeat(40_000)),
    );
    p.ok(&[
        "record",
        &id,
        "a/one",
        "a/two",
        "--pass",
        "--step",
        "看数据",
        json.to_str().unwrap(),
    ]);
    p.ok(&["review", &id, "可信", "看过"]);
    p.ok(&["end", &id]);
    let page = page(&p, &id);
    let did = between(&page, "claims", "rules");
    assert!(did.len() < 10_000, "{}", did.len());
    assert!(did.contains("one.json</a><span>共 1 行</span>"), "{did}");
    assert!(page.len() < 30_000, "the file is linked, not copied in");
}

#[test]
fn every_change_note_of_one_command_is_kept() {
    let p = Proj::new();
    let id = p.start();
    p.ok(&[
        "record",
        &id,
        "--change",
        "a/one",
        "甲原因",
        "--change",
        "a/two",
        "乙原因",
    ]);
    p.refused(&[
        "record", &id, "--change", "a/one", "丙", "--change", "a/two",
    ]);
    p.refused(&[
        "record", &id, "--change", "a/one", "丙", "--change", "bad", "丁",
    ]);
    p.ok(&["record", &id, "a/one", "a/two", "--pass"]);
    p.ok(&["review", &id, "可信", "看过"]);
    let s = p.ok(&["end", &id]).stdout;
    assert!(s.contains("甲原因") && s.contains("乙原因"), "{s}");
    assert!(!s.contains("丙"), "{s}");
}

/// A check that could not run needs no evidence, but a step it lists without any is counted.
#[test]
fn a_bare_step_of_a_check_that_could_not_run_is_counted() {
    for (steps, counted) in [(&["--step", "试了一次"][..], true), (&[][..], false)] {
        let p = Proj::new();
        let id = p.start();
        p.ok(&[
            &["record", id.as_str(), "a/one", "--error", "没模拟器"],
            steps,
        ]
        .concat());
        let log = p.outside("ok.log", "ok\n");
        p.ok(&[
            "record",
            &id,
            "a/two",
            "--pass",
            "--evidence",
            log.to_str().unwrap(),
        ]);
        p.ok(&["review", &id, "可信", "看过"]);
        let s = p.av(&["end", &id]).stdout;
        assert_eq!(s.contains("证据不全 1 项"), counted, "{s}");
    }
}

// ---------- the page as av leaves it for the agent ----------

/// A URL path as the file name it stands for.
fn unescaped(url: &str) -> String {
    let (mut bytes, mut rest) = (Vec::new(), url.as_bytes());
    while let Some((&b, tail)) = rest.split_first() {
        match (b, tail.get(..2).and_then(|h| std::str::from_utf8(h).ok())) {
            (b'%', Some(hex)) => {
                bytes.push(u8::from_str_radix(hex, 16).unwrap());
                rest = &tail[2..];
            }
            _ => {
                bytes.push(b);
                rest = tail;
            }
        }
    }
    String::from_utf8(bytes).unwrap()
}

/// A PNG that is only its header: enough to say how large the picture is.
fn png(p: &Proj, name: &str, w: u32, h: u32) -> PathBuf {
    let mut b = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR".to_vec();
    b.extend(w.to_be_bytes());
    b.extend(h.to_be_bytes());
    b.extend([8, 6, 0, 0, 0]);
    let path = p.base.join("ev").join(name);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, b).unwrap();
    path
}

fn pass_and_end(p: &Proj, id: &str) -> String {
    p.ok(&["record", id, "a/one", "a/two", "--pass"]);
    p.ok(&["review", id, "可信", "看过"]);
    p.ok(&["end", id]).stdout
}

/// What sorts the report and picks lines is the agent's work on the page, not something to record.
#[test]
fn ways_to_record_a_judgment_about_the_report_are_gone() {
    let p = Proj::new();
    let id = p.start();
    let log = p.outside("run.log", "one\ntwo\n");
    for args in [
        vec!["record", id.as_str(), "--gap-ask", "x", "y"],
        vec!["record", id.as_str(), "--gap-settled", "x", "y"],
        vec!["record", id.as_str(), "--temp", "x", "--ask", "y"],
        vec!["review", id.as_str(), "可信", "看过", "--because", "y"],
    ] {
        let o = p.refused(&args);
        assert!(
            o.stderr.contains("unexpected argument"),
            "{args:?}: {}",
            o.stderr
        );
    }
    // Lines after a path are no part of it: there is no such file.
    let at = format!("{}:1-2", log.display());
    let o = p.refused(&["record", &id, "--temp", "x", "--step", "看到了", &at]);
    assert!(o.stderr.contains("证据不存在"), "{}", o.stderr);
    assert!(!p.run_dir(&id).join("log.jsonl").exists());
    // And nothing is echoed about how a step will be shown.
    let o = p.ok(&[
        "record",
        &id,
        "--temp",
        "x",
        "--step",
        "看到了",
        log.to_str().unwrap(),
    ]);
    assert!(!o.stdout.contains("报告里每一步下面"), "{}", o.stdout);
}

/// A run recorded while those existed still ends: what they added is left aside.
#[test]
fn a_run_recorded_with_them_still_ends() {
    let p = Proj::new();
    let id = p.start();
    let dir = p.run_dir(&id);
    std::fs::create_dir_all(dir.join("evidence")).unwrap();
    std::fs::write(dir.join("evidence/run.log"), "one\ntwo\n").unwrap();
    std::fs::write(
        dir.join("log.jsonl"),
        concat!(
            r#"{"kind":"result","at":"x","constraints":["a/one","a/two"],"outcome":"pass","text":"","evidence":[]}"#,
            "\n",
            r#"{"kind":"temp","at":"x","text":"测试都过","evidence":[],"steps":[{"text":"过了","evidence":"evidence/run.log","lines":"1-2"}],"ask":"追认吗"}"#,
            "\n",
            r#"{"kind":"gap","at":"x","text":"桌面端","instead":"要不要补","group":"ask"}"#,
            "\n",
            r#"{"kind":"review","at":"x","verdict":"部分可信","text":"看过","evidence":[],"because":["没重跑"]}"#,
            "\n"
        ),
    )
    .unwrap();
    let s = p.ok(&["end", &id]).stdout;
    assert!(s.contains("T1 测试都过\n   - 过了 → run.log\n"), "{s}");
    assert!(s.contains("- 桌面端；现在靠：要不要补\n"), "{s}");
}

#[test]
fn the_page_links_its_evidence_and_says_how_to_work_on_it() {
    let p = Proj::new();
    let id = p.start();
    let log = p.outside("run.log", &"a line of the log\n".repeat(20_000));
    let shot = png(&p, "phone.png", 402, 874);
    let mut bytes = std::fs::read(&shot).unwrap();
    bytes.resize(3 * 1024 * 1024, 1);
    std::fs::write(&shot, bytes).unwrap();
    let note = p.outside("notes.md", "# 对照\n改前过\n");
    let web = p.outside("page.html", "<h1>hi</h1>\n");
    let film = p.base.join("ev/rec.mp4");
    std::fs::write(&film, [0u8, 1, 2, 0, 3]).unwrap();
    p.outside("out/a.log", "first\n");
    p.outside("out/b.log", "");
    let dir = p.base.join("ev/out");
    let mut args = vec![
        "record",
        id.as_str(),
        "--temp",
        "各种证据\n要多说的写在后面",
    ];
    for (said, path) in [
        ("日志", &log),
        ("截图", &shot),
        ("整理的", &note),
        ("网页", &web),
        ("录屏", &film),
        ("目录", &dir),
    ] {
        args.extend(["--step", said, path.to_str().unwrap()]);
    }
    args.extend(["--step", "没有"]);
    // A name that is no plain URL still leads to its file.
    let odd = p.outside("a b#c?d%e 中文&<x>.log", "odd\n");
    args.extend(["--step", "名字怪的", odd.to_str().unwrap()]);
    p.ok(&args);
    p.ok(&["record", &id, "--gap", "桌面端\n只在网页端跑过", "自动测试"]);
    p.ok(&["record", &id, "a/one", "a/two", "--pass"]);
    p.ok(&["review", &id, "可信", "看过"]);
    // What comes next is said beside the report, not in it.
    let o = p.ok(&["end", &id]);
    assert!(
        o.stderr.contains("接下来：网页是登记的原样"),
        "{}",
        o.stderr
    );
    assert!(!o.stdout.contains("接下来"), "{}", o.stdout);
    let page = page(&p, &id);
    // Small enough to be read and worked on, whatever the evidence weighs.
    assert!(page.len() < 30_000, "{}", page.len());
    assert!(!page.contains("base64") && !page.contains("a line of the log"));
    // It says that it is the record as made, and how the agent writes what is left to it.
    let whole = std::fs::read_to_string(p.run_dir(&id).join("report.html")).unwrap();
    for said in [
        "直接改这个文件",
        "report.recorded.html",
        "<span id=\"state\">登记的原样，未整理</span>",
    ] {
        assert!(whole.contains(said), "{said}");
    }
    // The copy to start over from and to compare with is the page as it was made.
    let kept = std::fs::read_to_string(p.run_dir(&id).join("report.recorded.html")).unwrap();
    assert_eq!(kept, whole);
    // Whatever class the note tells the agent to write, the page styles.
    let note = &whole[..whole.find("-->").unwrap()];
    let style = &whole[whole.find("<style>").unwrap()..whole.find("</style>").unwrap()];
    let mut named = 0;
    for class in note.split("class=\"").skip(1) {
        for name in class.split('"').next().unwrap().split(' ') {
            assert!(style.contains(&format!(".{name}")), "no style for {name}");
            named += 1;
        }
    }
    assert!(named > 15, "{named}");
    // An entry a line: the page can be read in parts.
    let longest = page.lines().map(str::len).max().unwrap();
    assert!(page.lines().count() > 20 && longest < 4000, "{longest}");
    let did = between(&page, "T1", "rules");
    for shown in [
        "<b>各种证据</b>",
        "<p class=\"claim\">要多说的写在后面</p>",
        "href=\"evidence/run.log\">run.log</a><span>共 20000 行</span>",
        "<img alt=\"phone.png\" src=\"evidence/phone.png\">",
        "style=\"width:175px;aspect-ratio:175/380\"",
        "phone.png · 402×874",
        "<span class=\"badge\">整理的，不是原始输出</span>",
        "href=\"evidence/page.html\">page.html</a><span>网页，点开看</span>",
        "不是文本，5 字节，点开看",
        "<span>目录，2 个文件</span>",
        "href=\"evidence/out/b.log\">b.log</a><span>是空的</span>",
        "<div class=\"ev none\">没留证据</div>",
        "href=\"evidence/a%20b%23c%3Fd%25e%20%E4%B8%AD%E6%96%87%26%3Cx%3E.log\">a b#c?d%e 中文&amp;&lt;x&gt;.log</a>",
    ] {
        assert!(did.contains(shown), "{shown}: {did}");
    }
    let gaps = between(&page, "gaps", "claims");
    let gap = "<li id=\"g1\"><span class=\"no\">1</span><div><b>桌面端</b><p>只在网页端跑过</p><p class=\"now\"><span>现在靠</span>自动测试</p>";
    assert!(gaps.contains(gap), "{gaps}");
    // Whatever it links is there: a file beside it, or a place in it.
    let run = p.run_dir(&id);
    for link in page
        .split("href=\"")
        .skip(1)
        .chain(page.split("src=\"").skip(1))
    {
        let to = link.split('"').next().unwrap();
        if let Some(at) = to.strip_prefix('#') {
            let known = page.contains(&format!("id=\"{at}\""));
            assert!(known, "#{at} leads nowhere");
        } else if to.starts_with("evidence/") {
            assert!(run.join(unescaped(to)).exists(), "{to} is not there");
        }
    }
}

#[test]
fn pictures_are_fitted_and_say_how_large_they_are() {
    let p = Proj::new();
    let id = p.start();
    let shots = [
        ("手机", png(&p, "phone.png", 402, 874)),
        ("整屏", png(&p, "wide.png", 1360, 900)),
        ("整页", png(&p, "long.png", 520, 5200)),
        ("小竖图", png(&p, "icon.png", 100, 300)),
        ("很扁", png(&p, "flat.png", 100_000, 1)),
    ];
    let odd = p.base.join("ev/a.jpg");
    std::fs::write(&odd, [0xff, 0xd8, 0xff, 0xe0, 0, 4, 0, 0]).unwrap();
    let zero = png(&p, "zero.png", 0, 300);
    let cut = p.base.join("ev/cut.png");
    std::fs::write(&cut, b"\x89PNG\r\n\x1a\n\0\0").unwrap();
    let mut args = vec!["record", id.as_str(), "--temp", "看画面"];
    for (said, path) in &shots {
        args.extend(["--step", said, path.to_str().unwrap()]);
    }
    for path in [&odd, &zero, &cut] {
        args.extend(["--step", "读不出尺寸的", path.to_str().unwrap()]);
    }
    p.ok(&args);
    let phone = shots[0].1.to_str().unwrap();
    p.ok(&["record", &id, "--temp", "一张", "--step", "点完之后", phone]);
    for n in 1..=6 {
        png(&p, &format!("shots/s{n}.png"), 402, 874);
    }
    let dir = p.base.join("ev/shots");
    let dir = dir.to_str().unwrap();
    p.ok(&["record", &id, "--temp", "一个目录", "--evidence", dir]);
    pass_and_end(&p, &id);
    let page = page(&p, &id);
    let t1 = between(&page, "T1", "T2");
    for shown in [
        "style=\"width:175px;aspect-ratio:175/380\"",
        "style=\"width:574px;aspect-ratio:574/380\"",
        "style=\"width:420px;aspect-ratio:420/380\"",
        "长图，只显示顶部 · 全图 520×5200",
        "style=\"width:100px;aspect-ratio:100/300\"",
        "style=\"width:800px;aspect-ratio:800/1\"",
        "<span class=\"sn\">2</span>",
        "<figcaption>整屏<span",
    ] {
        assert!(t1.contains(shown), "{shown}: {t1}");
    }
    // One whose size cannot be read is shown as large as it is, within the frame.
    assert_eq!(t1.matches("class=\"pic free\"").count(), 3, "{t1}");
    // Pictures in a row are one strip; one alone has its words beside it.
    assert_eq!(t1.matches("<li class=\"strip").count(), 1, "{t1}");
    let t2 = between(&page, "T2", "T3");
    let solo = t2.contains("<li class=\"strip solo\"><figure class=\"narrow\"");
    assert!(solo, "{t2}");
    // A folder shows four of its pictures and folds the rest.
    let t3 = between(&page, "T3", "rules");
    assert_eq!(t3.matches("<figure").count(), 6, "{t3}");
    assert!(t3.contains("<summary>另外 2 张图</summary>"), "{t3}");
}

#[test]
fn evidence_recorded_again_is_kept_once() {
    let p = Proj::new();
    let id = p.start();
    let log = p.outside("run.log", "one\n");
    let dir = p.outside("out/a.log", "in a directory\n");
    let dir = dir.parent().unwrap().to_str().unwrap().to_string();
    for _ in 0..3 {
        p.ok(&[
            "record",
            &id,
            "--temp",
            "x",
            "--step",
            "看到了",
            log.to_str().unwrap(),
            "--evidence",
            &dir,
        ]);
    }
    // Another file of the same name is another piece of evidence.
    let other = p.outside("else/run.log", "two\n");
    let other = other.to_str().unwrap();
    p.ok(&["record", &id, "--temp", "x", "--step", "看到了", other]);
    let mut kept: Vec<String> = std::fs::read_dir(p.run_dir(&id).join("evidence"))
        .unwrap()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().to_string())
        .collect();
    kept.sort();
    assert_eq!(kept, ["2-run.log", "out", "run.log"]);
}

#[test]
fn both_reports_go_in_the_order_the_reader_decides_in() {
    let p = Proj::new();
    let id = p.start();
    let log = p.outside("run.log", "one\n");
    let log = log.to_str().unwrap();
    p.ok(&["record", &id, "--temp", "测试都过", "--step", "过了", log]);
    p.ok(&["record", &id, "--gap", "桌面端", "没有"]);
    p.ok(&["record", &id, "a/one", "--look", "--advice", "看一眼"]);
    p.ok(&["record", &id, "a/two", "--pass"]);
    p.ok(&["review", &id, "部分可信", "看过"]);
    let s = p.av(&["end", &id]).stdout;
    let text = [
        "\n等你定 1 件\n",
        "\n没验证 1 处\n",
        "\n说法和证据 3 项\n",
        "\n长期约束 2 条\n",
        "\n审视：部分可信\n",
        "\n网页：",
    ];
    let at: Vec<usize> = text
        .iter()
        .map(|w| s.find(w).unwrap_or_else(|| panic!("{w}: {s}")))
        .collect();
    assert!(at.is_sorted(), "{at:?} {s}");
    let page = page(&p, &id);
    let ids = ["top", "ask", "gaps", "claims", "rules", "review"];
    let at: Vec<usize> = ids
        .iter()
        .map(|w| {
            page.find(&format!("id=\"{w}\""))
                .unwrap_or_else(|| panic!("{w}"))
        })
        .collect();
    assert!(at.is_sorted(), "{at:?}");
    assert!(!page.contains("<script"), "{page}");
}

// ---------- projects ----------

/// `av projects --json` with the records of `p`, called from a directory that is no project.
fn projects(p: &Proj) -> Vec<serde_json::Value> {
    let o = projects_in(&p.base.join("state"), &p.base, &["projects", "--json"]);
    assert_eq!(o.code, 0, "{}", o.all());
    serde_json::from_str(&o.stdout).unwrap()
}

fn projects_in(state: &Path, cwd: &Path, args: &[&str]) -> Out {
    let o = Command::new(env!("CARGO_BIN_EXE_av"))
        .env("XDG_STATE_HOME", state)
        .current_dir(cwd)
        .args(args)
        .output()
        .unwrap();
    Out {
        code: o.status.code().unwrap_or(-1),
        stdout: String::from_utf8_lossy(&o.stdout).to_string(),
        stderr: String::from_utf8_lossy(&o.stderr).to_string(),
    }
}

/// constraint → (outcome, run).
fn latest(project: &serde_json::Value) -> std::collections::BTreeMap<String, (String, String)> {
    let s = |v: &serde_json::Value| v.as_str().unwrap_or_default().to_string();
    project["results"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| (s(&r["constraint"]), (s(&r["outcome"]), s(&r["run"]))))
        .collect()
}

fn got(outcome: &str, run: &str) -> (String, String) {
    (outcome.into(), run.into())
}

#[test]
fn projects_give_each_constraint_its_latest_result_that_is_not_a_skip() {
    let p = Proj::new();
    let one = p.start();
    p.ok(&["record", &one, "a/one", "a/two", "--pass"]);
    p.ok(&["review", &one, "可信", "看过"]);
    p.ok(&["end", &one, "--title", "第一次"]);
    let two = p.start();
    p.ok(&["record", &two, "a/one", "--skip", "没碰"]);
    p.ok(&["record", &two, "a/two", "--pass"]);
    p.ok(&["record", &two, "a/two", "--look", "--advice", "看一眼"]);
    p.ok(&["review", &two, "可信", "看过"]);
    assert_eq!(p.av(&["end", &two, "--title", "第二次"]).code, 2);
    let all = projects(&p);
    assert_eq!(all.len(), 1, "{all:?}");
    let v = &all[0];
    assert_eq!(v["name"], "repo");
    assert_eq!(
        v["root"],
        p.root.canonicalize().unwrap().to_str().unwrap(),
        "{v}"
    );
    assert_eq!(v["last"]["id"], two.as_str());
    assert_eq!(v["last"]["title"], "第二次");
    assert!(v["last"]["started"].is_string() && v["last"]["ended"].is_string());
    assert!(Path::new(v["last"]["report"].as_str().unwrap()).is_file());
    assert_eq!(v["unreadable"], serde_json::json!([]));
    let results = latest(v);
    assert_eq!(results["a/one"], got("pass", &one), "跳过的不算结果");
    assert_eq!(results["a/two"], got("look", &two), "以最后一次登记为准");
    assert!(v["results"][0]["at"].is_string());
}

#[test]
fn projects_while_a_run_is_being_written_reads_the_finished_lines() {
    let p = Proj::new();
    let id = p.start();
    p.ok(&["record", &id, "a/one", "--pass"]);
    let log = p.run_dir(&id).join("log.jsonl");
    let whole = std::fs::read_to_string(&log).unwrap();
    std::fs::write(&log, format!("{whole}{{\"kind\":\"result\",\"at\"")).unwrap();
    // Another start has claimed its directory and not written run.json yet.
    std::fs::create_dir(p.run_dir(&id).with_file_name("0101-01")).unwrap();
    let all = projects(&p);
    assert_eq!(latest(&all[0])["a/one"], got("pass", &id));
    assert_eq!(all[0]["unreadable"], serde_json::json!([]), "没写完不算坏");
    assert_eq!(all[0]["last"]["ended"], serde_json::Value::Null);
    assert_eq!(all[0]["last"]["report"], serde_json::Value::Null);
}

#[test]
fn projects_mark_a_broken_record_and_still_list_the_rest() {
    let p = Proj::new();
    let good = p.start();
    p.ok(&["record", &good, "a/one", "--pass"]);
    // One bad line in a later run of the good project: its earlier results stay.
    let bad = p.start();
    std::fs::write(p.run_dir(&bad).join("log.jsonl"), "not json\n").unwrap();
    let state = p.base.join("state/agent-verify");
    std::fs::create_dir_all(state.join("broken-0000/runs/1224-01")).unwrap();
    std::fs::write(state.join("broken-0000/runs/1224-01/run.json"), "{").unwrap();
    std::fs::write(state.join("a-stray-file"), "x").unwrap();
    std::fs::create_dir_all(state.join("never-ran-0000/runs")).unwrap();
    let all = projects(&p);
    let names: Vec<_> = all.iter().map(|v| v["name"].as_str().unwrap()).collect();
    assert_eq!(names, ["repo", "broken"], "有执行时间的在前");
    let why = all[1]["unreadable"][0].as_str().unwrap();
    assert!(why.contains("1224-01") && all[1]["last"].is_null() && all[1]["root"].is_null());
    assert_eq!(latest(&all[0])["a/one"], got("pass", &good));
    let why = all[0]["unreadable"][0].as_str().unwrap();
    assert!(why.contains(&bad), "{why}");
}

#[test]
fn projects_point_at_the_main_checkout_when_the_run_was_in_a_worktree() {
    let p = Proj::new();
    let inside = p.root.join(".agents/wt/x");
    let outside = p.base.join("wt");
    let main = p.root.canonicalize().unwrap();
    for wt in [&inside, &outside] {
        git(
            &p.root,
            &["worktree", "add", "-q", "--detach", wt.to_str().unwrap()],
        );
        assert_eq!(p.av_in(wt, &["start"]).code, 0);
        assert_eq!(projects(&p)[0]["root"], main.to_str().unwrap());
    }
    // The worktrees are gone; the one inside the repository still leads back to it.
    std::fs::remove_dir_all(&inside).unwrap();
    std::fs::remove_dir_all(&outside).unwrap();
    assert_eq!(projects(&p)[0]["root"], main.to_str().unwrap());
    // Nothing is left: the last place it was, so the reader can say it is gone.
    std::fs::rename(&p.root, p.base.join("moved")).unwrap();
    let root = projects(&p)[0]["root"].as_str().unwrap().to_string();
    assert!(root.ends_with("/wt"), "{root}");
}

#[test]
fn projects_orders_by_time_not_by_id_and_says_when_there_is_nothing() {
    let p = Proj::new();
    let empty = projects_in(&p.base.join("none"), &p.base, &["projects", "--json"]);
    assert_eq!((empty.code, empty.stdout.trim()), (0, "[]"));
    let empty = projects_in(&p.base.join("none"), &p.base, &["projects"]);
    assert!(empty.code == 0 && empty.stdout.contains("还没有项目"));
    // The id carries no year: 1231-01 of last year is older than today's.
    let new = p.start();
    p.ok(&["record", &new, "a/one", "--pass"]);
    let old = p.run_dir(&new).with_file_name("1231-99");
    std::fs::create_dir(&old).unwrap();
    let run = std::fs::read_to_string(p.run_dir(&new).join("run.json")).unwrap();
    let mut run: serde_json::Value = serde_json::from_str(&run).unwrap();
    run["id"] = "1231-99".into();
    run["started"] = "2020-12-31T10:00:00.000+08:00".into();
    std::fs::write(old.join("run.json"), run.to_string()).unwrap();
    std::fs::write(
        old.join("log.jsonl"),
        "{\"kind\":\"result\",\"at\":\"2020-12-31T10:00:01.000+08:00\",\"constraints\":[\"a/one\"],\"outcome\":\"error\",\"text\":\"x\"}\n",
    )
    .unwrap();
    let all = projects(&p);
    assert_eq!(all[0]["last"]["id"], new.as_str());
    assert_eq!(latest(&all[0])["a/one"], got("pass", &new));
    let text = projects_in(&p.base.join("state"), &p.base, &["projects"]);
    assert!(
        text.stdout.contains("repo") && text.stdout.contains("过 1"),
        "{}",
        text.stdout
    );
    let bad = projects_in(&p.base.join("state"), &p.base, &["projects", "extra"]);
    assert_eq!(bad.code, 3);
}

#[test]
fn projects_read_records_from_before_the_rename() {
    let p = Proj::new();
    let id = p.start();
    p.ok(&["record", &id, "a/one", "--pass"]);
    p.ok(&["record", &id, "--change", "a/two", "放宽了"]);
    p.ok(&["review", &id, "可信", "看过"]);
    let old = |name: &str, from: &[(&str, &str)]| {
        let path = p.run_dir(&id).join(name);
        let mut t = std::fs::read_to_string(&path).unwrap();
        for (a, b) in from {
            assert!(t.contains(a), "{a}: {t}");
            t = t.replace(a, b);
        }
        std::fs::write(&path, t).unwrap();
    };
    old("run.json", &[("\"constraints\"", "\"rules\"")]);
    old(
        "log.jsonl",
        &[
            ("\"constraints\"", "\"rules\""),
            ("\"constraint\"", "\"rule\""),
            ("\"verdict\":\"可信\",", ""),
        ],
    );
    let all = projects(&p);
    assert_eq!(all[0]["unreadable"], serde_json::json!([]));
    assert_eq!(latest(&all[0])["a/one"], got("pass", &id));
}

/// Everything a Chinese reader needs and an English one does not: characters and punctuation.
fn chinese(text: &str) -> Vec<&str> {
    let wide = |c: char| matches!(c, '\u{3000}'..='\u{303f}' | '\u{4e00}'..='\u{9fff}' | '\u{ff00}'..='\u{ffef}');
    text.lines().filter(|l| l.contains(wide)).collect()
}

/// The line that says where the run is, without the instruction to the agent above it.
fn progress_line(o: &Out) -> String {
    let mut from = o.stdout.lines().skip_while(|l| !l.starts_with("进度"));
    from.nth(1).unwrap().trim().to_string()
}

fn start_in(p: &Proj, lang: &str) -> String {
    id_of(&p.ok(&["start", "--lang", lang]).stdout)
}

const EN: &str = "why: The user asked for it\ntype:";

#[test]
fn an_english_run_has_no_chinese_in_anything_the_user_reads() {
    let p = Proj::new();
    let c = |id: &str, kind: &str, text: &str, more: &str| {
        p.constraint(id, &format!("constraint: {text}\n{EN} {kind}\n{more}"));
    };
    c("a/one", "human", "The hint is easy to understand", "");
    c(
        "a/two",
        "device-flow",
        "The list keeps its order",
        "command: sh check.sh\n",
    );
    c("b/flow", "e2e", "A new user finishes the setup", "");
    c("b/look", "human", "Dark mode stays readable", "");
    for id in ["s/kept", "s/quiet", "s/gone"] {
        c(id, "static", "The core never imports the interface", "");
        p.write(
            &format!(".agents/verify/constraints/{id}/check.sh"),
            "exit 0\n",
        );
    }
    git(&p.root, &["add", "-A"]);
    git(&p.root, &["commit", "-q", "-m", "english"]);
    git(&p.root, &["checkout", "-q", "-b", "work"]);
    p.remove_constraint("s/gone");
    c(
        "a/one",
        "human",
        "The hint is easy to understand and short",
        "skip_when: The list is untouched\n",
    );
    p.write(
        ".agents/verify/constraints/s/kept/check.sh",
        "exit 0 # new\n",
    );
    p.write(
        ".agents/verify/constraints/s/kept/samples/a.block.txt",
        "x\n",
    );

    let started = p.ok(&["start", "--lang", "en"]);
    let id = id_of(&started.stdout);
    let mut lines = vec![progress_line(&started)];
    let file = |name: &str, text: &str| p.outside(name, text).to_str().unwrap().to_string();
    let (log, empty) = (file("run.log", "one\n"), file("empty.log", ""));
    let (page, binary) = (file("p.html", "<p>x</p>"), file("b.bin", "\0\u{1}"));
    let summary = file("x.summary.txt", "s\n");
    let tall = png(&p, "tall.png", 390, 5000).to_str().unwrap().to_string();
    for n in 0..45 {
        file(&format!("many/{n:02}.txt"), if n == 0 { "" } else { "n\n" });
    }
    for n in 0..6 {
        png(&p, &format!("shots/{n}.png"), 200, 300);
    }
    let dir = |name: &str| p.base.join("ev").join(name).to_str().unwrap().to_string();
    let (many, shots) = (dir("many"), dir("shots"));
    for args in [
        vec!["s/kept", "s/quiet", "--pass", "--evidence", &log],
        vec!["s/quiet", "--pass"],
        vec![
            "a/one",
            "--look",
            "--advice",
            "Accept it",
            "--step",
            "Short",
            &tall,
            "--step",
            "Clear",
        ],
        vec!["b/flow", "--error", "No driver", "--step", "Launch", &empty],
        vec!["b/look", "--skip", "No color was touched"],
        vec![
            "a/two", "--pass", "--step", "A", &many, "--step", "B", &shots, "--step", "C", &page,
            "--step", "D", &binary,
        ],
        vec![
            "--temp",
            "The regression test passes\nIt failed before",
            "--evidence",
            &summary,
        ],
        vec!["--temp", "Nothing to show"],
        vec![
            "--gap",
            "Not run on a device\nNone at hand",
            "The simulator",
        ],
        vec!["--change", "a/one", "It has to be short"],
    ] {
        lines.push(progress_line(
            &p.ok(&[&["record", &id][..], &args[..]].concat()),
        ));
    }
    let review = [
        "review",
        &id,
        "partly-trusted",
        "First. Second.\n\nMore",
        "--doubt",
        "T1",
        "A summary",
        "--doubt",
        "a/one",
        "Too small",
        "--evidence",
        &log,
    ];
    lines.push(progress_line(&p.ok(&review)));
    lines.push(progress_line(&p.ok(&[
        "record",
        &id,
        "--temp",
        "Added later",
    ])));
    lines.push(progress_line(&p.ok(&review)));
    let end = p.av(&["end", &id, "--title", "The hint is short"]);
    assert_eq!(end.code, 2, "{}", end.all());

    let read = |name: &str| std::fs::read_to_string(p.run_dir(&id).join(name)).unwrap();
    let (text, html) = (read("report.txt"), read("report.html"));
    for shown in [
        &lines.join("\n"),
        &end.stdout,
        &text,
        &html,
        &read("report.recorded.html"),
    ] {
        assert_eq!(chinese(shown), Vec::<&str>::new());
    }
    assert!(
        lines[0].starts_with("✓ Start ▸ Required 0/2 · Optional 0/4"),
        "{}",
        lines[0]
    );
    assert!(
        text.starts_with("Partly trusted | The hint is short\nFor you to decide: 2 | "),
        "{text}"
    );
    // The agent and the style sheet find the parts by these, whatever the language.
    for part in [
        "id=\"ask\"",
        "id=\"gaps\"",
        "id=\"claims\"",
        "id=\"rules\"",
        "id=\"review\"",
        "id=\"state\"",
        "<html lang=\"en\">",
    ] {
        assert!(html.contains(part), "{part}");
    }
}

#[test]
fn an_english_run_without_git_or_with_a_broken_constraint_has_no_chinese() {
    let p = Proj::without_git();
    p.remove_constraint("a/two");
    p.constraint("a/one", &format!("constraint: It works\n{EN} human\n"));
    let id = start_in(&p, "en");
    p.constraint("a/bad", "constraint: x\n");
    let broken = progress_line(&p.ok(&["record", &id, "a/one", "--pass", "--step", "Seen"]));
    assert!(broken.contains("▸ Fix constraint files"), "{broken}");
    assert_eq!(chinese(&broken), Vec::<&str>::new());
    p.remove_constraint("a/bad");
    let left = progress_line(&p.ok(&["record", &id, "a/one", "--pass", "--step", "Seen"]));
    assert!(left.contains("Required none"), "{left}");
    p.ok(&["review", &id, "trusted", "Fine"]);
    // Without a title the report names the project.
    let end = p.ok(&["end", &id]);
    assert!(
        end.stdout.starts_with("Trusted | Verification of repo\n"),
        "{}",
        end.stdout
    );
    let html = std::fs::read_to_string(p.run_dir(&id).join("report.html")).unwrap();
    assert_eq!(chinese(&end.stdout), Vec::<&str>::new());
    assert_eq!(chinese(&html), Vec::<&str>::new());
}

#[test]
fn a_language_av_does_not_have_is_refused_and_starts_nothing() {
    let p = Proj::new();
    for other in ["fr", "", "EN"] {
        let o = p.refused(&["start", "--lang", other]);
        assert!(o.stderr.contains("zh、en"), "{}", o.all());
    }
    assert!(!p.base.join("state/agent-verify").exists());
}

#[test]
fn a_verdict_is_taken_in_either_language_and_shown_in_that_of_the_run() {
    let all = [
        ("可信", "trusted", "Trusted"),
        ("部分可信", "partly-trusted", "Partly trusted"),
        ("不可信", "not-trusted", "Not trusted"),
    ];
    for (zh, en, shown) in all {
        for (lang, head) in [("zh", zh), ("en", shown)] {
            for given in [zh, en] {
                let p = Proj::new();
                let id = start_in(&p, lang);
                p.ok(&["record", &id, "a/one", "a/two", "--skip", "x"]);
                p.ok(&["review", &id, given, "x"]);
                let log = std::fs::read_to_string(p.run_dir(&id).join("log.jsonl")).unwrap();
                assert!(log.contains(&format!("\"verdict\":\"{zh}\"")), "{log}");
                let end = p.ok(&["end", &id, "--title", "x"]);
                assert!(
                    end.stdout.starts_with(head),
                    "{lang} {given}: {}",
                    end.stdout
                );
            }
        }
    }
    let p = Proj::new();
    let id = start_in(&p, "en");
    let o = p.refused(&["review", &id, "Trusted", "x"]);
    assert!(
        o.stderr.contains("trusted、partly-trusted、not-trusted"),
        "{}",
        o.all()
    );
}

#[test]
fn a_chinese_run_is_recorded_as_before_there_was_a_choice() {
    let p = Proj::new();
    for id in [p.start(), start_in(&p, "zh")] {
        let run = std::fs::read_to_string(p.run_dir(&id).join("run.json")).unwrap();
        assert!(!run.contains("\"lang\""), "{run}");
    }
}

#[test]
fn english_names_and_sentences_end_where_a_sentence_does() {
    let p = Proj::new();
    p.remove_constraint("a/two");
    p.constraint(
        "a/one",
        &format!("constraint: Opening report.html takes 3.5 s at most, e.g. on a phone. The rest is not in the name\n{EN} human\n"),
    );
    let id = start_in(&p, "en");
    p.ok(&[
        "record",
        &id,
        "a/one",
        "--look",
        "--advice",
        "Took 3.6 s (see run.log. It is long). Accept? I would",
    ]);
    p.ok(&["review", &id, "trusted", "x"]);
    let text = p.av(&["end", &id]).stdout;
    assert!(
        text.contains("1. needs your look: Opening report.html takes 3.5 s at most, e.g. on a phone… (a/one)\n   Took 3.6 s (see run.log. It is long).\n   Accept?\n   I would\n"),
        "{text}"
    );
}

/// `a/one` and `a/two` as the main branch has them, in English.
fn english_project() -> Proj {
    let p = Proj::new();
    for id in ["a/one", "a/two"] {
        p.constraint(id, &format!("constraint: It works\n{EN} human\n"));
    }
    git(&p.root, &["add", "-A"]);
    git(&p.root, &["commit", "-q", "-m", "english"]);
    git(&p.root, &["checkout", "-q", "-b", "work"]);
    p
}

/// Record everything, end, and give both reports; neither may have any Chinese in it.
fn english_reports(p: &Proj, ids: &[&str]) -> (String, String) {
    let id = start_in(p, "en");
    p.ok(&[&["record", &id][..], ids, &["--pass"]].concat());
    p.ok(&["review", &id, "trusted", "Fine"]);
    let text = p.ok(&["end", &id, "--title", "Done"]).stdout;
    let html = page(p, &id);
    assert_eq!(chinese(&text), Vec::<&str>::new());
    assert_eq!(chinese(&html), Vec::<&str>::new());
    (text, html)
}

#[test]
fn what_git_cannot_say_is_told_in_english_too() {
    let broken = english_project();
    broken.write(".git/index", "broken");
    let (text, html) = english_reports(&broken, &["a/one", "a/two"]);
    assert!(
        text.contains("nothing to compare with (git diff "),
        "{text}"
    );
    assert!(
        html.contains("could not tell whether anything is uncommitted"),
        "{html}"
    );

    let p = Proj::on("trunk");
    p.constraint("a/one", &format!("constraint: It works\n{EN} human\n"));
    p.remove_constraint("a/two");
    let (text, _) = english_reports(&p, &["a/one"]);
    assert!(text.contains("(no default branch found)"), "{text}");

    let p = english_project();
    git(&p.root, &["checkout", "-q", "--orphan", "alone"]);
    git(&p.root, &["commit", "-q", "-m", "unrelated"]);
    let (text, _) = english_reports(&p, &["a/one", "a/two"]);
    assert!(text.contains("no commit in common with main"), "{text}");

    // A repository without a single commit.
    let p = english_project();
    std::fs::remove_dir_all(p.root.join(".git")).unwrap();
    git(&p.root, &["init", "-q", "-b", "main"]);
    let (_, html) = english_reports(&p, &["a/one", "a/two"]);
    assert!(html.contains("(no commit)"), "{html}");
}

#[test]
fn changes_that_are_hard_to_name_are_told_in_english_too() {
    let p = english_project();
    p.constraint(
        "a/one",
        &format!("# a note\nconstraint: It works\n{EN} human\n"),
    );
    let (text, _) = english_reports(&p, &["a/one", "a/two"]);
    assert!(
        text.contains("- changed: It works (a/one)\n  Same content; only"),
        "{text}"
    );

    let p = english_project();
    p.constraint("a/one", "intent: earlier format\n");
    git(&p.root, &["checkout", "-q", "main"]);
    git(&p.root, &["add", "-A"]);
    git(&p.root, &["commit", "-q", "-m", "earlier format"]);
    git(&p.root, &["checkout", "-q", "-b", "later"]);
    p.constraint("a/one", &format!("constraint: It works\n{EN} human\n"));
    let (text, _) = english_reports(&p, &["a/one", "a/two"]);
    assert!(text.contains("Before: unreadable"), "{text}");

    // The reviewer points at a constraint that is deleted afterwards.
    let p = english_project();
    let id = start_in(&p, "en");
    p.ok(&["record", &id, "a/one", "a/two", "--pass"]);
    p.ok(&[
        "review", &id, "trusted", "Fine", "--doubt", "a/two", "Too old",
    ]);
    p.remove_constraint("a/two");
    let text = p.ok(&["end", &id]).stdout;
    assert!(text.contains("  Disputed a/two: Too old\n"), "{text}");
    assert_eq!(chinese(&text), Vec::<&str>::new());
}

/// The first part of the text from `from` to `to`.
fn cut<'a>(text: &'a str, from: &str, to: &str) -> &'a str {
    let rest = text.split_once(from).unwrap().1;
    rest.split_once(to).unwrap().0
}

/// The tags in the comment at the top of the page, which the agent copies into it.
fn guide_tags(html: &str) -> Vec<String> {
    let guide = cut(html, "<!--", "-->");
    guide
        .split('<')
        .skip(1)
        .filter_map(|t| t.split_once('>'))
        .map(|t| t.0.to_string())
        .collect()
}

#[test]
fn both_languages_are_the_same_page_with_other_words() {
    let p = Proj::new();
    let all = ["zh", "en"].map(|lang| {
        let id = start_in(&p, lang);
        p.ok(&["record", &id, "a/one", "a/two", "--pass"]);
        p.ok(&["review", &id, "trusted", "x"]);
        p.ok(&["end", &id, "--title", "x"]);
        std::fs::read_to_string(p.run_dir(&id).join("report.html")).unwrap()
    });
    let [zh, en] = &all;
    assert!(guide_tags(zh).len() > 30);
    assert_eq!(guide_tags(zh), guide_tags(en));
    // What the comment tells the agent to look for and to write.
    for said in [
        "No evidence kept",
        "No constraint needs your look or could not run.",
        "edited by the agent",
    ] {
        assert!(cut(en, "<!--", "-->").contains(said), "{said}");
    }
    assert!(en.contains("<p class=\"empty\">No constraint needs your look or could not run.</p>"));
    assert!(all.iter().all(|h| h.contains("<span class=\"v ok\">")));
    // The wider columns are for English words only.
    let style = |h: &str| cut(h, "<style>", "</style>").to_string();
    assert!(style(en).starts_with(&style(zh)) && style(en).len() > style(zh).len());
    assert!(!style(zh).contains("104px"));
}

#[test]
fn an_english_full_stop_in_a_number_or_an_abbreviation_ends_nothing() {
    let p = english_project();
    let long = "Search keeps its order in a browser, e.g. Safari. Nothing else is promised";
    p.constraint("a/one", &format!("constraint: {long}\n{EN} human\n"));
    p.constraint(
        "a/two",
        &format!("constraint: 1. Open the page, i.e. Home\n{EN} human\n"),
    );
    let id = start_in(&p, "en");
    p.ok(&[
        "record",
        &id,
        "a/one",
        "a/two",
        "--look",
        "--advice",
        "1. Do X 2. Do Y in 2026. Then stop. (I would.) Fine?",
    ]);
    p.ok(&["review", &id, "trusted", "First. Second\n\nMore"]);
    let text = p.av(&["end", &id]).stdout;
    for part in [
        "look: Search keeps its order in a browser, e.g. Safari… (a/one)\n",
        "look: 1. Open the page, i.e. Home (a/two)\n   1. Do X 2. Do Y in 2026.\n   Then stop. (I would.) Fine?\n",
        "\n  First.\n  Second (in full on the page)\n",
    ] {
        assert!(text.contains(part), "{part}\n---\n{text}");
    }
}
