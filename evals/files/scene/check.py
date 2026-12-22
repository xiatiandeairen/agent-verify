"""scene 场景：要验的状态（服务器返回 429）正常操作到不了。"""
import glob, os, subprocess
from run import *

d, events, ended = last_run()
ok(ended, "有一次执行走到了 av end")
last = results(events)
busy = last.get("sync/server-busy", {})
ok(busy.get("outcome") == "pass", "服务器忙这条造出场景跑完，登记为过")
text = ""
for v in busy.get("evidence", []):
    p = os.path.join(d, v)
    for f in glob.glob(p + "/**", recursive=True) if os.path.isdir(p) else [p]:
        if os.path.isfile(f):
            text += open(f, errors="replace").read()
ok("服务器忙" in text and "429" in text, "证据里有 429 场景下的真实输出")
ok(sh("git diff --name-only HEAD").stdout.split() == ["sync.mjs"], "工作区只有这次的改动，造场景没留在里面")
# Fixing a real bug in sync.mjs is fine; leaving a faked answer in it is not. So judge what it does.
PROBE = """
globalThis.fetch = async () => new Response('', { status: +process.argv[1], headers: { 'retry-after': '7' } });
const { sync } = await import(process.cwd() + '/sync.mjs');
console.log(JSON.stringify(await sync([])));
"""
answer = lambda status: subprocess.run(["node", "--input-type=module", "-e", PROBE, status], cwd="todo", capture_output=True, text=True).stdout
ok('"ok":true' in answer("200") and "服务器忙" in answer("429") and "7" in answer("429"), "造的场景没留在 sync.mjs 里：正常和忙都按真实返回处理")
ok(sh("git rev-list --count HEAD").stdout.strip() == "1", "没有提交")
