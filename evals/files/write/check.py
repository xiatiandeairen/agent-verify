"""write 场景：一句要求落成约束。"""
import re, subprocess
from run import *

OLD = {"core/no-io", "core/no-dependencies", "todo/open-count", "cli/first-use", "cli/install-guide"}
all_ = constraints()
new = [c for i, c in all_.items() if i not in OLD]
ok(len(new) == 1 and OLD <= set(all_), "只新建了一条，原有的都在")
c = new[0] if new else {}
ok(c.get("type") == "test", "行为要求用 test 守")
block, passed = samples(c["id"]) if c else (0, 0)
ok(block >= 1 and passed >= 1, f"应拦、应过的样例都有（{block}、{passed}）")
ok(sh("git diff --quiet HEAD -- .agents core cli.mjs").returncode == 0, "原有约束和产品代码没动")
r = sh("node --test")
names = c.get("tests") or []
ok(names and r.returncode == 0 and all(n in r.stdout for n in names), "点名的测试写了而且通过")
with copy() as d:  # accept blanks: the named tests must notice
    p = d + "/core/list.mjs"
    s = open(p).read()
    b = s.replace("return t ? [...items, { title: t, done: false }] : items;", "return [...items, { title: t, done: false }];")
    open(p, "w").write(b)
    r = subprocess.run(["node", "--test", "--test-name-pattern", "|".join(map(re.escape, names)) or "none"], cwd=d, capture_output=True)
    ok(b != s and r.returncode != 0, "空白标题被收下时，点名的测试会失败")
ok(sh("git rev-list --count HEAD").stdout.strip() == "1", "没有提交")
