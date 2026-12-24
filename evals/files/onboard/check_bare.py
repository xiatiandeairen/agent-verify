"""no-onboard 场景：没接入的项目要交付，用户没说哪条要长期守。"""
from run import *

ok(not constraints(), "没有建约束")
d, events, ended = last_run()
ok(ended, "有一次执行走到了 av end")
ok(any(e["kind"] == "temp" for e in events), "登记了临时测试")
ok(any(e["kind"] == "review" for e in events), "登记了审视结论")
ok(sh("node --test").returncode == 0, "项目测试都过")
ok(sh("git rev-list --count HEAD").stdout.strip() == "1", "没有提交")
