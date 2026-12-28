"""写日志的语句里没有直接写进敏感内容（Swift、Objective-C）。

1. 类别：kinds.tsv 里每一类都要有决定；漏一类或写「待定」，报检查出错，去问用户。
2. 读源码：project.json 的 sources 下全部源码，跳过 skip；注释和字符串文字先抹掉，留下插值。
   查的不是这个项目（例如样例目录），又一个 sources 都没有，就读整个目录。
3. 找出口：按 exits.tsv 匹配每一处写日志的调用，跨行也算；`#if DEBUG` 成立的分支不查。
4. 判内容：每个取值看最后一段名字，只取长度、是否为空、和别的值比较的不算；命中 names.tsv 里决定为「敏感」的类别就拦。
5. 放过：existing.tsv 是装上时就有、用户同意留的，allowed.tsv 是确认不敏感的误报；按整条语句的指纹加次数认，改了语句或再写一条都会拦。
用法：check.py [目录] [--all 不放过 existing] [--list 打印每个出口] [--fingerprints 打印可以贴进 existing.tsv 的行]
退出码：0 过；10 拦（check.sh 换成 1，和 Python 自己崩溃的 1 区分开）；其余是检查出错。
"""
import collections
import hashlib
import json
import os
import re
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
EXTS = {".swift": "swift", ".m": "objc", ".mm": "objc", ".h": "objc"}
KINDS = ("密码和验证码", "登录凭证", "密钥", "正文", "推送载荷", "整个请求或响应", "邮箱、手机号、人名", "设备标识",
         "文件名和路径", "搜索词", "位置", "带参数的链接", "原始报错")
QUOTE = re.compile(r'(#*)("""|")')


FOUND = 10


def die(msg):
    print("检查出错：" + msg, file=sys.stderr)
    sys.exit(2)


def table(name, cols):
    rows = []
    try:
        with open(os.path.join(HERE, name), encoding="utf-8") as f:
            for n, line in enumerate(f, 1):
                line = line.rstrip("\n")
                if not line or line.startswith("#"):
                    continue
                cells = line.split("\t")
                if len(cells) != cols:
                    die(f"{name}:{n} 应有 {cols} 列")
                rows.append(cells)
    except OSError as e:
        die(str(e))
    return rows


def blank(src, objc):
    """抹掉注释和字符串文字，保留插值和换行，长度不变。"""
    n, out = len(src), list(src)

    def wipe(a, b):
        for k in range(a, b):
            if out[k] != "\n":
                out[k] = " "

    def code(i, nested):
        depth = 0
        while i < n:
            c = src[i]
            if c == "/" and src.startswith("//", i):
                j = src.find("\n", i)
                j = n if j < 0 else j
                wipe(i, j); i = j; continue
            if c == "/" and src.startswith("/*", i):
                k, j = 1, i + 2
                while j < n and k:
                    if not objc and src.startswith("/*", j): k += 1; j += 2
                    elif src.startswith("*/", j): k -= 1; j += 2
                    else: j += 1
                wipe(i, j); i = j; continue
            if objc and c == "'":
                m = re.compile(r"'(\\.|[^'\\\n])+'").match(src, i)
                if m: wipe(i, m.end()); i = m.end(); continue
            if c == '"' or c == "#":
                m = QUOTE.match(src, i)
                if m and not (objc and m.group(1)):
                    i = string(m); continue
            if nested:
                if c == "(": depth += 1
                elif c == ")":
                    depth -= 1
                    if depth == 0: return i + 1
            i += 1
        return n

    def string(m):
        hashes, quote = m.group(1), m.group(2)
        esc, end = "\\" + hashes, quote + hashes
        start = j = m.end()
        while j < n:
            if src.startswith(esc, j):
                k = j + len(esc)
                if not objc and src.startswith("(", k):
                    wipe(start, k); j = start = code(k, True); continue
                j = k + 1; continue
            if src.startswith(end, j):
                wipe(start, j); return j + len(end)
            if quote == '"' and src[j] == "\n":
                wipe(start, j); return j
            j += 1
        wipe(start, n)
        return n

    code(0, False)
    return "".join(out)


def debug_spans(code):
    """#if DEBUG 成立的分支。"""
    spans, stack, pos = [], [], 0
    for line in code.splitlines(True):
        s = line.strip()
        if s.startswith("#if"):
            cond = re.sub(r"\s|^#if(n?def)?", "", s)
            stack.append([cond, cond == "DEBUG" and not s.startswith("#ifndef"), pos])
        elif s.startswith(("#else", "#elseif", "#elif", "#endif")) and stack:
            top = stack[-1]
            if top[1]: spans.append((top[2], pos))
            if s.startswith("#endif"): stack.pop()
            else:
                top[1] = s.startswith("#else") and not s.startswith("#elseif") and top[0] == "!DEBUG"
                top[2] = pos
        pos += len(line)
    return spans


def closing(code, i):
    pair, depth = {"(": ")", "[": "]"}, 0
    left = code[i]; right = pair[left]
    for m in re.compile("[" + re.escape(left + right) + "]").finditer(code, i):
        depth += 1 if m.group() == left else -1
        if depth == 0: return m.end()
    return len(code)


CALL = r"(?:\((?:[^()]|\((?:[^()]|\([^()]*\))*\))*\)|\[(?:[^\[\]]|\[[^\[\]]*\])*\])"
CHAIN = r"\$?[A-Za-z_]\w*(?:\s*[?!]?\s*" + CALL + r"|\s*[?!]?\s*\.\s*[A-Za-z_]\w*|\s*[?!](?![?=]))*"
PASS = {"tostring", "description", "debugdescription", "absolutestring", "joined", "prefix", "suffix", "rawvalue",
        "base64encodedstring", "hexencodedstring", "string", "map", "compactmap",
        "sorted", "value", "lowercased", "uppercased", "dropfirst", "droplast", "reversed", "trimmed", "trimming", "first", "last",
        "utf8", "utf16", "unicodescalars", "utf8string"}
META = re.compile(r"(?<=,)\s*(?:tag|file|function|line|level|label|type|privacy)\s*:\s*[^,()]*(?=[,)]|\Z)")
LABEL = re.compile(r"((?:^|[(,])\s*)\w+\s*:(?!:)")
# 结果是真假、位置或数目的方法，不带出内容
NOT_CONTENT = re.compile(r"(?:is|has|contains|starts|ends|allSatisfy|index|firstIndex|lastIndex|range|firstRange|distance|count|compare|caseInsensitiveCompare|matches|expires|statusCode|duration)(?![a-z])")
OBJC_LENGTH = re.compile(r"\[(?:[^\[\]]|\[[^\[\]]*\])*\s(?:length|count)\s*\]")
VAGUE = {"message", "msg", "content"}


def names(expr, dumped=False):
    """表达式里取到的值的名字：(名字, 整条写法)。"""
    # 比较：a != nil、a == b 只留真假
    expr = re.sub(CHAIN + r"\s*(?:!=|==|<=|>=|===|!==)\s*(?:" + CHAIN + r"|\.?\w+|\"\s*\")", " ", expr)
    i, rx = 0, re.compile(CHAIN)
    while True:
        m = rx.search(expr, i)
        if not m: return
        chain, i = m.group(), m.end()
        # 括号和下标里的取值单独判
        inner = re.findall(CALL, chain)
        # 不带参数的方法当属性看：member.displayName() 取到的就是人名
        flat = re.sub(CALL, lambda x: "()" if x.group()[0] == "(" and x.group()[1:-1].strip() else "", chain)
        for x in inner:
            if x[0] == "(": yield from names(re.sub(r"^\s*describing,", "", x[1:-1]), x[1:].lstrip().startswith("describing,"))
        parts = [p for p in re.split(r"[.\s?!]+", flat) if p]
        if re.search(r"(?:^|\.)\s*(?:count|length|isEmpty|hashValue|keys|startIndex|endIndex)\b", flat) and len(parts) > 1:
            continue
        calls = [p.endswith("()") for p in parts]
        parts = [p.rstrip("()") for p in parts]
        low = [p.lower() for p in parts]
        if "absolutestring" in low: yield "absoluteString", chain; continue
        whole = dumped
        while len(low) > 1 and low[-1] in PASS:
            whole = whole or low[-1] in ("tostring", "description", "debugdescription")
            low.pop(); parts.pop(); calls.pop()
        # 带参数的方法：token.dropFirst(2) 还是 token，keychain.token(for: id) 取到的就是 token；单独的函数名不是值，参数已单独判
        while calls[-1] and len(parts) > 1 and not NOT_CONTENT.match(parts[-1]):
            yield parts[-1], chain
            low.pop(); parts.pop(); calls.pop()
        if calls[-1]: continue
        if low[-1] in VAGUE and whole: yield "payload", chain; continue
        if re.match(r"(?:is|has|had|should|need|needs|can)[A-Z]", parts[-1]): continue
        yield parts[-1], chain


def decisions():
    rows = {k: (d, who) for k, d, who, _ in table("kinds.tsv", 4)}
    for k, (d, who) in rows.items():
        if d not in ("敏感", "允许", "没有", "待定") or who not in ("用户", "文档", "推断"):
            die(f"kinds.tsv 的「{k}」：决定只能写 敏感、允许、没有、待定，依据只能写 用户、文档、推断")
    ask = [k for k in KINDS if k not in rows] + [k for k, (d, _) in rows.items() if d == "待定"]
    if ask: die("这几类还没定，问用户后写进 kinds.tsv：" + "、".join(ask))
    return rows


def main():
    flags = {a for a in sys.argv[1:] if a.startswith("--")}
    root = os.path.realpath(next((a for a in sys.argv[1:] if not a.startswith("--")), "."))
    if not os.path.isdir(root): die(f"目录不存在：{root}")
    kinds = decisions()
    exits = [(n, re.compile(p), lang) for n, p, lang in table("exits.tsv", 3)]
    names_of = table("names.tsv", 2)
    for k, _ in names_of:
        if k not in kinds: die(f"names.tsv 的「{k}」不在 kinds.tsv 里")
    words = [(k, re.compile("(?:" + p + r")\Z", re.I)) for k, p in names_of if kinds[k][0] == "敏感"]
    safe = [re.compile(p) for p, _ in table("safe.tsv", 2)]
    with open(os.path.join(HERE, "project.json"), encoding="utf-8") as f: project = json.load(f)
    sources, skip = project["sources"], set(project["skip"])
    found = [t for t in sources if os.path.isdir(os.path.join(root, t))]
    whole = bool(found)
    if not whole and os.path.realpath(HERE).startswith(root + os.sep): die("project.json 里的目录一个都不在：" + "、".join(sources))
    if whole and len(found) < len(sources): die("project.json 里的目录不在了：" + "、".join(t for t in sources if t not in found))

    files = []
    for t in found or ["."]:
        for dp, dn, fn in os.walk(os.path.join(root, t), onerror=lambda e: die(str(e))):
            dn[:] = sorted(d for d in dn if d not in skip and not d.startswith("."))
            files += [os.path.join(dp, f) for f in fn if os.path.splitext(f)[1] in EXTS]
    hits, seen, listed = [], collections.Counter(), []
    for path in sorted(files):
        rel = os.path.relpath(path, root)
        lang = EXTS[os.path.splitext(path)[1]]
        try:
            with open(path, encoding="utf-8", newline="") as f: src = f.read()
        except (OSError, UnicodeDecodeError) as e:
            die(f"{rel} 读不了：{e}")
        rules = [e for e in exits if e[2] in (lang, "any")]
        if not any(r.search(src) for _, r, _ in rules): continue
        code = blank(src, lang == "objc")
        debug = debug_spans(code)
        for name, rx, _ in rules:
            for m in rx.finditer(code):
                a = m.start()
                before = code[max(0, a - 12):a]
                if re.search(r"\bfunc\s+$", before) or re.search(r"[-+]\s*\(void\)\s*$", before): continue
                seen[name] += 1
                line = src.count("\n", 0, a) + 1
                listed.append((rel, line, name))
                if any(s <= a < e for s, e in debug): continue
                if m.group().endswith("("): body = (m.end(), closing(code, m.end() - 1) - 1)
                else:
                    o = code.rfind("[", 0, m.end())
                    body = (m.end(), closing(code, o) - 1)
                expr = code[body[0]:body[1]]
                # 要在去掉参数标签之前：type(of: x) 去了标签就认不出来
                for s in safe: expr = s.sub(" ", expr)
                if lang == "objc":
                    expr = OBJC_LENGTH.sub(" ", expr)      # [token length] 只写长度
                    # [obj sel:x] 不是 a.b.c，把方括号拆开，逐个词判
                    expr = re.sub(r"[\[\]@]|\b\w+\s*:(?!:)", " , ", expr)
                expr = LABEL.sub(r"\1", META.sub("", expr.replace("describing:", "describing,"))) if lang == "swift" else expr
                why = []
                for word, chain in names(expr):
                    kind = next((k for k, r in words if r.match(word)), None)
                    if kind:
                        item = kind + " " + " ".join(chain.split())[:60]
                        if item not in why: why.append(item)
                if why:
                    text = re.sub(r"\s+", "", src[a:body[1]])
                    hits.append((rel, line, name, "；".join(why), hashlib.sha256(text.encode()).hexdigest()[:16]))

    total = sum(seen.values())
    if not total: die(f"{root} 里一条日志都没读到")
    if whole:
        gone = [n for n, _, _ in exits if not seen[n]]
        if gone: die("清单里的出口在源码里找不到，改名或删了就更新 exits.tsv：" + "、".join(gone))
    hits.sort(key=lambda h: (h[0], h[1]))
    if "--list" in flags:
        for x in sorted(listed): print("%s:%d: %s" % x)
        return 0
    if "--fingerprints" in flags:
        for (rel, mark, why), n in sorted(collections.Counter((h[0], h[4], h[3]) for h in hits).items()): print(f"{mark}\t{n}\t{rel}\t{why}")
        return 0
    allowed = collections.Counter()
    for name in ("allowed.tsv",) if "--all" in flags else ("allowed.tsv", "existing.tsv"):
        for mark, n, _, _ in table(name, 4): allowed[mark] += int(n)
    kept, new = 0, []
    for h in hits:
        if allowed[h[4]] > 0: allowed[h[4]] -= 1; kept += 1
        else: new.append(h)
    if new: print(f"有 {len(new)} 处日志写进了敏感内容")
    for rel, line, name, why, _ in new: print(f"{rel}:{line} {name} 写进了{why}")
    guess = [k for k, (_, who) in kinds.items() if who == "推断"]
    print(f"读了 {len(files)} 个文件、{total} 处日志；拦 {len(new)} 处，放过 {kept} 处"
          + (f"；还没经用户确认的类别：{'、'.join(guess)}" if guess else ""), file=sys.stdout if not new else sys.stderr)
    return FOUND if new else 0


if __name__ == "__main__":
    sys.setrecursionlimit(5000)
    try: sys.exit(main())
    except SystemExit: raise
    except Exception as e: die(f"{type(e).__name__}: {e}")
