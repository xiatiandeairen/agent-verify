#!/bin/sh
# Constraints regress/sample-prove and regress/sample-accept: run exactly one test of
# cli/tests/sample.rs (av end to end on examples/multi-sample) and check it really ran.
#   sh .agents/verify/checks/regress-sample.sh <约束名> <测试名>
#   sample-prove  -> multi_sample_proves
#   sample-accept -> multi_sample_accepts
# Exit 0 pass: the one test ran and passed.
# Exit 1 block: the test failed, or it did not run exactly once (renamed, filtered out,
#   #[ignore]d); first line "<约束名>: ...", then the test output, whose panic message
#   names the multi-sample constraint and sample av got wrong.
# Exit 2 error: bad arguments, node or ast-grep missing (the test needs both), cargo did not
#   build or produced no result line.
set -u
LC_ALL=C
export LC_ALL
[ $# -eq 2 ] || { echo "usage: regress-sample.sh <约束名> <测试名>" >&2; exit 2; }
name=$1 test=$2
for tool in cargo node ast-grep; do
  command -v "$tool" >/dev/null 2>&1 || { echo "$name: PATH 里没有 $tool" >&2; exit 2; }
done
cd cli || exit 2

out=$(cargo test --offline --locked --test sample -- --exact "$test" 2>&1); code=$?
# passed failed ignored, summed over every "test result:" line; -1 when there is none.
set -- $(printf '%s\n' "$out" | awk '/^test result:/ { n++; for (i = 1; i < NF; i++) {
  if ($(i+1) ~ /^passed/) p += $i; if ($(i+1) ~ /^failed/) f += $i
  if ($(i+1) ~ /^ignored/) g += $i } } END { print n ? p+0 : -1, f+0, g+0 }')
if [ "$1" -lt 0 ]; then
  echo "$name: cargo test 没有结果行（编译失败或没跑起来），退出码 $code" >&2
  printf '%s\n' "$out" | tail -30 >&2
  exit 2
fi
if [ "$2" -gt 0 ] || [ "$1" -ne 1 ] || [ "$3" -gt 0 ]; then
  echo "$name: $test 应恰好执行 1 个并通过，实际 passed=$1 failed=$2 ignored=$3"
  printf '%s\n' "$out"
  exit 1
fi
[ "$code" -ne 0 ] && { printf '%s\n' "$out" | tail -30 >&2; exit 2; }
echo "$name: ok"
exit 0
