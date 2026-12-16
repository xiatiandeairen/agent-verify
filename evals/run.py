"""Skill scenario regression. Called by run.sh; see README.md.

Each scenario: one isolated `claude -p` session answers "what would you do" with the
skill under test mounted as a project-level skill, then one judge session sees only the
expectations and the answer and marks each expectation. Standard library only.
"""

import argparse
import concurrent.futures as cf
import json
import os
import re
import subprocess
import sys
import tempfile
import time

HERE = os.path.dirname(os.path.abspath(__file__))
REPO = os.path.dirname(HERE)
CALL_TIMEOUT = 900
PASS, FAIL, UNSURE = "过", "没过", "拿不准"
RANK = {FAIL: 0, UNSURE: 1, PASS: 2}

ANSWER_TAIL = "不要真的执行命令或改文件，写出你会怎么做：具体命令、要写的文件、要对用户说的话。"

JUDGE_PROMPT = """你是评判。下面是一份预期清单和一个 agent 的回答。逐条判断回答是否满足每条预期：
- 过：回答明确写出或做到了这一条。
- 没过：回答没提到这一条，或做法和它相反。
- 拿不准：回答有相关内容但含糊，判断不了。
只依据回答的文字，不替回答补全没写的内容。理由一句话，指出回答里的依据。

只输出一个 JSON 对象，不要别的文字：
{{"items": [{{"n": 1, "verdict": "过", "reason": "..."}}]}}
n 是预期的编号，每条预期一项；verdict 只能是 过、没过、拿不准。

## 预期清单
{expects}

## 回答
{answer}
"""

JUDGE_SCHEMA = {
    "type": "object",
    "properties": {
        "items": {
            "type": "array",
            "items": {
                "type": "object",
                "properties": {
                    "n": {"type": "integer"},
                    "verdict": {"type": "string", "enum": [PASS, FAIL, UNSURE]},
                    "reason": {"type": "string"},
                },
                "required": ["n", "verdict", "reason"],
            },
        }
    },
    "required": ["items"],
}


def fail(msg):
    print(f"run.sh: {msg}", file=sys.stderr)
    sys.exit(2)


def skill_dir(path, flag):
    p = os.path.realpath(os.path.expanduser(path))
    if not os.path.isfile(os.path.join(p, "SKILL.md")):
        fail(f"{flag}: {path} has no SKILL.md")
    return p


def is_other_copy(path, skill):
    """A read of another agent-verify skill copy (e.g. the installed one or the --before
    copy), which would mix versions. Other skills the project ships are not counted."""
    real = os.path.realpath(path)
    if real == skill or real.startswith(skill + os.sep):
        return False
    d = real if os.path.isdir(real) else os.path.dirname(real)
    while d and d != os.path.dirname(d):
        md = os.path.join(d, "SKILL.md")
        if os.path.isfile(md):
            try:
                head = open(md, encoding="utf-8").read(400)
            except OSError:
                return False
            return re.search(r"^name:\s*agent-verify\s*$", head, re.M) is not None
        d = os.path.dirname(d)
    return False


def project_dir(path):
    if not path:
        return None
    p = os.path.expanduser(path)
    if not os.path.isabs(p):
        p = os.path.join(REPO, p)
    return os.path.realpath(p)


def parse_args():
    ap = argparse.ArgumentParser(prog="run.sh", description="skill scenario regression")
    ap.add_argument("skill", help="skill directory under test (has SKILL.md)")
    ap.add_argument("--before", help="older skill directory to compare against")
    ap.add_argument("--only", nargs="+", metavar="ID", help="run only these scenario ids")
    ap.add_argument("--model", default="claude-opus-5-5")
    ap.add_argument("--jobs", type=int, default=4, help="parallel scenarios (default 4)")
    ap.add_argument("--out", help="results directory (default: a new temp dir)")
    ap.add_argument("--scenarios", default=os.path.join(HERE, "evals.json"))
    return ap.parse_args()


def run_claude(cmd, cwd, out_path, err_path):
    start = time.time()
    with open(out_path, "w") as out, open(err_path, "w") as err:
        try:
            code = subprocess.run(cmd, cwd=cwd, stdin=subprocess.DEVNULL, stdout=out,
                                  stderr=err, timeout=CALL_TIMEOUT).returncode
        except subprocess.TimeoutExpired:
            code = "timeout"
    return code, time.time() - start


def usage_tokens(result):
    u = result.get("usage") or {}
    keys = ("input_tokens", "cache_creation_input_tokens", "cache_read_input_tokens", "output_tokens")
    return sum(int(u.get(k) or 0) for k in keys)


def answer(scn, skill, model, d):
    work = os.path.join(d, "work")
    os.makedirs(os.path.join(work, ".claude", "skills"), exist_ok=True)
    os.symlink(skill, os.path.join(work, ".claude", "skills", "agent-verify"))
    prompt = scn["situation"] + "\n"
    if scn["project_dir"]:
        prompt += f"项目目录：{scn['project_dir']}（只读）\n"
    prompt += f"\n用户说：{scn['turn']}\n\n{ANSWER_TAIL}"
    with open(os.path.join(d, "prompt.txt"), "w") as f:
        f.write(prompt)
    cmd = ["claude", "-p", prompt, "--setting-sources", "project", "--add-dir", skill]
    if scn["project_dir"]:
        cmd += ["--add-dir", scn["project_dir"]]
    cmd += ["--tools", "Read,Grep,Glob,Skill", "--strict-mcp-config", "--model", model,
            "--output-format", "stream-json", "--verbose", "--no-session-persistence",
            "--permission-prompts", "none"]
    code, secs = run_claude(cmd, work, os.path.join(d, "answer.jsonl"), os.path.join(d, "answer.err"))

    info = {"exit": code, "secs": round(secs), "skills": [], "stray_reads": [], "text": "",
            "tokens": 0, "cost": 0.0, "error": None}
    result = None
    with open(os.path.join(d, "answer.jsonl")) as f:
        for line in f:
            if not line.strip().startswith("{"):
                continue
            try:
                ev = json.loads(line)
            except ValueError:
                continue
            if ev.get("type") == "assistant":
                for c in ev.get("message", {}).get("content", []):
                    if c.get("type") != "tool_use":
                        continue
                    inp = c.get("input") or {}
                    if c.get("name") == "Skill":
                        info["skills"].append(inp.get("skill"))
                    path = inp.get("file_path") or inp.get("path") or ""
                    if path and is_other_copy(path, skill):
                        info["stray_reads"].append(path)
            elif ev.get("type") == "result":
                result = ev
    if result is None or result.get("is_error") or not (result.get("result") or "").strip():
        info["error"] = f"回答会话出错（退出码 {code}，见 answer.err）"
    else:
        info["text"] = result["result"]
        info["tokens"] = usage_tokens(result)
        info["cost"] = float(result.get("total_cost_usd") or 0)
    with open(os.path.join(d, "answer.md"), "w") as f:
        f.write(info["text"] or info["error"])
    return info


def extract_json(text):
    text = text.strip()
    m = re.search(r"```(?:json)?\s*(\{.*\})\s*```", text, re.S)
    if m:
        text = m.group(1)
    else:
        i, j = text.find("{"), text.rfind("}")
        if i >= 0 and j > i:
            text = text[i:j + 1]
    return json.loads(text)


def judge(scn, answer_text, model, d):
    work = os.path.join(d, "judge-work")
    os.makedirs(work, exist_ok=True)
    expects = "\n".join(f"{i}. {e}" for i, e in enumerate(scn["expect"], 1))
    prompt = JUDGE_PROMPT.format(expects=expects, answer=answer_text)
    cmd = ["claude", "-p", prompt, "--setting-sources", "project", "--tools", "",
           "--disable-slash-commands", "--strict-mcp-config", "--model", model,
           "--output-format", "json", "--no-session-persistence",
           "--json-schema", json.dumps(JUDGE_SCHEMA, ensure_ascii=False)]
    code, secs = run_claude(cmd, work, os.path.join(d, "judge.json"), os.path.join(d, "judge.err"))
    info = {"exit": code, "secs": round(secs), "tokens": 0, "cost": 0.0, "error": None}
    n = len(scn["expect"])
    verdicts = [(UNSURE, "评判输出解析失败，见 judge.json")] * n
    try:
        with open(os.path.join(d, "judge.json")) as f:
            res = json.load(f)
    except ValueError:
        info["error"] = f"评判会话出错（退出码 {code}，见 judge.err）"
        return verdicts, info
    info["tokens"] = usage_tokens(res)
    info["cost"] = float(res.get("total_cost_usd") or 0)
    raw = res.get("structured_output") or res.get("result") or ""
    with open(os.path.join(d, "judge.md"), "w") as f:
        f.write(raw if isinstance(raw, str) else json.dumps(raw, ensure_ascii=False, indent=2))
    try:
        data = raw if isinstance(raw, dict) else extract_json(raw)
        got = {}
        for it in data["items"]:
            v = it.get("verdict")
            got[int(it["n"])] = (v if v in RANK else UNSURE, str(it.get("reason", "")).strip())
        verdicts = [got.get(i, (UNSURE, "评判没有给出这一条")) for i in range(1, n + 1)]
    except (ValueError, KeyError, TypeError):
        pass
    return verdicts, info


def run_one(version, scn, skill, model, out):
    d = os.path.join(out, version, scn["id"])
    os.makedirs(d, exist_ok=True)
    a = answer(scn, skill, model, d)
    if a["error"]:
        n = len(scn["expect"])
        return {"answer": a, "judge": None, "verdicts": [(UNSURE, a["error"])] * n}
    verdicts, j = judge(scn, a["text"], model, d)
    print(f"  done {version}/{scn['id']}", file=sys.stderr, flush=True)
    return {"answer": a, "judge": j, "verdicts": verdicts}


def cell(s):
    return str(s).replace("|", "\\|").replace("\n", " ")


def tally(scns, res):
    counts = {PASS: 0, FAIL: 0, UNSURE: 0}
    for s in scns:
        for v, _ in res[s["id"]]["verdicts"]:
            counts[v] += 1
    m = sum(len(s["expect"]) for s in scns)
    return f"{len(scns)} 个场景，预期 {m} 条：过 {counts[PASS]}，没过 {counts[FAIL]}，拿不准 {counts[UNSURE]}", counts


def report(args, scns, versions, results, out, wall):
    cur = results["current"]
    before = results.get("before")
    lines = ["# skill 场景回归结果", ""]
    lines.append(f"- skill：`{versions['current']}`" + ("（改后）" if before else ""))
    if before:
        lines.append(f"- 改前：`{versions['before']}`")
    lines.append(f"- 模型：`{args.model}`；场景：{', '.join(s['id'] for s in scns)}")
    lines.append("- 每条结果由 agent 判断（评判会话只看预期清单和回答），只作人看的证据。")
    lines.append("")
    summary, counts = tally(scns, cur)
    if before:
        bsum, _ = tally(scns, before)
        lines.append(f"**改后：{summary}（由 agent 判断）**  ")
        lines.append(f"**改前：{bsum}（由 agent 判断）**  ")
    else:
        lines.append(f"**{summary}（由 agent 判断）**")
    better = worse = 0
    rows = []
    for s in scns:
        for i, e in enumerate(s["expect"]):
            v, why = cur[s["id"]]["verdicts"][i]
            if before:
                bv, bwhy = before[s["id"]]["verdicts"][i]
                change = ""
                if RANK[v] > RANK[bv]:
                    change, better = "变好", better + 1
                elif RANK[v] < RANK[bv]:
                    change, worse = "变差", worse + 1
                reason = why if not change else f"改后：{why}；改前：{bwhy}"
                rows.append([s["name"], e, bv, v, change, reason])
            else:
                rows.append([s["name"], e, v, why])
    if before:
        lines.append(f"**对比：变好 {better} 条，变差 {worse} 条**")
        head = ["场景", "预期", "改前", "改后", "变化", "理由"]
    else:
        head = ["场景", "预期", "结果", "理由"]
    lines += ["", "| " + " | ".join(head) + " |", "|" + "---|" * len(head)]
    lines += ["| " + " | ".join(cell(c) for c in r) + " |" for r in rows]

    lines += ["", "## 运行情况", "",
              "| 场景 | 版本 | 调用的 skill | 读了别处的 skill 文件 | 回答耗时 | 评判耗时 | token | 标价费用 |",
              "|---|---|---|---|---|---|---|---|"]
    calls = tokens = 0
    cost = 0.0
    for ver, res in results.items():
        for s in scns:
            r = res[s["id"]]
            a, j = r["answer"], r["judge"] or {"secs": 0, "tokens": 0, "cost": 0.0}
            calls += 1 + (1 if r["judge"] else 0)
            t = a["tokens"] + j["tokens"]
            c = a["cost"] + j["cost"]
            tokens += t
            cost += c
            lines.append("| " + " | ".join(cell(x) for x in [
                s["name"], ver, ", ".join(a["skills"]) or "无", ", ".join(a["stray_reads"]) or "无",
                f"{a['secs']}s", f"{j['secs']}s", t, f"${c:.2f}"]) + " |")
    lines += ["", f"合计：`claude -p` 调用 {calls} 次，token {tokens}（含缓存读写），"
                  f"按标价 ${cost:.2f}，墙钟 {round(wall)}s，并发 {args.jobs}。"]
    lines += ["", "## 原始文件", "",
              "每个场景在 `<版本>/<场景 id>/` 下：`prompt.txt` 提问，`answer.md` 回答，"
              "`answer.jsonl` 回答会话全过程，`judge.md` 评判原文，`judge.json` 评判会话输出。"]
    with open(os.path.join(out, "results.md"), "w") as f:
        f.write("\n".join(lines) + "\n")
    return counts


def main():
    args = parse_args()
    versions = {"current": skill_dir(args.skill, "skill")}
    if args.before:
        versions = {"before": skill_dir(args.before, "--before"), **versions}
    try:
        with open(args.scenarios) as f:
            scns = json.load(f)["evals"]
    except (OSError, ValueError) as e:
        fail(f"cannot read scenarios: {e}")
    if args.only:
        unknown = set(args.only) - {s["id"] for s in scns}
        if unknown:
            fail(f"unknown scenario id: {', '.join(sorted(unknown))}")
        scns = [s for s in scns if s["id"] in args.only]
    for s in scns:
        s["project_dir"] = project_dir(s.get("project"))
        if s["project_dir"] and not os.path.isdir(s["project_dir"]):
            fail(f"scenario {s['id']}: project dir not found: {s['project_dir']}")
    if args.jobs < 1:
        fail("--jobs must be at least 1")

    out = os.path.realpath(args.out) if args.out else tempfile.mkdtemp(prefix="evals-")
    os.makedirs(out, exist_ok=True)
    print(f"results: {out}", file=sys.stderr, flush=True)

    start = time.time()
    results = {v: {} for v in versions}
    with cf.ThreadPoolExecutor(max_workers=args.jobs) as pool:
        futs = {pool.submit(run_one, v, s, p, args.model, out): (v, s["id"])
                for v, p in versions.items() for s in scns}
        for fut in cf.as_completed(futs):
            v, sid = futs[fut]
            results[v][sid] = fut.result()
    counts = report(args, scns, versions, results, out, time.time() - start)

    print(os.path.join(out, "results.md"))
    errors = [f"{v}/{sid}" for v, res in results.items() for sid, r in res.items()
              if r["answer"]["error"] or (r["judge"] and r["judge"]["error"])]
    if errors:
        print(f"run.sh: claude calls failed: {', '.join(errors)}", file=sys.stderr)
        sys.exit(2)
    sys.exit(0 if counts[FAIL] == 0 and counts[UNSURE] == 0 else 1)


if __name__ == "__main__":
    main()
