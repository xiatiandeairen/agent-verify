//! Writing constraints: `av set`, `av sample`, `av remove`, and `av list` for reading them.
//! The caller answers questions by label and is told what to do next; where and how a constraint
//! is stored stays in here. Without content a command only shows; nothing is half written.

use crate::constraints::{
    self, constraints_dir, own_script, takes_command, Answer, Item, Need, ITEMS, TESTS_SCRIPT,
    TYPES,
};
use crate::xdg::{self, Project};
use serde_yaml::{Mapping, Value};
use std::path::{Path, PathBuf};

fn dir_of(p: &Project, id: &str) -> PathBuf {
    constraints_dir(&p.root).join(id)
}

fn file_of(p: &Project, id: &str) -> PathBuf {
    dir_of(p, id).join("constraint.yaml")
}

fn io(path: &Path) -> impl Fn(std::io::Error) -> String + '_ {
    move |e| format!("{}：{e}", path.display())
}

/// `'…'` for a shell.
pub fn quoted(path: &Path) -> String {
    format!("'{}'", path.display().to_string().replace('\'', "'\\''"))
}

fn missing(p: &Project, id: &str) -> String {
    format!(
        "没有这条约束：{id}（看全部：{av} list；新建：{av} set {id} --type <类型>）",
        av = p.av
    )
}

// ---------- list ----------

/// Every constraint with what deciding to update or remove it needs, and the format problems of
/// the ones that cannot be read.
/// Plain text for the shell when it can be read as one word, quoted otherwise.
pub fn word_for_shell(text: &str) -> String {
    let plain = |c: char| c.is_alphanumeric() || "/._-+~".contains(c);
    if !text.is_empty() && text.chars().all(plain) {
        text.into()
    } else {
        quoted(Path::new(text))
    }
}

pub fn list(p: &Project) -> (String, Option<String>) {
    let (all, errors) = constraints::load(&p.root);
    let mut o = if all.is_empty() && errors.is_empty() {
        format!(
            "还没有约束（项目 {}）\n加第一条：{} set <领域>/<名字> --type <{}>（每种类型管什么：av set --help）\n",
            p.root.display(),
            p.av,
            TYPES.join("|")
        )
    } else {
        format!("共 {} 条约束\n", all.len())
    };
    for c in &all {
        o.push_str(&format!("\n{}（{}）\n", c.id, c.kind));
        for (i, a) in c.answers() {
            if ["constraint", "update_when", "remove_when"].contains(&i.key) {
                o.push_str(&indented(&a.show(i.label)));
            }
        }
    }
    if !all.is_empty() {
        o.push_str(&format!(
            "\n看一条的全部内容：{av} set <约束>；看样例：{av} sample <约束>\n",
            av = p.av
        ));
    }
    if !p.root.join(TESTS_SCRIPT).is_file() {
        o.push_str(&format!("\n{}\n", entry_missing(p)));
    }
    let bad = (!errors.is_empty()).then(|| crate::run::format_errors(p, &errors));
    (o, bad)
}

fn entry_missing(p: &Project) -> String {
    format!(
        "项目还没有测试入口，写到这个文件：{}\n     {}",
        p.root.join(TESTS_SCRIPT).display(),
        constraints::TESTS_SCRIPT_RULE
    )
}

/// Every line two spaces in, with a final newline.
pub fn indented(text: &str) -> String {
    text.lines()
        .map(|l| {
            if l.is_empty() {
                "\n".into()
            } else {
                format!("  {l}\n")
            }
        })
        .collect()
}

// ---------- set ----------

/// What the file says now, as far as it can be read: item key → answer, its type, and the keys
/// that belong to no item.
#[derive(Default)]
struct Current {
    text: String,
    kind: Option<String>,
    answers: Vec<(&'static str, Answer)>,
    unknown: Vec<String>,
}

fn answer_of(v: &Value) -> Option<Answer> {
    match v {
        Value::String(s) => Some(Answer::Text(s.clone())),
        Value::Sequence(l) => Some(Answer::List(
            l.iter()
                .map(|x| match x {
                    Value::String(s) => s.clone(),
                    other => serde_yaml::to_string(other)
                        .unwrap_or_default()
                        .trim_end()
                        .to_string(),
                })
                .collect(),
        )),
        _ => None,
    }
}

fn mapping(text: &str) -> Result<Mapping, String> {
    match serde_yaml::from_str(text) {
        Ok(Value::Mapping(m)) => Ok(m),
        Ok(_) => Err("顶层不是字段表".into()),
        Err(e) => Err(e.to_string()),
    }
}

fn current(p: &Project, id: &str) -> Result<Option<Current>, String> {
    let file = file_of(p, id);
    if !constraints::exists(&p.root, id) {
        return Ok(None);
    }
    let text = std::fs::read_to_string(&file).map_err(io(&file))?;
    let map = mapping(&text).map_err(|e| format!("{} 读不出来，先修好它：{e}", file.display()))?;
    let mut c = Current {
        text,
        ..Current::default()
    };
    for (k, v) in &map {
        let k = k.as_str().unwrap_or_default().to_string();
        if k == "type" {
            c.kind = v.as_str().map(str::to_string);
        } else if let Some(i) = ITEMS.iter().find(|i| i.key == k) {
            if let Some(a) = answer_of(v) {
                c.answers.push((i.key, a));
            }
        } else {
            c.unknown.push(k);
        }
    }
    Ok(Some(c))
}

fn same_name(p: &Project, id: &str) -> Result<(), String> {
    match constraints::valid_id(id)
        .then(|| constraints::written_as(&p.root, id))
        .flatten()
    {
        Some(real) => Err(format!("磁盘上写作 {real}，大小写要一致：用 {real}")),
        None => Ok(()),
    }
}

/// A name that is safe as a directory and in a shell without quoting.
fn valid_new_id(id: &str) -> bool {
    constraints::valid_id(id)
        && id.split('/').all(|s| {
            !s.starts_with(['.', '-'])
                && s.chars()
                    .all(|c| c.is_alphanumeric() || c == '-' || c == '_' || c == '.')
        })
}

/// `av set <约束> [--type T]`: what it says now, or what a new one has to answer.
/// With `form` (from standard input) the answers are saved.
pub fn set(
    p: &Project,
    id: &str,
    kind: Option<&str>,
    form: Option<&str>,
) -> Result<String, String> {
    if let Some(k) = kind {
        if !TYPES.contains(&k) {
            return Err(format!("类型是 {k}：只能是 {} 之一", TYPES.join("、")));
        }
    }
    same_name(p, id)?;
    let now = current(p, id)?;
    if now.is_none() {
        if !valid_new_id(id) {
            return Err(format!(
                "约束名 {id} 不对：写成 <领域>/<名字>，只用字母、数字、-、_"
            ));
        }
        if kind.is_none() {
            return Err(missing(p, id));
        }
    }
    match form {
        None => Ok(ask(p, id, kind, now.as_ref())),
        Some(form) => save(p, id, kind, now, form),
    }
}

fn ask(p: &Project, id: &str, kind: Option<&str>, now: Option<&Current>) -> String {
    let empty = Current::default();
    let cur = now.unwrap_or(&empty);
    let kind = kind.or(cur.kind.as_deref()).unwrap_or_default();
    let has = |i: &Item| cur.answers.iter().find(|(k, _)| *k == i.key);
    let mut o = match now {
        None => format!("{id}（{kind}）还没有，要回答：\n\n"),
        Some(_) => format!("{id}（{kind}）\n\n"),
    };
    for i in &ITEMS {
        if let Some((_, a)) = has(i) {
            o.push_str(&format!("{}\n", a.show(i.label)));
        }
    }
    let open: Vec<&Item> = ITEMS
        .iter()
        .filter(|i| i.need(kind) != Need::No && has(i).is_none())
        .collect();
    if now.is_some() && !open.is_empty() {
        o.push_str("\n没写的：\n");
    }
    for i in &open {
        let need = if i.need(kind) == Need::Must {
            "必答"
        } else {
            "可选"
        };
        o.push_str(&format!("{}（{need}）：{}\n", i.label, i.hint));
    }
    let with_type = if now.is_none() || cur.kind.as_deref() != Some(kind) {
        format!(" --type {}", if kind.is_empty() { "<类型>" } else { kind })
    } else {
        String::new()
    };
    let example = if now.is_none() {
        "要求：…\n为什么：\n  长的可以换行，\n  缩进两格接着写"
    } else {
        "该更新：…"
    };
    let rule = if now.is_none() {
        "一项一行，必答的都要写；可选的有才写："
    } else {
        "只写要改的项，没写的项原样保留；要删掉一项就写空，比如「该更新：」："
    };
    o.push_str(&format!(
        "\n保存：{rule}\n{} set {id}{with_type} --fill <<'EOF'\n{example}\nEOF\n",
        p.av
    ));
    o
}

/// The answers in a filled form. A line at the margin starts an item (`要求：…`); indented lines,
/// blank lines and `- ` lines go on with it. Everything not understood is a problem.
fn read_form(
    form: &str,
    unknown: &[String],
) -> (Vec<(&'static Item, Answer)>, Vec<String>, Vec<String>) {
    enum To {
        Item(&'static Item),
        Drop(String),
        Nothing,
    }
    let mut parts: Vec<(To, String, Vec<&str>)> = Vec::new();
    let mut problems = Vec::new();
    for (n, line) in form.lines().enumerate() {
        let goes_on =
            line.trim().is_empty() || line.starts_with([' ', '\t']) || line.starts_with("- ");
        if goes_on {
            match parts.last_mut() {
                Some((_, _, rest)) => rest.push(line),
                None if line.trim().is_empty() => {}
                None => problems.push(format!("第 {} 行前面没有项目名：{line}", n + 1)),
            }
            continue;
        }
        let Some((head, value)) = line.split_once(['：', ':']) else {
            problems.push(format!(
                "第 {} 行认不出是哪一项：{line}（接着上一项写就缩进两格）",
                n + 1
            ));
            continue;
        };
        // 要求（必答） is how the question was asked.
        let label = head.split('（').next().unwrap_or(head).trim();
        let to = if let Some(i) = ITEMS.iter().find(|i| i.label == label) {
            To::Item(i)
        } else if unknown.iter().any(|k| k == label) {
            To::Drop(label.to_string())
        } else {
            let hint = if label == "类型" {
                "用 --type 写"
            } else {
                "接着上一项写就缩进两格"
            };
            problems.push(format!("认不出「{label}」（{hint}）"));
            To::Nothing
        };
        parts.push((to, value.trim().to_string(), Vec::new()));
    }
    let mut answers: Vec<(&'static Item, Answer)> = Vec::new();
    let mut dropped = Vec::new();
    for (to, first, rest) in parts {
        let rest = dedent(&rest);
        match to {
            To::Nothing => {}
            To::Drop(k) if first.is_empty() && rest.is_empty() => dropped.push(k),
            To::Drop(k) => problems.push(format!("「{k}」没有这一项：写空删掉它")),
            To::Item(i) => {
                if answers.iter().any(|(x, _)| x.key == i.key) {
                    problems.push(format!("「{}」写了两次", i.label));
                }
                answers.push((i, to_answer(i, &first, &rest)));
            }
        }
    }
    (answers, dropped, problems)
}

/// Without the indentation all lines share, and without blank lines around them.
fn dedent(lines: &[&str]) -> Vec<String> {
    let blank = |l: &&str| l.trim().is_empty();
    let from = lines.iter().position(|l| !blank(l)).unwrap_or(lines.len());
    let to = lines
        .iter()
        .rposition(|l| !blank(l))
        .map_or(from, |n| n + 1);
    let lines = &lines[from..to];
    let depth = |l: &str| l.len() - l.trim_start_matches([' ', '\t']).len();
    let common = lines
        .iter()
        .filter(|l| !blank(l))
        .map(|l| depth(l))
        .min()
        .unwrap_or(0);
    lines
        .iter()
        .map(|l| l.get(common..).unwrap_or("").to_string())
        .collect()
}

fn to_answer(i: &Item, first: &str, rest: &[String]) -> Answer {
    if !i.is_list() {
        let lines = std::iter::once(first)
            .filter(|f| !f.is_empty())
            .chain(rest.iter().map(String::as_str));
        return Answer::Text(lines.collect::<Vec<_>>().join("\n"));
    }
    let mut out: Vec<String> = Vec::new();
    if !first.is_empty() {
        out.push(first.to_string());
    }
    for l in rest {
        match (l.strip_prefix("- "), out.last_mut()) {
            (Some(x), _) => out.push(x.trim().to_string()),
            (None, Some(last)) if l.starts_with([' ', '\t']) => {
                last.push('\n');
                // Two spaces are the form's indentation; one space or a tab is meant the same.
                let l = l
                    .strip_prefix("  ")
                    .or_else(|| l.strip_prefix([' ', '\t']))
                    .unwrap_or(l);
                last.push_str(l.trim_end());
            }
            _ if l.trim().is_empty() => {}
            _ => out.push(l.trim().to_string()),
        }
    }
    if i.key == "tests" {
        out = out
            .iter()
            .flat_map(|t| t.split(['、', ',', '，', ' ', '\n']))
            .map(str::trim)
            .filter(|t| !t.is_empty())
            .map(str::to_string)
            .collect();
    }
    Answer::List(out)
}

fn save(
    p: &Project,
    id: &str,
    kind: Option<&str>,
    now: Option<Current>,
    form: &str,
) -> Result<String, String> {
    let new_type = kind.is_some_and(|k| now.as_ref().is_some_and(|c| c.kind.as_deref() != Some(k)));
    if form.trim().is_empty() && !new_type {
        return Err(format!(
            "没有收到内容：用 --fill <<'EOF' 从标准输入给，格式看 {} set {id}",
            p.av
        ));
    }
    let is_new = now.is_none();
    let cur = now.unwrap_or_default();
    let (answers, dropped, mut problems) = read_form(form, &cur.unknown);

    // (key, new value or None to delete), only for what really changes.
    let mut changes: Vec<(String, Option<Value>)> = Vec::new();
    let mut shown: Vec<(&'static Item, Option<Answer>, Option<Answer>)> = Vec::new();
    if let Some(k) = kind.filter(|k| cur.kind.as_deref() != Some(k)) {
        changes.push(("type".into(), Some(Value::from(k))));
    }
    changes.extend(dropped.iter().map(|k| (k.clone(), None)));
    let stored = mapping(&cur.text).unwrap_or_default();
    for (i, a) in answers {
        let old = cur
            .answers
            .iter()
            .find(|(k, _)| *k == i.key)
            .map(|(_, a)| a.clone());
        let new = (!a.is_empty()).then_some(a);
        let shape_ok = stored.get(i.key).is_none_or(|v| {
            if i.is_list() {
                v.is_sequence()
            } else {
                v.is_string()
            }
        });
        if shape_ok && old.as_ref().map(|o| o.show("")) == new.as_ref().map(|n| n.show("")) {
            continue;
        }
        let value = new.as_ref().map(|a| match a {
            Answer::Text(t) => Value::from(t.clone()),
            Answer::List(l) => Value::from(l.clone()),
        });
        changes.push((i.key.into(), value));
        shown.push((i, old, new));
    }

    let text = apply(&cur.text, &changes)?;
    let parsed = constraints::parse(id, &text, |i| format!("「{}」", i.label));
    if let Err(es) = &parsed {
        // Nothing is stored for a new one, so there is nothing to delete.
        problems.extend(es.iter().map(|e| {
            if is_new {
                e.replace(constraints::NOT_USED, "去掉这项")
            } else {
                e.clone()
            }
        }));
    }
    let c = match parsed {
        Ok(c) if problems.is_empty() => c,
        _ => {
            return Err(format!(
                "没有保存，{} 处要改：\n  {}",
                problems.len(),
                problems.join("\n  ")
            ))
        }
    };
    if changes.is_empty() {
        return Ok(format!("{id}（{}）没有变化", c.kind));
    }

    let first = !p.root.join(".agents").join("verify").is_dir();
    write_atomically(&file_of(p, id), &text)?;

    let mut o = format!(
        "已保存 {id}（{}）{}\n",
        c.kind,
        if is_new { "：新建" } else { "" }
    );
    if first {
        o.push_str(&format!(
            "这是第一条约束，建在项目 {}；要建在别的目录就先删掉它（{} remove {id} --force），再加 --root <目录> 重建\n",
            p.root.display(),
            p.av
        ));
    }
    if is_new {
        o.push('\n');
        for (i, a) in c.answers() {
            o.push_str(&indented(&a.show(i.label)));
        }
    } else {
        if let (Some(k), Some(old)) = (kind, &cur.kind) {
            if k != old {
                o.push_str(&format!("\n类型\n  原：{old}\n  现：{k}\n"));
            }
        }
        for (i, old, new) in &shown {
            let side = |name: &str, a: &Option<Answer>| match a {
                Some(a) => indented(&a.show(name)),
                None => format!("  {name}：（没有）\n"),
            };
            o.push_str(&format!(
                "\n{}\n{}{}",
                i.label,
                side("原", old),
                side("现", new)
            ));
        }
    }
    let retest = is_new
        || changes
            .iter()
            .any(|(k, _)| ["type", "constraint", "command", "tests"].contains(&k.as_str()));
    o.push_str(&next_steps(p, &c, is_new, retest));
    Ok(o)
}

/// What is left to do for a constraint that was just saved, in the order to do it.
fn next_steps(p: &Project, c: &constraints::Constraint, is_new: bool, retest: bool) -> String {
    let (id, av) = (&c.id, &p.av);
    let mut steps = Vec::new();
    if is_new {
        steps.push(format!(
            "先想好样例，后面的检查拿它们当考题：\n     \
             {av} sample {id} --block \"<违反要求的一种情形>\"\n     \
             {av} sample {id} --pass \"<看着像违反、其实没有的一种情形>\""
        ));
    }
    if takes_command(&c.kind) && c.field("command").is_none() {
        let script = p.root.join(own_script(id));
        if !script.is_file() {
            steps.push(format!(
                "检查脚本就写到这个文件（目录已经建好）：{}\n     在项目根目录跑。退出码 0 过；1 拦，第一行写原因，之后每行「文件:行 说明」；其他是检查自己出错",
                script.display()
            ));
        }
    }
    if c.kind == "test" {
        if is_new {
            steps.push(format!(
                "把 {} 写进项目自己的测试文件，名字一字不差",
                c.tests.join("、")
            ));
        }
        if !p.root.join(TESTS_SCRIPT).is_file() {
            steps.push(entry_missing(p));
        }
    }
    if retest {
        steps.push(format!(
            "{}：{av} sample {id} 会列出样例和怎么跑",
            if is_new {
                if ["spec-review", "e2e", "human"].contains(&c.kind.as_str()) {
                    "逐个判样例，应拦的都拦、应过的都过；判错了改要求的写法，不改样例"
                } else {
                    "逐个跑样例，应拦的都拦、应过的都过；判错了改检查，不改样例"
                }
            } else {
                "要求或检查变了，先补上变化对应的样例，再全部重跑"
            }
        ));
        let real = match c.kind.as_str() {
            "static" | "test" => Some(format!(
                "python3 -I <skill>/scripts/required.py --root {} --only {id}{}（{}）",
                quoted(&p.root),
                p.with_av(),
                crate::run::SKILL_DIR
            )),
            "ui-test" => c.command(),
            _ => None,
        };
        if let Some(real) = real {
            steps.push(format!(
                "在项目现在的代码上跑一次，应当过：{real}\n     \
                 被拦下说明现有代码就违反要求：{}，由用户定",
                if c.kind == "static" {
                    "改代码、留作现存违规还是改要求"
                } else {
                    "改代码还是改要求"
                }
            ));
        }
    }
    if !is_new {
        steps.push(format!(
            "正在一次执行里（有 {av} start 给的编号）时，写明为什么改：{av} record <编号> --change {id} \"<原因>\""
        ));
    }
    let mut o = String::from("\n接下来：\n");
    for (n, s) in steps.iter().enumerate() {
        o.push_str(&format!("  {}. {s}\n", n + 1));
    }
    o
}

/// The stored order of the keys.
fn rank(key: &str) -> usize {
    match key {
        "constraint" => 0,
        "why" => 1,
        "type" => 2,
        k => ITEMS
            .iter()
            .position(|i| i.key == k)
            .map_or(usize::MAX, |n| n + 1),
    }
}

fn one(key: &str, value: &Value) -> Result<String, String> {
    let mut m = Mapping::new();
    m.insert(Value::from(key), value.clone());
    serde_yaml::to_string(&m).map_err(|e| e.to_string())
}

/// Apply the changes to the text of a constraint file, touching only the lines of the changed
/// keys. The result is read back: when a layout the line split does not understand gives other
/// values, the whole file is written anew instead.
fn apply(text: &str, changes: &[(String, Option<Value>)]) -> Result<String, String> {
    let mut want = if text.trim().is_empty() {
        Mapping::new()
    } else {
        mapping(text)?
    };
    for (k, v) in changes {
        let key = Value::from(k.as_str());
        match v {
            Some(v) => {
                want.insert(key, v.clone());
            }
            None => {
                want.shift_remove(&key);
            }
        }
    }
    let by_lines = edit_lines(text, changes)?;
    let same = |t: &str| {
        if want.is_empty() {
            t.trim().is_empty()
        } else {
            mapping(t).is_ok_and(|m| m == want)
        }
    };
    if same(&by_lines) {
        return Ok(by_lines);
    }
    if text.lines().any(|l| l.trim_start().starts_with('#')) {
        return Err("这个文件的写法只改一项会丢掉里面的注释，没有保存：先把注释挪走再改".into());
    }
    let mut keys: Vec<&Value> = want.keys().collect();
    keys.sort_by_key(|k| rank(k.as_str().unwrap_or_default()));
    let mut whole = String::new();
    for k in keys {
        whole.push_str(&one(k.as_str().unwrap_or_default(), &want[k])?);
    }
    if same(&whole) {
        Ok(whole)
    } else {
        Err("内容里有存不下来的字符：去掉控制字符再试".into())
    }
}

fn edit_lines(text: &str, changes: &[(String, Option<Value>)]) -> Result<String, String> {
    // The text before the first key, then one block of lines per key. A quoted value may go on at
    // the margin, so a line only starts a key that the file really has.
    let known = mapping(text).unwrap_or_default();
    let mut head = String::new();
    let mut blocks: Vec<(String, String)> = Vec::new();
    for line in text.split_inclusive('\n') {
        let key = (!line.starts_with([' ', '\t', '#', '-', '\n', '\r']))
            .then(|| line.split_once(':'))
            .flatten()
            .map(|(k, _)| k.trim().trim_matches(['"', '\'']).to_string())
            .filter(|k| known.contains_key(k.as_str()));
        match (key, blocks.last_mut()) {
            (Some(k), _) => blocks.push((k, line.to_string())),
            (None, Some((_, b))) => b.push_str(line),
            (None, None) => head.push_str(line),
        }
    }
    if let Some((_, last)) = blocks.last_mut() {
        if !last.ends_with('\n') {
            last.push('\n');
        }
    }
    for (key, value) in changes {
        let new = match value {
            Some(v) => one(key, v)?,
            None => String::new(),
        };
        if let Some(n) = blocks.iter().position(|(k, _)| k == key) {
            // Comments and blank lines after the value are not part of it.
            let old = &blocks[n].1;
            let lines: Vec<&str> = old.split_inclusive('\n').collect();
            // In a `|` or `>` text an indented # is part of it.
            let block = lines[0]
                .split_once(':')
                .is_some_and(|(_, v)| v.trim_start().starts_with(['|', '>']));
            let comment = |l: &str| {
                let l = if block { l } else { l.trim_start() };
                l.starts_with('#')
            };
            let keep = lines
                .iter()
                .rposition(|l| !l.trim().is_empty() && !comment(l))
                .map_or(0, |n| n + 1);
            blocks[n].1 = new + &lines[keep..].concat();
        } else if value.is_some() {
            let at = blocks
                .iter()
                .rposition(|(k, _)| rank(k) < rank(key))
                .map_or(0, |n| n + 1);
            blocks.insert(at, (key.clone(), new));
        }
    }
    Ok(head + &blocks.into_iter().map(|(_, b)| b).collect::<String>())
}

fn write_atomically(file: &Path, text: &str) -> Result<(), String> {
    // A link is written through, not replaced by a file.
    let real = file.canonicalize().unwrap_or(file.to_path_buf());
    let file = real.as_path();
    let dir = file.parent().unwrap_or(Path::new("."));
    std::fs::create_dir_all(dir).map_err(io(dir))?;
    let tmp = dir.join(format!(".constraint.yaml.{}", std::process::id()));
    std::fs::write(&tmp, text).map_err(io(&tmp))?;
    std::fs::rename(&tmp, file).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        io(file)(e)
    })
}

// ---------- sample ----------

struct Sample {
    name: String,
    path: PathBuf,
    block: bool,
    title: String,
}

fn samples_dir(p: &Project, id: &str) -> PathBuf {
    dir_of(p, id).join("samples")
}

/// The samples, and the names of what is in the directory but is no sample.
/// `<block|pass>.<说明>`, or the older `<类别>.<block|pass|gap>.<说明>` where gap passes.
fn samples(p: &Project, id: &str) -> Result<(Vec<Sample>, Vec<String>), String> {
    let dir = samples_dir(p, id);
    let mut names: Vec<String> = match std::fs::read_dir(&dir) {
        Ok(rd) => rd
            .flatten()
            .map(|e| e.file_name().to_string_lossy().to_string())
            .filter(|n| !n.starts_with('.'))
            .collect(),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Vec::new(),
        Err(e) => return Err(io(&dir)(e)),
    };
    names.sort();
    let mut found = Vec::new();
    let mut other = Vec::new();
    for name in names {
        let bare = [".patch", ".md"]
            .iter()
            .find_map(|x| name.strip_suffix(x))
            .unwrap_or(&name);
        let parts: Vec<&str> = bare.splitn(3, '.').collect();
        let verdict = |w: &str| match w {
            "block" => Some(true),
            "pass" => Some(false),
            _ => None,
        };
        let read = match (parts.as_slice(), verdict(parts[0])) {
            ([w, ..], Some(b)) if parts.len() > 1 => {
                Some((b, bare[w.len() + 1..].to_string(), true))
            }
            ([_, "gap", t], _) => Some((false, t.to_string(), false)),
            ([_, w, t], _) => verdict(w).map(|b| (b, t.to_string(), false)),
            _ => None,
        };
        let path = dir.join(&name);
        match read {
            Some((block, title, new)) => {
                // The sentence itself is in the file; the name only has a shortened form.
                let sentence = (new && path.is_file())
                    .then(|| std::fs::read_to_string(&path).ok())
                    .flatten()
                    .and_then(|t| t.lines().find(|l| !l.trim().is_empty()).map(str::to_string));
                found.push(Sample {
                    title: sentence.unwrap_or(title),
                    name,
                    path,
                    block,
                });
            }
            None => other.push(name),
        }
    }
    found.sort_by_key(|s| !s.block);
    Ok((found, other))
}

/// The type of a constraint that may be broken otherwise.
fn kind_of(p: &Project, id: &str) -> Result<String, String> {
    same_name(p, id)?;
    if !constraints::exists(&p.root, id) {
        return Err(missing(p, id));
    }
    current(p, id)?
        .and_then(|c| c.kind)
        .filter(|k| TYPES.contains(&k.as_str()))
        .ok_or_else(|| {
            format!(
                "{id} 的类型不对：先用 {} set {id} --type <类型> --fill 改好",
                p.av
            )
        })
}

fn word(block: bool) -> &'static str {
    if block {
        "应拦"
    } else {
        "应过"
    }
}

const SLUG_CHARS: usize = 40;

/// A file name every shell takes as it is, short enough for every file system.
fn slug(text: &str) -> String {
    let mut out = String::new();
    for c in text.chars() {
        if c.is_alphanumeric() || c == '_' {
            out.push(c);
        } else if !out.is_empty() && !out.ends_with('-') {
            out.push('-');
        }
        if out.chars().count() >= SLUG_CHARS {
            break;
        }
    }
    let out = out.trim_end_matches('-');
    if out.is_empty() {
        "sample".into()
    } else {
        out.into()
    }
}

fn has_file(dir: &Path) -> bool {
    std::fs::read_dir(dir).is_ok_and(|d| {
        d.flatten()
            .any(|e| !e.path().is_dir() || has_file(&e.path()))
    })
}

/// A static sample that needs the real project: it only says what to change there.
const WORDS: &str = "说明.md";

fn in_words(dir: &Path) -> bool {
    let names = |d: &Path| -> Vec<_> {
        std::fs::read_dir(d)
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.file_name())
            .collect()
    };
    names(dir) == [WORDS]
}

pub fn show_samples(p: &Project, id: &str) -> Result<String, String> {
    let kind = kind_of(p, id)?;
    let (found, other) = samples(p, id)?;
    let mut o = if found.is_empty() {
        format!("{id}（{kind}）还没有样例\n")
    } else {
        format!("{id}（{kind}）{} 个样例\n", found.len())
    };
    for s in &found {
        let empty = s.path.is_dir() && !has_file(&s.path);
        let words = kind == "static" && in_words(&s.path);
        o.push_str(&format!(
            "\n{}  {}{}\n  {}\n",
            word(s.block),
            s.title,
            if empty {
                "（还没放内容，跑了也不算数）"
            } else if words {
                "（只有文字：照 说明.md 在项目副本里改了，再在副本里跑检查）"
            } else {
                ""
            },
            s.path.display()
        ));
    }
    if !other.is_empty() {
        o.push_str(&format!("\n认不出的：{}\n", other.join("、")));
    }
    if !found.is_empty() {
        o.push_str(&format!("\n怎么跑：{}\n", how_to_run(p, id, &kind)));
    }
    for (block, flag) in [(true, "--block"), (false, "--pass")] {
        if !found.iter().any(|s| s.block == block) {
            o.push_str(&format!(
                "\n还没有{}的样例：{} sample {id} {flag} \"<说明>\"\n",
                word(block),
                p.av
            ));
        }
    }
    Ok(o)
}

fn how_to_run(p: &Project, id: &str, kind: &str) -> String {
    match kind {
        "static" => {
            let script = own_script(id);
            let command = current(p, id)
                .ok()
                .flatten()
                .and_then(|c| {
                    c.answers.iter().find_map(|(k, a)| match a {
                        Answer::Text(t) if *k == "command" => Some(t.clone()),
                        _ => None,
                    })
                })
                .unwrap_or_else(|| format!("sh {script}"));
            let own = command.contains(&script);
            let command = command
                .replace(&format!("./{script}"), &script)
                .replace(&script, &quoted(&p.root.join(&script)));
            let note = if own {
                ""
            } else {
                "\n  检查命令里的相对路径要换成绝对路径。"
            };
            format!(
                "每个样例复制到临时目录，在那里跑一遍检查；应拦的退出码要是 1，应过的要是 0，其他是检查自己出错；对不上就改检查，不改样例。{note}\n  \
                 for s in {}/*/; do [ \"$(ls -A \"$s\")\" = {WORDS} ] && continue; d=$(mktemp -d); cp -R \"$s.\" \"$d\"; (cd \"$d\" && git init -q && git add -A && {command}) >\"$d.log\" 2>&1; echo \"退出码 $? $(basename \"$s\")\"; done",
                quoted(&samples_dir(p, id))
            )
        }
        "test" => format!(
            "每一条都在项目的临时副本里真的照着改一次，跑 python3 -I <skill>/scripts/required.py --root <副本> --only {id}{}；应拦的要因为这处改动被拦下（不是编译不过），应过的要过",
            p.with_av()
        ),
        "ui-test" => "每一条都在项目的临时副本里真的照着改一次，在副本里跑这条约束的检查命令；应拦的要因为这处改动被拦下（不是编译不过），应过的要过".into(),
        _ => format!(
            "每个样例交给一个不知道答案的 agent 判：只给它要求、为什么（{} set {id}）和样例正文，不给文件名和这份清单；判的和应拦、应过一致才算对，不一致就改要求的写法", p.av
        ),
    }
}

pub fn add_sample(p: &Project, id: &str, block: bool, text: &str) -> Result<String, String> {
    let kind = kind_of(p, id)?;
    let text = text.trim();
    if text.is_empty() {
        return Err("样例的说明是空的：写一句它考什么".into());
    }
    let (found, _) = samples(p, id)?;
    let files = kind == "static";
    let first = text.lines().next().unwrap_or(text).trim_end();
    if files && first != text {
        return Err(
            "static 的样例说明只写一行，内容放文件：先用一句话加样例，再照输出把文件放进去".into(),
        );
    }
    let base = format!("{}.{}", if block { "block" } else { "pass" }, slug(first));
    // Without regard to case: on many disks two such names are one file.
    let taken = |n: &str| {
        found
            .iter()
            .any(|s| s.name.trim_end_matches(".md").to_lowercase() == n.to_lowercase())
    };
    // For static the name is all that is kept of the sentence, up to where it was cut.
    let cut = slug(first).chars().count() >= SLUG_CHARS;
    let known =
        |s: &Sample| s.block == block && (s.title == first || files && !cut && s.name == base);
    if found.iter().any(known) {
        return Err(format!(
            "已经有这个样例了：{first}（{} sample {id} 看全部）",
            p.av
        ));
    }
    let name = std::iter::once(base.clone())
        .chain((2..).map(|n| format!("{base}-{n}")))
        .find(|n| !taken(n))
        .unwrap_or(base);
    let dir = samples_dir(p, id);
    let path = if files {
        dir.join(name)
    } else {
        dir.join(format!("{name}.md"))
    };
    if files {
        std::fs::create_dir_all(&path).map_err(io(&path))?;
    } else {
        std::fs::create_dir_all(&dir).map_err(io(&dir))?;
        std::fs::write(&path, format!("{text}\n")).map_err(io(&path))?;
    }
    let next = match kind.as_str() {
        "static" => format!(
            "把内容放进：{}/\n  只放让检查得出结论的最少几个文件，按项目里的相对路径摆，不依赖项目代码；离不开整个项目的，只放一份 {WORDS}，写清在项目副本里改哪里、改成什么",
            path.display()
        ),
        "test" | "ui-test" => format!(
            "只记下了这句话，还没证明什么：要在项目的临时副本里照它真的改一次，看检查的结果。没写清改哪里、改成什么的，接着写进：{}",
            path.display()
        ),
        _ => format!(
            "情形要配代码或细节时接着写进：{}\n  正文里不写该拦还是该过，判的人会看到它",
            path.display()
        ),
    };
    Ok(format!(
        "已加样例，{}：{first}\n{next}\n看全部和怎么跑：{} sample {id}",
        word(block),
        p.av
    ))
}

// ---------- remove ----------

pub fn remove(p: &Project, id: &str, force: bool) -> Result<String, String> {
    same_name(p, id)?;
    if !constraints::exists(&p.root, id) {
        return Err(missing(p, id));
    }
    let dir = dir_of(p, id);
    if dir.is_symlink() || dir.parent().is_some_and(Path::is_symlink) {
        return Err(format!(
            "没有删：{id} 经符号链接指到别处，av 不删约束目录外的文件；要不要去掉这个链接由用户定：{}",
            dir.display()
        ));
    }
    let status = xdg::git(
        &p.root,
        &[
            "-c",
            "core.quotepath=false",
            "status",
            "--porcelain",
            "--ignored",
            "--untracked-files=all",
            "--",
            &dir.to_string_lossy(),
        ],
    )?;
    let lost: Vec<&str> = status.lines().filter_map(|l| l.get(3..)).collect();
    let list: String = lost.iter().map(|l| format!("  {l}\n")).collect();
    if !lost.is_empty() && !force {
        return Err(format!(
            "没有删，{id} 里有没提交过的内容，删了找不回来：\n{list}这些内容要不要留由用户定；用户说这些内容也不要了，再跑：{} remove {id} --force", p.av
        ));
    }
    std::fs::remove_dir_all(&dir).map_err(io(&dir))?;
    if let Some(domain) = dir.parent() {
        // Only when it was the last one: fails on a directory that is not empty.
        let _ = std::fs::remove_dir(domain);
    }
    let kept = if lost.is_empty() {
        "提交过，git 里找得回来".to_string()
    } else {
        format!("这些没提交过，找不回来了：\n{}", list.trim_end())
    };
    Ok(format!(
        "已删除 {id}，连同它的检查脚本和样例；{kept}\n正在一次执行里时，写明为什么删：{} record <编号> --change {id} \"<原因>\"", p.av
    ))
}
