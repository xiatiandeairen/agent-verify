#!/bin/sh
# Constraint todo/open-count: runs the web unit test of the open count in web/rules.test.mjs.
# Exit 0 pass; 1 block (the test failed, or it did not run: renamed, removed, skipped or
# marked todo); 2 error (node did not run, the run was cancelled, or the name matched more
# than one passing test).
set -u
LC_ALL=C
export LC_ALL
NAME=open-count
TEST='the open count skips done items'

out=$(node --test --test-reporter=tap --test-name-pattern="$TEST" web/rules.test.mjs 2>&1)
count() { printf '%s\n' "$out" | sed -n "s/^# $1 \([0-9][0-9]*\)$/\1/p"; }
pass=$(count pass) fail=$(count fail) skipped=$(count skipped) todo=$(count todo) cancelled=$(count cancelled)
if [ -z "$pass" ] || [ -z "$fail" ]; then
  echo "$NAME: node --test 没跑起来"
  printf '%s\n' "$out" | tail -20
  exit 2
fi
if [ "$fail" != 0 ]; then
  echo "$NAME: 未完成计数的测试没通过"
  printf '%s\n' "$out" | grep -vE '^ *duration_ms|^# duration_ms'
  exit 1
fi
# The test's own result line. When the pattern matches no test, node still reports the file
# itself as one passing test, so the counts alone cannot tell that the test went away.
ran=$(printf '%s\n' "$out" | grep -cE "^ *ok [0-9]+ - .*$TEST\$")
if [ "$ran" = 0 ] || [ "${skipped:-0}" != 0 ] || [ "${todo:-0}" != 0 ]; then
  echo "$NAME: 测试「$TEST」没有执行（被改名、删除、跳过或标成待办）：执行 $ran、跳过 ${skipped:-0}、待办 ${todo:-0}"
  exit 1
fi
if [ "$ran" != 1 ] || [ "${cancelled:-0}" != 0 ]; then
  echo "$NAME: 应恰好执行 1 个测试「$TEST」，实际执行 $ran、取消 ${cancelled:-0}" >&2
  exit 2
fi
echo "$NAME: ok"
