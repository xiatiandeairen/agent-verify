#!/bin/sh
# Render tests (MultiTodo-iOSRenderTests, built on RenderKit): render the views offline, drive
# them through their accessibility elements, and write PNGs, render trees and interaction records.
#   scripts/render-ios.sh build                                         build for testing, no device
#   scripts/render-ios.sh <simulator udid> <result bundle> <out dir> [test id]
# Without a test id it runs the whole MultiTodo-iOSRenderTests target. The out dir receives the
# render output (RENDERKIT_OUT). Read the counts with:
#   xcrun xcresulttool get test-results summary --path <result bundle>
set -eu
if [ "${1:-}" = build ]; then
  cd "$(dirname "$0")/../apple"
  sh ../scripts/generate-apple.sh >/dev/null
  exec xcodebuild build-for-testing -workspace MultiTodo.xcworkspace -scheme MultiTodo-iOSRenderTests \
    -destination 'generic/platform=iOS Simulator' -derivedDataPath build/dd -quiet
fi
[ $# -ge 3 ] || { echo "usage: $0 build | $0 <simulator udid> <xcresult path> <out dir> [test id]" >&2; exit 2; }
ONLY=${4:-MultiTodo-iOSRenderTests}
case $2 in /*) BUNDLE=$2 ;; *) BUNDLE=$PWD/$2 ;; esac
case $3 in /*) OUT=$3 ;; *) OUT=$PWD/$3 ;; esac
cd "$(dirname "$0")/../apple"
sh ../scripts/generate-apple.sh >/dev/null
rm -rf "$BUNDLE"
mkdir -p "$OUT"
# The test process reads RENDERKIT_OUT; xcodebuild hands TEST_RUNNER_-prefixed variables to it.
TEST_RUNNER_RENDERKIT_OUT=$OUT
export TEST_RUNNER_RENDERKIT_OUT
exec xcodebuild test -workspace MultiTodo.xcworkspace -scheme MultiTodo-iOSRenderTests \
  -destination "platform=iOS Simulator,id=$1" -derivedDataPath build/dd \
  -only-testing:"$ONLY" -resultBundlePath "$BUNDLE"
