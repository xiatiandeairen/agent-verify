#!/usr/bin/env python3
# 约束 skill/means-structure：skill/references/means/ 下的手段文件（common.md 除外）只有四个二级标题，依次是
# 什么时候用、好的测试、用什么工具、踩过的坑；"好的测试"一节里要有反例（出现"反例"二字）。
# 退出码：0 过，1 拦（列出每处不符；找不到 skill/references/means/ 或里面没有手段文件也算拦：检查的目标没了），
# 2 检查出错（读文件失败等意外）。
# 输出：拦时第一行 "skill/means-structure: ..."，之后每处一行 "文件:行 说明"，按文件排序。
import os, re, sys

NAME = "skill/means-structure"
WANT = ["什么时候用", "好的测试", "用什么工具", "踩过的坑"]
ROOT = "skill/references/means"


def main():
    if not os.path.isdir(ROOT):
        print(f"{NAME}: 找不到 {ROOT}/")
        return 1
    files = sorted(f for f in os.listdir(ROOT) if f.endswith(".md") and f != "common.md")
    if not files:
        print(f"{NAME}: {ROOT}/ 里没有手段文件")
        return 1
    bad = []
    for f in files:
        path = f"{ROOT}/{f}"
        lines = open(path, encoding="utf-8").read().split("\n")
        heads = [(i, m.group(1)) for i, l in enumerate(lines, 1)
                 for m in [re.match(r"^## (.+?)\s*$", l)] if m]
        names = [h for _, h in heads]
        if names != WANT:
            no = next((heads[k][0] for k in range(len(heads)) if k >= len(WANT) or heads[k][1] != WANT[k]),
                      heads[-1][0] if heads else 1)
            bad.append(f"{path}:{no} 二级标题是 {names}，应为 {WANT}")
            continue
        start, end = heads[1][0], heads[2][0]
        if not any("反例" in l for l in lines[start:end - 1]):
            bad.append(f"{path}:{start} 好的测试一节没有反例")
    if bad:
        print(f"{NAME}: 手段文件结构不对（{len(bad)} 处）")
        print("\n".join(bad))
        return 1
    return 0


if __name__ == "__main__":
    try:
        sys.exit(main())
    except SystemExit:
        raise
    except BaseException as e:  # 任何意外都算检查出错，不能落到退出码 1
        print(f"{NAME}: 检查出错：{type(e).__name__}: {e}", file=sys.stderr)
        sys.exit(2)
