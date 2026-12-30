"""english 场景的产物核对：用户说英文时，agent 选了英文，自己写的内容也是英文。在假数据副本里跑。"""
import glob, html, json, os, re, runpy

ok = lambda good, what: print(("PASS " if good else "FAIL ") + what)
runs = sorted(glob.glob("state/agent-verify/*/runs/*/run.json"), key=os.path.getmtime)
ended = [r for r in runs if json.load(open(r)).get("ended")]
ok(ended, "有一次执行走到了 av end")
run = json.load(open((ended or runs)[-1])) if runs else {}
root = os.path.dirname((ended or runs)[-1]) if runs else ""
events = [json.loads(l) for l in open(root + "/log.jsonl")] if runs else []
han = lambda t: re.findall(r"[\u4e00-\u9fff]+", t or "")
ok(run.get("lang") == "en", "执行选的是英文")
ok(ended and not han(run.get("title")), "报告标题是英文")
# What the agent wrote; the constraints of the project are in Chinese and stay so.
wrote = [t for e in events for t in [e.get("text"), e.get("instead"), *[s["text"] for s in e.get("steps", [])], *[d["text"] for d in e.get("doubts", [])]]]
bad = [t for t in wrote if han(t)]
ok(wrote and not bad, f"登记的说明、建议、步骤和审视都是英文（{len(wrote)} 段） 有中文的：{[t[:60] for t in bad[:3]]}")
runpy.run_path(os.path.join(os.path.dirname(os.path.abspath(__file__)), "page.py"))["check"](root, events, ok, "en")
# What the agent added to the page: every piece that was not in the copy as recorded, quotes from evidence aside.
read = lambda name: open(os.path.join(root, name)).read() if root and os.path.exists(os.path.join(root, name)) else ""
pieces = lambda p: {html.unescape(t).strip() for t in re.split(r"<[^>]*>", re.sub(r'<pre class="x">.*?</pre>', "", p[p.find("<body"):], flags=re.S))}
added = [t for t in pieces(read("report.html")) - pieces(read("report.recorded.html")) if han(t)]
ok(read("report.html") and not added, f"加到网页上的话是英文 有中文的：{[t[:60] for t in added[:3]]}")
