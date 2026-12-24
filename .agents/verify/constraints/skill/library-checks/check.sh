#!/bin/sh
# 约束 skill/library-checks：模板库里的检查判得对。跑 skill/scripts/tests/test_library.py：它把模板复制进临时项目，
# 用真的构建工具跑，逐个改坏。
# 退出码：0 全过；1 有测试判得不对，第一行是原因，之后每行一个测试；2 检查出错（缺工具、测试自己报错、没有测试跑起来）。
NAME=skill/library-checks
TESTS=skill/scripts/tests/test_library.py
[ -f "$TESTS" ] || { echo "$NAME: 找不到 $TESTS"; exit 1; }
for t in tuist cargo swift npx ast-grep; do
  command -v "$t" >/dev/null || { echo "$NAME: 检查出错：没装 $t" >&2; exit 2; }
done
ls "$HOME"/.gradle/wrapper/dists/*/*/*/bin/gradle >/dev/null 2>&1 || command -v gradle >/dev/null || { echo "$NAME: 检查出错：没装 gradle" >&2; exit 2; }
out=$(python3 -I -m unittest discover skill/scripts/tests -p test_library.py 2>&1)
code=$?
ran=$(printf '%s\n' "$out" | sed -n 's/^Ran \([0-9]*\) tests* .*/\1/p')
all=$(grep -c '^ *def test_' "$TESTS")
if [ "$code" = 0 ] && [ "$all" -gt 0 ] && [ "${ran:-0}" = "$all" ]; then echo "$ran 个测试全过"; exit 0; fi
bad=$(printf '%s\n' "$out" | sed -n "s|^FAIL: \(.*\)|$TESTS:1 \1|p" | LC_ALL=C sort)
if [ -z "$bad" ] || printf '%s\n' "$out" | grep -q '^ERROR: '; then
  printf '%s: 检查出错，跑了 %s 个测试\n%s\n' "$NAME" "${ran:-0}" "$(printf '%s\n' "$out" | tail -40)" >&2; exit 2
fi
printf '%s: 模板的检查判得不对\n%s\n\n%s\n' "$NAME" "$bad" "$out"
exit 1
