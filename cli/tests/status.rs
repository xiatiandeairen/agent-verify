//! `av status`: each behaviour gets a case that should pass and one that should report
//! a problem (or be refused).

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};

static N: AtomicUsize = AtomicUsize::new(0);

const FOO: &str = "demo/no-foo";

const FOO_CHECK: &str = r#"#!/bin/sh
hits=$(grep -rn foo src | sort)
if [ -n "$hits" ]; then
  echo "$hits"
  echo "no-foo: src 里出现了 foo"
  exit 1
fi
echo "no-foo: ok"
"#;

const FOO_SPEC: &str = "when: src 下的任何文件\nexpect: 不出现 foo\nwhy: foo 是废弃的叫法\nverify: script\ncheck: sh .agents/verify/checks/no-foo.sh\nblock_exit: [1]\ncheck_files: [.agents/verify/checks/no-foo.sh]\n";

fn new_file(path: &str, line: &str) -> String {
    format!("diff --git a/{path} b/{path}\nnew file mode 100644\n--- /dev/null\n+++ b/{path}\n@@ -0,0 +1 @@\n+{line}\n")
}

fn edit(path: &str, from: &str, to: &str) -> String {
    format!(
        "diff --git a/{path} b/{path}\n--- a/{path}\n+++ b/{path}\n@@ -1 +1 @@\n-{from}\n+{to}\n"
    )
}

struct Out {
    code: i32,
    stdout: String,
    stderr: String,
}

impl Out {
    fn all(&self) -> String {
        format!("{}{}", self.stdout, self.stderr)
    }
    fn index(&self) -> String {
        let p = self
            .stderr
            .lines()
            .find_map(|l| l.strip_prefix("首页："))
            .expect("home page path on stderr");
        std::fs::read_to_string(p).unwrap()
    }
    fn index_path(&self) -> PathBuf {
        PathBuf::from(
            self.stderr
                .lines()
                .find_map(|l| l.strip_prefix("首页："))
                .unwrap(),
        )
    }
}

#[track_caller]
fn code(o: &Out, want: i32) {
    assert_eq!(o.code, want, "{}", o.all());
}

struct Repo {
    top: PathBuf,
    xdg: PathBuf,
}

impl Drop for Repo {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(self.top.parent().unwrap());
    }
}

impl Repo {
    fn new() -> Repo {
        let base = std::env::temp_dir().join(format!(
            "av-status-{}-{}",
            std::process::id(),
            N.fetch_add(1, Ordering::SeqCst)
        ));
        let _ = std::fs::remove_dir_all(&base);
        let r = Repo {
            top: base.join("repo"),
            xdg: base.join("xdg"),
        };
        std::fs::create_dir_all(&r.top).unwrap();
        r.git(&["init", "-q"]);
        r.w("src/a.txt", "ok\n");
        r.w("src/ui.txt", "fine\n");
        r.w(".gitignore", "target/\n");
        r.commit();
        r
    }
    fn w(&self, rel: &str, text: &str) {
        let p = self.top.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    }
    fn v(&self, rel: &str, text: &str) {
        self.w(&format!(".agents/verify/{rel}"), text);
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
    fn foo(&self) {
        self.v(&format!("constraints/{FOO}.yaml"), FOO_SPEC);
        self.v("checks/no-foo.sh", FOO_CHECK);
        let s = |n: &str, t: &str| self.v(&format!("constraints/{FOO}/{n}.patch"), t);
        s("detect.block.new-file", &new_file("src/b.txt", "foo"));
        s("detect.block.edit", &edit("src/a.txt", "ok", "foo"));
        s("clean.pass.bar", &new_file("src/b.txt", "bar"));
        s("scope.pass.outside-src", &new_file("docs/x.txt", "foo"));
    }
    /// A second cheap constraint `demo/no-bar`, unproved until something proves it.
    fn bar(&self, extra: &str) {
        self.v("checks/no-bar.sh", "#!/bin/sh\nif grep -rq bar src; then echo 'no-bar: 有 bar'; exit 1; fi\necho 'no-bar: ok'\n");
        self.v(
            "constraints/demo/no-bar.yaml",
            &format!("when: src\nexpect: 没有 bar\nwhy: 旧叫法\nverify: lint\ncheck: sh .agents/verify/checks/no-bar.sh\nblock_exit: [1]\ncheck_files: [.agents/verify/checks/no-bar.sh]\n{extra}"),
        );
        self.v(
            "constraints/demo/no-bar/detect.block.x.patch",
            &new_file("src/x.txt", "bar"),
        );
        self.v(
            "constraints/demo/no-bar/clean.pass.y.patch",
            &new_file("src/x.txt", "baz"),
        );
    }
    fn costly(&self, name: &str, verify: &str) {
        self.v(
            &format!("checks/{name}.sh"),
            &format!("#!/bin/sh\nif grep -q cut src/ui.txt; then echo \"{name}: 标题被截断\"; exit 1; fi\necho \"{name}: ok\"\n"),
        );
        self.v(
            &format!("constraints/ui/{name}.yaml"),
            &format!("when: 列表，窄屏\nexpect: 标题不截断（{name}）\nwhy: 用户靠标题区分条目\nverify: {verify}\ncheck: sh .agents/verify/checks/{name}.sh\nblock_exit: [1]\ncheck_files: [.agents/verify/checks/{name}.sh]\n"),
        );
        self.v(
            &format!("constraints/ui/{name}/detect.block.cut.patch"),
            &edit("src/ui.txt", "fine", "cut"),
        );
        self.v(
            &format!("constraints/ui/{name}/clean.pass.other.patch"),
            &edit("src/ui.txt", "fine", "wide"),
        );
    }
    fn human(&self, name: &str) {
        self.v(
            &format!("constraints/look/{name}.yaml"),
            "when: 录音列表，窄屏，超长标题\nexpect: 标题按词折行\nwhy: 用户靠标题区分录音\nverify: human\n",
        );
    }
    fn av_at(&self, root: &Path, args: &[&str]) -> Out {
        let o = Command::new(env!("CARGO_BIN_EXE_av"))
            .current_dir(root)
            .env("XDG_CACHE_HOME", self.xdg.join("cache"))
            .env("XDG_STATE_HOME", self.xdg.join("state"))
            .env("XDG_CONFIG_HOME", self.xdg.join("config"))
            .env("XDG_DATA_HOME", self.xdg.join("data"))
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
    fn av(&self, args: &[&str]) -> Out {
        self.av_at(&self.top, args)
    }
    fn status(&self) -> Out {
        self.av(&["status"])
    }
    /// One finished acceptance round; returns finish's output.
    fn accept(&self, req: &str) -> Out {
        let s = self.av(&["accept", "start", req]);
        assert!([0, 1, 2].contains(&s.code), "{}", s.all());
        self.av(&["accept", "finish"])
    }
    fn remote(&self) {
        self.git(&[
            "remote",
            "add",
            "origin",
            "https://example.invalid/demo.git",
        ]);
    }
    /// Every `run.json` of the acceptances, any work tree.
    fn run_files(&self) -> Vec<PathBuf> {
        walk(&self.xdg.join("state"))
            .into_iter()
            .filter(|p| p.ends_with("run.json"))
            .collect()
    }
}

fn walk(d: &Path) -> Vec<PathBuf> {
    let mut v = vec![];
    for e in std::fs::read_dir(d).into_iter().flatten().flatten() {
        let p = e.path();
        if p.is_dir() {
            v.extend(walk(&p));
        } else {
            v.push(p);
        }
    }
    v.sort();
    v
}

fn line<'a>(out: &'a Out, start: &str) -> &'a str {
    out.stdout
        .lines()
        .find(|l| l.starts_with(start))
        .unwrap_or_else(|| panic!("no line {start}: {}", out.all()))
}

// ---------- the screen: proof states ----------

#[test]
fn everything_proved_exits_0() {
    let r = Repo::new();
    r.foo();
    r.human("title-wrap");
    code(&r.av(&["prove", FOO]), 0);
    let o = r.status();
    code(&o, 0);
    assert!(
        o.stdout.lines().next().unwrap().ends_with("　约束 2"),
        "{}",
        o.all()
    );
    assert_eq!(
        line(&o, "有检查守着"),
        "有检查守着   1　其中证明作废 0 条、未证明 0 条 ›"
    );
    assert_eq!(line(&o, "要你看"), "要你看       1（human）");
    assert_eq!(
        line(&o, "已知缺口"),
        "已知缺口     0 ›　　现存违规 0 条约束 ›"
    );
    assert_eq!(
        line(&o, "近 30 天"),
        "近 30 天     验收中被拦 0 次，误报约 0 次"
    );
}

#[test]
fn stale_unproven_existing_and_partial_are_counted_and_exit_1() {
    let r = Repo::new();
    r.foo();
    r.bar("existing: src 里 0 处\ngaps: [大写 BAR 拦不住]\n");
    r.costly("title", "ui-test");
    r.costly("flow", "e2e");
    code(&r.av(&["prove", FOO]), 0);
    code(&r.av(&["prove", "ui/title"]), 0);
    // Weaken the check after its proof: the fingerprint moves, the proof is void.
    r.v("checks/no-foo.sh", &FOO_CHECK.replace("exit 1", "exit 0"));
    let o = r.status();
    code(&o, 1);
    // no-foo void; no-bar (existing) and ui/flow (never proved) unproven; ui/title partial.
    assert_eq!(
        line(&o, "有检查守着"),
        "有检查守着   4　其中证明作废 1 条、未证明 2 条；部分证明 1 条（ui-test、e2e） ›"
    );
    assert_eq!(
        line(&o, "已知缺口"),
        "已知缺口     1 ›　　现存违规 1 条约束 ›"
    );
}

#[test]
fn broken_constraint_is_shown_and_exits_1() {
    let r = Repo::new();
    r.foo();
    code(&r.av(&["prove", FOO]), 0);
    r.v("constraints/demo/broken.yaml", "when: x\n");
    let o = r.status();
    code(&o, 1);
    assert_eq!(line(&o, "格式不对"), "格式不对     1 条，没算进上面 ›");
    assert_eq!(
        line(&o, "有检查守着"),
        "有检查守着   1　其中证明作废 0 条、未证明 0 条 ›"
    );
}

#[test]
fn json_carries_the_same_counts() {
    let r = Repo::new();
    r.foo();
    r.bar("");
    r.human("title-wrap");
    code(&r.av(&["prove", FOO]), 0);
    let o = r.av(&["status", "--json"]);
    code(&o, 1);
    let v: serde_json::Value = serde_json::from_str(&o.stdout).unwrap();
    assert_eq!(v["total"], 3);
    assert_eq!(v["checked"], 2);
    assert_eq!(v["valid"], 1);
    assert_eq!(v["unproven"], 1);
    assert_eq!(v["stale"], 0);
    assert_eq!(v["human"], 1);
    assert_eq!(v["constraints"][0]["id"], "demo/no-bar");
    assert_eq!(v["constraints"][0]["proof"], "unproven");
    assert_eq!(v["constraints"][1]["proof"], "valid");
    assert!(v["false_alarm_note"].as_str().unwrap().starts_with("近似"));
}

#[test]
fn same_records_same_screen() {
    let make = || {
        let r = Repo::new();
        r.remote();
        r.foo();
        r.bar("");
        r.commit();
        r.w("src/a.txt", "foo\n");
        r.accept("加功能");
        r
    };
    let (a, b) = (make(), make());
    let (sa, sb) = (a.status(), b.status());
    code(&sa, 1);
    assert_eq!(sa.stdout, sb.stdout);
    assert_ne!(sa.stderr, sb.stderr, "paths differ, and only on stderr");
}

// ---------- blocks and false alarms ----------

#[test]
fn blocks_in_finished_acceptances_are_counted() {
    let r = Repo::new();
    r.foo();
    r.bar("");
    r.commit();
    r.w("src/a.txt", "foo\n");
    code(&r.accept("加功能"), 1);
    code(&r.accept("加功能"), 1);
    r.w("src/a.txt", "ok\n");
    r.w("src/z.txt", "bar\n");
    code(&r.accept("加功能"), 1);
    let o = r.status();
    assert_eq!(
        line(&o, "近 30 天"),
        "近 30 天     验收中被拦 3 次，误报约 0 次　最常拦的 2 条 ›"
    );
    assert!(
        o.stdout
            .contains("\n             demo/no-foo 2 次、demo/no-bar 1 次\n"),
        "{}",
        o.all()
    );
}

#[test]
fn unfinished_and_old_acceptances_are_not_counted_in_the_window() {
    let r = Repo::new();
    r.foo();
    r.commit();
    r.w("src/a.txt", "foo\n");
    code(&r.accept("加功能"), 1);
    // Push the finished round out of the 30-day window.
    let f = r.run_files().pop().unwrap();
    let mut run: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&f).unwrap()).unwrap();
    run["finished"] = "2020-01-01T00:00:00.000Z".into();
    std::fs::write(&f, run.to_string()).unwrap();
    // Started, never finished: no verdict, nothing counted.
    code(&r.av(&["accept", "start", "加功能"]), 1);
    let o = r.status();
    assert_eq!(
        line(&o, "近 30 天"),
        "近 30 天     验收中被拦 0 次，误报约 0 次"
    );
    let one = r.av(&["status", FOO]);
    assert!(
        one.stdout.contains("验收中被拦：累计 1 次，近 30 天 0 次"),
        "{}",
        one.all()
    );
}

#[test]
fn clean_sample_added_to_an_existing_constraint_counts_as_a_false_alarm() {
    let r = Repo::new();
    r.foo();
    code(&r.accept("a"), 0);
    // The user ruled a block a false alarm: a "不误拦" sample is added.
    r.v(
        &format!("constraints/{FOO}/clean.pass.comment.patch"),
        &new_file("src/c.txt", "fo o"),
    );
    code(&r.accept("b"), 0);
    code(&r.accept("b"), 0); // a later round of the same requirement lists it again: counted once
    let o = r.status();
    assert_eq!(
        line(&o, "近 30 天"),
        "近 30 天     验收中被拦 0 次，误报约 1 次"
    );
    let one = r.av(&["status", FOO]);
    assert!(
        one.stdout.contains("误报：约 1 次，近 30 天 1 次（近似"),
        "{}",
        one.all()
    );
    assert!(
        one.stdout.contains("\n  clean.pass.comment\n"),
        "{}",
        one.all()
    );
}

#[test]
fn clean_samples_of_new_constraints_are_not_false_alarms() {
    let r = Repo::new();
    r.foo();
    code(&r.accept("a"), 0); // first acceptance: every sample is new
    r.bar(""); // a new constraint with its own clean sample
    code(&r.accept("b"), 0);
    r.v(
        &format!("constraints/{FOO}/detect.block.third.patch"),
        &new_file("src/d.txt", "foo"),
    );
    code(&r.accept("c"), 0); // a new block sample is not a false alarm either
    let o = r.status();
    assert_eq!(
        line(&o, "近 30 天"),
        "近 30 天     验收中被拦 0 次，误报约 0 次"
    );
}

// ---------- work trees ----------

#[test]
fn acceptances_of_every_worktree_are_counted_together() {
    let r = Repo::new();
    r.remote();
    r.foo();
    r.commit();
    let wt = r.top.parent().unwrap().join("wt");
    r.git(&["worktree", "add", "-q", wt.to_str().unwrap()]);
    r.w("src/a.txt", "foo\n");
    std::fs::write(wt.join("src/a.txt"), "foo\n").unwrap();
    code(&r.accept("需求 A"), 1);
    code(&r.av_at(&wt, &["accept", "start", "需求 B"]), 1);
    code(&r.av_at(&wt, &["accept", "finish"]), 1);
    let o = r.av_at(&wt, &["status"]);
    assert_eq!(
        line(&o, "近 30 天"),
        "近 30 天     验收中被拦 2 次，误报约 0 次　最常拦的 1 条 ›"
    );
    let html = o.index();
    assert!(
        html.contains("<h3>需求 A</h3>") && html.contains("<h3>需求 B</h3>"),
        "{html}"
    );
    assert!(
        html.contains("工作区 "),
        "two work trees are told apart: {html}"
    );
}

#[test]
fn another_project_is_not_counted() {
    let (a, b) = (Repo::new(), Repo::new());
    for r in [&a, &b] {
        r.foo();
        r.commit();
        r.w("src/a.txt", "foo\n");
    }
    // Same XDG directories, different projects (no remote: keyed by the git directory).
    let b_root = b.top.clone();
    let o = a.av_at(&b_root, &["accept", "start", "x"]);
    code(&o, 1);
    code(&a.av_at(&b_root, &["accept", "finish"]), 1);
    let o = a.status();
    assert_eq!(
        line(&o, "近 30 天"),
        "近 30 天     验收中被拦 0 次，误报约 0 次"
    );
}

// ---------- the home page ----------

#[test]
fn home_page_lists_constraints_and_reports() {
    let r = Repo::new();
    r.foo();
    r.costly("title", "ui-test");
    r.human("title-wrap");
    code(&r.av(&["prove", "ui/title"]), 0);
    let f = r.accept("加功能");
    code(&f, 0);
    // finish refreshes the home page as well.
    let home = f.index_path();
    assert!(std::fs::read_to_string(&home)
        .unwrap()
        .contains("<h3>加功能</h3>"));
    let o = r.status();
    assert_eq!(o.index_path(), home);
    let html = o.index();
    assert!(html.starts_with("<!doctype html>"), "{html}");
    for want in [
        "<b>demo/no-foo</b>",
        "<b>ui/title</b>",
        "<b>look/title-wrap</b>",
        "部分证明",
        "会报错 detect：2 个样例，全部符合期望：拦 2",
        "不误报 clean：1 个样例，全部符合期望：过 1",
        "<h3>加功能</h3>",
        "第 1 轮</a> · <span class=\"met\">全部达到</span>",
    ] {
        assert!(html.contains(want), "missing {want}: {html}");
    }
    // The link resolves from the page's own directory, and the report links back.
    let href = html
        .split("<a href=\"")
        .nth(1)
        .unwrap()
        .split('"')
        .next()
        .unwrap();
    let report = home
        .parent()
        .unwrap()
        .join(href.replace("%E5%8A%A0%E5%8A%9F%E8%83%BD", "加功能"));
    let page =
        std::fs::read_to_string(&report).unwrap_or_else(|e| panic!("{}: {e}", report.display()));
    assert!(page.contains("<a href=\"../../../../../../index.html\">"));
    assert!(
        report
            .parent()
            .unwrap()
            .join("../../../../../../index.html")
            .canonicalize()
            .unwrap()
            == home.canonicalize().unwrap()
    );
}

#[test]
fn home_page_has_no_link_for_an_unfinished_round() {
    let r = Repo::new();
    r.foo();
    code(&r.av(&["accept", "start", "加功能"]), 0);
    let o = r.status();
    let html = o.index();
    assert!(
        html.contains("<h2 id=\"reports\">验收报告（0）</h2><p>还没有出过报告。</p>"),
        "{html}"
    );
    assert!(!html.contains("report.html"), "{html}");
}

#[test]
fn home_page_escapes_constraint_text() {
    let r = Repo::new();
    r.foo();
    r.v(
        &format!("constraints/{FOO}.yaml"),
        &FOO_SPEC.replace("不出现 foo", "不出现 <script>foo</script>"),
    );
    let html = r.status().index();
    assert!(!html.contains("<script>foo"), "{html}");
    assert!(html.contains("&lt;script&gt;foo&lt;/script&gt;"), "{html}");
}

// ---------- one constraint ----------

#[test]
fn one_constraint_shows_proof_dimensions_and_time() {
    let r = Repo::new();
    r.foo();
    code(&r.av(&["prove", FOO]), 0);
    let o = r.av(&["status", FOO]);
    code(&o, 0);
    assert!(
        o.stdout.starts_with(
            "demo/no-foo（script）\n情形：src 下的任何文件\n预期：不出现 foo\n证明：证明有效，20"
        ),
        "{}",
        o.all()
    );
    assert!(
        o.stdout.contains("证明，整套连跑 3 次结果一致，工具 sh "),
        "{}",
        o.all()
    );
    for want in [
        "    会报错 detect：2 个样例，全部符合期望：拦 2\n",
        "    不误报 clean：1 个样例，全部符合期望：过 1\n",
        "    范围对 scope：1 个样例，全部符合期望：过 1\n",
        "已知缺口：0 条\n",
        "验收中被拦：累计 0 次，近 30 天 0 次\n",
    ] {
        assert!(o.stdout.contains(want), "missing {want}: {}", o.all());
    }
    let j = r.av(&["status", FOO, "--json"]);
    let v: serde_json::Value = serde_json::from_str(&j.stdout).unwrap();
    assert_eq!(v["proof"], "valid");
    assert_eq!(v["dims"][0]["dim"], "detect");
}

#[test]
fn one_stale_constraint_shows_its_last_proof_and_exits_1() {
    let r = Repo::new();
    r.foo();
    code(&r.av(&["prove", FOO]), 0);
    r.v(
        &format!("constraints/{FOO}/detect.block.third.patch"),
        &new_file("src/d.txt", "foo"),
    );
    let o = r.av(&["status", FOO]);
    code(&o, 1);
    assert!(
        o.stdout.contains("证明：证明作废（上次证明 20"),
        "{}",
        o.all()
    );
    assert!(
        o.stdout.contains("要重新证明：av prove demo/no-foo"),
        "{}",
        o.all()
    );
    assert!(
        o.stdout
            .contains("上次证明的各维度（已作废）：\n    会报错 detect：2 个样例"),
        "{}",
        o.all()
    );
}

#[test]
fn unknown_constraint_is_refused() {
    let r = Repo::new();
    r.foo();
    let o = r.av(&["status", "demo/nope"]);
    code(&o, 3);
    assert!(o.stderr.contains("没有约束 demo/nope"), "{}", o.all());
    assert!(o.stdout.is_empty());
}

// ---------- proofs no acceptance has vouched for ----------

fn valid_line(o: &Out) -> &str {
    line(o, "证明有效")
}

#[test]
fn proof_from_a_plain_prove_is_marked_as_not_vouched_for() {
    let r = Repo::new();
    r.foo();
    r.commit();
    code(&r.av(&["prove", FOO]), 0);
    let o = r.status();
    code(&o, 0);
    assert_eq!(
        valid_line(&o),
        "证明有效     1 条，其中 1 条还没经过验收复核"
    );
    assert!(
        o.index().contains("证明有效（未经验收复核）"),
        "{}",
        o.index()
    );
    let v: serde_json::Value = serde_json::from_str(&r.av(&["status", "--json"]).stdout).unwrap();
    assert_eq!(v["valid"], 1);
    assert_eq!(v["untrusted"], 1);
    assert_eq!(v["constraints"][0]["untrusted"], true);
    let one = r.av(&["status", FOO]);
    assert!(one.stdout.contains("  还没经过验收复核"), "{}", one.all());
}

#[test]
fn proof_vouched_for_by_an_acceptance_is_not_marked_until_the_record_is_rewritten() {
    let r = Repo::new();
    r.foo();
    r.commit();
    code(&r.av(&["prove", FOO]), 0);
    code(&r.accept("加功能"), 0);
    let o = r.status();
    assert_eq!(
        valid_line(&o),
        "证明有效     1 条，其中 0 条还没经过验收复核"
    );
    assert!(!o.index().contains("未经验收复核"), "{}", o.index());
    let v: serde_json::Value = serde_json::from_str(&r.av(&["status", "--json"]).stdout).unwrap();
    assert_eq!(v["untrusted"], 0);
    assert_eq!(v["constraints"][0]["untrusted"], false);
    // The record is rewritten by hand afterwards: still valid by fingerprint, no longer vouched for.
    let rec = walk(&r.xdg.join("cache"))
        .into_iter()
        .find(|p| p.parent().is_some_and(|d| d.ends_with("proofs")))
        .unwrap();
    let t = std::fs::read_to_string(&rec).unwrap();
    std::fs::write(&rec, format!("{t}\n")).unwrap();
    assert_eq!(
        valid_line(&r.status()),
        "证明有效     1 条，其中 1 条还没经过验收复核"
    );
}

// ---------- the project key ----------

fn key(root: &Path) -> String {
    agent_verify::xdg::Project::locate(root).unwrap().key
}

#[test]
fn worktrees_of_one_repository_without_a_remote_share_the_key_and_the_proofs() {
    let r = Repo::new();
    r.foo();
    r.commit();
    let wt = r.top.parent().unwrap().join("wt");
    r.git(&["worktree", "add", "-q", wt.to_str().unwrap()]);
    assert_eq!(key(&r.top), key(&wt));
    code(&r.av(&["prove", FOO]), 0);
    let o = r.av_at(&wt, &["status"]);
    code(&o, 0);
    assert_eq!(
        valid_line(&o),
        "证明有效     1 条，其中 1 条还没经过验收复核"
    );
}

#[test]
fn different_repositories_get_different_keys() {
    let (a, b) = (Repo::new(), Repo::new());
    // Both work trees are called `repo`: same name, different repositories.
    assert_eq!(a.top.file_name(), b.top.file_name());
    let (ka, kb) = (key(&a.top), key(&b.top));
    assert!(
        ka.starts_with("repo-") && kb.starts_with("repo-"),
        "{ka} {kb}"
    );
    assert_ne!(ka, kb);
}
