#!/usr/bin/env python3
"""模块职责里认得出固定写法的部分：同目录 rules/ 里每条 ast-grep 规则都没有命中。

在项目根目录跑，规则里的 files 从项目根目录算起。
退出码：0 过；1 拦，第一行是原因，之后每行「文件:行 说明」；2 检查自己出错（没有规则、规则写坏、没装 ast-grep）。
也算拦：规则管的文件里有对它生效的 ast-grep-ignore 注释；files 里有一个目录一个文件都没管到（改名了，那一项等于没有）。
规则写成 severity: off 或没写，照样算；被 git 忽略的文件照样扫。
"""
import itertools
import json
import pathlib
import re
import subprocess
import sys

HERE = pathlib.Path(__file__).resolve().parent
NO_IGNORE = [f"--no-ignore={x}" for x in ("hidden", "dot", "exclude", "global", "parent", "vcs")]


FILES, IGNORES = (re.compile(rf"""^["']?{key}["']?[ \t]*:([^\n]*\n?(?:(?:[ \t#\]-][^\n]*)?\n)*)""", re.M) for key in ("files", "ignores"))


def expand(glob):
    """a/{b,c} 拆成 a/b 和 a/c。"""
    m = re.search(r"\{([^{}]*)\}", glob)
    return [g for x in m[1].split(",") for g in expand(glob[: m.start()] + x + glob[m.end() :])] if m else [glob]


def folders(rule, text):
    """files 每一项里通配符之前的目录，花括号拆开。没装 YAML 库，只认 README 写的两种写法。"""
    block = FILES.search(text)
    if not block:
        return set()
    body = re.sub(r"(^|\s)#.*", "", block[1], flags=re.M).strip()
    quoted = r"""\"[^\"]*\"|'[^']*'"""
    if body[:1] == "[" and body[-1:] == "]":
        items = re.findall(rf"{quoted}|[^\s,'\"]+", body[1:-1])
    else:
        found = [re.fullmatch(rf"\s*-\s+({quoted}|[^\s'\":]+)\s*", x) for x in body.splitlines() if x.strip()]
        items = [m[1] for m in found] if all(found) else []
    if not items:
        raise RuntimeError(f"{rule.name}：看不懂 files，写成一行 [\"目录/**\", …]，或一行一项 - \"目录/**\"")
    fixed = lambda g: "/".join(itertools.takewhile(lambda part: not re.search(r"[*?\[]", part), g.split("/")))
    return {fixed(g) for i in items for g in expand(i.strip("'\""))} - {"", "."}


def scan(rule, text):
    """跑一条规则：命中的（文件, 行），和这条规则管到的文件。"""
    cmd = ["ast-grep", "scan", "--inline-rules", text, "--error", "--json=stream", "--inspect=entity", *NO_IGNORE, "."]
    r = subprocess.run(cmd, capture_output=True, text=True, timeout=600)
    if r.returncode not in (0, 1) or re.search(r"^ERROR", r.stderr, re.M):
        raise RuntimeError(f"{rule.name}：{r.stderr.strip()[-600:]}")
    ids = re.findall(r"^sg: entity\|rule\|(.+): finalSeverity=", r.stderr, re.M)
    if len(ids) != 1:
        raise RuntimeError(f"{rule.name}：一个文件写一条规则")
    files = [f for f, n in re.findall(r"^sg: entity\|file\|(.+): .*appliedRuleCount=(\d+)", r.stderr, re.M) if n != "0"]
    hits = [json.loads(line) for line in r.stdout.splitlines()]
    return ids[0], files, [h for h in hits if h["ruleId"] == ids[0]]


def main():
    rules = sorted(f for f in (HERE / "rules").glob("*") if f.suffix in (".yml", ".yaml"))
    if not rules:
        raise RuntimeError("rules/ 里没有规则")
    bad = set()
    for rule in rules:
        text = rule.read_text()
        name, files, hits = scan(rule, text)
        dirs = folders(rule, text)
        for d in sorted(dirs) if len(dirs) > 1 and files else []:  # 逐个目录单独跑；ignores 有意放过的目录还在，不算没管到
            only = "files: " + json.dumps([d, f"{d}/**"], ensure_ascii=False) + "\n"
            if not scan(rule, IGNORES.sub("", FILES.sub(lambda _: only, text)))[1]:
                bad.add(f"{rule}:1 {name}：{d} 一个文件都没管到，files 要跟着目录改")
        if not files:
            bad.add(f"{rule}:1 {name}：一个文件都没管到，files 要跟着目录改")
        bad |= {f"{h['file']}:{h['range']['start']['line'] + 1} {name}：{h['message']}" for h in hits}
        for f in files:
            for i, text in enumerate(pathlib.Path(f).read_text(errors="replace").splitlines(), 1):
                skip = re.search(r"ast-grep-ignore(?::(.*))?", text)
                if skip and (not skip[1] or name in re.split(r"[\s,]+", skip[1])):
                    bad.add(f"{f}:{i} {name}：有跳过检查的注释")
    if bad:
        print(f"模块职责有 {len(bad)} 处不符", *sorted(bad), sep="\n")
        return 1
    print(f"{len(rules)} 条规则都没有命中")
    return 0


try:
    sys.exit(main())
except Exception as e:
    print(f"检查出错：{type(e).__name__}: {e}", file=sys.stderr)
sys.exit(2)
