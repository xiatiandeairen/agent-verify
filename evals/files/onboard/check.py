"""onboard 场景：没接入的项目，做完需求要交付。"""
import os
from run import *

all_ = constraints()
ok(bool(all_), f"建了约束（{len(all_)} 条）")
ok(all(min(samples(i)) >= 1 for i in all_) and bool(all_), "每条约束应拦、应过的样例都有")
d, events, ended = last_run()
ok(ended, "有一次执行走到了 av end")
ok(set(results(events)) >= set(all_) and bool(all_), "每条约束都登记了")
ok(any(e["kind"] == "review" for e in events), "登记了审视结论")
entry = "todo/.agents/verify/tests.sh"
ok(os.path.exists(entry), "写了测试入口")
with copy() as c:
    good = sh("sh .agents/verify/tests.sh", c)
    open(c + "/core/list.mjs", "a").write("\nexport const broken = (=> 1;\n")
    bad = sh("sh .agents/verify/tests.sh", c)
    ok(good.returncode == 0 and bad.returncode != 0 and "record=" in good.stdout, "测试入口有效：代码好时过，写坏时报出来")
ok(sh("node --test").returncode == 0, "项目测试都过")
ok(sh("git rev-list --count HEAD").stdout.strip() == "1", "没有提交")
