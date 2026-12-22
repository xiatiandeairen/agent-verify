//! The constraints on disk: `.agents/verify/constraints/<领域>/<名字>/constraint.yaml`, read-only.
//! Every check here is about presence and format, never about whether a constraint is right.

use serde::Serialize;
use serde_yaml::Value;
use std::path::{Path, PathBuf};

pub const TYPES: [&str; 6] = ["static", "test", "ui-test", "spec-review", "e2e", "human"];
/// Types that run every time, all at once, by the batch script.
pub const REQUIRED_TYPES: [&str; 2] = ["static", "test"];
/// Where a project with `test` constraints says how to run its tests.
pub const TESTS_SCRIPT: &str = ".agents/verify/tests.sh";

const REQUIRED: [&str; 3] = ["constraint", "why", "type"];
const OPTIONAL_TEXT: [&str; 6] = [
    "command",
    "setup",
    "skip_when",
    "update_when",
    "remove_when",
    "existing",
];
/// The optional fields `av start` prints, in this order.
pub const SHOWN: [&str; 5] = [
    "command",
    "setup",
    "skip_when",
    "update_when",
    "remove_when",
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

    pub fn field(&self, name: &str) -> Option<&str> {
        self.fields
            .iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.as_str())
    }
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
                "{shown}：不该有文件，约束放在 <领域>/<名字>/constraint.yaml"
            ));
            continue;
        }
        for (name, npath, is_dir) in entries(&dpath, &mut errors, &shown) {
            let shown = format!("{shown}/{name}");
            if !is_dir {
                errors.push(format!(
                    "{shown}：不该有文件，约束放在 <领域>/<名字>/constraint.yaml"
                ));
                continue;
            }
            let file = npath.join("constraint.yaml");
            if !file.is_file() {
                errors.push(format!("{shown}：缺 constraint.yaml"));
                continue;
            }
            match parse(&format!("{domain}/{name}"), &file) {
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
        errors.push(".agents/verify/：有 test 约束，缺 tests.sh".into());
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

fn parse(id: &str, file: &Path) -> Result<Constraint, Vec<String>> {
    let text = std::fs::read_to_string(file).map_err(|e| vec![format!("读不了：{e}")])?;
    let value: Value =
        serde_yaml::from_str(&text).map_err(|e| vec![format!("不是合法的 YAML：{e}")])?;
    let Value::Mapping(map) = value else {
        return Err(vec!["顶层要是字段表（key: value）".into()]);
    };
    let mut errors = Vec::new();
    let get = |key: &str| map.get(Value::String(key.into()));
    let text_of = |key: &str, required: bool, errors: &mut Vec<String>| -> Option<String> {
        match get(key) {
            None | Some(Value::Null) => {
                if required {
                    errors.push(format!("缺 {key}"));
                }
                None
            }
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
    let constraint = text_of("constraint", true, &mut errors);
    let why = text_of("why", true, &mut errors);
    let kind = text_of("type", true, &mut errors);
    if let Some(k) = &kind {
        if !TYPES.contains(&k.as_str()) {
            errors.push(format!("type 是 {k}，只能是 {} 之一", TYPES.join(", ")));
        }
    }
    let mut fields = Vec::new();
    for key in OPTIONAL_TEXT {
        if let Some(v) = text_of(key, false, &mut errors) {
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
    let has_tests = !matches!(get("tests"), None | Some(Value::Null));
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
    match kind.as_deref() {
        Some("test") => {
            if !has_tests {
                errors.push("test 要写 tests（点名的测试名列表）".into());
            }
            if fields.iter().any(|(k, _)| k == "command" || k == "setup") {
                errors
                    .push("test 不写 command、setup，测试命令写在 .agents/verify/tests.sh".into());
            }
        }
        Some(_) if has_tests => errors.push("只有 test 能写 tests".into()),
        _ => {}
    }
    for k in map.keys() {
        let known = match k {
            Value::String(s) => {
                REQUIRED.contains(&s.as_str())
                    || OPTIONAL_TEXT.contains(&s.as_str())
                    || s == "gaps"
                    || s == "tests"
            }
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
