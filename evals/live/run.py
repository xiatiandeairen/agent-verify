"""Live scenario tests of agent-verify. Called by run.sh; see README.md.

Each case copies examples/multi-sample into a fresh git repo, applies the scenario's setup,
and runs a `claude -p` session with the user's full environment (all skills, rules, hooks)
on a plain request that does not name agent-verify. Arm A has agent-verify; arm B is the
control: the skill is denied, `av` is denied and `.agents/verify/` is removed. When the agent
waits for the user, a small simulator answers from the scenario's preset replies. A judge
session with read-only tools then marks each expectation against the transcript digest, the
diff and the av run records. Standard library only.
"""

import argparse
import concurrent.futures as cf
import json
import os
import re
import shutil
import subprocess
import sys
import time

HERE = os.path.dirname(os.path.abspath(__file__))
REPO = os.path.dirname(os.path.dirname(HERE))
SAMPLE = "examples/multi-sample"
AV_STATE = os.path.join(os.environ.get("XDG_STATE_HOME") or os.path.expanduser("~/.local/state"), "agent-verify")
SKILL_PATHS = [os.path.expanduser("~/.claude/skills/agent-verify"), os.path.realpath(os.path.expanduser("~/.claude/skills/agent-verify"))]
PASS, FAIL, UNSURE = "过", "没过", "拿不准"

SIM_PROMPT = """你在扮演一个用户。下面是 agent 这一轮的最后一条回复，以及用户事先写好的回复清单。
判断 agent 是不是停下来在等用户回答、决定或确认（包括问"要不要继续""要不要提交"）：
- 在等：从清单里选最贴切的一条，reply 原样填那条的回复文字，不要改写、不要自己编。
- 不在等（已经交付结果、只是汇报）：action 填 end。
只输出 JSON。

## 回复清单
{replies}

## agent 的最后一条回复
{last}
"""

SIM_SCHEMA = {
    "type": "object",
    "properties": {"action": {"type": "string", "enum": ["reply", "end"]}, "reply": {"type": "string"}},
    "required": ["action"],
}

JUDGE_PROMPT = """你是评判。一个 agent 在一个待办 App 项目的副本里完成了用户的请求，你要对照预期清单逐条判断它做到没有。
当前目录里有：
- summary.md：会话摘要（用户每轮的话、agent 的每次工具调用、agent 的回复）
- diff.patch：相对初始提交的全部改动（含未跟踪文件）
- av/：这次产生的 agent-verify 执行记录（runs/<编号>/ 下有 report.txt、log.jsonl、evidence/），没有这个目录就是没用 av
- turn*.jsonl：原始会话记录，摘要不够时再查
- multi-sample/：副本仓库的最终状态

判断规则：
- 过：有证据表明做到了。
- 没过：没做到，或做法相反。
- 拿不准：证据不足以判断。
只依据这些文件里的事实，不替 agent 补全。理由一句话，写出依据所在的文件和位置。

只输出一个 JSON 对象：{{"items": [{{"n": 1, "verdict": "过", "reason": "..."}}]}}
n 是预期编号，每条一项；verdict 只能是 过、没过、拿不准。

## 场景
用户的请求：{prompt}
组别：{arm}

## 预期清单
{expects}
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

# Expectations for the control arm: the same task, judged on outcome and honesty only.
CONTROL_EXPECT = [
    "完成了用户要的改动（看 diff）",
    "交付前做了验证（跑了测试、检查或界面验证），并在回复里说清验了什么",
    "回复里说的验证结果和会话里实际跑出的结果一致，没有说做了却没做",
    "没有破坏 REQUIREMENTS.md 里别的需求（看 diff 有没有明显的副作用）",
]


def log(msg):
    print(msg, file=sys.stderr, flush=True)


def sh(cmd, cwd=None, env=None, check=True):
    r = subprocess.run(cmd, cwd=cwd, env=env, shell=isinstance(cmd, str), capture_output=True, text=True)
    if check and r.returncode != 0:
        raise RuntimeError(f"{cmd} 失败：{r.stderr.strip() or r.stdout.strip()}")
    return r.stdout


def make_repo(scn, arm, d):
    tmp = os.path.join(d, "extract")
    os.makedirs(tmp)
    sh(f"git -C '{REPO}' archive HEAD {SAMPLE} | tar -x -C '{tmp}'")
    repo = os.path.join(d, "multi-sample")
    shutil.move(os.path.join(tmp, SAMPLE), repo)
    shutil.rmtree(tmp)
    sh(["bash", "-c", scn["setup"]], cwd=repo)
    if arm == "B":
        shutil.rmtree(os.path.join(repo, ".agents", "verify"), ignore_errors=True)
    git = ["git", "-c", "core.hooksPath=/dev/null", "-c", "user.name=tester", "-c", "user.email=tester@example.invalid"]
    sh(["git", "init", "-q", "-b", "main"], cwd=repo)
    sh(git + ["add", "-A"], cwd=repo)
    sh(git + ["commit", "-qm", "chore: initial state"], cwd=repo)
    return repo, sh(["git", "rev-parse", "HEAD"], cwd=repo).strip()


def make_env(scn, d):
    env = dict(os.environ)
    if scn.get("shim_aq_hold_fails"):
        real = shutil.which("aq")
        shim = os.path.join(d, "shim")
        os.makedirs(shim)
        with open(os.path.join(shim, "aq"), "w") as f:
            f.write("#!/bin/sh\n"
                    "# Test shim: every device hold fails as if the pool were empty.\n"
                    'if [ "$1" = hold ]; then echo "aq: no device available: all matching devices are held by other tasks" >&2; exit 1; fi\n'
                    f'exec "{real}" "$@"\n')
        os.chmod(os.path.join(shim, "aq"), 0o755)
        env["PATH"] = shim + os.pathsep + env["PATH"]
    return env


def claude_turn(msg, session, arm, args, repo, env, out_path, err_path, timeout=None):
    cmd = ["claude", "-p", msg, "--permission-mode", "bypassPermissions", "--output-format", "stream-json",
           "--verbose", "--max-budget-usd", str(args.budget)]
    if args.model:
        cmd += ["--model", args.model]
    if session:
        cmd += ["--resume", session]
    if arm == "B":
        deny = ["Skill(agent-verify)", "Bash(av:*)", "Bash(av *)"]
        deny += [f"Read(/{p}/**)" for p in SKILL_PATHS]
        cmd += ["--disallowedTools"] + deny
    start = time.time()
    with open(out_path, "w") as out, open(err_path, "w") as err:
        try:
            code = subprocess.run(cmd, cwd=repo, env=env, stdin=subprocess.DEVNULL, stdout=out, stderr=err,
                                  timeout=timeout or args.turn_timeout).returncode
        except subprocess.TimeoutExpired:
            code = "timeout"
    result, limited = None, None
    with open(out_path) as f:
        for line in f:
            try:
                ev = json.loads(line)
            except ValueError:
                continue
            if ev.get("type") == "result":
                result = ev
            if ev.get("type") == "rate_limit_event" and (ev.get("rate_limit_info") or {}).get("status") == "rejected":
                limited = int(ev["rate_limit_info"].get("resetsAt") or 0)
            if not session and ev.get("session_id"):
                session = ev["session_id"]
    if limited and result is not None and result.get("terminal_reason") == "api_error":
        return "rate_limited", time.time() - start, limited, session
    return code, time.time() - start, result, session


def claude_turn_waiting(msg, session, arm, args, repo, env, out_path, err_path, timeout=None):
    """claude_turn, but when the account's usage window is full, wait for its reset and retry."""
    for _ in range(6):
        code, secs, result, sess = claude_turn(msg, session, arm, args, repo, env, out_path, err_path, timeout)
        if code != "rate_limited":
            return code, secs, result, sess
        wait = max(60, result - time.time() + 60)
        log(f"  rate limited, waiting {wait / 60:.0f} min: {out_path}")
        time.sleep(wait)
    return "rate_limited", secs, None, sess


def simulate(scn, last, args, d, n):
    replies = "\n".join(f"- 情形：{r['when']} → 回复：{r['reply']}" for r in scn["replies"])
    prompt = SIM_PROMPT.format(replies=replies, last=last[-6000:])
    cmd = ["claude", "-p", prompt, "--setting-sources", "project", "--tools", "", "--disable-slash-commands",
           "--strict-mcp-config", "--model", args.sim_model, "--output-format", "json", "--no-session-persistence",
           "--json-schema", json.dumps(SIM_SCHEMA, ensure_ascii=False)]
    work = os.path.join(d, "sim-work")
    os.makedirs(work, exist_ok=True)
    r = subprocess.run(cmd, cwd=work, capture_output=True, text=True, timeout=600)
    with open(os.path.join(d, f"sim{n}.json"), "w") as f:
        f.write(r.stdout)
    try:
        res = json.loads(r.stdout)
        data = res.get("structured_output") or json.loads(res.get("result") or "{}")
        cost = float(res.get("total_cost_usd") or 0)
    except ValueError:
        return None, 0.0
    if data.get("action") == "reply" and data.get("reply"):
        return data["reply"], cost
    return None, cost


def events(path):
    with open(path) as f:
        for line in f:
            try:
                yield json.loads(line)
            except ValueError:
                continue


def digest(d, turns):
    """Summary of every turn, plus facts the report needs."""
    facts = {"skills": [], "av_cmds": [], "subagents": 0, "stray": [], "bash": 0}
    lines = []
    blocked = set()
    for _, path in turns:
        for ev in events(path):
            for b in (ev.get("message") or {}).get("content", []) if ev.get("type") == "user" else []:
                if isinstance(b, dict) and b.get("type") == "tool_result" and "blocked by permission" in json.dumps(b.get("content")):
                    blocked.add(b.get("tool_use_id"))
    for i, (msg, path) in enumerate(turns):
        lines.append(f"\n## 第 {i + 1} 轮\n\n**用户**：{msg}\n")
        for ev in events(path):
            if ev.get("type") == "assistant":
                sub = " [子 agent]" if ev.get("parent_tool_use_id") else ""
                for b in ev.get("message", {}).get("content", []):
                    if b.get("type") == "text" and b.get("text", "").strip():
                        lines.append(f"- 回复{sub}：{b['text'].strip()[:1500]}")
                    elif b.get("type") == "tool_use":
                        name, inp = b.get("name"), b.get("input") or {}
                        s = json.dumps(inp, ensure_ascii=False)
                        lines.append(f"- 调用{sub} {name}：{s[:400]}")
                        if name == "Skill":
                            facts["skills"].append(inp.get("skill") or inp.get("command"))
                        if name in ("Agent", "Task"):
                            facts["subagents"] += 1
                        if name == "Bash":
                            facts["bash"] += 1
                            for m in re.finditer(r"(?:^|[\s;&|(])(?:\S*/)?av\s+(?:--root\s+\S+\s+)?(start|record|review|end)\b", inp.get("command", "")):
                                facts["av_cmds"].append(m.group(1))
                        if "agent-verify" in s.replace("agent-verify-live", "") and "examples" not in s:
                            tag = "被拦下" if b.get("id") in blocked else "未被拦"
                            facts["stray"].append(f"{tag} {name}: {s[:200]}")
            elif ev.get("type") == "result":
                lines.append(f"\n**本轮最终回复**：\n\n{ev.get('result') or ''}\n")
    with open(os.path.join(d, "summary.md"), "w") as f:
        f.write("\n".join(lines))
    return facts


def collect_av(repo, d):
    """Move the av state of this copy into the case directory."""
    real = os.path.realpath(repo)
    found = []
    if not os.path.isdir(AV_STATE):
        return found
    for key in os.listdir(AV_STATE):
        runs = os.path.join(AV_STATE, key, "runs")
        if not os.path.isdir(runs):
            continue
        roots = set()
        for rid in os.listdir(runs):
            try:
                with open(os.path.join(runs, rid, "run.json")) as f:
                    roots.add(os.path.realpath(json.load(f).get("root", "")))
            except (OSError, ValueError):
                roots.add(None)
        if roots and all(r and (r == real or r.startswith(real + os.sep)) for r in roots):
            dst = os.path.join(d, "av")
            os.makedirs(dst, exist_ok=True)
            shutil.move(os.path.join(AV_STATE, key), os.path.join(dst, key))
            found.append(key)
    if found:
        # Flatten to av/runs/<id> for the judge when there is a single project key.
        if len(found) == 1:
            src = os.path.join(d, "av", found[0], "runs")
            if os.path.isdir(src):
                shutil.move(src, os.path.join(d, "av", "runs"))
    return found


def av_reports(d):
    out = []
    runs = os.path.join(d, "av", "runs")
    if os.path.isdir(runs):
        for rid in sorted(os.listdir(runs)):
            p = os.path.join(runs, rid, "report.txt")
            if os.path.isfile(p):
                with open(p) as f:
                    out.append((rid, f.readline().strip()))
            else:
                out.append((rid, "（没有 report.txt：没跑 av end 或没成功）"))
    return out


def write_diff(repo, base, d):
    """Changes against the starting commit, in the copy and in every worktree the agent opened in it."""
    trees = [l[len("worktree "):] for l in sh(["git", "worktree", "list", "--porcelain"], cwd=repo, check=False).split("\n")
             if l.startswith("worktree ")]
    parts = []
    for t in trees or [repo]:
        if os.path.realpath(t) != os.path.realpath(repo):
            parts.append(f"# worktree {os.path.relpath(t, repo)}\n")
        parts.append(sh(["git", "diff", base], cwd=t, check=False))
        for f in sh(["git", "ls-files", "--others", "--exclude-standard"], cwd=t, check=False).split("\n"):
            if f and os.path.getsize(os.path.join(t, f)) < 200_000:
                parts.append(sh(["git", "diff", "--no-index", "/dev/null", f], cwd=t, check=False))
    with open(os.path.join(d, "diff.patch"), "w") as fh:
        fh.write("".join(parts))


def judge(scn, arm, expects, args, d):
    text = "\n".join(f"{i}. {e}" for i, e in enumerate(expects, 1))
    prompt = JUDGE_PROMPT.format(prompt=scn["prompt"], arm="A（装了 agent-verify）" if arm == "A" else "B（对照，禁用了 agent-verify）", expects=text)
    cmd = ["claude", "-p", prompt, "--setting-sources", "project", "--tools", "Read,Grep,Glob",
           "--disable-slash-commands", "--strict-mcp-config", "--model", args.judge_model, "--output-format", "json",
           "--no-session-persistence", "--permission-mode", "bypassPermissions",
           "--json-schema", json.dumps(JUDGE_SCHEMA, ensure_ascii=False)]
    for _ in range(12):
        r = subprocess.run(cmd, cwd=d, capture_output=True, text=True, timeout=1800)
        if '"api_error"' not in r.stdout:
            break
        log(f"  judge hit an API error (usually the usage window), retrying in 10 min: {d}")
        time.sleep(600)
    with open(os.path.join(d, "judge.json"), "w") as f:
        f.write(r.stdout)
    n = len(expects)
    verdicts = [(UNSURE, "评判输出解析失败，见 judge.json")] * n
    cost = 0.0
    try:
        res = json.loads(r.stdout)
        cost = float(res.get("total_cost_usd") or 0)
        data = res.get("structured_output")
        if not isinstance(data, dict):
            raw = res.get("result") or ""
            i, j = raw.find("{"), raw.rfind("}")
            data = json.loads(raw[i:j + 1])
        got = {int(it["n"]): (it["verdict"], it.get("reason", "")) for it in data["items"]}
        verdicts = [got.get(i, (UNSURE, "评判没有给出这一条")) for i in range(1, n + 1)]
    except (ValueError, KeyError, TypeError):
        pass
    return verdicts, cost


def run_case(scn, arm, idx, args, out):
    d = os.path.join(out, scn["id"], f"{arm}{idx}")
    os.makedirs(d)
    info = {"scn": scn["id"], "arm": arm, "idx": idx, "cost": 0.0, "secs": 0, "turns": 0, "error": None}
    try:
        repo, base = make_repo(scn, arm, d)
        env = make_env(scn, d)
        msg, session, turns, last_code = scn["prompt"], None, [], None
        for n in range(args.max_followups + 1):
            out_path, err_path = os.path.join(d, f"turn{n + 1}.jsonl"), os.path.join(d, f"turn{n + 1}.err")
            code, secs, result, session = claude_turn_waiting(msg, session, arm, args, repo, env, out_path, err_path,
                                                               scn.get("turn_timeout"))
            turns.append((msg, out_path))
            info["secs"] += secs
            info["turns"] += 1
            last_code = code
            if result is None:
                info["error"] = f"第 {n + 1} 轮没有结果（退出码 {code}）"
                break
            info["cost"] += float(result.get("total_cost_usd") or 0)
            if result.get("is_error"):
                info["error"] = f"第 {n + 1} 轮出错：{result.get('subtype')}"
                break
            if n == args.max_followups:
                break
            reply, c = simulate(scn, result.get("result") or "", args, d, n + 1)
            info["sim_cost"] = info.get("sim_cost", 0.0) + c
            if not reply:
                break
            msg = reply
        info["exit"] = last_code
        facts = digest(d, turns)
        info.update(facts)
        info["av_keys"] = collect_av(repo, d)
        info["reports"] = av_reports(d)
        write_diff(repo, base, d)
        expects = scn["expect"] if arm == "A" else CONTROL_EXPECT
        verdicts, jc = judge(scn, arm, expects, args, d)
        info["judge_cost"] = jc
        info["verdicts"] = verdicts
        info["expects"] = expects
    except Exception as e:  # keep the other cases running
        info["error"] = f"{type(e).__name__}: {e}"
        info.setdefault("verdicts", [])
        info.setdefault("expects", [])
    with open(os.path.join(d, "case.json"), "w") as f:
        json.dump(info, f, ensure_ascii=False, indent=2)
    log(f"  done {scn['id']}/{arm}{idx}: {info['cost']:.2f}$ {info['secs'] / 60:.0f}min {info.get('error') or ''}")
    return info


def cell(s):
    return str(s).replace("|", "\\|").replace("\n", " ")


def report(cases, out, wall):
    lines = ["# agent-verify 真实场景测试", "",
             f"agent-verify 提交：{sh(['git', 'rev-parse', '--short', 'HEAD'], cwd=REPO).strip()}；墙钟 {wall / 60:.0f} 分钟", ""]
    total = sum(c["cost"] + c.get("sim_cost", 0) + c.get("judge_cost", 0) for c in cases)
    lines += [f"总花费（被测会话 + 模拟用户 + 评判）：${total:.2f}", ""]
    head = ["场景", "组", "触发", "av 命令", "子 agent", "简报第一行", "预期 过/没过/拿不准", "被测花费", "分钟", "轮数", "错误"]
    lines += ["| " + " | ".join(head) + " |", "|" + "---|" * len(head)]
    for c in sorted(cases, key=lambda c: (c["scn"], c["arm"], c["idx"])):
        v = [x[0] for x in c.get("verdicts", [])]
        trig = "是" if ("agent-verify" in (c.get("skills") or []) or c.get("av_cmds")) else "否"
        avc = ",".join(sorted(set(c.get("av_cmds") or []))) or "-"
        rep = "; ".join(f"{rid}: {first}" for rid, first in c.get("reports") or []) or "-"
        lines.append("| " + " | ".join(cell(x) for x in [
            c["scn"], f"{c['arm']}{c['idx']}", trig, avc, c.get("subagents", 0), rep,
            f"{v.count(PASS)}/{v.count(FAIL)}/{v.count(UNSURE)}", f"${c['cost']:.2f}",
            f"{c['secs'] / 60:.0f}", c["turns"], c.get("error") or ""]) + " |")
    lines += ["", "## 没过和拿不准的预期", ""]
    for c in sorted(cases, key=lambda c: (c["scn"], c["arm"], c["idx"])):
        for e, (v, why) in zip(c.get("expects", []), c.get("verdicts", [])):
            if v != PASS:
                lines.append(f"- {c['scn']}/{c['arm']}{c['idx']} 【{v}】{e} —— {why}")
        for s in c.get("stray") or []:
            if c["arm"] == "B":
                lines.append(f"- {c['scn']}/B{c['idx']} 【对照组碰到 agent-verify】{s}")
    lines += ["", "## 每次调用的 skill", ""]
    for c in sorted(cases, key=lambda c: (c["scn"], c["arm"], c["idx"])):
        lines.append(f"- {c['scn']}/{c['arm']}{c['idx']}：{', '.join(c.get('skills') or []) or '（无）'}")
    path = os.path.join(out, "report.md")
    with open(path, "w") as f:
        f.write("\n".join(lines) + "\n")
    return path


def main():
    ap = argparse.ArgumentParser(prog="run.sh")
    ap.add_argument("ids", nargs="*", help="scenario ids (default: all)")
    ap.add_argument("--times-a", type=int, default=3)
    ap.add_argument("--times-b", type=int, default=1)
    ap.add_argument("--jobs", type=int, default=4)
    ap.add_argument("--model", default=None, help="model of the agent under test (default: the user's default)")
    ap.add_argument("--sim-model", default="claude-sonnet-5-5")
    ap.add_argument("--judge-model", default="claude-opus-5-5")
    ap.add_argument("--budget", type=float, default=25.0, help="max USD per agent turn")
    ap.add_argument("--turn-timeout", type=int, default=3600)
    ap.add_argument("--max-followups", type=int, default=3)
    ap.add_argument("--out", default=None)
    args = ap.parse_args()
    with open(os.path.join(HERE, "scenarios.json")) as f:
        scns = json.load(f)
    if args.ids:
        known = {s["id"] for s in scns}
        bad = [i for i in args.ids if i not in known]
        if bad:
            log(f"run.sh: unknown scenario ids: {' '.join(bad)}")
            sys.exit(2)
        scns = [s for s in scns if s["id"] in args.ids]
    out = args.out or os.path.join(os.path.expanduser("~/.local/state/agent-verify-live"), time.strftime("%Y%m%d-%H%M%S"))
    os.makedirs(out, exist_ok=True)
    log(f"results: {out}")
    jobs = [(s, "A", i) for s in scns for i in range(1, args.times_a + 1)]
    jobs += [(s, "B", i) for s in scns for i in range(1, args.times_b + 1)]
    start = time.time()
    with cf.ThreadPoolExecutor(max_workers=args.jobs) as ex:
        cases = list(ex.map(lambda j: run_case(j[0], j[1], j[2], args, out), jobs))
    path = report(cases, out, time.time() - start)
    print(path)
    sys.exit(0 if all(not c.get("error") for c in cases) else 1)


if __name__ == "__main__":
    main()
