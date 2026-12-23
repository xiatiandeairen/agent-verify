#!/usr/bin/env python3
"""Run every required constraint (static and test) of a project once, and report per constraint.

    python3 -I required.py --root <project> [--run <id>] [--out <evidence dir>] [--only <id>...] [--av <path>]

- Constraints come from `av list --json` (the same reading as `av start`).
- `.agents/verify/tests.sh`, the project's own build and test run, goes first and runs once when
  the project has one, also without any test constraint: static checks may only confirm that a
  switch is still on and count on the build having used it. When it did not get through, nothing
  in the batch counts as passed. With --only it runs only when a test constraint is chosen.
- static: each `command` runs once, in the project root, with `sh -c`; exit 0 pass, 1 block,
  anything else means the check itself broke.
- test: the output of tests.sh has lines `record=<path> format=<format>`
  (format xcresult, junit or cargo-text) name the records this run produced. Every name a test
  constraint lists must have passed in every record it appears in (one record per platform: it
  has to pass on each), and at most once per record.

Exit: 0 all passed; 1 something blocked and nothing broke; 2 something broke; 3 the script
could not judge anything (bad arguments, av unusable, tests.sh missing).

The output ends with what to do next, as commands that run as they are (--run fills in the id
`av start` gave).

Writes to --out (a new temporary directory when not given): run.log (everything printed, first line the command), results.tsv (one row per
problem, one row per passing constraint), test.log (tests.sh output), test-record-<n>.<ext>
(the records; an xcresult bundle as its exported JSON), and pass.txt (the ids that passed; not
when tests.sh did not get through).

Only the standard library, so it runs as `python3 -I` anywhere.
"""

import argparse
import json
import os
import re
import shlex
import subprocess
import sys
import tempfile
import time
import xml.etree.ElementTree as ET

REQUIRED_TYPES = ("static", "test")
TESTS_SH = ".agents/verify/tests.sh"
RECORD_LINE = re.compile(r"^record=(.+?) format=(xcresult|junit|cargo-text)\s*$")
PLACE = re.compile(r"^(\S+?:\d+)(?::\d+)?:?(?:\s+|(?<=:))(.*)$")
CARGO_LINE = re.compile(r"^test (\S+)(?: - should panic)? \.\.\. (ok|FAILED|ignored)\b")

# code -> (verdict, next step). verdict: "block" or "error".
CODES = {
    "run-failed": ("error", "编译没过、测试没跑完，或没有约束点名的测试失败了：先看是不是这次改动引起的，是就修；确实是环境问题才登记跑不了"),
    "record-unreadable": ("error", "记录不存在、损坏或格式不认识：修 tests.sh 再整批重跑"),
    "exit-swallowed": ("error", "tests.sh 写错了：让它照测试命令的退出码返回，再整批重跑"),
    "static-block": ("block", "改代码"),
    "static-broken": ("error", "检查本身没跑起来，不代表代码有问题：修检查或环境；修不了才登记跑不了"),
    "test-failed": ("block", "改代码"),
    "test-missing": ("block", "测试被改名就用 av set 更新名单并 av record --change 写明原因；被删了就补回来"),
    "test-skipped": ("block", "跳过不算过：去掉跳过，或者问用户"),
    "test-expected-failure": ("block", "预期失败不算过：去掉标记，或者问用户"),
    "test-ambiguous": ("error", "同一份记录里一个名字对上了多个测试：改名，让名字在这份记录里唯一"),
    "test-empty-list": ("error", "名单是空的：用 av set 补上点名的测试"),
}
STATUS_CODES = {
    "failed": ("test-failed", "失败"),
    "skipped": ("test-skipped", "跳过"),
    "expected-failure": ("test-expected-failure", "预期失败"),
}
VERDICT = {"pass": "过", "block": "拦", "error": "出错"}


class Usage(Exception):
    """The script cannot judge anything: exit 3."""


def norm(name):
    """A test name as lists write it: no module or class path, no trailing `()` or Swift
    argument labels such as `(_:reason:)`."""
    name = re.sub(r"\((\w+:)*\)$", "", name.strip())
    return name.rsplit("::", 1)[-1]


# ---- records -------------------------------------------------------------------------------
# Each parser returns [(name, status, detail)], status one of
# passed, failed, skipped, expected-failure.


def parse_xcresult(data):
    out = []

    def walk(node):
        if node.get("nodeType") == "Test Case":
            result = node.get("result", "")
            status = {
                "Passed": "passed",
                "Failed": "failed",
                "Skipped": "skipped",
                "Expected Failure": "expected-failure",
            }.get(result, "failed")
            msgs = [
                c.get("name", "")
                for c in node.get("children", [])
                if c.get("nodeType") in ("Failure Message", "Expected Failure", "Skip Message")
            ]
            detail = " / ".join(m.replace("\n", " ") for m in msgs)
            if status == "failed" and result != "Failed":
                detail = f"结果是 {result or '空'}" + (f"：{detail}" if detail else "")
            out.append((node.get("name", ""), status, detail))
        for c in node.get("children", []):
            walk(c)

    for n in data.get("testNodes", []):
        walk(n)
    return out


def parse_junit(text):
    root = ET.fromstring(text)
    out = []
    for tc in root.iter("testcase"):
        name = tc.get("name", "")
        skipped = tc.find("skipped")
        failure = tc.find("failure")
        if failure is None:
            failure = tc.find("error")
        if skipped is not None and skipped.get("type") == "todo":
            out.append((name, "expected-failure", "todo"))
        elif skipped is not None and "xfail" in (skipped.get("type") or ""):
            out.append((name, "expected-failure", (skipped.get("message") or "").strip()))
        elif skipped is not None:
            out.append((name, "skipped", (skipped.get("message") or "").strip()))
        elif failure is not None:
            msg = (failure.get("message") or "").strip()
            body = (failure.text or "").strip().splitlines()
            where = tc.get("file") or ""
            if tc.get("line"):
                where += f":{tc.get('line')}"
            detail = msg or (body[0] if body else "失败")
            out.append((name, "failed", f"{detail}（{where}）" if where else detail))
        else:
            out.append((name, "passed", ""))
    return out


def parse_cargo(text):
    out = []
    lines = text.splitlines()
    details = {}
    cur = None
    for line in lines:
        m = re.match(r"^---- (\S+) stdout ----$", line)
        if m:
            cur = m.group(1)
            details[cur] = []
            continue
        if cur is not None:
            if line.startswith("failures:") or line.startswith("---- "):
                cur = None
            elif line.strip() and not line.startswith("note: run with"):
                details[cur].append(line.strip())
    for line in lines:
        m = CARGO_LINE.match(line)
        if not m:
            continue
        name, word = m.group(1), m.group(2)
        status = {"ok": "passed", "FAILED": "failed", "ignored": "skipped"}[word]
        detail = " / ".join(details.get(name, [])) if status == "failed" else ""
        out.append((name, status, detail))
    return out


def read_record(root, path, fmt, out_dir, n):
    """[(name, status, detail)] from one record; raises ValueError when it cannot be read."""
    full = path if os.path.isabs(path) else os.path.join(root, path)
    if not os.path.exists(full):
        raise ValueError(f"记录不存在：{path}")
    try:
        if fmt == "xcresult":
            if os.path.isdir(full):
                r = subprocess.run(
                    ["xcrun", "xcresulttool", "get", "test-results", "tests", "--path", full],
                    capture_output=True,
                    text=True,
                )
                if r.returncode != 0:
                    raise ValueError(f"xcresulttool 读不了 {path}：{r.stderr.strip()[-300:]}")
                text = r.stdout
            else:
                text = open(full, encoding="utf-8").read()
            save(out_dir, f"test-record-{n}.json", text)
            return parse_xcresult(json.loads(text))
        text = open(full, encoding="utf-8", errors="replace").read()
        if fmt == "junit":
            save(out_dir, f"test-record-{n}.xml", text)
            return parse_junit(text)
        save(out_dir, f"test-record-{n}.txt", text)
        return parse_cargo(text)
    except (OSError, json.JSONDecodeError, ET.ParseError) as e:
        raise ValueError(f"读不了 {path}（{fmt}）：{e}")


# ---- running -------------------------------------------------------------------------------


def save(out_dir, name, text):
    with open(os.path.join(out_dir, name), "w", encoding="utf-8") as f:
        f.write(text)


def tail(text, n):
    lines = [l for l in text.rstrip().splitlines()]
    return lines[-n:]


def load_constraints(av, root):
    try:
        r = subprocess.run(
            [av, "--root", root, "list", "--json"], capture_output=True, text=True, errors="replace"
        )
    except OSError as e:
        raise Usage(f"av 用不了（{av}）：{e}")
    if r.returncode != 0:
        raise Usage(f"av list --json 失败（退出码 {r.returncode}）：\n{r.stderr.strip()}")
    try:
        return json.loads(r.stdout)
    except json.JSONDecodeError as e:
        raise Usage(f"av list --json 的输出不是 JSON：{e}")


def run_static(root, c):
    """[(code, location, detail)]; empty when it passed."""
    r = subprocess.run(
        ["sh", "-c", c["command"]], cwd=root, capture_output=True, text=True, errors="replace"
    )
    if r.returncode == 0:
        return [], r
    if r.returncode == 1:
        lines = [l for l in r.stdout.splitlines() if l.strip()]
        head = lines[0] if lines else "检查拦下了，没有输出原因"
        rest = lines[1:]
        probs = [("static-block", "", head)]
        for l in rest:
            m = PLACE.match(l)  # `file:line text` or, as grep prints it, `file:line:text`
            loc, what = m.groups() if m else l.split(" ", 1) if " " in l else (l, "")
            probs.append(("static-block", loc, what.strip()))
        return probs, r
    msg = tail(r.stderr or r.stdout, 5)
    return [("static-broken", "", f"退出码 {r.returncode}：" + " / ".join(msg))], r


def run_tests(root, out_dir, named):
    """({name: [(record path, status, detail)]}, header line, run-level problem or None).

    `named`: the tests some constraint names; None when only some constraints are run."""
    started = time.time() - 1  # mtime granularity
    r = subprocess.run(["sh", TESTS_SH], cwd=root, capture_output=True, text=True, errors="replace")
    log = f"sh {TESTS_SH}\n{r.stdout}{r.stderr}"
    save(out_dir, "test.log", log)
    records = []
    for line in r.stdout.splitlines():
        m = RECORD_LINE.match(line.strip())
        if m:
            records.append((m.group(1), m.group(2)))
    head = f"测试记录：{TESTS_SH}（退出码 {r.returncode}）→ " + (
        "、".join(f"{p}（{f}）" for p, f in records) if records else "没有记录"
    ) + f"  日志 {os.path.join(out_dir, 'test.log')}"
    if not records:
        if r.returncode != 0:
            return {}, head, ("run-failed", f"{TESTS_SH} 退出码 {r.returncode}，没打印 record= 行；输出最后几行：" + " / ".join(tail(log, 8)))
        return {}, head, ("record-unreadable", f"{TESTS_SH} 没打印 record=<路径> format=<xcresult|junit|cargo-text>")
    def fail(why, text=None):
        code = "run-failed" if r.returncode != 0 else "record-unreadable"
        return {}, head, (code, f"{why}；最后几行：" + " / ".join(tail(text or log, 8)))

    by_name = {}
    for n, (path, fmt) in enumerate(records, 1):
        full = path if os.path.isabs(path) else os.path.join(root, path)
        if os.path.exists(full) and os.path.getmtime(full) < started:
            # Left over from an earlier run (a build that failed before writing a new one).
            return fail(f"{path} 是这次运行之前写的，不是这次的记录（{TESTS_SH} 退出码 {r.returncode}）")
        try:
            rows = read_record(root, path, fmt, out_dir, n)
        except ValueError as e:
            return fail(str(e))
        if not rows:
            # A record with no test in it means that stack never ran (a build error, a crash
            # before the first test): one problem for the whole run, not a missing test per name.
            text = None
            if fmt != "xcresult":
                text = open(full, encoding="utf-8", errors="replace").read()
            return fail(f"{path} 里一个测试都没有（{TESTS_SH} 退出码 {r.returncode}）", text)
        for name, status, detail in rows:
            by_name.setdefault(norm(name), []).append((path, status, detail))
    failed = [name for name, hits in by_name.items() if any(st == "failed" for _, st, _ in hits)]
    if r.returncode == 0 and failed:
        return {}, head, ("exit-swallowed", f"记录里有 {len(failed)} 个失败的测试（{'、'.join(failed[:3])}），{TESTS_SH} 却退出 0")
    if r.returncode != 0 and not failed:
        # Nothing in the records explains the exit code: some platform or stack never ran and
        # printed no record of its own.
        return fail(f"{TESTS_SH} 退出码 {r.returncode}，记录里却没有失败的测试：可能有平台没跑起来、也没打印它的 record= 行")
    if r.returncode != 0 and named is not None and not named & set(failed):
        # No constraint would report it, and an unrelated failure does not explain the exit code:
        # another platform may not have built, and a runner may show a file that does not even
        # parse as one failing test.
        return fail(f"{TESTS_SH} 退出码 {r.returncode}，失败的是没有约束点名的测试：{'、'.join(failed[:3])}")
    return by_name, head, None


def one_line(text):
    return " ".join(str(text).split())


def judge_test(c, by_name):
    names = c.get("tests") or []
    if not names:
        return [("test-empty-list", "", "名单是空的")]
    problems = []
    for name in names:
        hits = by_name.get(name, [])
        if not hits:
            problems.append(("test-missing", name, "没有执行：记录里找不到这个测试"))
            continue
        by_record = {}
        for path, status, detail in hits:
            by_record.setdefault(path, []).append((status, detail))
        for path, found in by_record.items():
            where = f"（记录 {path}）" if len(by_record) > 1 else ""
            if len(found) > 1:
                problems.append(("test-ambiguous", name, f"对上了 {len(found)} 个测试{where}"))
                continue
            status, detail = found[0]
            if status in STATUS_CODES:
                code, word = STATUS_CODES[status]
                problems.append((code, name, word + where + (f"：{detail}" if detail else "")))
    return problems


def verdict(problems):
    if not problems:
        return "pass"
    if any(CODES[p[0]][0] == "error" for p in problems):
        return "error"
    return "block"


def main(argv):
    ap = argparse.ArgumentParser(description="一次跑完全部 static、test 约束，逐条给结论。")
    ap.add_argument("--root", required=True, help="项目根（含 .agents/verify/）")
    ap.add_argument("--run", default="<编号>", metavar="编号", help="av start 给的编号，填进登记命令")
    ap.add_argument("--out", help="证据目录，默认新建一个临时目录")
    ap.add_argument("--only", nargs="+", action="extend", default=[], metavar="约束", help="只跑这些约束")
    ap.add_argument("--av", default="av", help="av 的路径，默认取 PATH 里的")
    try:
        a = ap.parse_args(argv)
    except SystemExit as e:
        return 0 if e.code == 0 else 3
    root = os.path.abspath(a.root)
    out_dir = os.path.abspath(a.out) if a.out else None
    printed = []

    def say(line=""):
        printed.append(line)
        print(line)

    try:
        allc = load_constraints(a.av, root)
        chosen = [c for c in allc if c.get("type") in REQUIRED_TYPES]
        if a.only:
            ids = {c["id"]: c for c in allc}
            for i in a.only:
                if i not in ids:
                    raise Usage(f"--only {i}：没有这条约束")
                if ids[i].get("type") not in REQUIRED_TYPES:
                    raise Usage(f"--only {i}：是 {ids[i].get('type')}，不归批量脚本跑")
            chosen = [c for c in chosen if c["id"] in a.only]
        tests = [c for c in chosen if c["type"] == "test"]
        if tests and not os.path.isfile(os.path.join(root, TESTS_SH)):
            raise Usage(f"有 test 约束，缺 {TESTS_SH}")
        if not chosen and (a.only or not os.path.isfile(os.path.join(root, TESTS_SH))):
            raise Usage(f"没有要跑的 static、test 约束，也没有测试入口 {TESTS_SH}")
        try:
            out_dir = out_dir or tempfile.mkdtemp(prefix="required-")
            os.makedirs(out_dir, exist_ok=True)
            for stale in os.listdir(out_dir):
                if stale in ("pass.txt", "results.tsv", "run.log", "test.log") or stale.startswith("test-record-"):
                    os.remove(os.path.join(out_dir, stale))
        except OSError as e:
            raise Usage(f"--out {a.out} 用不了：{e}")
    except Usage as e:
        print(f"[script-usage] {e}", file=sys.stderr)
        print("→ 修调用，或补 tests.sh，再重跑", file=sys.stderr)
        return 3

    # Commands an agent can run from anywhere: run ids repeat across projects.
    parts = [os.path.abspath(__file__), "--root", root, "--run", a.run]
    parts += ["--out", out_dir] if a.out else []
    parts += ["--only", *a.only] if a.only else []
    parts += ["--av", a.av] if a.av != "av" else []
    rerun = "python3 -I " + " ".join(shlex.quote(x) for x in parts)
    av = shlex.quote(a.av)
    if os.path.realpath(os.getcwd()) != os.path.realpath(root):
        av += f" --root {shlex.quote(root)}"
    printed.append(rerun)
    results = {}  # id -> problems
    by_name, test_head, run_problem = {}, None, None
    if tests or (not a.only and os.path.isfile(os.path.join(root, TESTS_SH))):
        by_name, test_head, run_problem = run_tests(
            root, out_dir, None if a.only else {norm(n) for c in tests for n in c.get("tests") or []}
        )
        if not tests and run_problem and run_problem[0] == "record-unreadable":
            run_problem = None  # it got through; only a named test needs a readable record
    for c in sorted(chosen, key=lambda c: c["id"]):
        if c["type"] == "static":
            results[c["id"]], _ = run_static(root, c)
    for c in tests:
        results[c["id"]] = [] if run_problem else judge_test(c, by_name)

    n_static = sum(1 for c in chosen if c["type"] == "static")
    groups = {"pass": [], "block": [], "error": []}
    for c in sorted(chosen, key=lambda c: c["id"]):
        if run_problem and c["type"] == "test":
            groups["error"].append(c["id"])
        else:
            groups[verdict(results[c["id"]])].append(c["id"])
    say(
        f"必跑约束：static {n_static} 条、test {len(tests)} 条｜过 {len(groups['pass'])}｜拦 {len(groups['block'])}｜出错 {len(groups['error'])}"
        + (f"｜项目流程没跑通（{TESTS_SH}），这一批过的都不算数" if run_problem else "")
    )
    if test_head:
        say(test_head)
    elif not a.only:
        say(f"项目没有测试入口 {TESTS_SH}：这次没有编译和测试，上面只是各条检查自己的结果")

    by_id = {c["id"]: c for c in chosen}
    rows = []

    def show(ids, title):
        say("")
        say(f"── {title} {len(ids)} ──")
        for i in ids:
            c = by_id[i]
            probs = results[i]
            codes = sorted({p[0] for p in probs})
            say(f"{c['type']}  {i}  [{', '.join(codes)}]")
            for code, where, detail in probs:
                say(f"  {where}  {one_line(detail)}" if where else f"  {one_line(detail)}")
            outdated = [(label, c[key]) for label, key in (("该更新", "update_when"), ("该删除", "remove_when")) if c.get(key)]
            say(f"  约束原文：{one_line(c['constraint'])}")
            for label, when in outdated:
                say(f"  {label}：{one_line(when)}")
            for code in codes:
                step = CODES[code][1]
                if outdated and step == "改代码":
                    step = f"拦下的每一处分别看：是{'或'.join(label for label, _ in outdated)}写的那种改动造成的，改约束（{av} set {i}，检查和样例跟着改），不把代码改回去；其余的改代码"
                say(f"  → {step}")

    if groups["block"]:
        show(groups["block"], "拦")
    other_errors = [i for i in groups["error"] if not (run_problem and by_id[i]["type"] == "test")]
    if other_errors or run_problem:
        say("")
        say(f"── 出错 {len(groups['error'])} ──" if groups["error"] else "── 出错 ──")
        if run_problem:
            code, detail = run_problem
            say(f"test  全部 {len(tests)} 条  [{code}]" if tests else f"项目流程 {TESTS_SH}  [{code}]")
            say(f"  {one_line(detail)}")
            say(f"  → {CODES[code][1]}")
        for i in other_errors:
            c = by_id[i]
            probs = results[i]
            codes = sorted({p[0] for p in probs})
            say(f"{c['type']}  {i}  [{', '.join(codes)}]")
            for code, where, detail in probs:
                say(f"  {where}  {one_line(detail)}" if where else f"  {one_line(detail)}")
            for code in codes:
                say(f"  → {CODES[code][1]}")

    for c in sorted(chosen, key=lambda c: c["id"]):
        i = c["id"]
        extra = [c.get("update_when") or "", c.get("remove_when") or ""]
        if run_problem and c["type"] == "test":
            code, detail = run_problem
            rows.append([i, c["type"], VERDICT["error"], code, "", detail, CODES[code][1]] + extra)
        elif not results[i]:
            rows.append([i, c["type"], VERDICT["pass"], "", "", "", ""] + extra)
        else:
            for code, where, detail in results[i]:
                # A constraint with any error is an error as a whole, on every one of its rows.
                rows.append([i, c["type"], VERDICT[verdict(results[i])], code, where, detail, CODES[code][1]] + extra)
    header = ["id", "手段", "结论", "代号", "位置", "详情", "下一步", "该更新", "该删除"]
    clean = one_line
    save(out_dir, "results.tsv", "\n".join("\t".join(clean(v) for v in r) for r in [header] + rows) + "\n")

    pass_file = os.path.join(out_dir, "pass.txt")
    evidence = f"--evidence {shlex.quote(out_dir)}"
    if groups["pass"] and not run_problem:
        save(out_dir, "pass.txt", "\n".join(groups["pass"]) + "\n")
    record_pass = f"{av} record {a.run} $(cat {shlex.quote(pass_file)}) --pass {evidence}"
    failed = [i for i in groups["error"] if not run_problem]
    say("")
    say("── 接下来 ──")
    if run_problem:
        say("先让项目流程跑通，拦下的也一并处理；这一批过的不登记")
        say(f"再整批重跑：{rerun}")
        unknown = " ".join(c["id"] for c in sorted(chosen, key=lambda c: c["id"]) if c["id"] not in groups["block"])
        if not chosen:
            say(f"确实是环境问题、修不了时，写明编译和测试没跑成：{av} record {a.run} --temp \"编译和测试没跑成：<哪里跑不起来，试过什么>\" {evidence}")
        if unknown:
            say(f"确实是环境问题、修不了时，没有定论的这些登记成跑不了：{av} record {a.run} {unknown} --error \"<哪里跑不起来，试过什么>\" {evidence}")
    elif groups["block"] or failed:
        say(f"照每条的 → 处理，再整批重跑：{rerun}")
        if groups["block"]:
            say(f"拦下的里面，改不改要用户定的才登记成要用户看：{av} record {a.run} <约束> --look --advice \"<建议>\" {evidence}")
        if failed:
            say(f"检查修不了的登记成跑不了：{av} record {a.run} {' '.join(failed)} --error \"<哪里跑不起来，试过什么>\" {evidence}")
        if groups["pass"]:
            say(f"过的 {len(groups['pass'])} 条：之后还会改代码就等重跑后再登记；不会再改就登记：{record_pass}")
    elif not chosen:
        say(f"项目流程跑通了，没有 static、test 约束要登记；记成临时测试：{av} record {a.run} --temp \"编译和测试跑通\" {evidence}")
    else:
        say(f"全过，登记：{record_pass}")
    say("")
    say(f"结果表 {os.path.join(out_dir, 'results.tsv')}")
    save(out_dir, "run.log", "\n".join(printed) + "\n")
    if groups["error"] or run_problem:
        return 2
    if groups["block"]:
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
