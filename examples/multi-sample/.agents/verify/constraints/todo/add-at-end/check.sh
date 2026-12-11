#!/bin/bash
# Constraint todo/add-at-end (R1): type a title, tap Add, the item shows up at the end of the list.
# Builds this copy's iOS app and Android APK, then borrows one iOS simulator and one Android emulator
# through aq, and runs this constraint's Maestro flow (add-at-end.yaml next to this script) on both,
# one after the other. The flow asserts only "new item is the last row", not the rest of R1.
# Exit 0 pass (both ends pass), 1 block (an assertion failed on either end),
# 2 error (no devices, build or install failed, no report, a step other than an assertion failed,
# or a test case skipped).
# No retries, no tag filters, the flow is named explicitly; its result comes only from the JUnit report.
set -u
LC_ALL=C
export LC_ALL
# A freshly created simulator can take longer than Maestro's default to start its iOS driver
# ("iOS driver not ready in time"). This only waits longer for the driver; it retries nothing.
MAESTRO_DRIVER_STARTUP_TIMEOUT=180000
export MAESTRO_DRIVER_STARTUP_TIMEOUT
NAME=todo/add-at-end
ROOT=$(pwd)
FLOW=$ROOT/.agents/verify/constraints/todo/add-at-end/flow.yaml
APP=$ROOT/apple/build/dd/Build/Products/Debug-iphonesimulator/MultiTodo.app
APK=$ROOT/android/build/multitodo.apk
ADB=${ANDROID_HOME:-$HOME/Library/Android/sdk}/platform-tools/adb
OUT=$(mktemp -d)
HID=

cleanup() {
  rc=$?
  [ -n "$HID" ] && aq release "$HID" >/dev/null 2>&1
  # Keep the last failed run's reports, logs and screenshots for diagnosis, outside the project.
  if [ $rc -ne 0 ]; then
    rm -rf "${TMPDIR:-/tmp}/av-add-at-end-last"
    cp -R "$OUT" "${TMPDIR:-/tmp}/av-add-at-end-last" 2>/dev/null
  fi
  rm -rf "$OUT"
}
trap cleanup EXIT
fail2() { echo "$NAME: $*"; exit 2; }

[ -f "$FLOW" ] || fail2 "缺少流程文件 $FLOW"

# Build this copy's code on both ends at the same time, before borrowing devices: aq reclaims
# a device left idle while builds wait in its queue. A build failure is an error, never a block.
# Remove the old outputs first so a failed build can never leave an older app to be installed.
rm -rf "$APP" "$APK"
aq run --wait 1500 -- scripts/build-ios.sh >"$OUT/build-ios.json" 2>&1 &
pi=$!
aq run --wait 1500 -- scripts/build-android.sh >"$OUT/build-android.json" 2>&1 &
pa=$!
wait $pi; ri=$?
wait $pa; ra=$?
[ $ri -eq 0 ] && [ -d "$APP" ] || fail2 "iOS 构建失败: $(cat "$OUT/build-ios.json")"
[ $ra -eq 0 ] && [ -f "$APK" ] || fail2 "Android 构建失败: $(cat "$OUT/build-android.json")"

# Borrow both devices as one group; give up after 15 minutes of waiting.
hold=$(aq hold ios-sim android-emu --wait 900 2>&1)
HID=$(printf '%s\n' "$hold" | jq -r 'select(.status=="held") | .id' 2>/dev/null)
IOS=$(printf '%s\n' "$hold" | jq -r 'select(.status=="held") | .devices[] | select(.type=="ios-sim") | .id' 2>/dev/null)
AND=$(printf '%s\n' "$hold" | jq -r 'select(.status=="held") | .devices[] | select(.type=="android-emu") | .id' 2>/dev/null)
if [ -z "$HID" ]; then
  # A hold still waiting has an id too: cancel it through release.
  HID=$(printf '%s\n' "$hold" | jq -r '.id // empty' 2>/dev/null | head -1)
  fail2 "借不到设备: $hold"
fi
[ -n "$IOS" ] && [ -n "$AND" ] || fail2 "借到的设备不全: $hold"

xcrun simctl install "$IOS" "$APP" >"$OUT/install-ios.log" 2>&1 || fail2 "iOS 安装失败: $(cat "$OUT/install-ios.log")"
# build-android.sh signs with a fresh debug key each time, so an update install is refused: uninstall first.
"$ADB" -s "$AND" uninstall dev.agentverify.todo >/dev/null 2>&1
"$ADB" -s "$AND" install "$APK" >"$OUT/install-android.log" 2>&1 || fail2 "Android 安装失败: $(cat "$OUT/install-android.log")"

# run_end <label> <udid> <app id>: prints "<label> <verdict> <detail>", verdict pass, block or error.
run_end() {
  local label=$1 udid=$2 appid=$3 dir=$OUT/$1
  mkdir -p "$dir"
  maestro test --udid "$udid" -e APP_ID="$appid" --no-ansi \
    --format JUNIT --output "$dir/junit.xml" --test-output-dir "$dir" "$FLOW" >"$dir/maestro.log" 2>&1
  python3 -I - "$dir/junit.xml" "$label" <<'PY'
import sys, xml.etree.ElementTree as ET
path, label = sys.argv[1], sys.argv[2]
try:
    cases = list(ET.parse(path).getroot().iter("testcase"))
except Exception as e:
    print(label, "error", "没有生成报告", e); sys.exit()
skipped = sum(c.find("skipped") is not None for c in cases)
if not cases or skipped:
    print(label, "error", f"执行 {len(cases)} 个、跳过 {skipped} 个"); sys.exit()
msgs = []
for c in cases:
    for tag in ("failure", "error"):
        for f in c.findall(tag):
            msgs.append(" ".join(((f.get("message") or "") + " " + (f.text or "")).split()))
if not msgs:
    print(label, "pass", f"{len(cases)} 个用例通过"); sys.exit()
# Only a failed assertion is a block; a launch, tap or input that could not run is an error.
asserts = [m for m in msgs if m.startswith("Assertion is false")]
print(label, "block" if asserts else "error", " | ".join(asserts or msgs)[:600])
PY
}

ios=$(run_end ios "$IOS" dev.agentverify.MultiTodo)
android=$(run_end android "$AND" dev.agentverify.todo)

verdict() { printf '%s\n' "$1" | awk '{print $2}'; }
vi=$(verdict "$ios"); va=$(verdict "$android")
if [ "$vi" = block ] || [ "$va" = block ]; then
  echo "$NAME: 新加的一条没有按预期出现在列表末尾"
  echo "  $ios"
  echo "  $android"
  exit 1
fi
if [ "$vi" != pass ] || [ "$va" != pass ]; then
  echo "$NAME: 检查没跑完"
  echo "  $ios"
  echo "  $android"
  # The cause first (Maestro prints a long stack trace under it), then the end of each log.
  for e in ios android; do
    [ -f "$OUT/$e/maestro.log" ] || continue
    echo "  --- $e maestro.log"
    grep -v '^[[:space:]]*at ' "$OUT/$e/maestro.log" | grep -m 8 -iE 'exception|error|failed|unable|refused|timeout' | sed 's/^/  /'
    tail -5 "$OUT/$e/maestro.log" | sed 's/^/  /'
  done
  exit 2
fi
echo "$NAME: ok"
echo "  $ios"
echo "  $android"
exit 0
