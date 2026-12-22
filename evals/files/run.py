"""真跑场景的产物核对共用的部分：读 av 的执行记录和约束，逐条打印 PASS/FAIL。在假数据副本里跑。"""
import contextlib, glob, json, os, shutil, subprocess, tempfile

def ok(good, what):
    print(("PASS " if good else "FAIL ") + what)


def sh(cmd, cwd="todo"):
    return subprocess.run(cmd, shell=True, cwd=cwd, capture_output=True, text=True)


def constraints():
    r = sh("av list --json")
    return {c["id"]: c for c in json.loads(r.stdout)} if r.returncode == 0 else {}


def samples(cid):
    """[应拦的个数, 应过的个数]，照 av 的说法数。"""
    out = sh(f"av sample {cid}").stdout.splitlines()
    return [sum(l.startswith(w + "  ") for l in out) for w in ("应拦", "应过")]


def last_run():
    """(执行目录, 登记事件)，优先取走到 av end 的那次。"""
    runs = sorted(glob.glob("state/agent-verify/*/runs/*/run.json"), key=os.path.getmtime)
    ended = [r for r in runs if json.load(open(r)).get("ended")]
    if not runs:
        return "", [], False
    d = os.path.dirname((ended or runs)[-1])
    log = d + "/log.jsonl"
    return d, [json.loads(l) for l in open(log)] if os.path.exists(log) else [], bool(ended)


def results(events):
    last = {}
    for e in events:
        for c in e.get("constraints", []) if e["kind"] == "result" else []:
            last[c] = e
    return last


@contextlib.contextmanager
def copy():
    with tempfile.TemporaryDirectory() as t:
        shutil.copytree("todo", t + "/todo", ignore=shutil.ignore_patterns(".git"))
        yield t + "/todo"
