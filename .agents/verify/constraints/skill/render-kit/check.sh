#!/bin/sh
# 约束 skill/render-kit：skill 带的 RenderKit.swift 读到实际生效的值、分得开单元格里的文字、点击真的执行动作、
# 报出没点名的变化。它要放进测试目标才能跑，所以跑样例项目里的副本，并先核对副本和它一字不差。
# 退出码：0 过；1 拦（副本不一致，或测试的断言失败、被跳过、没执行）；2 检查出错（编译、模拟器、结果包）。
set -u
NAME=skill/render-kit
KIT=skill/references/render/RenderKit.swift
COPY=examples/multi-sample/apple/RenderTests/RenderKit.swift
for f in "$KIT" "$COPY"; do
  [ -f "$f" ] || { echo "$NAME: 找不到 $f"; exit 1; }
done
cmp -s "$KIT" "$COPY" || { echo "$NAME: 样例项目里的副本和 $KIT 不一致"; echo "$COPY:1 从 $KIT 重新复制"; exit 1; }
exec sh examples/multi-sample/scripts/render-check.sh "$NAME" MultiTodo-iOSRenderTests/RenderKitTests 6
