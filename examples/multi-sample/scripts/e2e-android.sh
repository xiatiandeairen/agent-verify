#!/bin/sh
# Install the APK built by scripts/build-android.sh on an emulator and run one Maestro flow:
#   scripts/e2e-android.sh <emulator serial> <output dir> [flow]
# The flow defaults to e2e/r1-add.yaml. The output dir gets junit.xml and Maestro's screenshots and logs.
set -eu
[ $# -ge 2 ] || { echo "usage: $0 <emulator serial> <output dir> [flow]" >&2; exit 2; }
ROOT=$(cd "$(dirname "$0")/.." && pwd)
FLOW=${3:-$ROOT/e2e/r1-add.yaml}
APK=$ROOT/android/build/multitodo.apk
[ -f "$APK" ] || { echo "missing $APK: run scripts/build-android.sh first" >&2; exit 2; }
ADB=${ANDROID_HOME:-$HOME/Library/Android/sdk}/platform-tools/adb
# build-android.sh signs with a fresh debug key every time, so an update install is refused;
# uninstall first (the flow starts from a cleared state anyway).
"$ADB" -s "$1" uninstall dev.agentverify.todo >/dev/null 2>&1 || true
"$ADB" -s "$1" install "$APK"
mkdir -p "$2"
exec maestro test --udid "$1" -e APP_ID=dev.agentverify.todo --no-ansi \
  --format JUNIT --output "$2/junit.xml" --test-output-dir "$2" "$FLOW"
