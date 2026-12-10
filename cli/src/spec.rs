//! The constraint file (`.agents/verify/constraints/<领域>/<名字>.yaml`) and its
//! samples (`<名字>/<维度>.<期望>.<说明>.patch`), with the format rules from the design.

use serde::Deserialize;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

pub const VERIFY: [&str; 6] = ["lint", "test", "script", "ui-test", "e2e", "human"];
pub const DIMS: [&str; 5] = ["detect", "clean", "scope", "edge", "bypass"];
pub const EXPECTS: [&str; 3] = ["block", "pass", "gap"];
/// Device-bound checks prove only these two dimensions (S5).
pub const PARTIAL_DIMS: [&str; 2] = ["detect", "clean"];

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Raw {
    when: Option<String>,
    expect: Option<String>,
    why: Option<String>,
    verify: Option<String>,
    check: Option<String>,
    block_exit: Option<Vec<i64>>,
    check_files: Option<Vec<String>>,
    env: Option<BTreeMap<String, serde_yaml::Value>>,
    gaps: Option<Vec<String>>,
    existing: Option<String>,
}

#[derive(Debug, Clone)]
pub struct Sample {
    /// File name without `.patch`, e.g. `bypass.block.alias-import`.
    pub name: String,
    pub path: PathBuf,
    pub dim: String,
    pub expect: String,
    /// `expect-output:` lines before the first `diff --git`.
    pub fragments: Vec<String>,
    pub text: String,
}

#[derive(Debug, Clone)]
pub struct Spec {
    /// `<领域>/<名字>`.
    pub id: String,
    /// `<名字>`: what a blocking check's output must mention.
    pub name: String,
    /// Constraint file relative to the project root.
    pub file: String,
    pub when: String,
    pub expect: String,
    pub why: String,
    pub verify: String,
    pub check: Option<String>,
    pub block_exit: Vec<i32>,
    /// Relative to the project root, normalised (no `./`, no trailing `/`).
    pub check_files: Vec<String>,
    pub env: BTreeMap<String, String>,
    pub gaps: Vec<String>,
    pub existing: Option<String>,
    pub samples: Vec<Sample>,
}

impl Spec {
    pub fn is_human(&self) -> bool {
        self.verify == "human"
    }
    /// ui-test and e2e are proved on detect and clean only (S5).
    pub fn is_partial(&self) -> bool {
        matches!(self.verify.as_str(), "ui-test" | "e2e")
    }
}

fn filled(s: &Option<String>) -> bool {
    s.as_deref().is_some_and(|v| !v.trim().is_empty())
}

fn env_name_ok(k: &str) -> bool {
    let mut cs = k.chars();
    matches!(cs.next(), Some(c) if c == '_' || c.is_ascii_alphabetic())
        && cs.all(|c| c == '_' || c.is_ascii_alphanumeric())
}

/// `a/./b/` → `a/b`; `None` for absolute paths or paths leaving the project.
fn norm(p: &str) -> Option<String> {
    let p = p.trim();
    if p.is_empty() || p.starts_with('/') {
        return None;
    }
    let mut parts = Vec::new();
    for c in p.split('/') {
        match c {
            "" | "." => {}
            ".." => return None,
            c => parts.push(c),
        }
    }
    (!parts.is_empty()).then(|| parts.join("/"))
}

pub fn fragments(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    for l in text.lines() {
        if l.starts_with("diff --git ") {
            break;
        }
        if let Some(v) = l.strip_prefix("expect-output:") {
            out.push(v.trim().to_string());
        }
    }
    out
}

/// `<领域>/<名字>`, also accepting the file path with or without `.yaml`.
pub fn normalize_id(arg: &str) -> String {
    let a = arg.trim().trim_start_matches("./");
    let a = a.strip_prefix(".agents/verify/constraints/").unwrap_or(a);
    a.strip_suffix(".yaml")
        .unwrap_or(a)
        .trim_end_matches('/')
        .to_string()
}

/// Load one constraint and its samples. Every format problem is returned, not just the first.
pub fn load(root: &Path, arg: &str) -> Result<Spec, Vec<String>> {
    let id = normalize_id(arg);
    let segs: Vec<&str> = id.split('/').collect();
    if segs.len() != 2 || segs.iter().any(|s| s.is_empty() || *s == "." || *s == "..") {
        return Err(vec![format!("约束名写成 <领域>/<名字>：{arg}")]);
    }
    let file = format!(".agents/verify/constraints/{id}.yaml");
    let abs = root.join(&file);
    let text = match std::fs::read_to_string(&abs) {
        Ok(t) => t,
        Err(_) => return Err(vec![format!("找不到约束 {id}（{file}）")]),
    };
    let raw: Raw = match serde_yaml::from_str(&text) {
        Ok(r) => r,
        Err(e) => return Err(vec![format!("{file}：格式不对：{e}")]),
    };
    let mut errs = Vec::new();
    let e = |errs: &mut Vec<String>, m: String| errs.push(format!("{file}：{m}"));

    for (k, v) in [
        ("when", &raw.when),
        ("expect", &raw.expect),
        ("why", &raw.why),
        ("verify", &raw.verify),
    ] {
        if !filled(v) {
            e(&mut errs, format!("缺 {k}"));
        }
    }
    let verify = raw.verify.clone().unwrap_or_default().trim().to_string();
    if verify == "build" {
        e(&mut errs, "verify 不再有 build：守声明保持严格（可见性、依赖声明）用 lint 或 script；证明违规写法编译不过，写编译失败测试，用 test（自己编译片段的用 script）".to_string());
    } else if !verify.is_empty() && !VERIFY.contains(&verify.as_str()) {
        e(
            &mut errs,
            format!("verify 取值不对：{verify}（可选 {}）", VERIFY.join("、")),
        );
    }
    let human = verify == "human";

    if human {
        let present: Vec<&str> = [
            ("check", raw.check.is_some()),
            ("block_exit", raw.block_exit.is_some()),
            ("check_files", raw.check_files.is_some()),
            ("env", raw.env.is_some()),
            ("gaps", raw.gaps.is_some()),
            ("existing", raw.existing.is_some()),
        ]
        .into_iter()
        .filter(|(_, p)| *p)
        .map(|(k, _)| k)
        .collect();
        if !present.is_empty() {
            e(
                &mut errs,
                format!("verify: human 不能有检查类字段：{}", present.join("、")),
            );
        }
    } else {
        if !filled(&raw.check) {
            e(&mut errs, "缺 check（除 human 外必填）".into());
        }
        match &raw.block_exit {
            None => e(&mut errs, "缺 block_exit（除 human 外必填）".into()),
            Some(v) if v.is_empty() => e(&mut errs, "block_exit 不能为空".into()),
            Some(v) => {
                for c in v {
                    if *c == 0 {
                        e(&mut errs, "block_exit 不能含 0：0 表示过".into());
                    } else if !(1..=255).contains(c) {
                        e(&mut errs, format!("block_exit 取值不对：{c}（1～255）"));
                    }
                }
            }
        }
        match &raw.check_files {
            None => e(&mut errs, "缺 check_files（除 human 外必填）".into()),
            Some(v) if v.is_empty() => e(&mut errs, "check_files 不能为空".into()),
            Some(v) => {
                for f in v {
                    match norm(f) {
                        None => e(&mut errs, format!("check_files 要写项目内的相对路径：{f}")),
                        Some(n) if !root.join(&n).exists() => {
                            e(&mut errs, format!("check_files 里的文件不存在：{f}"))
                        }
                        _ => {}
                    }
                }
            }
        }
    }

    let mut env = BTreeMap::new();
    for (k, v) in raw.env.clone().unwrap_or_default() {
        if !env_name_ok(&k) {
            e(&mut errs, format!("env 变量名不对：{k}"));
        }
        let s = match v {
            serde_yaml::Value::String(s) => s,
            serde_yaml::Value::Number(n) => n.to_string(),
            serde_yaml::Value::Bool(b) => b.to_string(),
            _ => {
                e(&mut errs, format!("env 的 {k} 要写成一个值"));
                continue;
            }
        };
        env.insert(k, s);
    }

    // Samples.
    let dir_rel = format!(".agents/verify/constraints/{id}");
    let dir = root.join(&dir_rel);
    let mut samples = Vec::new();
    if dir.exists() {
        if human {
            e(&mut errs, format!("verify: human 不能有样例：{dir_rel}/"));
        }
        let mut entries: Vec<_> = std::fs::read_dir(&dir)
            .map(|r| r.filter_map(|x| x.ok()).collect())
            .unwrap_or_default();
        entries.sort_by_key(|x| x.file_name());
        for ent in entries {
            let fname = ent.file_name().to_string_lossy().to_string();
            if fname.starts_with('.') {
                continue;
            }
            let rel = format!("{dir_rel}/{fname}");
            if !ent.path().is_file() {
                errs.push(format!("{rel}：样例目录里只放 .patch 文件"));
                continue;
            }
            let Some(stem) = fname.strip_suffix(".patch") else {
                errs.push(format!("{rel}：样例目录里只放 .patch 文件"));
                continue;
            };
            let parts: Vec<&str> = stem.splitn(3, '.').collect();
            if parts.len() != 3 || parts[2].is_empty() {
                errs.push(format!("{rel}：样例名写成 <维度>.<期望>.<说明>.patch"));
                continue;
            }
            let (dim, exp) = (parts[0], parts[1]);
            let mut ok = true;
            if !DIMS.contains(&dim) {
                errs.push(format!(
                    "{rel}：维度取值不对：{dim}（可选 {}）",
                    DIMS.join("、")
                ));
                ok = false;
            }
            if !EXPECTS.contains(&exp) {
                errs.push(format!(
                    "{rel}：期望取值不对：{exp}（可选 {}）",
                    EXPECTS.join("、")
                ));
                ok = false;
            }
            if ok && matches!(verify.as_str(), "ui-test" | "e2e") && !PARTIAL_DIMS.contains(&dim) {
                errs.push(format!(
                    "{rel}：verify: {verify} 只证明 detect、clean 两维，不收 {dim}"
                ));
                ok = false;
            }
            let text = match std::fs::read_to_string(ent.path()) {
                Ok(t) => t,
                Err(err) => {
                    errs.push(format!("{rel}：读不了：{err}"));
                    continue;
                }
            };
            let frags = fragments(&text);
            if frags.iter().any(|f| f.is_empty()) {
                errs.push(format!("{rel}：expect-output: 后面要写片段"));
                ok = false;
            }
            if ok {
                samples.push(Sample {
                    name: stem.to_string(),
                    path: ent.path(),
                    dim: dim.to_string(),
                    expect: exp.to_string(),
                    fragments: frags,
                    text,
                });
            }
        }
    }

    if !errs.is_empty() {
        return Err(errs);
    }
    let name = segs[1].to_string();
    Ok(Spec {
        id,
        name,
        file,
        when: raw.when.unwrap_or_default(),
        expect: raw.expect.unwrap_or_default(),
        why: raw.why.unwrap_or_default(),
        verify,
        check: raw.check,
        block_exit: raw
            .block_exit
            .unwrap_or_default()
            .into_iter()
            .map(|c| c as i32)
            .collect(),
        check_files: raw
            .check_files
            .unwrap_or_default()
            .iter()
            .filter_map(|f| norm(f))
            .collect(),
        env,
        gaps: raw.gaps.unwrap_or_default(),
        existing: raw.existing,
        samples,
    })
}
