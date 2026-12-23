#!/usr/bin/env python3
# 约束 skill/links-intact：两个 skill（skill/、skill-ui/）的链接都指向存在的文件；每个 .md 都能从自己的 SKILL.md
# 顺着链接走到；SKILL.md 开头的 front matter 里 name 是安装目录名、description 非空且不超过 1024 个字符；
# skill-ui/ 只能由用户主动调用：disable-model-invocation 是 true。
# 退出码：0 过，1 拦，2 检查出错。
#
# 判定约束：
# 下面以 skill/ 为例，skill-ui/ 同样查一遍（skill-ui/evals/ 是评测素材，不算 skill 的文件）。
# - 文件清单：遍历 skill/ 目录（被 git 忽略的也算），取全部 .md。skill/ 或 skill/SKILL.md 不存在算拦（目标消失）。
# - 链接：去掉代码块（``` 或 ~~~ 围起来的、列表外空行后缩进 4 格的）和行内代码后，取行内链接和图片 [x](目标)、![x](目标)，
#   引用式定义 [x]: 目标（目标可以写在尖括号里），以及 HTML 的 <a href> 和 <img src>。带协议（http:、mailto: 等）的、只有锚点（#xxx）的不管；
#   其余去掉 #锚点 和 ?查询、按 URL 解码，相对所在文件的目录解析，必须存在（文件或目录都算）。
#   以 / 开头的绝对路径算断链：换台机器就不存在。大小写要和实际文件名完全一致（macOS 不分大小写，Linux 分）。
#   锚点本身不核对。
# - 孤立文件：从 skill/SKILL.md 起，顺着指向 skill/ 下 .md 的链接走，走不到的 .md 都算孤立。
# - front matter：SKILL.md 第一行必须是 ---，到下一个 --- 行为止；按"键: 值"读顶层键，值支持单引号、
#   双引号、> 和 | 块、缩进的多行纯量。name 必须恰好是 agent-verify（skill/ 经软链装成
#   ~/.claude/skills/agent-verify，Agent Skills 规范要求 name 和所在目录名一致）；description 去掉首尾空白后
#   非空，按字符数（不是字节）不超过 1024。name、description 缺失或重复都算拦。
# 输出：拦时第一行 "skill/links-intact: ..."，之后每处一行 "文件:行 说明"，按文件、行排序。
import json
import os
import re
import sys
import urllib.parse

NAME = "skill/links-intact"
# (directory, name it is installed under, only the user may start it)
SKILLS = [("skill", "agent-verify", False), ("skill-ui", "agent-verify-ui", True)]
MAX_DESC = 1024


def md_files(skill):
    out = []
    for d, dirs, files in os.walk(skill):
        dirs.sort()
        if d == "skill-ui" and "evals" in dirs:
            dirs.remove("evals")
        for f in files:
            if f.endswith(".md"):
                out.append(os.path.normpath(os.path.join(d, f)).replace(os.sep, "/"))
    return sorted(out)


def strip_code(lines):
    """Lines with fenced blocks blanked and inline code spans removed (line numbers kept)."""
    out, fence, indented = [], None, False
    prev, last_text = "", ""  # previous line; last non-blank line outside code
    for l in lines:
        m = re.match(r"^\s{0,3}(```+|~~~+)", l)
        if fence:
            if m and m.group(1)[0] == fence[0] and len(m.group(1)) >= len(fence):
                fence = None
            out.append("")
            prev = l
            continue
        is_ind = re.match(r"^( {4}|\t)", l) is not None
        if indented and (is_ind or not l.strip()):
            out.append("")
            prev = l
            continue
        indented = False
        # Indented code block: 4 spaces or a tab after a blank line, not inside a list.
        in_list = re.match(r"^\s*([-*+]|\d+\.)\s", last_text) or re.match(r"^\s", last_text)
        if is_ind and not prev.strip() and not in_list:
            indented = True
            out.append("")
            prev = l
            continue
        if m:
            fence = m.group(1)
            out.append("")
            prev = l
            continue
        out.append(re.sub(r"(`+).+?\1", "", l))
        prev = l
        if l.strip():
            last_text = l
    return out


INLINE_RE = re.compile(r"\]\(\s*(<[^>\n]*>|[^)\s]+)(?:\s+(?:\"[^\"]*\"|'[^']*'|\([^)]*\)))?\s*\)")
HTML_RE = re.compile(r"""<(?:a|img)\b[^>]*?\s(?:href|src)\s*=\s*(?:"([^"]*)"|'([^']*)'|([^\s>]+))""", re.I)
REFDEF_RE = re.compile(r"^\s{0,3}\[[^\]]+\]:\s*(<[^>\n]*>|\S+)")
SCHEME_RE = re.compile(r"^[A-Za-z][A-Za-z0-9+.-]*:")


def links(path):
    with open(path, encoding="utf-8") as fh:
        lines = fh.read().split("\n")
    for no, l in enumerate(strip_code(lines), 1):
        for m in INLINE_RE.finditer(l):
            yield no, m.group(1)
        for m in HTML_RE.finditer(l):
            yield no, next(g for g in m.groups() if g is not None)
        m = REFDEF_RE.match(l)
        if m:
            yield no, m.group(1)


def exists_exact(p):
    """os.path.exists with exact letter case (macOS file systems ignore case; Linux does not)."""
    if not os.path.exists(p):
        return False
    parts = [x for x in p.split("/") if x not in ("", ".")]
    cur = "."
    for part in parts:
        if part == "..":
            cur = os.path.join(cur, part)
            continue
        try:
            if part not in os.listdir(cur):
                return False
        except OSError:
            return False
        cur = os.path.join(cur, part)
    return True


def resolve(src, target):
    """None when the link is not a file link; else the path relative to the project root."""
    t = target.strip()
    if t.startswith("<") and t.endswith(">"):
        t = t[1:-1].strip()
    if not t or t.startswith("#") or SCHEME_RE.match(t):
        return None
    t = re.split(r"[#?]", t, 1)[0]
    t = urllib.parse.unquote(t)
    if t.startswith("/"):
        return t  # absolute: reported as broken
    return os.path.normpath(os.path.join(os.path.dirname(src), t)).replace(os.sep, "/")


def unquote_scalar(v):
    v = v.strip()
    if len(v) >= 2 and v[0] == v[-1] == "'":
        return v[1:-1].replace("''", "'")
    if len(v) >= 2 and v[0] == v[-1] == '"':
        try:
            return json.loads(v)
        except ValueError:
            return v[1:-1]
    return re.sub(r"\s+#.*$", "", v)


def front_matter(entry, want_name, user_only, problems):
    with open(entry, encoding="utf-8") as fh:
        lines = fh.read().split("\n")
    if not lines or lines[0].rstrip() != "---":
        problems.append((entry, 1, "开头不是 front matter（第一行要是 ---）"))
        return
    end = next((i for i in range(1, len(lines)) if lines[i].rstrip() == "---"), None)
    if end is None:
        problems.append((entry, 1, "front matter 没有结束的 ---"))
        return
    body = lines[1:end]
    keys = {}
    i = 0
    while i < len(body):
        l = body[i]
        m = re.match(r"^([A-Za-z0-9_-]+)\s*:(.*)$", l)
        if not m:
            i += 1
            continue
        key, raw, no = m.group(1), m.group(2).strip(), i + 2
        i += 1
        cont = []
        while i < len(body) and (body[i].startswith((" ", "\t")) or not body[i].strip()):
            cont.append(body[i])
            i += 1
        while cont and not cont[-1].strip():
            cont.pop()
        if re.match(r"^[|>][+-]?\d*$", raw):
            parts = [c.strip() for c in cont]
            val = ("\n" if raw[0] == "|" else " ").join(parts)
        elif cont:
            val = " ".join([unquote_scalar(raw)] + [c.strip() for c in cont])
        else:
            val = unquote_scalar(raw)
        keys.setdefault(key, []).append((no, val))
    for key in ("name", "description"):
        if key not in keys:
            problems.append((entry, 1, f"front matter 里没有 {key}"))
        elif len(keys[key]) > 1:
            problems.append((entry, keys[key][1][0], f"front matter 里 {key} 重复"))
    if "name" in keys and len(keys["name"]) == 1:
        no, v = keys["name"][0]
        if v != want_name:
            problems.append((entry, no, f"name 是 {v!r}，应为安装目录名 {want_name}"))
    if "description" in keys and len(keys["description"]) == 1:
        no, v = keys["description"][0]
        v = v.strip()
        if not v:
            problems.append((entry, no, "description 是空的"))
        elif len(v) > MAX_DESC:
            problems.append((entry, no, f"description 有 {len(v)} 个字符，超过 {MAX_DESC}"))
    if user_only and [v for _, v in keys.get("disable-model-invocation", [])] != ["true"]:
        problems.append((entry, 1, "front matter 里要有 disable-model-invocation: true：只能由用户主动调用"))


def check(skill, want_name, user_only, problems):
    entry = f"{skill}/SKILL.md"
    if not os.path.isfile(entry):
        problems.append((entry, 1, "文件不存在"))
        return
    files = md_files(skill)
    edges = {}
    for f in files:
        edges[f] = set()
        for no, target in links(f):
            p = resolve(f, target)
            if p is None:
                continue
            if p.startswith("/") or not exists_exact(p):
                problems.append((f, no, f"链接的文件不存在：{target}"))
            elif p.endswith(".md"):
                edges[f].add(p)
    seen, todo = {entry}, [entry]
    while todo:
        for nxt in edges.get(todo.pop(), ()):
            if nxt not in seen:
                seen.add(nxt)
                todo.append(nxt)
    for f in files:
        if f not in seen:
            problems.append((f, 1, "孤立文件：从 SKILL.md 顺着链接走不到"))
    front_matter(entry, want_name, user_only, problems)


def main():
    problems = []
    for skill, want_name, user_only in SKILLS:
        check(skill, want_name, user_only, problems)
    if not problems:
        return 0
    problems = sorted(set(problems))
    print(f"{NAME}: skill 有断链、孤立文件或 front matter 不合规（{len(problems)} 处）")
    for f, no, msg in problems:
        print(f"{f}:{no} {msg}")
    return 1


if __name__ == "__main__":
    try:
        sys.exit(main())
    except SystemExit:
        raise
    except BaseException as e:  # 任何意外都算检查出错，不能落到退出码 1
        print(f"{NAME}: 检查出错：{type(e).__name__}: {e}", file=sys.stderr)
        sys.exit(2)
