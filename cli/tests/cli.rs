//! Each check gets a case that should pass and one that should fail.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};

static N: AtomicUsize = AtomicUsize::new(0);

struct Repo {
    root: PathBuf,
}

impl Repo {
    fn new() -> Repo {
        let root = std::env::temp_dir().join(format!(
            "av-test-{}-{}",
            std::process::id(),
            N.fetch_add(1, Ordering::SeqCst)
        ));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join(".agents/verify")).unwrap();
        // Code the scopes point at.
        for f in [
            "Modules/Features/MXAIUIModule/Sources/A.swift",
            "Modules/Features/MXAIUIModule/Sources/Chat/B.swift",
            "Modules/Features/MXMeetingModule/Sources/M.swift",
            "Modules/Infra/MXKit/Sources/K.swift",
            "App/Sources/AppDelegate.swift",
            "AGENTS.md",
            ".swiftlint.yml",
        ] {
            let p = root.join(f);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(&p, format!("// {f}\nline2\nline3\n")).unwrap();
        }
        let r = Repo { root };
        r.w("scopes/MXAIUIModule.yaml", "paths: [\"Modules/Features/MXAIUIModule/**\"]\n");
        r.w("scopes/MXMeetingModule.yaml", "paths: [\"Modules/Features/MXMeetingModule/**\"]\n");
        r.w("scopes/MXKit.yaml", "paths: [\"Modules/Infra/MXKit/**\"]\n");
        r.w("scopes/Features.yaml", "includes: [MXAIUIModule, MXMeetingModule]\n");
        r.w("scopes/App.yaml", "paths: [\"App/Sources/**\"]\n");
        r
    }
    fn w(&self, rel: &str, text: &str) {
        let p = self.root.join(".agents/verify").join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    }
    fn code(&self, rel: &str, text: &str) {
        let p = self.root.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    }
    fn av(&self, args: &[&str]) -> (i32, String) {
        let o = Command::new(env!("CARGO_BIN_EXE_av"))
            .arg("--root")
            .arg(&self.root)
            .args(args)
            .current_dir(&self.root)
            .output()
            .unwrap();
        let mut s = String::from_utf8_lossy(&o.stdout).to_string();
        s.push_str(&String::from_utf8_lossy(&o.stderr));
        (o.status.code().unwrap_or(-1), s)
    }
    fn check(&self) -> (i32, String) {
        self.av(&["check"])
    }
    /// The theme example from the design: intent → global rule → module refinement.
    fn theme(&self) {
        self.w(
            "intents/theme/dynamic-color.yaml",
            "statement: 颜色走主题机制，支持明暗切换\nsource: { ref: \"AGENTS.md:1\", date: 2026-11-09 }\nstatus: active\n",
        );
        self.w(
            "constraints/theme/no-raw-layer-color.yaml",
            "when: 任何代码给 layer 设颜色\nexpect: 不直接写 layer.borderColor，走 mx 动态色 API\nwhy: 暗色切换时 cgColor 不跟着变\nscope: all\nparents: [{ id: theme/dynamic-color }]\nguards: [{ stage: commit, means: lint, ref: \".swiftlint.yml#no_direct_layer_border_color_ios\" }]\nstatus: active\n",
        );
        self.w(
            "constraints/theme/ai-module-light-only.yaml",
            "when: 在 MXAIUIModule 里给视图设颜色\nexpect: 走 mx 动态色 API，不进 lint 豁免\nwhy: 只支持 light 是临时决策\nscope: MXAIUIModule\nparents: [{ id: theme/dynamic-color }, { id: theme/no-raw-layer-color }]\nguards: [{ stage: commit, means: lint }]\nstatus: active\n",
        );
    }
    fn review_all(&self) {
        let (c, o) = self.av(&["review", "theme/dynamic-color", "--tree"]);
        assert_eq!(c, 0, "{o}");
    }
}

impl Drop for Repo {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

fn has(out: &str, s: &str) -> bool {
    out.contains(s)
}

#[test]
fn clean_after_review() {
    let r = Repo::new();
    r.theme();
    let (c, o) = r.check();
    assert_eq!(c, 2, "未确认前只有未审：{o}");
    assert!(!has(&o, "错误  "), "{o}");
    r.review_all();
    let (c, o) = r.check();
    assert_eq!(c, 0, "{o}");
}

// 1. fields, enums, ids
#[test]
fn missing_field_and_bad_status() {
    let r = Repo::new();
    r.w("constraints/x/a.yaml", "expect: e\nwhy: w\nguards: [{ stage: commit, means: lint }]\nstatus: live\n");
    let (c, o) = r.check();
    assert_eq!(c, 1);
    assert!(has(&o, "约束缺 when"), "{o}");
    assert!(has(&o, "status 取值不对：live"), "{o}");
}

#[test]
fn unknown_field_and_duplicate_id() {
    let r = Repo::new();
    r.w("constraints/x/a.yaml", "when: w\nexpect: e\nwhy: y\nstatement: oops\nstatus: proposed\n");
    r.w("intents/x/b.yaml", "statement: s\nsource: { ref: 会话 }\nstatus: active\n");
    r.w("constraints/x/b.yaml", "when: w\nexpect: e\nwhy: y\nstatus: proposed\n");
    let (c, o) = r.check();
    assert_eq!(c, 1);
    assert!(has(&o, "格式不对"), "{o}");
    assert!(has(&o, "编号 x/b 与"), "{o}");
}

// 2. references and cycles
#[test]
fn missing_parent_cycle_and_replaced_by() {
    let r = Repo::new();
    r.w("constraints/x/a.yaml", "when: w\nexpect: e\nwhy: y\nparents: [{ id: x/b }]\nstatus: proposed\nreplaced_by: x/zzz\n");
    r.w("constraints/x/b.yaml", "when: w\nexpect: e\nwhy: y\nparents: [{ id: x/a }]\nstatus: proposed\n");
    r.w("constraints/x/c.yaml", "when: w\nexpect: e\nwhy: y\nparents: [{ id: nope/none }]\nstatus: proposed\n");
    let (c, o) = r.check();
    assert_eq!(c, 1);
    assert!(has(&o, "父链成环"), "{o}");
    assert!(has(&o, "父节点不存在：nope/none"), "{o}");
    assert!(has(&o, "replaced_by 指向的记录不存在：x/zzz"), "{o}");
}

// 3. scopes
#[test]
fn undeclared_empty_and_cyclic_scopes() {
    let r = Repo::new();
    r.w("constraints/x/a.yaml", "when: w\nexpect: e\nwhy: y\nscope: Nowhere\nstatus: proposed\n");
    r.w("scopes/Gone.yaml", "paths: [\"Modules/Bridge/RustBridge/**\"]\n");
    r.w("scopes/L1.yaml", "includes: [L2]\n");
    r.w("scopes/L2.yaml", "includes: [L1]\n");
    let (c, o) = r.check();
    assert_eq!(c, 1);
    assert!(has(&o, "作用域 Nowhere 没有声明"), "{o}");
    assert!(has(&o, "作用域已空"), "{o}");
    assert!(has(&o, "includes 成环"), "{o}");
}

// U14: a directory move empties a scope; fixing one scope file is enough.
#[test]
fn directory_move_needs_one_scope_edit() {
    let r = Repo::new();
    r.theme();
    r.review_all();
    std::fs::rename(
        r.root.join("Modules/Features/MXAIUIModule"),
        r.root.join("Modules/Features/MXAIModule"),
    )
    .unwrap();
    let (c, o) = r.check();
    assert_eq!(c, 1);
    assert!(has(&o, "scopes/MXAIUIModule.yaml  作用域已空"), "{o}");
    r.w("scopes/MXAIUIModule.yaml", "paths: [\"Modules/Features/MXAIModule/**\"]\n");
    let (c, o) = r.check();
    assert_eq!(c, 0, "约束文件不用动：{o}");
}

// U14 with references: refs written relative to a scope survive the move too.
#[test]
fn scope_relative_refs_survive_a_move() {
    let r = Repo::new();
    r.code("Modules/Features/MXAIUIModule/RULES.md", "rule one\nrule two\n");
    r.w("intents/x/rule.yaml", "statement: 规则一\nsource: { ref: \"MXAIUIModule:RULES.md:1\" }\nstatus: active\n");
    r.w("constraints/x/c.yaml", "when: w\nexpect: e\nwhy: y\nscope: MXAIUIModule\nparents: [{ id: x/rule }]\nguards: [{ stage: commit, means: lint, ref: \"MXAIUIModule:RULES.md\" }]\nstatus: active\n");
    r.av(&["review", "x/rule", "--tree"]);
    let (c, o) = r.check();
    assert_eq!(c, 0, "{o}");
    std::fs::rename(r.root.join("Modules/Features/MXAIUIModule"), r.root.join("Modules/Features/MXAIModule")).unwrap();
    r.w("scopes/MXAIUIModule.yaml", "paths: [\"Modules/Features/MXAIModule/**\"]\n");
    let (c, o) = r.check();
    assert_eq!(c, 0, "只改作用域文件：{o}");
    r.code("Modules/Features/MXAIModule/RULES.md", "rule one changed\nrule two\n");
    let (c, o) = r.check();
    assert_eq!(c, 2);
    assert!(has(&o, "出处 MXAIUIModule:RULES.md:1 的内容变了"), "{o}");
}

// 4. refinement stays inside its parent
#[test]
fn refinement_outside_parent() {
    let r = Repo::new();
    r.w("constraints/x/parent.yaml", "when: w\nexpect: e\nwhy: y\nscope: MXAIUIModule\nguards: [{ stage: commit, means: lint }]\nstatus: active\n");
    r.w("constraints/x/inside.yaml", "when: w\nexpect: e2\nwhy: y\nscope: \"MXAIUIModule:Sources/Chat/**\"\nparents: [{ id: x/parent }]\nguards: [{ stage: commit, means: lint }]\nstatus: active\n");
    r.w("constraints/x/outside.yaml", "when: w\nexpect: e3\nwhy: y\nscope: Features\nparents: [{ id: x/parent }]\nguards: [{ stage: commit, means: lint }]\nstatus: active\n");
    let (c, o) = r.check();
    assert_eq!(c, 1);
    assert!(has(&o, "outside.yaml  作用域不是父约束 x/parent 的子集"), "{o}");
    assert!(!has(&o, "inside.yaml  作用域不是"), "{o}");
}

// 5. suspect and unreviewed (U9, U10, U19)
#[test]
fn parent_change_marks_children_suspect_and_review_tree_clears() {
    let r = Repo::new();
    r.theme();
    r.review_all();
    r.w(
        "intents/theme/dynamic-color.yaml",
        "statement: 颜色统一走主题机制，支持明暗切换\nsource: { ref: \"AGENTS.md:1\", date: 2026-11-09 }\nstatus: active\n",
    );
    let (c, o) = r.check();
    assert_eq!(c, 2, "{o}");
    assert!(has(&o, "no-raw-layer-color.yaml  父节点 theme/dynamic-color 改过"), "{o}");
    assert!(has(&o, "ai-module-light-only.yaml  父节点 theme/dynamic-color 改过"), "{o}");
    let (_, f) = r.av(&["find", "theme/dynamic-color"]);
    assert!(has(&f, "子孙 2 条"), "{f}");
    r.review_all();
    let (c, o) = r.check();
    assert_eq!(c, 0, "{o}");
}

#[test]
fn retired_parent_and_edited_child() {
    let r = Repo::new();
    r.theme();
    r.review_all();
    r.w(
        "constraints/theme/ai-module-light-only.yaml",
        &std::fs::read_to_string(r.root.join(".agents/verify/constraints/theme/ai-module-light-only.yaml"))
            .unwrap()
            .replace("，不进 lint 豁免", ""),
    );
    let (c, o) = r.check();
    assert_eq!(c, 2);
    assert!(has(&o, "ai-module-light-only.yaml  确认后又改过"), "{o}");
    let t = std::fs::read_to_string(r.root.join(".agents/verify/constraints/theme/no-raw-layer-color.yaml"))
        .unwrap()
        .replace("status: active", "status: retired");
    r.w("constraints/theme/no-raw-layer-color.yaml", &t);
    let (_, o) = r.check();
    assert!(has(&o, "父节点 theme/no-raw-layer-color 已废弃"), "{o}");
}

// 6. guards
#[test]
fn guards() {
    let r = Repo::new();
    r.w("constraints/x/none.yaml", "when: w\nexpect: e\nwhy: y\nstatus: active\n");
    r.w("constraints/x/bad.yaml", "when: w\nexpect: e2\nwhy: y\nguards: [{ stage: nightly, means: fuzz }]\nstatus: active\n");
    r.w("constraints/x/ref.yaml", "when: w\nexpect: e3\nwhy: y\nguards: [{ stage: commit, means: lint, ref: \"Tools/checks/gone.py\" }]\nstatus: active\n");
    r.w("constraints/x/case.yaml", "when: w\nexpect: e4\nwhy: y\nguards: [{ stage: accept, means: unit, ref: CASE-DEVPANEL-3 }]\nstatus: active\n");
    r.w("constraints/x/proposed.yaml", "when: w\nexpect: e5\nwhy: y\nstatus: proposed\n");
    let (c, o) = r.check();
    assert_eq!(c, 1);
    assert!(has(&o, "none.yaml  生效的约束没有守护"), "{o}");
    assert!(has(&o, "stage 取值不对：nightly"), "{o}");
    assert!(has(&o, "means 取值不对：fuzz"), "{o}");
    assert!(has(&o, "ref 指向的文件不存在：Tools/checks/gone.py"), "{o}");
    assert!(!has(&o, "case.yaml  错误"), "{o}");
    assert!(!has(&o, "proposed.yaml  生效的约束没有守护"), "{o}");
}

// 7. source fingerprint (U13); external sources are only hints (U12)
#[test]
fn source_file_change_and_external_source() {
    let r = Repo::new();
    r.theme();
    r.w("intents/x/prd.yaml", "statement: 录制中的会议不能点进详情\nsource: { ref: \"用户会话\", date: 2026-11-20 }\nstatus: active\n");
    r.review_all();
    r.av(&["review", "x/prd"]);
    let (c, o) = r.check();
    assert_eq!(c, 0, "{o}");
    r.code("AGENTS.md", "// changed first line\nline2\nline3\n");
    let (c, o) = r.check();
    assert_eq!(c, 2);
    assert!(has(&o, "dynamic-color.yaml  出处 AGENTS.md:1 的内容变了"), "{o}");
    r.code("AGENTS.md", "// AGENTS.md\nline2 changed\nline3\n");
    let (c, o) = r.check();
    assert_eq!(c, 0, "只改了别的行，不报：{o}");
}

// find (U5, U6, U7)
#[test]
fn find_by_path_scope_id_keyword() {
    let r = Repo::new();
    r.theme();
    r.w("constraints/meeting/no-detail-while-recording.yaml", "when: 会议在录制中\nexpect: 不能点进详情\nwhy: 需求\nscope: MXMeetingModule\nguards: [{ stage: accept, means: e2e }]\nstatus: active\n");
    r.w("constraints/infra/keychain-only-in-mxkit.yaml", "when: 任何代码读写 Keychain\nexpect: 只经 MXKeychainBackend 调用\nwhy: 推断：集中处理访问组\nscope: all\nguards: [{ stage: commit, means: lint, ref: \"AGENTS.md\" }]\nstatus: active\n");
    r.w("constraints/todo/open-count.yaml", "when: 两条未完成，标完成一条\nexpect: 未完成数从 2 变成 1\nwhy: 需求\nguards: [{ stage: accept, means: unit }]\nstatus: active\n");
    r.w("constraints/theme/old.yaml", "when: 旧\nexpect: 旧规则\nwhy: y\nscope: MXAIUIModule\nstatus: retired\n");
    r.review_all();

    let (c, o) = r.av(&["find", "Modules/Features/MXAIUIModule/Sources/A.swift"]);
    assert_eq!(c, 0);
    assert!(has(&o, "theme/ai-module-light-only"), "{o}");
    assert!(has(&o, "theme/no-raw-layer-color"), "全部代码的约束也要出：{o}");
    assert!(has(&o, "infra/keychain-only-in-mxkit"), "{o}");
    assert!(has(&o, "← theme/dynamic-color"), "带父链：{o}");
    assert!(!has(&o, "meeting/no-detail-while-recording"), "别的模块不出：{o}");
    assert!(!has(&o, "theme/old"), "废弃的不出：{o}");
    assert!(!has(&o, "todo/open-count"), "不绑定代码位置的行为约束不按路径出：{o}");
    let (_, o) = r.av(&["find", "未完成数"]);
    assert!(has(&o, "todo/open-count"), "关键词仍能查到：{o}");

    let (_, o) = r.av(&["find", "App/Sources/New.swift"]);
    assert!(has(&o, "infra/keychain-only-in-mxkit"), "{o}");
    assert!(!has(&o, "theme/ai-module-light-only"), "{o}");

    let (_, o) = r.av(&["find", "Features"]);
    assert!(has(&o, "meeting/no-detail-while-recording") && has(&o, "theme/ai-module-light-only"), "{o}");

    let (_, o) = r.av(&["find", "Keychain"]);
    assert!(has(&o, "infra/keychain-only-in-mxkit"), "{o}");

    let (c, _) = r.av(&["find", "没有这个词"]);
    assert_eq!(c, 1);
}

#[test]
fn except_scope() {
    let r = Repo::new();
    r.w("constraints/x/no-ffi.yaml", "when: 调 FFI\nexpect: 只在桥接层\nwhy: y\nscope: { except: [MXKit] }\nguards: [{ stage: commit, means: lint }]\nstatus: active\n");
    let (_, o) = r.av(&["find", "Modules/Infra/MXKit/Sources/K.swift"]);
    assert!(!has(&o, "x/no-ffi"), "{o}");
    let (_, o) = r.av(&["find", "App/Sources/AppDelegate.swift"]);
    assert!(has(&o, "x/no-ffi"), "{o}");
}

// U26: 2,000 records
#[test]
fn two_thousand_records_are_fast() {
    let r = Repo::new();
    r.w("intents/gen/root.yaml", "statement: 根\nsource: { ref: 会话 }\nstatus: active\n");
    for i in 0..2000 {
        let scope = ["MXAIUIModule", "MXMeetingModule", "MXKit", "App", "Features"][i % 5];
        r.w(
            &format!("constraints/gen{}/c{i}.yaml", i % 20),
            &format!("when: 情形 {i}\nexpect: 效果 {i}\nwhy: y\nscope: {scope}\nparents: [{{ id: gen/root }}]\nguards: [{{ stage: commit, means: lint }}]\nstatus: active\n"),
        );
    }
    let t = std::time::Instant::now();
    let (c, _) = r.check();
    let check_ms = t.elapsed().as_millis();
    let t = std::time::Instant::now();
    r.av(&["find", "Modules/Features/MXAIUIModule/Sources/A.swift"]);
    let find_ms = t.elapsed().as_millis();
    eprintln!("2000 records: check {check_ms} ms, find {find_ms} ms");
    assert_eq!(c, 2);
    let _ = Path::new("");
    assert!(check_ms < 3000, "check {check_ms} ms");
}
