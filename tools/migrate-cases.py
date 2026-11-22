#!/usr/bin/env python3
"""Migrate an old agent-verify cases.md into a constraint dataset.

usage: migrate-cases.py <cases.md> <project root> <env.md out>

- Each case row becomes constraints/<domain>/<CASE-ID>.yaml (the old id is kept as the
  short name, so tests that mention it are still found).
- A section that starts with "需求：" becomes an intent; its rows list it as a parent.
- The "环境" section (and anything before the first case section) goes to env.md.
- Nothing is reviewed here: run `av review` afterwards.
"""
import os
import re
import sys
from datetime import date

LAYERS = [("单元", "unit"), ("集成", "integration"), ("界面", "e2e"), ("不测", "manual")]
ENDS = ["iOS", "Android", "macOS", "网页", "Web", "Apple"]


def yq(s: str) -> str:
    """A YAML double-quoted scalar."""
    return '"' + s.replace("\\", "\\\\").replace('"', '\\"') + '"'


def cells(line: str):
    parts = [p.strip() for p in line.strip().strip("|").split("|")]
    return parts


def guards_of(text: str):
    guards, notes = [], []
    for tok in re.split(r"[；;+＋]", text):
        tok = tok.strip()
        if not tok:
            continue
        means = next((m for k, m in LAYERS if k in tok), None)
        end = next((e for e in ENDS if tok.startswith(e)), None)
        if means is None:
            notes.append(tok)
            continue
        g = {"stage": "accept", "means": means}
        if end and means == "e2e":
            g["ends"] = [end]
        if g not in guards:
            guards.append(g)
        extra = re.sub(r"^(%s)\s*" % "|".join(ENDS), "", tok)
        for k, _ in LAYERS:
            extra = extra.replace(k, "", 1) if extra.startswith(k) else extra
        extra = extra.strip(" ：:（）()")
        if extra:
            notes.append(extra)
    if not guards:
        guards.append({"stage": "accept", "means": "manual"})
    return guards, notes


def main():
    src, root, env_out = sys.argv[1], sys.argv[2], sys.argv[3]
    lines = open(src, encoding="utf-8").read().splitlines()
    today = date.today().isoformat()
    base = os.path.join(root, ".agents", "verify")
    env_lines, section, req_intent, in_env = [], None, None, False
    head_done = False
    made = {"intents": 0, "constraints": 0}
    for i, line in enumerate(lines):
        if line.startswith("## "):
            section = line[3:].strip()
            in_env = section.startswith("环境")
            req_intent = None
            head_done = True
            if in_env:
                env_lines.append(line)
            continue
        if not head_done or in_env:
            env_lines.append(line)
            continue
        if line.startswith("需求：") and section:
            first_id = None
            for later in lines[i + 1:]:
                m = re.match(r"\|\s*(CASE-[A-Z0-9]+)-\d+", later)
                if m:
                    first_id = m.group(1)
                    break
                if later.startswith("## "):
                    break
            domain = (first_id or "CASE-REQ").split("-", 1)[1].lower()
            req_intent = f"{domain}/requirement-{i + 1}"
            p = os.path.join(base, "intents", f"{req_intent}.yaml")
            os.makedirs(os.path.dirname(p), exist_ok=True)
            with open(p, "w", encoding="utf-8") as f:
                f.write(f"statement: {yq(section + '：' + line[3:].strip())}\n")
                f.write(f"source: {{ ref: {yq('旧用例表 ' + section)}, date: {today} }}\n")
                f.write("status: active\n")
            made["intents"] += 1
            continue
        m = re.match(r"\|\s*(CASE-([A-Z0-9]+)-\d+)\s*\|", line)
        if not m:
            continue
        c = cells(line)
        if len(c) < 4:
            continue
        cid, domain = m.group(1), m.group(2).lower()
        when, expect, verify = c[1], c[2], c[3]
        guards, notes = guards_of(verify)
        why = f"需求：{section}" if req_intent else f"推断：{section}一节登记的需求行为"
        if notes:
            why += "；验证说明：" + "；".join(notes)
        p = os.path.join(base, "constraints", domain, f"{cid}.yaml")
        os.makedirs(os.path.dirname(p), exist_ok=True)
        with open(p, "w", encoding="utf-8") as f:
            f.write(f"when: {yq(when)}\n")
            f.write(f"expect: {yq(expect)}\n")
            f.write(f"why: {yq(why)}\n")
            f.write(f"source: {{ ref: {yq('旧用例表 ' + cid)}, date: {today} }}\n")
            if req_intent:
                f.write(f"parents: [{{ id: {req_intent} }}]\n")
            f.write("guards:\n")
            for g in guards:
                ends = f", ends: [{', '.join(g['ends'])}]" if "ends" in g else ""
                f.write(f"  - {{ stage: {g['stage']}, means: {g['means']}{ends} }}\n")
            f.write("status: active\n")
        made["constraints"] += 1
    os.makedirs(os.path.dirname(env_out), exist_ok=True)
    if not os.path.exists(env_out):
        with open(env_out, "w", encoding="utf-8") as f:
            f.write("\n".join(env_lines).strip() + "\n")
    print(f"{src}: {made['intents']} intents, {made['constraints']} constraints, env -> {env_out}")


if __name__ == "__main__":
    main()
