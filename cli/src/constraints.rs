//! The constraints on disk: `.agents/verify/constraints/<领域>/<名字>/constraint.yaml`, how each
//! type is made up, and reading them (`edit.rs` writes them).
//! Every check here is about presence and format, never about whether a constraint is right.

use serde::Serialize;
use serde_yaml::Value;
use std::path::{Path, PathBuf};

pub const TYPES: [&str; 7] = [
    "static",
    "test",
    "render",
    "device-flow",
    "spec-review",
    "e2e",
    "human",
];
/// Types that were renamed, as (old, new). No alias: the old name is refused, naming the new one.
const RENAMED: [(&str, &str); 1] = [("ui-test", "device-flow")];
/// Types that run every time, all at once, by the batch script.
pub const REQUIRED_TYPES: [&str; 2] = ["static", "test"];
/// Where a project with `test` constraints says how to run its tests.
pub const TESTS_SCRIPT: &str = ".agents/verify/tests.sh";

/// What to do with an item its type does not use, once it is stored.
pub const NOT_USED: &str = "写空删掉";

/// What that script has to do.
pub const TESTS_SCRIPT_RULE: &str = "每个项目写一次，之后的 test 约束共用。它只做两件事：用项目自己的测试命令把 av_ 开头的测试都跑到（全跑也行），每份结果记录打印一行 record=<路径> format=<xcresult|junit|cargo-text>；退出码照测试的。读记录、核对测试名由 required.py 做，不用写。\n     写完证明它有效：在项目的临时副本里弄坏一次编译、弄坏一个测试，各跑一次 required.py，两次都要报出来";

/// Whether a type has to, may, or must not answer an item.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Need {
    Must,
    /// Has to be answered before `av set` saves; a file stored without it is still read.
    Save,
    May,
    No,
}
use Need::{May, Must, No, Save};

/// One thing a constraint says about itself: asked for by `label`, stored under `key`.
#[derive(Debug)]
pub struct Item {
    pub label: &'static str,
    pub key: &'static str,
    /// In the order of [`TYPES`]. A type answers an item only when some step reads it.
    needs: [Need; 7],
    /// What to write, shown when the item is asked.
    pub hint: &'static str,
}

impl Item {
    pub fn need(&self, kind: &str) -> Need {
        TYPES
            .iter()
            .position(|t| *t == kind)
            .map_or(No, |n| self.needs[n])
    }
    /// [`Item::hint`], in the words of a type that means something else by it.
    pub fn hint_for(&self, kind: &str) -> &'static str {
        match (kind, self.key) {
            ("render", "command") => "渲染完机器就能判对错的（比如点了之后的状态）才写；不写就由 agent 看渲染出来的图和数据判",
            ("render", "setup") => "怎么渲染：跑哪个渲染测试、喂什么数据、看哪几种样子（深浅色、字号、方向）、看图和数据里的哪几处",
            _ => self.hint,
        }
    }
    pub fn is_list(&self) -> bool {
        self.key == "gaps" || self.key == "tests"
    }
}

/// Every item in the order it is asked, shown and stored (`type` is stored after `why`).
pub const ITEMS: [Item; 10] = [
    Item {
        label: "要求",
        key: "constraint",
        needs: [Must; 7],
        hint: "一句「情形：预期」，看着结果就能判对错",
    },
    Item {
        label: "为什么",
        key: "why",
        needs: [Must; 7],
        hint: "破坏了谁会在乎；以后靠它判断该改代码还是改约束",
    },
    Item {
        label: "检查命令",
        key: "command",
        needs: [May, No, May, May, No, No, No],
        hint: "项目已有现成命令能查就写上；不写就用这条约束自己的检查脚本",
    },
    Item {
        label: "测试",
        key: "tests",
        needs: [No, Must, No, No, No, No, No],
        hint: "守着它的测试名，写全名，用「、」分开；以 av_ 开头（测试框架要求 test 开头的用 test_av_），只用小写字母、数字和单下划线",
    },
    Item {
        label: "造场景",
        key: "setup",
        needs: [No, No, Must, May, No, May, May],
        hint: "怎么到要验的状态：构建、借设备、预置数据；正常操作到不了的，写明造哪个输入、改哪里",
    },
    Item {
        label: "可跳过",
        key: "skip_when",
        needs: [No, No, May, May, Must, May, May],
        hint: "改动满足什么条件时不用做这条，看着改动就能判断，比如「没碰 src/ui/」",
    },
    Item {
        label: "该更新",
        key: "update_when",
        needs: [May; 7],
        hint: "出现什么改动，说明这条约束要跟着改",
    },
    Item {
        label: "该删除",
        key: "remove_when",
        needs: [May; 7],
        hint: "出现什么改动，说明不用再守它",
    },
    Item {
        label: "拦不住的",
        key: "gaps",
        needs: [Save; 7],
        hint: "哪些违反发现不了，一行一条，每条以「- 」开头；没找到的，写查过哪些改法",
    },
    Item {
        label: "现存违规",
        key: "existing",
        needs: [May, No, No, No, No, No, No],
        hint: "用户同意保留的：数量和所在函数，不写行号",
    },
];

#[derive(Debug, Clone, Serialize)]
pub struct Constraint {
    /// `<领域>/<名字>`.
    pub id: String,
    pub constraint: String,
    pub why: String,
    #[serde(rename = "type")]
    pub kind: String,
    /// The optional text fields that are present, as (field, value).
    pub fields: Vec<(String, String)>,
    pub gaps: Vec<String>,
    /// `test` only: the test names it names, checked by the batch script.
    pub tests: Vec<String>,
}

impl Constraint {
    /// `static` and `test` always run, all at once, by the batch script; the rest one by one.
    pub fn required(&self) -> bool {
        REQUIRED_TYPES.contains(&self.kind.as_str())
    }

    /// Every item it answers, in the order of [`ITEMS`].
    pub fn answers(&self) -> Vec<(&'static Item, Answer)> {
        ITEMS
            .iter()
            .filter_map(|i| {
                let a = match i.key {
                    "constraint" => Answer::Text(self.constraint.clone()),
                    "why" => Answer::Text(self.why.clone()),
                    "gaps" => Answer::List(self.gaps.clone()),
                    "tests" => Answer::List(self.tests.clone()),
                    k => Answer::Text(self.field(k)?.to_string()),
                };
                (!a.is_empty()).then_some((i, a))
            })
            .collect()
    }

    /// The command that checks it: its own check script when it names none and is checked by a
    /// script. `None` when no command decides it.
    pub fn command(&self) -> Option<String> {
        self.field("command")
            .map(str::to_string)
            .or_else(|| own_check(&self.kind).then(|| own_command(&self.id)))
    }

    pub fn field(&self, name: &str) -> Option<&str> {
        self.fields
            .iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.as_str())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Answer {
    Text(String),
    List(Vec<String>),
}

impl Answer {
    pub fn is_empty(&self) -> bool {
        match self {
            Answer::Text(t) => t.trim().is_empty(),
            Answer::List(l) => l.iter().all(|i| i.trim().is_empty()),
        }
    }
    /// `<标签>：<内容>` the way `av set --fill` reads it; more than one line goes underneath.
    pub fn show(&self, label: &str) -> String {
        let under = |text: &str, first: &str, rest: &str| -> String {
            text.lines()
                .enumerate()
                .map(|(n, l)| match (n, l.is_empty()) {
                    (_, true) => "\n".to_string(),
                    (0, _) => format!("\n{first}{l}"),
                    _ => format!("\n{rest}{l}"),
                })
                .collect()
        };
        match self {
            Answer::Text(t) if !t.trim_end().contains('\n') => format!("{label}：{}", t.trim_end()),
            Answer::Text(t) => format!("{label}：{}", under(t.trim_end(), "  ", "  ")),
            Answer::List(l) if label == "测试" => format!("{label}：{}", l.join("、")),
            Answer::List(l) if l.len() == 1 && !l[0].contains('\n') => format!("{label}：{}", l[0]),
            Answer::List(l) => {
                let items: String = l.iter().map(|i| under(i, "  - ", "    ")).collect();
                format!("{label}：{items}")
            }
        }
    }
}

/// Whether a constraint of this type that names no command has a check script of its own. A
/// `render` without a command has none: what was drawn is judged by reading it.
pub fn own_check(kind: &str) -> bool {
    ["static", "device-flow"].contains(&kind)
}

/// What a type is called now, when its name changed.
pub fn renamed(kind: &str) -> Option<&'static str> {
    RENAMED
        .iter()
        .find(|(old, _)| *old == kind)
        .map(|(_, new)| *new)
}

/// Why this is not a type, or `None` when it is one.
pub fn not_a_type(kind: &str) -> Option<String> {
    if let Some(new) = renamed(kind) {
        return Some(format!("{kind} 已改名为 {new}：用 --type {new}"));
    }
    (!TYPES.contains(&kind)).then(|| format!("只能是 {} 之一", TYPES.join("、")))
}

/// The check script a constraint has when it names no command, relative to the project.
pub fn own_script(id: &str) -> String {
    format!("{SHOWN_DIR}/{id}/check.sh")
}

fn own_command(id: &str) -> String {
    format!("sh {}", own_script(id))
}

pub fn constraints_dir(root: &Path) -> PathBuf {
    root.join(".agents").join("verify").join("constraints")
}

const SHOWN_DIR: &str = ".agents/verify/constraints";

/// All constraints sorted by id, and every format error found (all of them, not just the first).
pub fn load(root: &Path) -> (Vec<Constraint>, Vec<String>) {
    let mut constraints = Vec::new();
    let mut errors = Vec::new();
    let dir = constraints_dir(root);
    if !dir.exists() {
        return (constraints, errors);
    }
    for (domain, dpath, is_dir) in entries(&dir, &mut errors, SHOWN_DIR) {
        let shown = format!("{SHOWN_DIR}/{domain}");
        if !is_dir {
            errors.push(format!(
                "{shown}：不该有文件，它不属于哪条约束；是谁的先弄清，再挪走"
            ));
            continue;
        }
        for (name, npath, is_dir) in entries(&dpath, &mut errors, &shown) {
            let shown = format!("{shown}/{name}");
            if !is_dir {
                errors.push(format!(
                    "{shown}：不该有文件，它不属于哪条约束；是谁的先弄清，再挪走"
                ));
                continue;
            }
            let file = npath.join("constraint.yaml");
            if !file.is_file() {
                errors.push(format!("{shown}：缺 constraint.yaml"));
                continue;
            }
            let read = std::fs::read_to_string(&file).map_err(|e| vec![format!("读不了：{e}")]);
            let with_key = |i: &Item| format!("「{}」（{}）", i.label, i.key);
            match read.and_then(|t| parse(&format!("{domain}/{name}"), &t, with_key)) {
                Ok(r) => constraints.push(r),
                Err(es) => errors.extend(
                    es.into_iter()
                        .map(|e| format!("{shown}/constraint.yaml：{e}")),
                ),
            }
        }
    }
    constraints.sort_by(|a, b| a.id.cmp(&b.id));
    if constraints.iter().any(|c| c.kind == "test") && !root.join(TESTS_SCRIPT).is_file() {
        errors.push(format!(
            ".agents/verify/：有 test 约束，缺 tests.sh：{TESTS_SCRIPT_RULE}"
        ));
    }
    (constraints, errors)
}

/// Whether `<领域>/<名字>/constraint.yaml` is on disk, without parsing it: recording should not
/// stop while the agent is halfway through editing some other constraint.
pub fn exists(root: &Path, id: &str) -> bool {
    valid_id(id)
        && constraints_dir(root)
            .join(id)
            .join("constraint.yaml")
            .is_file()
}

/// The name on disk that `id` reaches though it is written differently: a disk that ignores case
/// finds `a/one` under `A/One`, while git and everything keyed by id do not. For a new
/// constraint it is the domain that may be written differently.
pub fn written_as(root: &Path, id: &str) -> Option<String> {
    let mut dir = constraints_dir(root);
    let mut real = Vec::new();
    for part in id.split('/') {
        let named = |same: &dyn Fn(&str) -> bool| {
            std::fs::read_dir(&dir)
                .into_iter()
                .flatten()
                .flatten()
                .map(|e| e.file_name().to_string_lossy().to_string())
                .find(|n| same(n))
        };
        let on_disk = if dir.join(part).exists() && named(&|n| n == part).is_none() {
            named(&|n| n.to_lowercase() == part.to_lowercase())?
        } else {
            part.to_string()
        };
        dir.push(&on_disk);
        real.push(on_disk);
    }
    let real = real.join("/");
    (real != id).then_some(real)
}

/// `a/b`: exactly two non-empty segments, neither `.` nor `..`.
pub fn valid_id(id: &str) -> bool {
    let parts: Vec<&str> = id.split('/').collect();
    parts.len() == 2
        && parts
            .iter()
            .all(|p| !p.trim().is_empty() && *p != "." && *p != ".." && !p.contains('\\'))
}

/// Entries of a directory sorted by name, dotfiles skipped: (name, path, is directory).
fn entries(dir: &Path, errors: &mut Vec<String>, shown: &str) -> Vec<(String, PathBuf, bool)> {
    let rd = match std::fs::read_dir(dir) {
        Ok(r) => r,
        Err(e) => {
            errors.push(format!("{shown}：读不了：{e}"));
            return Vec::new();
        }
    };
    let mut v: Vec<(String, PathBuf, bool)> = rd
        .flatten()
        .map(|e| {
            let p = e.path();
            (
                e.file_name().to_string_lossy().to_string(),
                p.clone(),
                p.is_dir(),
            )
        })
        .filter(|(n, _, _)| !n.starts_with('.'))
        .collect();
    v.sort();
    v
}

/// Read one constraint file, or everything wrong with it. `name` is how an item is called in
/// a problem: with its key for someone looking at the file, without for `av set`.
pub fn parse(
    id: &str,
    text: &str,
    name: impl Fn(&Item) -> String,
) -> Result<Constraint, Vec<String>> {
    let value: Value =
        serde_yaml::from_str(text).map_err(|e| vec![format!("不是合法的 YAML：{e}")])?;
    let Value::Mapping(map) = value else {
        return Err(vec!["顶层要是字段表（key: value）".into()]);
    };
    let mut errors = Vec::new();
    let get = |key: &str| map.get(Value::String(key.into()));
    let text_of = |key: &str, errors: &mut Vec<String>| -> Option<String> {
        match get(key) {
            None | Some(Value::Null) => None,
            Some(Value::String(s)) if s.trim().is_empty() => {
                errors.push(format!("{key} 是空的"));
                None
            }
            Some(Value::String(s)) => Some(s.clone()),
            Some(_) => {
                errors.push(format!("{key} 要是字符串"));
                None
            }
        }
    };
    let constraint = text_of("constraint", &mut errors);
    let why = text_of("why", &mut errors);
    let kind = text_of("type", &mut errors);
    let written = |key: &str| !matches!(get(key), None | Some(Value::Null));
    if !written("type") {
        errors.push("缺 type".into());
    }
    if let Some(k) = &kind {
        if let Some(why) = not_a_type(k) {
            errors.push(format!("type 是 {k}，{why}"));
        }
    }
    let mut fields = Vec::new();
    for key in ITEMS.iter().filter(|i| !i.is_list()).map(|i| i.key) {
        if key == "constraint" || key == "why" {
            continue;
        }
        if let Some(v) = text_of(key, &mut errors) {
            fields.push((key.to_string(), v));
        }
    }
    let mut gaps = Vec::new();
    match get("gaps") {
        None | Some(Value::Null) => {}
        Some(Value::Sequence(items)) => {
            for g in items {
                match g {
                    Value::String(s) => gaps.push(s.clone()),
                    _ => {
                        errors.push("gaps 的每一项要是字符串".into());
                        break;
                    }
                }
            }
        }
        Some(_) => errors.push("gaps 要是字符串列表".into()),
    }
    let mut tests = Vec::new();
    match get("tests") {
        None | Some(Value::Null) => {}
        Some(Value::Sequence(items)) if !items.is_empty() => {
            for t in items {
                match t {
                    Value::String(s) if !s.trim().is_empty() => {
                        if !valid_test_name(s) {
                            errors.push(format!(
                                "测试名 {s} 要以 av_ 或 test_av_ 开头，只用小写字母、数字和单下划线"
                            ));
                        }
                        tests.push(s.clone());
                    }
                    _ => {
                        errors.push("tests 要是非空的测试名列表".into());
                        break;
                    }
                }
            }
        }
        Some(_) => errors.push("tests 要是非空的测试名列表".into()),
    }
    for i in &ITEMS {
        match kind.as_deref().filter(|k| TYPES.contains(k)) {
            // Without a type only what every type needs can be asked for.
            None if i.needs == [Must; 7] && !written(i.key) => {
                errors.push(format!("缺{}", name(i)));
            }
            Some(k) if i.need(k) == Must && !written(i.key) => {
                errors.push(format!("缺{}：{}", name(i), i.hint_for(k)));
            }
            Some(k) if i.need(k) == No && written(i.key) => {
                errors.push(format!("{k} 不用{}：{NOT_USED}", name(i)));
            }
            _ => {}
        }
    }
    for k in map.keys() {
        let known = match k {
            Value::String(s) => s == "type" || ITEMS.iter().any(|i| i.key == s),
            _ => false,
        };
        if !known {
            let name = match k {
                Value::String(s) => s.clone(),
                other => serde_yaml::to_string(other)
                    .unwrap_or_default()
                    .trim()
                    .to_string(),
            };
            errors.push(format!("未知字段 {name}"));
        }
    }
    if !errors.is_empty() {
        return Err(errors);
    }
    Ok(Constraint {
        id: id.to_string(),
        constraint: constraint.unwrap_or_default(),
        why: why.unwrap_or_default(),
        kind: kind.unwrap_or_default(),
        fields,
        gaps,
        tests,
    })
}

/// `^(test_)?av_[a-z0-9]+(_[a-z0-9]+)*$`: one spelling every stack accepts (Rust warns on `__`).
pub fn valid_test_name(name: &str) -> bool {
    let rest = name.strip_prefix("test_").unwrap_or(name);
    let Some(body) = rest.strip_prefix("av_") else {
        return false;
    };
    !body.is_empty()
        && body.split('_').all(|part| {
            !part.is_empty()
                && part
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
        })
}
