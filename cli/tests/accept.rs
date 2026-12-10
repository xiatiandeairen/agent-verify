//! `av accept start / attach / finish / approve`: each behaviour gets a case that should
//! pass and one that should be refused or reported as a failure.

use agent_verify::proof::{self, ProofState};
use agent_verify::xdg::Dirs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};

static N: AtomicUsize = AtomicUsize::new(0);

const FOO: &str = "demo/no-foo";

/// Blocks (exit 1) when `foo` appears under src/; exits 2 ("broken") when $FLAG exists.
const FOO_CHECK: &str = r#"#!/bin/sh
if [ -n "$FLAG" ] && [ -f "$FLAG" ]; then echo "no-foo: 工具坏了"; exit 2; fi
hits=$(grep -rn foo src | sort)
if [ -n "$hits" ]; then
  echo "$hits"
  echo "no-foo: src 里出现了 foo"
  exit 1
fi
echo "no-foo: ok"
"#;

const FOO_SPEC: &str = "when: src 下的任何文件\nexpect: 不出现 foo\nwhy: foo 是废弃的叫法\nverify: script\ncheck: sh .agents/verify/checks/no-foo.sh\nblock_exit: [1]\ncheck_files: [.agents/verify/checks/no-foo.sh]\n";

struct Repo {
    top: PathBuf,
    xdg: PathBuf,
}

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
}

impl Repo {
    fn new() -> Repo {
        let base = std::env::temp_dir().join(format!(
            "av-accept-{}-{}",
            std::process::id(),
            N.fetch_add(1, Ordering::SeqCst)
        ));
        let _ = std::fs::remove_dir_all(&base);
        let r = Repo {
            top: base.join("repo"),
            xdg: base.join("xdg"),
        };
        std::fs::create_dir_all(&r.top).unwrap();
        std::fs::create_dir_all(&r.xdg).unwrap();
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
    fn flag(&self) -> PathBuf {
        self.xdg.join("flag")
    }
    /// `demo/no-foo`: a cheap script check with two block and two pass samples.
    fn foo(&self) {
        self.foo_spec(FOO_SPEC);
        self.v("checks/no-foo.sh", FOO_CHECK);
        let s = |n: &str, t: &str| self.v(&format!("constraints/{FOO}/{n}.patch"), t);
        s("detect.block.new-file", &new_file("src/b.txt", "foo"));
        s("detect.block.edit", &edit("src/a.txt", "ok", "foo"));
        s("clean.pass.bar", &new_file("src/b.txt", "bar"));
        s("scope.pass.outside-src", &new_file("docs/x.txt", "foo"));
    }
    fn foo_spec(&self, text: &str) {
        self.v(
            &format!("constraints/{FOO}.yaml"),
            &format!("{text}env: {{FLAG: \"{}\"}}\n", self.flag().display()),
        );
    }
    /// A device-bound check (`ui-test` or `e2e`) named `ui/<name>`: blocks when src/ui.txt
    /// says `cut`, and leaves target/ran-<name> behind so a test can tell it ran.
    fn costly(&self, name: &str, verify: &str) {
        let check = format!(
            "#!/bin/sh\nmkdir -p target && touch target/ran-{name}\nif grep -q cut src/ui.txt; then echo \"{name}: 标题被截断\"; exit 1; fi\necho \"{name}: ok\"\n"
        );
        self.v(&format!("checks/{name}.sh"), &check);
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
            "when: 录音列表，窄屏，超长标题\nexpect: 标题按词折行，不出现省略号，不和时长重叠\nwhy: 用户靠标题区分录音\nverify: human\n",
        );
    }
    fn ran(&self, name: &str) -> bool {
        self.top.join(format!("target/ran-{name}")).exists()
    }
    fn clear_ran(&self) {
        let _ = std::fs::remove_dir_all(self.top.join("target"));
    }
    fn av(&self, args: &[&str]) -> Out {
        let o = Command::new(env!("CARGO_BIN_EXE_av"))
            .current_dir(&self.top)
            .env("XDG_CACHE_HOME", self.xdg.join("cache"))
            .env("XDG_STATE_HOME", self.xdg.join("state"))
            .env("XDG_CONFIG_HOME", self.xdg.join("config"))
            .env("XDG_DATA_HOME", self.xdg.join("data"))
            .arg("--root")
            .arg(&self.top)
            .args(args)
            .output()
            .unwrap();
        Out {
            code: o.status.code().unwrap_or(-1),
            stdout: String::from_utf8_lossy(&o.stdout).to_string(),
            stderr: String::from_utf8_lossy(&o.stderr).to_string(),
        }
    }
    fn start(&self, req: &str, extra: &[&str]) -> Out {
        let mut a = vec!["accept", "start", req];
        a.extend_from_slice(extra);
        self.av(&a)
    }
    fn finish(&self) -> Out {
        self.av(&["accept", "finish"])
    }
    fn attach(&self, id: &str, file: &Path) -> Out {
        self.av(&["accept", "attach", id, file.to_str().unwrap()])
    }
    fn judge(&self, id: &str, x: &str, note: &str) -> Out {
        self.av(&["accept", "attach", id, "--existing", x, "--note", note])
    }
    fn dirs(&self) -> Dirs {
        Dirs {
            cache: self.xdg.join("cache/agent-verify"),
            state: self.xdg.join("state/agent-verify"),
            config: self.xdg.join("config/agent-verify"),
        }
    }
    /// An evidence file outside the repo, so the work tree does not move.
    fn evidence(&self, name: &str, bytes: &[u8]) -> PathBuf {
        let p = self.xdg.join("shots").join(name);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(&p, bytes).unwrap();
        p
    }
    fn html_of(&self, finish: &Out) -> String {
        let path = finish
            .stderr
            .lines()
            .find_map(|l| l.strip_prefix("完整版："))
            .expect("html path on stderr");
        std::fs::read_to_string(path).unwrap()
    }
    fn html_dir(&self, finish: &Out) -> PathBuf {
        let path = finish
            .stderr
            .lines()
            .find_map(|l| l.strip_prefix("完整版："))
            .unwrap();
        PathBuf::from(path).parent().unwrap().to_path_buf()
    }
}

impl Drop for Repo {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(self.top.parent().unwrap());
    }
}

fn png(w: u32, h: u32, dot: Option<(u32, u32)>) -> Vec<u8> {
    let img = image::RgbImage::from_fn(w, h, |x, y| match dot {
        Some((dx, dy)) if x.abs_diff(dx) < 6 && y.abs_diff(dy) < 6 => image::Rgb([255, 0, 0]),
        _ => image::Rgb([240, 240, 240]),
    });
    let mut buf = std::io::Cursor::new(Vec::new());
    img.write_to(&mut buf, image::ImageFormat::Png).unwrap();
    buf.into_inner()
}

#[track_caller]
fn code(o: &Out, want: i32) {
    assert_eq!(o.code, want, "{}", o.all());
}

// ---------- 1. proof review ----------

#[test]
fn review_reproves_new_constraints_then_reuses_its_own_proofs() {
    let r = Repo::new();
    r.foo();
    let o = r.start("加功能", &[]);
    code(&o, 0);
    assert!(
        o.stdout.contains("复核证明：重新证明 1 条（通过 1）"),
        "{}",
        o.all()
    );
    code(&r.finish(), 0);
    // Nothing changed: the proof this flow produced is reused, not re-run.
    let o = r.start("加功能", &[]);
    code(&o, 0);
    assert!(o.stdout.contains("复核证明：沿用 1 条"), "{}", o.all());
}

#[test]
fn review_catches_a_weakened_check() {
    // U2: the check no longer blocks; the fingerprint moved, re-proof exposes it.
    let r = Repo::new();
    r.foo();
    code(&r.start("加功能", &[]), 0);
    code(&r.finish(), 0);
    r.v("checks/no-foo.sh", &FOO_CHECK.replace("exit 1", "exit 0"));
    let o = r.start("加功能", &[]);
    code(&o, 1);
    assert!(
        o.stdout
            .contains("复核证明：重新证明 1 条（通过 0，没通过 1）"),
        "{}",
        o.all()
    );
    assert!(o.stdout.contains("没通过 demo/no-foo"), "{}", o.all());
    assert!(o.stdout.contains("期望 拦  实际 过"), "{}", o.all());
    let f = r.finish();
    code(&f, 1);
    assert!(f.stdout.contains("结论：有 1 条没达到"), "{}", f.all());
    assert!(
        f.stdout.contains("没达到 demo/no-foo：证明没通过"),
        "{}",
        f.all()
    );
}

// ---------- 2. forged proofs ----------

#[test]
fn proof_from_a_plain_prove_is_rerun_and_accepted() {
    let r = Repo::new();
    r.foo();
    code(&r.av(&["prove", FOO]), 0);
    // A record written outside the accept flow is not taken on trust.
    let o = r.start("加功能", &[]);
    code(&o, 0);
    assert!(
        o.stdout.contains("复核证明：重新证明 1 条（通过 1）"),
        "{}",
        o.all()
    );
}

#[test]
fn proof_record_edited_after_an_acceptance_vouched_for_it_is_rerun() {
    // Same fingerprint, but the record is no longer the one the acceptance produced.
    let r = Repo::new();
    r.foo();
    code(&r.start("加功能", &[]), 0);
    code(&r.finish(), 0);
    let proofs = r
        .xdg
        .join("cache/agent-verify")
        .read_dir()
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path()
        .join("proofs");
    let rec = proofs.read_dir().unwrap().next().unwrap().unwrap().path();
    let mut v: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&rec).unwrap()).unwrap();
    v["proved_at"] = serde_json::Value::String("2000-01-01T00:00:00Z".into());
    std::fs::write(&rec, v.to_string()).unwrap();
    let o = r.start("加功能", &[]);
    code(&o, 0);
    assert!(
        o.stdout.contains("复核证明：重新证明 1 条（通过 1）"),
        "{}",
        o.all()
    );
}

#[test]
fn hand_written_proof_is_rerun_and_caught() {
    // U3: weaken the check, then forge a record for the new fingerprint.
    let r = Repo::new();
    r.foo();
    code(&r.start("加功能", &[]), 0);
    code(&r.finish(), 0);
    r.v("checks/no-foo.sh", &FOO_CHECK.replace("exit 1", "exit 0"));
    let fp = match proof::status(&r.top, &r.dirs(), FOO).unwrap() {
        ProofState::Stale { fp } => fp,
        other => panic!("{other:?}"),
    };
    let proofs = r
        .xdg
        .join("cache/agent-verify")
        .read_dir()
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path()
        .join("proofs");
    let old = proofs.read_dir().unwrap().next().unwrap().unwrap().path();
    let mut rec: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(old).unwrap()).unwrap();
    rec["fp"] = serde_json::Value::String(fp.clone());
    std::fs::write(proofs.join(format!("{fp}.json")), rec.to_string()).unwrap();
    assert!(
        matches!(
            proof::status(&r.top, &r.dirs(), FOO).unwrap(),
            ProofState::Proved(_)
        ),
        "the forgery looks valid"
    );

    let o = r.start("加功能", &[]);
    code(&o, 1);
    assert!(o.stdout.contains("没通过 demo/no-foo"), "{}", o.all());
    let f = r.finish();
    code(&f, 1);
    assert!(
        f.stdout
            .lines()
            .nth(1)
            .unwrap()
            .starts_with("结论：有 1 条没达到"),
        "{}",
        f.all()
    );
    // The contradicted record is gone: it cannot pass for a proof anywhere else.
    assert!(matches!(
        proof::status(&r.top, &r.dirs(), FOO).unwrap(),
        ProofState::Stale { .. }
    ));
}

// ---------- 3. cheap checks: block stops ----------

#[test]
fn cheap_checks_all_pass_and_costly_ones_run() {
    let r = Repo::new();
    r.foo();
    r.costly("title", "ui-test");
    let o = r.start("加功能", &["--pick", "ui/title", "--reason", "改了列表"]);
    code(&o, 0);
    assert!(
        o.stdout
            .contains("便宜的检查（全跑）：1 条，过 1，拦 0，出错 0"),
        "{}",
        o.all()
    );
    assert!(r.ran("title"));
}

#[test]
fn cheap_block_stops_and_tells_the_agent_why() {
    // U1: the code violates; the acceptance stops before the costly checks.
    let r = Repo::new();
    r.foo();
    r.costly("title", "ui-test");
    r.commit();
    r.clear_ran();
    r.w("src/a.txt", "foo\n");
    let o = r.start("加功能", &["--pick", "ui/title", "--reason", "改了列表"]);
    code(&o, 1);
    for want in [
        "拦 demo/no-foo（script）",
        "预期：不出现 foo",
        "为什么有这条：foo 是废弃的叫法",
        "> src/a.txt:1:foo",
        "有拦，验收停在这里",
        "你不能改这条约束和检查",
    ] {
        assert!(o.stdout.contains(want), "missing {want}: {}", o.all());
    }
    // The proof is not blamed for code that violates: it waits for a later round.
    assert!(
        o.stdout.contains("推迟 1：现在的代码不打样例就过不了"),
        "{}",
        o.all()
    );
    assert!(!r.ran("title"), "costly check ran after a block");
    let f = r.finish();
    code(&f, 1);
    assert!(
        f.stdout.contains("ui-test/e2e 1 条没跑（便宜的检查有拦）"),
        "{}",
        f.all()
    );
}

// ---------- 4. check errors go to 要你看 ----------

#[test]
fn exit_code_in_block_exit_is_a_block_not_an_error() {
    let r = Repo::new();
    r.foo_spec(&FOO_SPEC.replace("block_exit: [1]", "block_exit: [1, 2]"));
    r.v("checks/no-foo.sh", FOO_CHECK);
    r.v(
        &format!("constraints/{FOO}/detect.block.x.patch"),
        &new_file("src/b.txt", "foo"),
    );
    r.v(
        &format!("constraints/{FOO}/clean.pass.y.patch"),
        &new_file("src/b.txt", "bar"),
    );
    std::fs::write(r.flag(), "").unwrap();
    let o = r.start("加功能", &[]);
    code(&o, 1);
    let f = r.finish();
    code(&f, 1);
    assert!(f.stdout.contains("结论：有 1 条没达到；"), "{}", f.all());
    assert!(!f.stdout.contains("跑不起来"), "{}", f.all());
}

#[test]
fn check_error_goes_to_look() {
    // U7-like: the tool is broken (exit 2, not in block_exit).
    let r = Repo::new();
    r.foo();
    code(&r.start("加功能", &[]), 0);
    code(&r.finish(), 0);
    std::fs::write(r.flag(), "").unwrap();
    let o = r.start("加功能", &[]);
    code(&o, 2);
    assert!(
        o.stdout
            .contains("出错 demo/no-foo（script）：检查出错（退出码 2，不在 block_exit 里）"),
        "{}",
        o.all()
    );
    let f = r.finish();
    code(&f, 2);
    assert!(
        f.stdout.contains("结论：没有没达到的；1 项要你看"),
        "{}",
        f.all()
    );
    assert!(f.stdout.contains("━ 要你看（1）\n  demo/no-foo 的检查跑不起来\n    原因：检查出错（退出码 2，不在 block_exit 里）"), "{}", f.all());
    assert!(f.stdout.contains("> no-foo: 工具坏了"), "{}", f.all());
}

// ---------- 5. existing is judged through attach ----------

fn existing_repo() -> Repo {
    let r = Repo::new();
    r.w("src/a.txt", "foo\n");
    r.v("checks/no-foo.sh", FOO_CHECK);
    r.foo_spec(&format!("{FOO_SPEC}existing: src/a.txt 里 1 处 foo\n"));
    r.commit();
    r
}

#[test]
fn existing_judged_all_old_is_met_and_marked_as_agents() {
    let r = existing_repo();
    let o = r.start("加功能", &[]);
    code(&o, 0); // not a stop: waits for the judgement
    assert!(
        o.stdout.contains("带 existing 被拦 1（待判断）"),
        "{}",
        o.all()
    );
    assert!(
        o.stdout.contains("existing：src/a.txt 里 1 处 foo"),
        "{}",
        o.all()
    );
    let f = r.finish();
    code(&f, 3);
    assert!(
        f.stderr.contains("带 existing 被拦、还没判断：demo/no-foo"),
        "{}",
        f.all()
    );
    code(&r.judge(FOO, "old", "只有 a.txt 那 1 处"), 0);
    let f = r.finish();
    code(&f, 0);
    assert!(
        f.stdout
            .contains("带 existing 被拦 1 条，agent 判为全是原有 1、有新增 0"),
        "{}",
        f.all()
    );
    assert!(
        f.stdout
            .contains("agent 判的 demo/no-foo：全是原有违规：只有 a.txt 那 1 处"),
        "{}",
        f.all()
    );
    assert!(f.stdout.contains("现存违规 1 条约束"), "{}", f.all());
}

#[test]
fn existing_judged_new_is_not_met_and_other_judgements_are_refused() {
    // U4: one more violation than the summary lists.
    let r = existing_repo();
    r.w("src/c.txt", "foo\n");
    code(&r.start("加功能", &[]), 0);
    code(&r.judge(FOO, "new", "c.txt 是新的"), 0);
    let f = r.finish();
    code(&f, 1);
    assert!(f.stdout.contains("结论：有 1 条没达到"), "{}", f.all());
    assert!(
        f.stdout
            .contains("检查拦了，agent 判为有新增违规：c.txt 是新的（agent 判的）"),
        "{}",
        f.all()
    );
    // Only blocked constraints with existing take a judgement.
    let r2 = Repo::new();
    r2.foo();
    code(&r2.start("加功能", &[]), 0);
    let j = r2.judge(FOO, "old", "x");
    code(&j, 3);
    assert!(j.stderr.contains("不待判断"), "{}", j.all());
}

// ---------- 6. costly checks: only the picked ones ----------

#[test]
fn only_picked_costly_checks_run() {
    let r = Repo::new();
    r.foo();
    r.costly("title", "ui-test");
    r.costly("flow", "e2e");
    r.commit();
    let o = r.start(
        "改小 bug",
        &["--pick", "ui/title", "--reason", "改了列表的标题"],
    );
    code(&o, 0);
    assert!(r.ran("title") && !r.ran("flow"));
    assert!(
        o.stdout
            .contains("贵的检查（按需选）：选了 1 条，过 1，拦 0，出错 0；没选 1 条"),
        "{}",
        o.all()
    );
    let f = r.finish();
    code(&f, 0);
    assert!(
        f.stdout
            .contains("选了 1 条：ui-test/e2e 1 条，过 1，拦 0，出错 0。没选 1 条"),
        "{}",
        f.all()
    );
    assert!(
        f.stdout
            .contains("  选了：ui/title\n  为什么：改了列表的标题"),
        "{}",
        f.all()
    );
    // U8: nothing picked.
    r.clear_ran();
    let o = r.start("改小 bug 2", &[]);
    code(&o, 0);
    assert!(!r.ran("title") && !r.ran("flow"));
    let f = r.finish();
    assert!(f.stdout.contains("没选，2 条都没跑"), "{}", f.all());
    // --all: every ui-test and e2e.
    let o = r.start("全跑", &["--all", "--reason", "发版前"]);
    code(&o, 0);
    assert!(r.ran("title") && r.ran("flow"));
}

#[test]
fn bad_picks_are_refused() {
    let r = Repo::new();
    r.foo();
    r.costly("title", "ui-test");
    for (args, want) in [
        (
            vec!["--pick", "ui/nope", "--reason", "x"],
            "--pick ui/nope：没有这条约束",
        ),
        (
            vec!["--pick", FOO, "--reason", "x"],
            "是便宜的检查，本来就全跑",
        ),
        (
            vec!["--pick", "ui/title"],
            "要用 --reason 写一句为什么选这些",
        ),
    ] {
        let o = r.start("加功能", &args);
        code(&o, 3);
        assert!(o.stderr.contains(want), "{want}: {}", o.all());
    }
    assert!(!r.ran("title"));
}

// ---------- 7. human without evidence: no report ----------

#[test]
fn picked_human_with_evidence_is_for_the_user_to_look_at() {
    let r = Repo::new();
    r.foo();
    r.human("title-wrap");
    let o = r.start(
        "加功能",
        &["--pick", "look/title-wrap", "--reason", "改了列表"],
    );
    code(&o, 0);
    assert!(o.stdout.contains("要取证据（human）"), "{}", o.all());
    assert!(o.stdout.contains("预期：标题按词折行"), "{}", o.all());
    code(
        &r.attach("look/title-wrap", &r.evidence("se.png", &png(32, 32, None))),
        0,
    );
    let f = r.finish();
    code(&f, 2);
    assert!(
        f.stdout.contains("结论：没有没达到的；1 项要你看"),
        "{}",
        f.all()
    );
    assert!(
        f.stdout
            .contains("  look/title-wrap：人看\n    看什么：标题按词折行"),
        "{}",
        f.all()
    );
    assert!(
        f.stdout
            .contains("证据：1 个，和上次认可的比：没有参照 1 ›"),
        "{}",
        f.all()
    );
}

#[test]
fn picked_human_without_evidence_gets_no_report() {
    let r = Repo::new();
    r.foo();
    r.human("title-wrap");
    r.human("other");
    code(
        &r.start(
            "加功能",
            &["--pick", "look/title-wrap", "--reason", "改了列表"],
        ),
        0,
    );
    // Evidence only for what was picked.
    let a = r.attach("look/other", &r.evidence("x.png", b"x"));
    code(&a, 3);
    assert!(a.stderr.contains("这次没被选中"), "{}", a.all());
    let f = r.finish();
    code(&f, 3);
    assert!(
        f.stderr.contains("选中的 human 没附证据：look/title-wrap"),
        "{}",
        f.all()
    );
    assert!(!f.stderr.contains("完整版"), "{}", f.all());
}

// ---------- 8. rounds ----------

#[test]
fn second_round_names_what_failed_in_the_first() {
    let r = Repo::new();
    r.foo();
    r.commit();
    r.w("src/a.txt", "foo\n");
    code(&r.start("加功能", &[]), 1);
    let f = r.finish();
    code(&f, 1);
    assert!(f.stdout.contains("第 1 轮验收\n"), "{}", f.all());
    r.w("src/a.txt", "ok\n");
    code(&r.start("加功能", &[]), 0);
    let f = r.finish();
    code(&f, 0);
    assert!(
        f.stdout
            .contains("第 2 轮验收。第 1 轮有 1 条没达到：demo/no-foo「不出现 foo」，已改"),
        "{}",
        f.all()
    );
    // Every round of one requirement is compared with what was there before round 1.
    assert!(
        f.stdout.contains("━ 这次需求（1 条约束）     达到 1"),
        "{}",
        f.all()
    );
    assert!(
        f.stdout.contains("━ 考题改动                首次验收"),
        "{}",
        f.all()
    );
}

#[test]
fn rounds_count_per_requirement_name() {
    let r = Repo::new();
    r.foo();
    code(&r.start("加功能", &[]), 0);
    code(&r.finish(), 0);
    let o = r.start("另一个需求", &[]);
    assert!(
        o.stdout.starts_with("验收开始：另一个需求（第 1 轮）"),
        "{}",
        o.all()
    );
    let f = r.finish();
    assert!(f.stdout.contains("第 1 轮验收\n"), "{}", f.all());
    let o = r.start("加功能", &[]);
    assert!(
        o.stdout.starts_with("验收开始：加功能（第 2 轮）"),
        "{}",
        o.all()
    );
}

// ---------- 9. exam changes ----------

#[test]
fn exam_changes_none_since_last_finish() {
    let r = Repo::new();
    r.foo();
    code(&r.start("a", &[]), 0);
    let f = r.finish();
    assert!(f.stdout.contains("━ 考题改动                首次验收，没有上一次可比：约束新增 1 条，样例新增 4 个；重新证明 1 条：通过 1"), "{}", f.all());
    code(&r.start("b", &[]), 0);
    let f = r.finish();
    assert!(
        f.stdout
            .contains("━ 考题改动                没有改动；证明全部沿用"),
        "{}",
        f.all()
    );
    assert!(f.stdout.contains("━ 这次需求（0 条约束）"), "{}", f.all());
}

#[test]
fn exam_changes_list_text_samples_gaps_existing() {
    let r = Repo::new();
    r.foo();
    code(&r.start("a", &[]), 0);
    code(&r.finish(), 0);
    r.foo_spec(&format!(
        "{}gaps: [大写 FOO 拦不住]\n",
        FOO_SPEC.replace("expect: 不出现 foo", "expect: 不出现 foo 这个词")
    ));
    r.v(
        &format!("constraints/{FOO}/bypass.gap.upper.patch"),
        &new_file("src/c.txt", "FOO"),
    );
    r.v(
        &format!("constraints/{FOO}/scope.pass.outside-src.patch"),
        &new_file("docs/y.txt", "foo"),
    );
    let o = r.start("b", &[]);
    code(&o, 0);
    let f = r.finish();
    code(&f, 0);
    assert!(
        f.stdout.contains("━ 考题改动                约束文字改了 1 条，gaps 改了 1 条，样例新增 1 个，样例改了 1 个；重新证明 1 条：通过 1"),
        "{}",
        f.all()
    );
    assert!(
        f.stdout.contains("━ 这次需求（1 条约束）     达到 1"),
        "{}",
        f.all()
    );
    let html = r.html_of(&f);
    assert!(
        html.contains("<b>样例新增</b>（1）：demo/no-foo/bypass.gap.upper"),
        "{html}"
    );
    assert!(
        html.contains("<span class=\"ins\">+ expect: 不出现 foo 这个词</span>"),
        "{html}"
    );
}

// ---------- 10. inventory ----------

#[test]
fn inventory_unchanged() {
    let r = Repo::new();
    r.foo();
    code(&r.start("a", &[]), 0);
    let f = r.finish();
    assert!(
        f.stdout.contains(
            "━ 家底变化                现存违规 0 条约束，已知缺口 0（没有上一份报告可比）"
        ),
        "{}",
        f.all()
    );
    code(&r.start("b", &[]), 0);
    let f = r.finish();
    assert!(
        f.stdout
            .contains("━ 家底变化                现存违规 0 → 0 条约束，已知缺口 0 → 0"),
        "{}",
        f.all()
    );
}

#[test]
fn inventory_counts_new_existing_and_gaps() {
    let r = Repo::new();
    r.foo();
    code(&r.start("a", &[]), 0);
    code(&r.finish(), 0);
    r.foo_spec(&format!(
        "{FOO_SPEC}gaps: [大写 FOO 拦不住, 拼接字符串拦不住]\n"
    ));
    r.v(
        "checks/no-bar.sh",
        "#!/bin/sh\nif grep -rq bar src; then echo 'no-bar: 有 bar'; exit 1; fi\n",
    );
    r.v(
        "constraints/demo/no-bar.yaml",
        "when: src\nexpect: 没有 bar\nwhy: 旧叫法\nverify: lint\ncheck: sh .agents/verify/checks/no-bar.sh\nblock_exit: [1]\ncheck_files: [.agents/verify/checks/no-bar.sh]\nexisting: 没有\n",
    );
    code(&r.start("b", &[]), 0);
    let f = r.finish();
    assert!(
        f.stdout
            .contains("━ 家底变化                现存违规 0 → 1 条约束，已知缺口 0 → 2"),
        "{}",
        f.all()
    );
}

// ---------- 11. HTML ----------

#[test]
fn html_report_has_every_constraint_and_its_log() {
    let r = Repo::new();
    r.foo();
    r.costly("title", "ui-test");
    code(&r.start("加功能", &[]), 0);
    let f = r.finish();
    code(&f, 0);
    let html = r.html_of(&f);
    assert!(html.starts_with("<!doctype html>"), "{html}");
    assert!(html.contains("<h1>验收：加功能</h1>"), "{html}");
    assert!(
        html.contains("<b>demo/no-foo</b>") && html.contains("<b>ui/title</b>"),
        "{html}"
    );
    assert!(html.contains("no-foo: ok"), "check log embedded");
    // The summary on stdout goes into the page as well.
    assert!(html.contains("便宜的检查（全跑）"), "{html}");
    assert!(r.html_dir(&f).join("report.txt").exists());
}

#[test]
fn html_report_escapes_check_output() {
    let r = Repo::new();
    r.foo();
    r.v(
        "checks/no-foo.sh",
        &FOO_CHECK.replace(
            "echo \"no-foo: ok\"",
            "echo \"no-foo: ok <script>alert(1)</script>\"",
        ),
    );
    code(&r.start("加功能", &[]), 0);
    let f = r.finish();
    let html = r.html_of(&f);
    assert!(
        !html.contains("<script>alert(1)"),
        "raw markup from a check leaked into the page"
    );
    assert!(
        html.contains("&lt;script&gt;alert(1)&lt;/script&gt;"),
        "{html}"
    );
}

// ---------- 12. marking differences ----------

fn human_round(r: &Repo, req: &str, files: &[(&str, Vec<u8>)]) -> Out {
    code(
        &r.start(req, &["--pick", "look/title-wrap", "--reason", "改了列表"]),
        0,
    );
    for (n, b) in files {
        code(&r.attach("look/title-wrap", &r.evidence(n, b)), 0);
    }
    r.finish()
}

#[test]
fn changed_image_and_text_are_marked() {
    let r = Repo::new();
    r.foo();
    r.human("title-wrap");
    let f = human_round(
        &r,
        "a",
        &[
            ("se.png", png(64, 64, None)),
            ("notes.txt", b"one\ntwo\n".to_vec()),
        ],
    );
    code(&f, 2);
    code(&r.av(&["accept", "approve", "look/title-wrap"]), 0);
    let f = human_round(
        &r,
        "b",
        &[
            ("se.png", png(64, 64, Some((20, 20)))),
            ("notes.txt", b"one\nthree\n".to_vec()),
        ],
    );
    code(&f, 2);
    assert!(
        f.stdout.contains("证据：2 个，和上次认可的比：不同 2 ›"),
        "{}",
        f.all()
    );
    let html = r.html_of(&f);
    let dir = r.html_dir(&f);
    assert!(
        dir.join("diff/look--title-wrap/se.png.diff.png").exists(),
        "diff map written"
    );
    assert!(
        html.contains("src=\"diff/look--title-wrap/se.png.diff.png\""),
        "{html}"
    );
    assert!(
        html.contains("src=\"approved-ref/look--title-wrap/se.png\""),
        "{html}"
    );
    assert!(
        html.contains("<span class=\"del\">- two</span>")
            && html.contains("<span class=\"ins\">+ three</span>"),
        "{html}"
    );
}

#[test]
fn identical_evidence_is_same_and_other_sizes_are_not_compared() {
    let r = Repo::new();
    r.foo();
    r.human("title-wrap");
    human_round(
        &r,
        "a",
        &[
            ("se.png", png(64, 64, None)),
            ("big.png", png(64, 64, None)),
        ],
    );
    code(&r.av(&["accept", "approve", "look/title-wrap"]), 0);
    let f = human_round(
        &r,
        "b",
        &[
            ("se.png", png(64, 64, None)),
            ("big.png", png(80, 64, None)),
        ],
    );
    assert!(
        f.stdout
            .contains("证据：2 个，和上次认可的比：相同 1，不同 1 ›"),
        "{}",
        f.all()
    );
    let html = r.html_of(&f);
    assert!(
        html.contains("尺寸不同：这次 80×64，上次认可 64×64"),
        "{html}"
    );
    assert!(!r
        .html_dir(&f)
        .join("diff/look--title-wrap/big.png.diff.png")
        .exists());
    assert!(!r
        .html_dir(&f)
        .join("diff/look--title-wrap/se.png.diff.png")
        .exists());
}

// ---------- 13. approving evidence ----------

#[test]
fn approved_evidence_becomes_the_next_reference() {
    let r = Repo::new();
    r.foo();
    r.human("title-wrap");
    let f = human_round(&r, "a", &[("se.png", png(32, 32, None))]);
    assert!(
        f.stdout.contains("和上次认可的比：没有参照 1 ›"),
        "{}",
        f.all()
    );
    assert!(
        r.html_of(&f).contains("av accept approve look/title-wrap"),
        "approve entry in the page"
    );
    let a = r.av(&["accept", "approve", "look/title-wrap"]);
    code(&a, 0);
    assert!(
        a.stdout.contains("已认可 look/title-wrap：1 个文件"),
        "{}",
        a.all()
    );
    let stored = r
        .xdg
        .join("data/agent-verify")
        .read_dir()
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    assert!(stored.join("approved/look--title-wrap/se.png").exists());
    let f = human_round(&r, "b", &[("se.png", png(32, 32, None))]);
    assert!(f.stdout.contains("和上次认可的比：相同 1 ›"), "{}", f.all());
}

#[test]
fn approving_needs_a_finished_report_with_evidence() {
    let r = Repo::new();
    r.foo();
    r.human("title-wrap");
    code(
        &r.start("a", &["--pick", "look/title-wrap", "--reason", "x"]),
        0,
    );
    code(
        &r.attach("look/title-wrap", &r.evidence("se.png", &png(32, 32, None))),
        0,
    );
    let a = r.av(&["accept", "approve", "look/title-wrap"]);
    code(&a, 3);
    assert!(a.stderr.contains("还没出报告"), "{}", a.all());
    code(&r.finish(), 2);
    let a = r.av(&["accept", "approve", FOO]);
    code(&a, 3);
    assert!(a.stderr.contains("没有证据"), "{}", a.all());
    assert!(!r.xdg.join("data").exists(), "nothing approved");
}

// ---------- the rest: determinism and a moving work tree ----------

#[test]
fn same_input_same_summary() {
    let make = || {
        let r = Repo::new();
        r.foo();
        r.costly("title", "ui-test");
        r.commit();
        r.w("src/a.txt", "foo\n");
        r
    };
    let (a, b) = (make(), make());
    let (sa, sb) = (a.start("加功能", &[]), b.start("加功能", &[]));
    assert_eq!(sa.stdout, sb.stdout);
    let (fa, fb) = (a.finish(), b.finish());
    assert_eq!(fa.stdout, fb.stdout);
    assert_ne!(fa.stderr, fb.stderr, "paths differ, and only on stderr");
}

#[test]
fn finish_refuses_when_the_work_tree_moved_after_start() {
    let r = Repo::new();
    r.foo();
    code(&r.start("加功能", &[]), 0);
    r.w("src/new.txt", "late edit\n");
    let f = r.finish();
    code(&f, 3);
    assert!(f.stderr.contains("start 之后工作区改了"), "{}", f.all());
    std::fs::remove_file(r.top.join("src/new.txt")).unwrap();
    code(&r.finish(), 0);
}

// ---------- samples that no longer apply to the code ----------

#[test]
fn samples_that_no_longer_apply_go_to_look_not_unmet() {
    // The agent's (compliant) edit moved the context of `detect.block.edit`.
    let r = Repo::new();
    r.foo();
    r.commit();
    r.w("src/a.txt", "okay\n");
    let o = r.start("加功能", &[]);
    code(&o, 2);
    assert!(
        o.stdout.contains("重新证明 1 条（通过 0，样例打不上 1）"),
        "{}",
        o.all()
    );
    assert!(o.stdout.contains("写代码的 agent 不改样例"), "{}", o.all());
    let f = r.finish();
    code(&f, 2);
    assert!(
        f.stdout.contains("结论：没有没达到的；1 项要你看"),
        "{}",
        f.all()
    );
    assert!(
        f.stdout
            .contains("  demo/no-foo 的样例打不上现在的代码，证明没法做"),
        "{}",
        f.all()
    );
}

#[test]
fn a_real_mismatch_next_to_unapplied_samples_is_still_unmet() {
    let r = Repo::new();
    r.foo();
    r.commit();
    r.w("src/a.txt", "okay\n");
    r.v("checks/no-foo.sh", &FOO_CHECK.replace("exit 1", "exit 0"));
    let o = r.start("加功能", &[]);
    code(&o, 1);
    assert!(
        o.stdout.contains("重新证明 1 条（通过 0，没通过 1）"),
        "{}",
        o.all()
    );
    let f = r.finish();
    code(&f, 1);
    assert!(
        f.stdout.contains("没达到 demo/no-foo：证明没通过"),
        "{}",
        f.all()
    );
}

// ---------- T4 fixes: approvals in the next report ----------

#[test]
fn approval_is_listed_in_the_next_report() {
    let r = Repo::new();
    r.foo();
    r.human("title-wrap");
    human_round(&r, "a", &[("se.png", png(32, 32, None))]);
    let a = r.av(&["accept", "approve", "look/title-wrap"]);
    code(&a, 0);
    assert!(
        a.stdout.contains("下一份报告的\"考题改动\"会列出这次认可"),
        "{}",
        a.all()
    );
    let f = human_round(&r, "b", &[("se.png", png(32, 32, None))]);
    code(&f, 2);
    let today = &humantime::format_rfc3339(std::time::SystemTime::now()).to_string()[..10];
    assert!(
        f.stdout
            .contains("━ 考题改动                认可证据 1 次；证明全部沿用"),
        "{}",
        f.all()
    );
    assert!(
        f.stdout.contains(&format!(
            "  认可了 look/title-wrap 的证据：{today}，「a」第 1 轮的 1 个文件（agent 执行的认可"
        )),
        "{}",
        f.all()
    );
    let html = r.html_of(&f);
    assert!(
        html.contains("<h3>认可过的证据</h3>") && html.contains("<b>look/title-wrap</b>"),
        "{html}"
    );
}

#[test]
fn approval_is_not_listed_again_after_it_was_reported() {
    let r = Repo::new();
    r.foo();
    r.human("title-wrap");
    human_round(&r, "a", &[("se.png", png(32, 32, None))]);
    code(&r.av(&["accept", "approve", "look/title-wrap"]), 0);
    let f = human_round(&r, "b", &[("se.png", png(32, 32, None))]);
    assert!(f.stdout.contains("认可了 look/title-wrap"), "{}", f.all());
    // "b" reported it; "c" is compared with "b" and has nothing new to list.
    let f = human_round(&r, "c", &[("se.png", png(32, 32, None))]);
    assert!(!f.stdout.contains("认可了 look/title-wrap"), "{}", f.all());
    assert!(
        f.stdout
            .contains("━ 考题改动                没有改动；证明全部沿用"),
        "{}",
        f.all()
    );
}

// ---------- T4 fixes: only what runs this time is re-proved ----------

#[test]
fn picked_costly_checks_are_reproved() {
    let r = Repo::new();
    r.foo();
    r.costly("title", "ui-test");
    r.costly("flow", "e2e");
    let o = r.start("加功能", &["--pick", "ui/title", "--reason", "改了列表"]);
    code(&o, 0);
    assert!(
        o.stdout.contains("复核证明：重新证明 2 条（通过 2）"),
        "{}",
        o.all()
    );
    assert!(matches!(
        proof::status(&r.top, &r.dirs(), "ui/title").unwrap(),
        ProofState::Proved(_)
    ));
    assert!(matches!(
        proof::status(&r.top, &r.dirs(), "ui/flow").unwrap(),
        ProofState::Stale { .. }
    ));
}

#[test]
fn unpicked_costly_checks_are_not_reproved_or_reported() {
    let r = Repo::new();
    r.foo();
    r.costly("title", "ui-test");
    r.costly("flow", "e2e");
    // Weakened: re-proving it would fail, and used to stop the acceptance.
    r.v("checks/flow.sh", "#!/bin/sh\necho 'flow: ok'\n");
    let o = r.start("加功能", &["--pick", "ui/title", "--reason", "改了列表"]);
    code(&o, 0);
    assert!(
        o.stdout.contains("复核证明：重新证明 2 条（通过 2）"),
        "{}",
        o.all()
    );
    assert!(!o.stdout.contains("ui/flow"), "{}", o.all());
    let f = r.finish();
    code(&f, 0);
    assert!(!f.stdout.contains("ui/flow"), "{}", f.all());
    assert!(r.html_of(&f).contains("没选，这次不复核"));
    // Picked, the same weakened check is caught.
    let o = r.start("加功能", &["--pick", "ui/flow", "--reason", "改了流程"]);
    code(&o, 1);
    assert!(o.stdout.contains("没通过 ui/flow"), "{}", o.all());
}

// ---------- T4 fixes: worktrees keep their own records ----------

impl Repo {
    /// A second work tree of the same repository, here with a remote.
    fn worktree(&self) -> PathBuf {
        self.git(&[
            "remote",
            "add",
            "origin",
            "https://example.invalid/demo.git",
        ]);
        let wt = self.top.parent().unwrap().join("wt");
        self.git(&["worktree", "add", "-q", wt.to_str().unwrap()]);
        wt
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
}

#[test]
fn two_worktrees_accept_at_the_same_time() {
    let r = Repo::new();
    r.foo();
    r.commit();
    let wt = r.worktree();
    code(&r.start("需求 A", &[]), 0);
    let o = r.av_at(&wt, &["accept", "start", "需求 B"]);
    code(&o, 0);
    // The proof is shared: the second work tree reuses what the first one proved.
    assert!(o.stdout.contains("复核证明：沿用 1 条"), "{}", o.all());
    let f = r.finish();
    code(&f, 0);
    assert!(f.stdout.starts_with("验收：需求 A\n"), "{}", f.all());
    let f = r.av_at(&wt, &["accept", "finish"]);
    code(&f, 0);
    assert!(f.stdout.starts_with("验收：需求 B\n"), "{}", f.all());
}

#[test]
fn a_worktree_does_not_see_another_ones_acceptance() {
    let r = Repo::new();
    r.foo();
    r.commit();
    let wt = r.worktree();
    code(&r.start("需求 A", &[]), 0);
    let f = r.av_at(&wt, &["accept", "finish"]);
    code(&f, 3);
    assert!(f.stderr.contains("没有进行中的验收"), "{}", f.all());
    // Round numbers are per work tree as well.
    let o = r.av_at(&wt, &["accept", "start", "需求 A"]);
    assert!(
        o.stdout.starts_with("验收开始：需求 A（第 1 轮）"),
        "{}",
        o.all()
    );
}

// ---------- 临时验证 (av accept temp) ----------

impl Repo {
    fn av_env(&self, env: &[(&str, &str)], args: &[&str]) -> Out {
        let o = Command::new(env!("CARGO_BIN_EXE_av"))
            .current_dir(&self.top)
            .env("XDG_CACHE_HOME", self.xdg.join("cache"))
            .env("XDG_STATE_HOME", self.xdg.join("state"))
            .env("XDG_CONFIG_HOME", self.xdg.join("config"))
            .env("XDG_DATA_HOME", self.xdg.join("data"))
            .envs(env.iter().copied())
            .arg("--root")
            .arg(&self.top)
            .args(args)
            .output()
            .unwrap();
        Out {
            code: o.status.code().unwrap_or(-1),
            stdout: String::from_utf8_lossy(&o.stdout).to_string(),
            stderr: String::from_utf8_lossy(&o.stderr).to_string(),
        }
    }
    /// `av accept temp <what> -- <cmd...>`.
    fn temp(&self, what: &str, cmd: &[&str]) -> Out {
        let mut a = vec!["accept", "temp", what, "--"];
        a.extend_from_slice(cmd);
        self.av(&a)
    }
    fn temp_ev(&self, what: &str, file: &Path) -> Out {
        self.av(&["accept", "temp", what, "--evidence", file.to_str().unwrap()])
    }
    /// A started round with one cheap constraint that passes.
    fn started() -> Repo {
        let r = Repo::new();
        r.foo();
        r.commit();
        code(&r.start("修 bug", &[]), 0);
        r
    }
}

#[test]
fn temp_command_that_exits_0_is_met() {
    let r = Repo::started();
    let t = r.temp("能复现原来的 bug", &["sh", "-c", "echo fixed"]);
    code(&t, 0);
    assert!(
        t.stdout
            .contains("已记下临时验证 1「能复现原来的 bug」：过"),
        "{}",
        t.all()
    );
    let f = r.finish();
    code(&f, 0);
    assert!(
        f.stdout.contains("结论：没有没达到的；没有要你看的"),
        "{}",
        f.all()
    );
    assert!(
        f.stdout
            .contains("━ 临时验证                1 条：过 1，没过 0，要你看 0 ›\n"),
        "{}",
        f.all()
    );
}

#[test]
fn temp_command_that_fails_is_not_met_but_still_recorded() {
    let r = Repo::started();
    let t = r.temp("能复现原来的 bug", &["sh", "-c", "echo boom; exit 3"]);
    // The command's failure goes into the conclusion, not into temp's exit code.
    code(&t, 0);
    assert!(
        t.stdout
            .contains("已记下临时验证 1「能复现原来的 bug」：没过（退出码 3）"),
        "{}",
        t.all()
    );
    let f = r.finish();
    code(&f, 1);
    assert!(
        f.stdout.contains("结论：有 1 条没达到；没有要你看的"),
        "{}",
        f.all()
    );
    assert!(
        f.stdout
            .contains("━ 临时验证                1 条：过 0，没过 1，要你看 0 ›\n"),
        "{}",
        f.all()
    );
    assert!(f.stdout.contains("  临时验证 1「能复现原来的 bug」：没过（退出码 3）\n    命令：sh -c 'echo boom; exit 3'\n    > boom\n"), "{}", f.all());
}

#[test]
fn temp_command_that_cannot_start_is_not_met() {
    let r = Repo::started();
    code(&r.temp("工具在", &["no-such-tool-av-test"]), 0);
    code(&r.finish(), 1);
}

#[test]
fn temp_command_runs_with_a_cleared_environment() {
    let r = Repo::started();
    let env = [("AV_TEMP_SECRET", "leak")];
    // Not passed through: the variable is empty inside the command ...
    code(
        &r.av_env(
            &env,
            &[
                "accept",
                "temp",
                "没漏变量",
                "--",
                "sh",
                "-c",
                "test -z \"$AV_TEMP_SECRET\"",
            ],
        ),
        0,
    );
    // ... so a command that needs it fails; PATH is a machine-level variable and is kept.
    code(
        &r.av_env(
            &env,
            &[
                "accept",
                "temp",
                "要变量",
                "--",
                "sh",
                "-c",
                "test -n \"$AV_TEMP_SECRET\"",
            ],
        ),
        0,
    );
    let f = r.finish();
    code(&f, 1);
    assert!(
        f.stdout.contains("2 条：过 1，没过 1，要你看 0"),
        "{}",
        f.all()
    );
    assert!(
        f.stdout.contains("临时验证 2「要变量」：没过"),
        "{}",
        f.all()
    );
}

#[test]
fn temp_runs_in_the_project_root() {
    let r = Repo::started();
    code(&r.temp("在项目根", &["test", "-f", "src/a.txt"]), 0);
    code(&r.temp("不在别处", &["test", "-f", "a.txt"]), 0);
    let f = r.finish();
    assert!(f.stdout.contains("2 条：过 1，没过 1"), "{}", f.all());
}

#[test]
fn temp_evidence_goes_to_look() {
    let r = Repo::started();
    let t = r.temp_ev(
        "暗色下按钮看得清",
        &r.evidence("dark.png", &png(16, 16, None)),
    );
    code(&t, 0);
    assert!(
        t.stdout
            .contains("已记下临时验证 1「暗色下按钮看得清」：证据 dark.png，归要你看"),
        "{}",
        t.all()
    );
    let f = r.finish();
    code(&f, 2);
    assert!(
        f.stdout.contains("结论：没有没达到的；1 项要你看"),
        "{}",
        f.all()
    );
    assert!(
        f.stdout.contains(
            "━ 要你看（1）\n  临时验证 1「暗色下按钮看得清」：人看\n    证据：dark.png ›\n"
        ),
        "{}",
        f.all()
    );
    assert!(
        f.stdout.contains("1 条：过 0，没过 0，要你看 1 ›"),
        "{}",
        f.all()
    );
}

#[test]
fn temp_evidence_that_is_not_a_file_is_refused() {
    let r = Repo::started();
    let t = r.temp_ev("截图", &r.xdg.join("no-such.png"));
    code(&t, 3);
    assert!(t.stderr.contains("不是文件"), "{}", t.all());
    // Nothing was recorded.
    let f = r.finish();
    code(&f, 0);
    assert!(
        f.stdout.contains("━ 临时验证                无\n"),
        "{}",
        f.all()
    );
}

#[test]
fn several_temps_in_one_round_are_counted_together() {
    let r = Repo::started();
    code(&r.temp("a", &["true"]), 0);
    code(&r.temp("b", &["false"]), 0);
    code(&r.temp_ev("c", &r.evidence("c.txt", b"log")), 0);
    let f = r.finish();
    // A failed temp outranks one to look at.
    code(&f, 1);
    assert!(
        f.stdout.contains("结论：有 1 条没达到；1 项要你看"),
        "{}",
        f.all()
    );
    assert!(
        f.stdout
            .contains("━ 临时验证                3 条：过 1，没过 1，要你看 1 ›"),
        "{}",
        f.all()
    );
}

#[test]
fn temp_needs_an_acceptance_in_progress() {
    let r = Repo::new();
    r.foo();
    let t = r.temp("x", &["true"]);
    code(&t, 3);
    assert!(t.stderr.contains("没有进行中的验收"), "{}", t.all());
}

#[test]
fn temp_after_finish_is_refused() {
    let r = Repo::started();
    code(&r.finish(), 0);
    let t = r.temp("晚了", &["true"]);
    code(&t, 3);
    assert!(t.stderr.contains("已经出了报告"), "{}", t.all());
}

#[test]
fn temp_needs_a_description_and_exactly_one_way_to_verify() {
    let r = Repo::started();
    let t = r.temp("  ", &["true"]);
    code(&t, 3);
    assert!(t.stderr.contains("描述不能为空"), "{}", t.all());
    let t = r.av(&["accept", "temp", "什么都没给"]);
    code(&t, 3);
    assert!(t.stderr.contains("写要跑的命令"), "{}", t.all());
    let ev = r.evidence("x.txt", b"x");
    let t = r.av(&[
        "accept",
        "temp",
        "两个都给",
        "--evidence",
        ev.to_str().unwrap(),
        "--",
        "true",
    ]);
    code(&t, 3);
    assert!(t.stderr.contains("只能给一个"), "{}", t.all());
    // None of the refused ones were recorded.
    let f = r.finish();
    code(&f, 0);
    assert!(
        f.stdout.contains("━ 临时验证                无\n"),
        "{}",
        f.all()
    );
}

#[test]
fn temp_output_inside_the_work_tree_blocks_the_report() {
    let r = Repo::started();
    let t = r.temp("生成文件", &["sh", "-c", "echo x > src/out.txt"]);
    code(&t, 0);
    assert!(t.stdout.contains("finish 会拒绝出报告"), "{}", t.all());
    let f = r.finish();
    code(&f, 3);
    assert!(f.stderr.contains("start 之后工作区改了"), "{}", f.all());
    assert!(
        f.stderr.contains("临时验证的命令在工作区里写了文件也算"),
        "{}",
        f.all()
    );
}

#[test]
fn temp_output_outside_the_work_tree_or_ignored_does_not() {
    let r = Repo::started();
    let out = r.xdg.join("temp-out.txt");
    let t = r.temp(
        "生成文件到外面",
        &["sh", "-c", &format!("echo x > '{}'", out.display())],
    );
    code(&t, 0);
    assert!(!t.stdout.contains("finish 会拒绝出报告"), "{}", t.all());
    code(
        &r.temp(
            "生成到被忽略的目录",
            &["sh", "-c", "mkdir -p target && echo x > target/out.txt"],
        ),
        0,
    );
    assert!(out.exists());
    code(&r.finish(), 0);
}

#[test]
fn no_temps_reads_none() {
    let r = Repo::started();
    let f = r.finish();
    code(&f, 0);
    assert!(f.stdout.contains("━ 这次需求"), "{}", f.all());
    let after_req = f.stdout.split("━ 这次需求").nth(1).unwrap();
    assert!(
        after_req.lines().nth(1).unwrap() == "━ 临时验证                无",
        "{}",
        f.all()
    );
}

#[test]
fn html_report_has_a_temp_section() {
    let r = Repo::started();
    code(
        &r.temp("输出带标签", &["sh", "-c", "echo '<b>hi</b>'; exit 1"]),
        0,
    );
    code(
        &r.temp_ev("截图", &r.evidence("shot.png", &png(16, 16, None))),
        0,
    );
    code(&r.temp_ev("日志", &r.evidence("run.log", b"line <1>")), 0);
    let f = r.finish();
    code(&f, 1);
    let html = r.html_of(&f);
    assert!(html.contains("<h2>临时验证（3）</h2>"), "{html}");
    assert!(
        html.contains("id=\"temp-1\"") && html.contains("输出带标签"),
        "{html}"
    );
    assert!(
        html.contains("<code>sh -c ") && html.contains("&lt;b&gt;hi&lt;/b&gt;&#39;; exit 1"),
        "command shown, escaped: {html}"
    );
    assert!(
        html.contains("&lt;b&gt;hi&lt;/b&gt;") && !html.contains("<b>hi</b>"),
        "output escaped: {html}"
    );
    assert!(html.contains("没过（退出码 1）"), "{html}");
    // Evidence shows like human evidence, without an approved reference.
    assert!(html.contains("<img src=\"temp/2/shot.png\""), "{html}");
    assert!(!html.contains("上次认可</figcaption>"), "{html}");
    assert!(html.contains("<pre>line &lt;1&gt;</pre>"), "{html}");
    assert!(r.html_dir(&f).join("temp/2/shot.png").is_file());
    // Counted in 要你看 and 没达到, with a link to the section.
    assert!(
        html.contains("要你看（2）") && html.contains("没达到（1）"),
        "{html}"
    );
    assert!(html.contains("href=\"#temp-1\""), "{html}");
}

#[test]
fn html_report_without_temps_says_none() {
    let r = Repo::started();
    let f = r.finish();
    let html = r.html_of(&f);
    assert!(html.contains("<h2>临时验证（0）</h2><p>无。</p>"), "{html}");
}

#[test]
fn json_carries_the_temps() {
    let r = Repo::started();
    let t = r.av(&["--json", "accept", "temp", "能过", "--", "true"]);
    code(&t, 0);
    let v: serde_json::Value = serde_json::from_str(&t.stdout).unwrap();
    assert_eq!(v["n"], 1);
    assert_eq!(v["res"], "pass");
    assert_eq!(v["command"], "true");
    code(&r.temp("不过", &["false"]), 0);
    let f = r.av(&["--json", "accept", "finish"]);
    code(&f, 1);
    let v: serde_json::Value = serde_json::from_str(&f.stdout).unwrap();
    let temps = v["temps"].as_array().unwrap();
    assert_eq!(temps.len(), 2);
    assert_eq!(temps[1]["res"], "fail");
    assert_eq!(temps[1]["exit"], 1);
    assert_eq!(v["status"], "not-met");
}

#[test]
fn json_has_no_temps_when_none_were_recorded() {
    let r = Repo::started();
    let f = r.av(&["--json", "accept", "finish"]);
    code(&f, 0);
    let v: serde_json::Value = serde_json::from_str(&f.stdout).unwrap();
    assert_eq!(v["temps"].as_array().unwrap().len(), 0);
}

#[test]
fn next_round_names_failed_temps_of_the_last_one() {
    let r = Repo::started();
    code(&r.temp("bug 修好了", &["false"]), 0);
    code(&r.finish(), 1);
    code(&r.start("修 bug", &[]), 0);
    code(&r.temp("bug 修好了", &["true"]), 0);
    let f = r.finish();
    code(&f, 0);
    assert!(
        f.stdout.contains("第 2 轮验收。第 1 轮临时验证没过 1 条\n"),
        "{}",
        f.all()
    );
    // A clean round after that one says so.
    code(&r.start("修 bug", &[]), 0);
    let f = r.finish();
    assert!(
        f.stdout.contains("第 3 轮验收。第 2 轮没有没达到的\n"),
        "{}",
        f.all()
    );
}

#[test]
fn status_counts_a_failed_temp_in_the_report_list() {
    let r = Repo::started();
    code(&r.temp("bug 修好了", &["false"]), 0);
    code(&r.finish(), 1);
    code(&r.start("另一个", &[]), 0);
    code(&r.finish(), 0);
    let s = r.av(&["--json", "status"]);
    let v: serde_json::Value = serde_json::from_str(&s.stdout).unwrap();
    let reports = v["reports"].as_array().unwrap();
    let of = |req: &str| reports.iter().find(|x| x["req"] == req).unwrap().clone();
    assert_eq!(of("修 bug")["not_met"], 1);
    assert_eq!(of("另一个")["not_met"], 0);
}

#[test]
fn same_temps_same_summary() {
    let make = || {
        let r = Repo::started();
        code(&r.temp("a", &["sh", "-c", "echo one; exit 2"]), 0);
        code(&r.temp_ev("b", &r.evidence("b.txt", b"x")), 0);
        r
    };
    let (a, b) = (make(), make());
    assert_eq!(a.finish().stdout, b.finish().stdout);
}

#[test]
fn temp_help_names_usage_and_exit_codes() {
    let r = Repo::new();
    let h = r.av(&["accept", "temp", "--help"]);
    code(&h, 0);
    assert!(
        h.stdout
            .contains("av accept temp \"<验证什么>\" -- <命令...>"),
        "{}",
        h.all()
    );
    assert!(h.stdout.contains("--evidence <文件>"), "{}", h.all());
    assert!(h.stdout.contains("退出码：0 记下了；3 不收"), "{}", h.all());
}
