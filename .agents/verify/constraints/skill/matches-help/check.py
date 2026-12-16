#!/usr/bin/env python3
# 约束 skill/matches-help：skill/ 里写的 av 命令、选项、退出码和现编出的 av 的 --help 一致。
# 退出码：0 过，1 拦（有对不上的），2 检查出错（编译失败、读不出 --help、skill 里一处 av 用法都没读到）。
#
# 判定约束：
# 1. 用 cli/ 的源码现编 av（cargo build --offline --locked，按 cargo 报出的可执行文件路径取），
#    不用工作区现成的二进制：改了源码的样例才测得出。cli/Cargo.toml 不存在算拦（目标消失）。
# 2. 从 `av --help` 起递归读每个子命令的 --help：子命令、选项（哪些要带值）、Usage 之前的说明里
#    "退出码[：]"之后到句号或换行为止、按逗号分号分开的各项开头的数字（括号里的不算）。
# 3. 读 skill/ 下全部 .md、.markdown（不分大小写；遍历目录，隐藏目录和被 git 忽略的也算）。按块切分：空行分段；列表的顶层条目
#    （行首的 "1. "、"- "）各成一块，缩进的续行归上一条；表格每行一块；代码块里每行一块。
#    在块里找：
#    a. av 调用：行内代码（反引号，可跨行；<code> 标签）或代码块行里，以 `av` 或 `.../av` 开头的命令（`&&`、`;`、`|` 之后也算）。
#       逐个词走：子命令必须存在；`--选项`、`-x` 必须在它出现处那一级命令的 --help 里；
#       正文里没加代码格式的 "av 小写词..." 也按调用查（只取连续的小写英文词）。
#       该是子命令的位置写了占位符（`av <命令> --help`），之后的选项按"任一命令有"判；`--` 之后不管。
#    b. 退出码表：表头首格含"退出码"的表，每行首格必须是 `命令` 加数字（如 `accept start` 1、`finish` 0、1）：
#       命令必须存在（单个词不是顶层命令时，按唯一的同名子命令认），数字必须在该命令 --help 的退出码里；
#       首格读不出这个形状算拦（写法变了就没法对照）。
#    c. 步骤标题：顶层编号条目的第一个加粗段里有 av 调用时，这一条（含缩进的续行）里的"退出码[为|是|：] N[、N 或 N]"
#       都算这个命令的退出码。
#    d. "`命令` 退出码 N"：反引号里的命令紧跟"退出码"；并列写的 "`命令`、`命令` 退出码 N" 每个命令都查。
#       命令认不出是 av 的（别的工具）不管。
#    e. 单独写的 `--选项`：块里有 a、b、c 给出的 av 命令时，必须是其中某个命令的选项；块里没有 av 命令时，
#       skill/ 根目录下的文件里必须是某个 av 命令的选项（means/ 讲别的工具，不管）。
#       单独一个 `av` 不给上下文。
# 4. 只查 skill 写到的是否存在于 --help（skill ⊆ --help），不要求 skill 把 --help 的每项都写到；
#    退出码只比数字，不比含义。
# 输出：拦时第一行 "skill/matches-help: ..."，之后每处一行 "文件:行 说明"，按文件、行排序。
import json
import os
import re
import shlex
import subprocess
import sys

NAME = "skill/matches-help"
SKILL = "skill"
EXEMPT_PREFIXES = ("skill/references/means/",)


def die(msg):
    print(f"{NAME}: 检查出错：{msg}", file=sys.stderr)
    sys.exit(2)


# ---------- 现编 av，读 --help ----------

def build_av():
    if not os.path.isfile("cli/Cargo.toml"):
        return None
    env = dict(os.environ)
    env["RUSTUP_AUTO_INSTALL"] = "0"  # 缺工具链时报错，不去下载
    r = subprocess.run(
        ["cargo", "build", "--offline", "--locked", "--bin", "av",
         "--manifest-path", "cli/Cargo.toml", "--message-format=json-render-diagnostics"],
        stdout=subprocess.PIPE, stderr=subprocess.PIPE, env=env, text=True)
    if r.returncode != 0:
        tail = "\n".join(r.stderr.strip().splitlines()[-15:])
        die(f"cargo build 失败（退出码 {r.returncode}）：\n{tail}")
    exe = None
    for line in r.stdout.splitlines():
        try:
            m = json.loads(line)
        except ValueError:
            continue
        if m.get("reason") == "compiler-artifact" and m.get("target", {}).get("name") == "av" \
                and m.get("executable"):
            exe = m["executable"]
    if not exe or not os.path.isfile(exe):
        die("cargo 没报出 av 的可执行文件")
    return exe


OPT_RE = re.compile(r"^\s+(?:(-[A-Za-z0-9]),\s+)?(--[A-Za-z0-9][A-Za-z0-9-]*)(?:[ =](<[^>]*>|\[[^\]]*\]))?")
SHORT_ONLY_RE = re.compile(r"^\s+(-[A-Za-z0-9])(?:\s+(<[^>]*>))?\s{2,}")
CODES_RE = re.compile(r"退出码\s*[：:]?(.*?)(?:。|\n|$)", re.S)


def parse_codes(about):
    codes = set()
    for seg in CODES_RE.findall(about):
        seg = re.sub(r"（[^）]*）|\([^)]*\)", "", seg)
        for item in re.split(r"[，；,;]", seg):
            m = re.match(r"\s*(\d+(?:\s*[、]\s*\d+)*)", item)
            if m:
                codes.update(int(x) for x in re.findall(r"\d+", m.group(1)))
    return codes


def parse_help(text):
    """Returns (subcommands, {option: takes_value}, codes)."""
    lines = text.splitlines()
    usage = next((i for i, l in enumerate(lines) if l.startswith("Usage:")), None)
    if usage is None:
        die("--help 里没有 Usage: 行")
    about = "\n".join(lines[:usage])
    subs, opts, section = [], {}, None
    for l in lines[usage:]:
        if re.match(r"^\S.*:$", l):
            section = l[:-1]
            continue
        if section == "Commands":
            m = re.match(r"^  (\S+)", l)
            if m and m.group(1) != "help":
                subs.append(m.group(1))
        elif section == "Options":
            m = OPT_RE.match(l)
            if m:
                takes = bool(m.group(3))
                opts[m.group(2)] = takes
                if m.group(1):
                    opts[m.group(1)] = takes
                continue
            m = SHORT_ONLY_RE.match(l)
            if m:
                opts[m.group(1)] = bool(m.group(2))
    return subs, opts, parse_codes(about)


def read_tree(exe):
    tree = {}  # path tuple -> {"subs": [...], "opts": {...}, "codes": set}

    def visit(path):
        r = subprocess.run([exe, *path, "--help"], stdout=subprocess.PIPE,
                           stderr=subprocess.PIPE, text=True)
        if r.returncode != 0:
            die(f"av {' '.join(path)} --help 退出码 {r.returncode}：{r.stderr.strip()}")
        subs, opts, codes = parse_help(r.stdout)
        tree[path] = {"subs": subs, "opts": opts, "codes": codes}
        for s in subs:
            visit(path + (s,))

    visit(())
    if not tree[()]["subs"]:
        die("av --help 里没读到任何子命令")
    return tree


# ---------- 读 skill ----------

def md_files():
    out = []
    for d, dirs, files in os.walk(SKILL):
        dirs.sort()
        for f in sorted(files):
            if f.lower().endswith((".md", ".markdown")):
                out.append(os.path.join(d, f).replace(os.sep, "/"))
    return sorted(out)


def blocks(path):
    """Yields (line_no, text, kind) blocks; kind is 'code' for a code-fence line."""
    with open(path, encoding="utf-8") as fh:
        lines = fh.read().split("\n")
    cur, start, fence = [], 0, None

    def flush():
        nonlocal cur
        if cur:
            yield_list.append((start, "\n".join(cur), "text"))
        cur = []

    yield_list = []
    for i, l in enumerate(lines, 1):
        s = l.strip()
        if fence:
            if s.startswith(fence):
                fence = None
            else:
                yield_list.append((i, l, "code"))
            continue
        m = re.match(r"^\s*(```+|~~~+)", l)
        if m:
            flush()
            fence = m.group(1)
            continue
        if not s:
            flush()
            continue
        new_block = (re.match(r"^(\d+\.|[-*+])\s", l) or l.lstrip().startswith("|")
                     or l.startswith("#"))
        if new_block or not cur:
            flush()
            start = i
        cur.append(l)
        if l.startswith("#"):
            flush()
    flush()
    return yield_list


CODE_SPAN_RE = re.compile(r"(`+)(.+?)\1", re.S)
HTML_CODE_RE = re.compile(r"<code>(.*?)</code>", re.S)
def code_spans(text):
    """Inline code: backtick spans (may cross lines) and <code> tags, line breaks as spaces."""
    spans = [m.group(2) for m in CODE_SPAN_RE.finditer(text)]
    spans += [m.group(1) for m in HTML_CODE_RE.finditer(text)]
    return [re.sub(r"\s*\n\s*", " ", x) for x in spans]


SEPS = {"&&", "||", ";", "|", "$(", "then", "do", "exec", "time"}


def split_words(s):
    try:
        return shlex.split(s)
    except ValueError:
        return s.split()


class Finder:
    def __init__(self, tree):
        self.tree = tree
        self.all_opts = set()
        for n in tree.values():
            self.all_opts.update(n["opts"])
        self.problems = []

    def bad(self, f, line, msg):
        self.problems.append((f, line, msg))

    def resolve_words(self, words):
        """Command path for words like ['accept', 'start'] or ['start']; None if not av's."""
        path = ()
        for w in words:
            if w in self.tree[path]["subs"]:
                path = path + (w,)
            else:
                break
        else:
            return path
        if len(words) == 1:
            hits = [p for p in self.tree if p and p[-1] == words[0]]
            if len(hits) == 1:
                return hits[0]
        return None

    def invocation(self, f, line, words):
        """Checks one `av ...` word list (after av). Returns the command path, '?' for a
        placeholder where a subcommand goes, or None when no subcommand is named."""
        path, unknown, named, i = (), False, False, 0
        while i < len(words):
            w = words[i]
            if w == "--":
                break
            if w.startswith("-") and len(w) > 1:
                opt = w.split("=", 1)[0]
                if unknown:
                    if opt not in self.all_opts:
                        self.bad(f, line, f"av 没有选项 {opt}")
                else:
                    opts = self.tree[path]["opts"]
                    shown = "av " + " ".join(path) if path else "av"
                    if opt not in opts:
                        self.bad(f, line, f"{shown.strip()} --help 里没有选项 {opt}")
                    elif opts[opt] and "=" not in w:
                        i += 1  # its value
                i += 1
                continue
            if not unknown and self.tree[path]["subs"]:
                if w.startswith("<") or "<" in w or w.startswith(("\"", "'")):
                    unknown = True
                elif w in self.tree[path]["subs"]:
                    path = path + (w,)
                    named = True
                else:
                    pre = ("av " + " ".join(path)).strip()
                    self.bad(f, line, f"{pre} 没有子命令 {w}")
                    unknown = True
            i += 1
        if unknown:
            return "?"
        return path if named else None

    def invocations_in(self, f, line, text, kind):
        """All av invocations in a block; returns list of command paths / '?'."""
        found = []
        sources = [text] if kind == "code" else code_spans(text)
        for src in sources:
            words = split_words(src)
            for j, w in enumerate(words):
                if (w == "av" or w.endswith("/av")) and (j == 0 or words[j - 1] in SEPS):
                    rest = []
                    for x in words[j + 1:]:
                        if x in SEPS:
                            break
                        rest.append(x)
                    r = self.invocation(f, line, rest)
                    if r is not None:
                        found.append(r)
        return found

    def check_codes(self, f, line, path, codes, how):
        have = self.tree[path]["codes"]
        shown = " ".join(("av",) + path)
        for c in codes:
            if c not in have:
                if have:
                    self.bad(f, line, f"{how}写 {shown} 退出码 {c}，{shown} --help 的退出码只有 "
                             + "、".join(str(x) for x in sorted(have)))
                else:
                    self.bad(f, line, f"{how}写 {shown} 退出码 {c}，{shown} --help 没写退出码")


PLAIN_AV_RE = re.compile(r"(?<![\w/.`-])av[ \t]+([a-z][a-z-]*(?:[ \t]+[a-z][a-z-]*)*)")
CODES_TXT = r"(\d+(?:\s*(?:、|,|，|或|和)\s*\d+)*)"
STEP_RE = re.compile(r"^\d+\.\s+\*\*(.+?)\*\*")
EXIT_WORD = r"退出码\s*(?:为|是|[：:])?\s*"
EXIT_IN_STEP_RE = re.compile(EXIT_WORD + CODES_TXT)
CMD_EXIT_RE = re.compile(r"((?:`[a-z][a-z -]*`\s*、\s*)*`[a-z][a-z -]*`)\s*(?:的)?" + EXIT_WORD + CODES_TXT)
CMD_RE = re.compile(r"`([a-z][a-z -]*)`")
TABLE_CELL_RE = re.compile(r"^`([a-z][a-z -]*)`\s+" + CODES_TXT + r"$")


def nums(s):
    return [int(x) for x in re.findall(r"\d+", s)]


def main():
    if not os.path.isdir(SKILL):
        print(f"{NAME}: skill/ 不存在")
        return 1
    exe = build_av()
    if exe is None:
        print(f"{NAME}: 找不到 av 的源码 cli/Cargo.toml")
        return 1
    tree = read_tree(exe)
    fd = Finder(tree)
    seen = 0
    for f in md_files():
        exempt = f.startswith(EXEMPT_PREFIXES)
        table_is_codes = False
        for line, text, kind in blocks(f):
            ctx = []
            # a. av 调用
            inv = fd.invocations_in(f, line, text, kind)
            seen += len(inv)
            ctx.extend(p for p in inv if p != "?")
            if kind == "code":
                continue
            # a'. 正文里没加代码格式的 av 调用
            plain = HTML_CODE_RE.sub(" ", CODE_SPAN_RE.sub(" ", text))
            for pm in PLAIN_AV_RE.finditer(plain):
                r = fd.invocation(f, line, pm.group(1).split())
                if r is not None:
                    seen += 1
                    if r != "?":
                        ctx.append(r)
            # b. 退出码表
            if text.lstrip().startswith("|"):
                cells = [c.strip() for c in text.strip().strip("|").split("|")]
                if re.fullmatch(r"[\s:|-]+", text.strip()):
                    pass  # 分隔行
                elif not table_is_codes and "退出码" in cells[0] and not cells[0].startswith("`"):
                    table_is_codes = True  # 表头
                elif table_is_codes:
                    m = TABLE_CELL_RE.match(cells[0])
                    if not m:
                        fd.bad(f, line, f"退出码表这一行的首格读不出\"`命令` 退出码\"：{cells[0]}")
                    else:
                        words = m.group(1).split()
                        if words[:1] == ["av"]:
                            words = words[1:]
                        p = fd.resolve_words(words) if words else None
                        seen += 1
                        if p is None:
                            fd.bad(f, line, f"av 没有命令 {m.group(1)}")
                        else:
                            ctx.append(p)
                            fd.check_codes(f, line, p, nums(m.group(2)), "退出码表")
            else:
                table_is_codes = False
            # c. 步骤标题
            m = STEP_RE.match(text)
            if m:
                steps = [p for p in fd.invocations_in(f, line, m.group(1), "text") if p != "?"]
                if len(steps) == 1:
                    for em in EXIT_IN_STEP_RE.finditer(text):
                        seen += 1
                        fd.check_codes(f, line, steps[0], nums(em.group(1)), "步骤里")
            # d. `命令` 退出码 N
            for cm in CMD_EXIT_RE.finditer(text):
                for one in CMD_RE.findall(cm.group(1)):
                    words = one.split()
                    if words and words[0] in ("av",):
                        words = words[1:]
                    p = fd.resolve_words(words) if words else None
                    if p:
                        seen += 1
                        ctx.append(p)
                        fd.check_codes(f, line, p, nums(cm.group(2)), "")
            # e. 单独写的 --选项
            for span in code_spans(text):
                w = split_words(span)
                if not w or not w[0].startswith("--") or w[0] == "--":
                    continue
                opt = w[0].split("=", 1)[0]
                if ctx:
                    if not any(opt in tree[p]["opts"] for p in ctx):
                        names = "、".join(" ".join(("av",) + p) for p in sorted(set(ctx)))
                        fd.bad(f, line, f"{names} 的 --help 里没有选项 {opt}")
                    seen += 1
                elif not exempt:
                    if opt not in fd.all_opts:
                        fd.bad(f, line, f"av 没有选项 {opt}")
                    seen += 1
    if seen == 0:
        die("skill/ 里一处 av 用法都没读到")
    if not fd.problems:
        return 0
    probs = sorted(set(fd.problems))
    print(f"{NAME}: skill 里写的 av 用法和 av --help 对不上（{len(probs)} 处）")
    for f, line, msg in probs:
        print(f"{f}:{line} {msg}")
    return 1


if __name__ == "__main__":
    try:
        sys.exit(main())
    except SystemExit:
        raise
    except BaseException as e:  # 任何意外都算检查出错，不能落到退出码 1
        print(f"{NAME}: 检查出错：{type(e).__name__}: {e}", file=sys.stderr)
        sys.exit(2)
