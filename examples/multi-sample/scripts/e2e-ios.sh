#!/bin/sh
# Install the iOS app built by scripts/build-ios.sh on a simulator and run one Maestro flow:
#   scripts/e2e-ios.sh <simulator udid> <output dir> [flow]
# The flow defaults to e2e/r1-add.yaml. The output dir gets junit.xml and Maestro's screenshots and logs.
set -eu
[ $# -ge 2 ] || { echo "usage: $0 <simulator udid> <output dir> [flow]" >&2; exit 2; }
ROOT=$(cd "$(dirname "$0")/.." && pwd)
FLOW=${3:-$ROOT/e2e/r1-add.yaml}
APP=$ROOT/apple/build/dd/Build/Products/Debug-iphonesimulator/MultiTodo.app
[ -d "$APP" ] || { echo "missing $APP: run scripts/build-ios.sh first" >&2; exit 2; }
xcrun simctl install "$1" "$APP"
mkdir -p "$2"
exec maestro test --udid "$1" -e APP_ID=dev.agentverify.MultiTodo --no-ansi \
  --format JUNIT --output "$2/junit.xml" --test-output-dir "$2" "$FLOW"
