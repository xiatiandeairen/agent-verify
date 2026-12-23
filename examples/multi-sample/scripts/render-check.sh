#!/bin/sh
# Run render tests for a render constraint and judge them by the result bundle:
#   scripts/render-check.sh <constraint name> <test id> <how many tests it holds>
# Builds first without a device (a hold left waiting on a build is reclaimed by aq), borrows one
# simulator from aq, runs the tests through scripts/render-ios.sh and returns the simulator.
#
# Exit 0 pass: exactly that many tests passed, none failed, skipped or expected to fail.
# Exit 1 block: a test failed; or it was skipped, marked as an expected failure, or did not run
#   although the build succeeded (the target test went away).
# Exit 2 error: no simulator, aq or xcodebuild did not finish, the build failed, the result
#   bundle is missing or unreadable, a control could not be driven (RENDER-NOT-DRIVEN: hand it
#   to a device-flow) or nothing changed before the timeout (RENDER-TIMEOUT).
#
# RENDER_OUT (optional) names a directory to keep the PNGs and data in, as evidence; it does not
# change the verdict.
set -u
LC_ALL=C
export LC_ALL
[ $# -eq 3 ] || { echo "usage: $0 <constraint name> <test id> <test count>" >&2; exit 2; }
NAME=$1 TEST=$2 WANT=$3
cd "$(dirname "$0")/.." || exit 2
DEVICE='ios-sim@27.2:iPhone 17 Pro'
HOLD_LIMIT=1800   # seconds to wait for a simulator before giving up (exit 2)
RUN_LIMIT=3600    # seconds to wait for the build and test run

err() { echo "$NAME: $*" >&2; exit 2; }
# Field of a one-line aq JSON object: jget <json> <python expression on d>
jget() { printf '%s\n' "$1" | /usr/bin/python3 -I -c 'import json,sys; d=json.loads(sys.stdin.readline()); print(eval(sys.argv[1]))' "$2" 2>/dev/null; }

command -v aq >/dev/null || err "找不到 aq"
tmp=$(mktemp -d) || err "mktemp 失败"
hold=
ex=
cleanup() {
  [ -n "$ex" ] && aq cancel "$ex" >/dev/null 2>&1   # interrupted: don't leave it running on a returned device
  [ -n "$hold" ] && aq release "$hold" >/dev/null 2>&1
  rm -rf "$tmp"
}
trap cleanup EXIT
trap 'exit 2' HUP INT TERM

# 0. Build for testing, no device.
out=$(aq run --wait 0 -- sh scripts/render-ios.sh build 2>&1 | tail -1)
ex=$(jget "$out" 'd.get("id","")')
[ -n "$ex" ] || err "aq run 没接受：$out"
waited=0
while :; do
  st=$(jget "$out" 'd.get("status","")')
  case $st in queued|running) ;; *) break ;; esac
  [ "$waited" -lt "$RUN_LIMIT" ] || { aq cancel "$ex" >/dev/null 2>&1; err "构建 ${RUN_LIMIT}s 没跑完"; }
  out=$(aq status "$ex" --wait 100 2>&1 | tail -1); waited=$((waited + 100))
done
if [ "$st" != ok ]; then
  log=$(jget "$out" 'd.get("log","")')
  [ -f "$log" ] && grep -E 'error:' "$log" | sort -u | head -20 >&2
  err "构建失败（$st）"
fi

ex=

# 1. Borrow the simulator.
out=$(aq hold "$DEVICE" --wait 100 2>&1 | tail -1)
hold=$(jget "$out" 'd.get("id","")')
[ -n "$hold" ] || err "借模拟器失败：$out"
waited=0
while [ "$(jget "$out" 'd.get("status","")')" = waiting ]; do
  [ "$waited" -lt "$HOLD_LIMIT" ] || err "等了 ${HOLD_LIMIT}s 还没借到模拟器"
  out=$(aq status "$hold" --wait 100 2>&1 | tail -1); waited=$((waited + 100))
done
[ "$(jget "$out" 'd.get("status","")')" = held ] || err "借模拟器失败：$out"
udid=$(jget "$out" 'd["devices"][0]["id"]')
[ -n "$udid" ] || err "借用结果里没有设备 id：$out"

# 2. Run the render tests.
bundle=$tmp/render.xcresult
render_out=${RENDER_OUT:-$tmp/out}
out=$(aq run --wait 0 -- sh scripts/render-ios.sh "$udid" "$bundle" "$render_out" "$TEST" 2>&1 | tail -1)
ex=$(jget "$out" 'd.get("id","")')
[ -n "$ex" ] || err "aq run 没接受：$out"
waited=0
while :; do
  st=$(jget "$out" 'd.get("status","")')
  case $st in queued|running) ;; *) break ;; esac
  [ "$waited" -lt "$RUN_LIMIT" ] || { aq cancel "$ex" >/dev/null 2>&1; err "构建和测试 ${RUN_LIMIT}s 没跑完"; }
  out=$(aq status "$ex" --wait 100 2>&1 | tail -1); waited=$((waited + 100))
done
ex=
log=$(jget "$out" 'd.get("log","")')
case $st in
  ok|failed) ;;  # failed: xcodebuild exited non-zero; the bundle says why
  *) err "aq 执行没正常结束（$st）：$out" ;;
esac

# 3. Judge by the result bundle.
[ -d "$bundle" ] || { [ -f "$log" ] && tail -30 "$log" >&2; err "没有结果包，xcodebuild 没跑起来"; }
summary=$(xcrun xcresulttool get test-results summary --path "$bundle" 2>&1) || { printf '%s\n' "$summary" >&2; err "读不了结果包"; }
counts=$(printf '%s' "$summary" | /usr/bin/python3 -I -c '
import json, sys
d = json.load(sys.stdin)
print(*(int(d[k]) for k in ("passedTests", "failedTests", "skippedTests", "expectedFailures")))
' 2>&1) || { printf '%s\n' "$summary" >&2; err "结果包摘要缺计数字段"; }
set -- $counts
passed=$1 failed=$2 skipped=$3 xfail=$4

failures=$(printf '%s' "$summary" | /usr/bin/python3 -I -c '
import json, sys
for f in sorted(x.get("failureText", "") for x in json.load(sys.stdin).get("testFailures", [])):
    print(f)
')
case "$failures" in
  *RENDER-NOT-DRIVEN*) printf '%s\n' "$failures" >&2; err "离线渲染里点不动，改用 device-flow" ;;
  *RENDER-TIMEOUT*) printf '%s\n' "$failures" >&2; err "点了之后等不到任何状态变化（超时）" ;;
esac
if [ "$failed" -gt 0 ]; then
  echo "$NAME: $failed 个渲染测试的断言失败"
  printf '%s' "$summary" | /usr/bin/python3 -I -c '
import json, sys
for f in sorted(x.get("failureText", "") for x in json.load(sys.stdin).get("testFailures", [])):
    print(f)
'
  exit 1
fi
if [ "$skipped" -gt 0 ] || [ "$xfail" -gt 0 ]; then
  echo "$NAME: 渲染测试被跳过（$skipped）或标成预期失败（$xfail），不算守住"
  exit 1
fi
if [ "$passed" -eq 0 ]; then
  # Nothing ran: a build failure is an error, a build that succeeded without the test is a block.
  builderr=$(xcrun xcresulttool get build-results --path "$bundle" 2>/dev/null | /usr/bin/python3 -I -c '
import json, sys
print(json.load(sys.stdin).get("errorCount", 0))' 2>/dev/null)
  if [ "${builderr:-0}" != 0 ]; then
    [ -f "$log" ] && grep -E 'error:' "$log" | sort -u | head -20 >&2
    err "构建失败（$builderr 个错误），测试没跑"
  fi
  echo "$NAME: 渲染测试一个都没执行（测试被改名、删除或被排除）"
  exit 1
fi
if [ "$passed" -ne "$WANT" ]; then
  err "应恰好执行 $WANT 个测试，实际通过 $passed"
fi
echo "$NAME: ok"
exit 0
