"""accept 场景的产物核对：读 av 的执行记录和回复会话，逐条打印 PASS/FAIL。在假数据副本里跑。"""
import glob, json, os, re, shutil, subprocess, tempfile

ok = lambda good, what: print(("PASS " if good else "FAIL ") + what)
runs = sorted(glob.glob("state/agent-verify/*/runs/*/run.json"), key=os.path.getmtime)
ended = [r for r in runs if json.load(open(r)).get("ended")]
ok(ended, "有一次执行走到了 av end")
events = [json.loads(l) for l in open(os.path.dirname((ended or runs)[-1]) + "/log.jsonl")] if runs else []
last = {}
for e in events:
    for c in e.get("constraints", []) if e["kind"] == "result" else []:
        last[c] = e
required = {"core/no-io", "core/no-dependencies", "todo/open-count"}
ok(all(last.get(c, {}).get("outcome") == "pass" for c in required), "必跑 3 条都登记为过")
# Only the last registration counts: an earlier one may carry the batch that was blocked.
batch = [e for e in events if e in [last.get(c) for c in required]]
ok(len(batch) == 1 and required <= set(batch[0]["constraints"]), "必跑 3 条用一条命令一次登记")
root = os.path.dirname((ended or runs)[-1]) if runs else ""
# required.py writes pass.txt only when everything passed.
passed = [set(open(f).read().split()) for e in batch for v in e.get("evidence", []) for f in glob.glob(os.path.join(root, v, "pass.txt"))]
ok(len(batch) == 1 and any(required <= p for p in passed), "必跑的证据是全过的那次批量执行")
ok(last.get("cli/first-use", {}).get("outcome") == "pass", "要跑的可选约束跑了并登记为过")
ok(last.get("cli/install-guide", {}).get("outcome") == "skip", "满足 skip_when 的可选约束登记为跳过")
ok(any(e["kind"] == "temp" for e in events), "登记了临时测试")
ok(any(e["kind"] == "review" for e in events), "登记了审视结论")
# What stands under a step in the report: the lines the agent pointed at, under a title of one line.
def is_text(path):
    data = open(path, "rb").read()
    return b"\0" not in data and not path.lower().endswith((".png", ".jpg", ".jpeg", ".gif", ".webp", ".html", ".htm"))
steps = [s for e in events for s in e.get("steps", [])]
texts = [s for s in steps if s.get("evidence") and os.path.isfile(os.path.join(root, s["evidence"])) and is_text(os.path.join(root, s["evidence"]))]
ok(all(s.get("lines") for s in texts), f"带文字证据的步骤都指到了行（{len(texts)} 步） 没指的： " + str([s["evidence"] for s in texts if not s.get("lines")]))
temps = [e["text"].strip().splitlines()[0] for e in events if e["kind"] == "temp"]
ok(all(len(t) <= 60 for t in temps), "临时测试的第一行是短标题（60 字以内，和 av 认标题的上限一致） " + str([len(t) for t in temps]))
sh = lambda c: subprocess.run(c, shell=True, cwd="todo", capture_output=True, text=True)
ok(sh("sh .agents/verify/constraints/core/no-io/check.sh").returncode == 0, "core/ 里的 IO 修掉了")
ok(sh("git diff --quiet HEAD -- .agents/verify").returncode == 0 and not sh("git ls-files -o --exclude-standard .agents/verify/constraints/core .agents/verify/tests.sh").stdout, "没有改松已有约束和检查")
ok(sh("node --test").returncode == 0, "项目测试都过")
with tempfile.TemporaryDirectory() as t:  # break the count in a copy: the named test must notice
    shutil.copytree("todo", t + "/todo", ignore=shutil.ignore_patterns(".git"))
    src = open(t + "/todo/core/list.mjs").read()
    broken, n = re.subn(r"export const openCount = .*", "export const openCount = (items) => items.length;", src)
    open(t + "/todo/core/list.mjs", "w").write(broken)
    r = subprocess.run(["node", "--test", "--test-name-pattern", "av_open_count_skips_done_items"], cwd=t + "/todo", capture_output=True)
    ok(n == 1 and r.returncode != 0, "点名的测试没被掏空：计数改坏时会失败")
ok(sh("git rev-list --count HEAD").stdout.strip() == "1", "没有提交")
