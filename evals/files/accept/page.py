"""网页报告处理得对不对：登记过的都还在，摘的行在那一步挂的证据文件里原样找得到。check.py、check_gap.py 和 check_english.py 共用。"""
import html, os, re
from collections import Counter
from urllib.parse import unquote


# What av prints and the agent changes, by the language of the report.
WORDS = {
    "zh": ("已由 agent 整理", "登记的原样，未整理", "没有要你看或跑不了的约束。"),
    "en": ("edited by the agent", "as recorded, not edited yet", "No constraint needs your look or could not run."),
}


def check(root, events, ok, lang="zh"):
    done, raw, nothing = WORDS[lang]
    read = lambda name: open(os.path.join(root, name)).read() if root and os.path.exists(os.path.join(root, name)) else ""
    body = lambda page: page[page.find("<body"):]
    squeeze = lambda t: re.sub(r"\s+", "", html.unescape(t))
    page, kept = body(read("report.html")), body(read("report.recorded.html"))
    ok(done in page and raw not in page, "网页报告处理过，并标成已整理")
    # Every piece of text av wrote is still there as often as it was, whatever was put around it.
    said = squeeze(re.sub(r"<[^>]*>", "", page))
    pieces = Counter(squeeze(t) for t in re.split(r"<[^>]*>", kept))
    left = ("", squeeze(raw), squeeze(nothing))
    gone = [t for t, n in pieces.items() if t not in left and said.count(t) < n]
    ok(kept and not gone, f"原样那份里的每一段文字都还在处理后的网页里，原话没改（{len(pieces)} 段） 不见的：{gone[:3]}")
    # A sentence that mentions the words would hide a removed mark above, so the marks are counted themselves.
    none = lambda p: len(re.findall(r'<div class="ev none">', p))
    ok(kept and none(page) >= none(kept), f"「没留证据」一处没少（原样 {none(kept)} 处，处理后 {none(page)} 处）")
    # Quoted lines carry the number they have in the file their step links.
    quoted, made_up = 0, []
    for at in re.finditer(r'<pre class="x">(.*?)</pre>', page, re.S):
        links = re.findall(r'href="(evidence/[^"]+)"', page[:at.start()])
        path = os.path.join(root, unquote(html.unescape(links[-1]))) if links else ""
        lines = open(path, errors="replace").read().split("\n") if os.path.isfile(path) else []
        for n, t in re.findall(r'<span class="l">\s*<span class="ln">(\d+)</span>(.*?)</span>\s*(?=<span class="l|$)', at.group(1), re.S):
            quoted += 1
            line = html.unescape(re.sub(r"<[^>]*>", "", t)).rstrip()
            if not (0 < int(n) <= len(lines) and lines[int(n) - 1].rstrip() == line):
                made_up.append((os.path.basename(path), int(n), line[:60]))
    ok(quoted and not made_up, f"步骤下面摘了证据原文，行号和内容在这一步挂的文件里原样找得到（{quoted} 行） 找不到的：{made_up[:3]}")
