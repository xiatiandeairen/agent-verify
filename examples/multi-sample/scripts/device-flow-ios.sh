#!/bin/sh
# Run iOS UI tests (XCUITest) on a simulator, building the app and the test target first:
#   scripts/device-flow-ios.sh <simulator udid> <result bundle path> [test id]
# Without a test id it runs R7, MultiTodo-iOSUITests/PersistenceUITests/testDoneItemSurvivesRestart.
# Read the counts from the result bundle: xcrun xcresulttool get test-results summary --path <bundle>
set -eu
[ $# -ge 2 ] || { echo "usage: $0 <simulator udid> <xcresult path> [test id]" >&2; exit 2; }
ONLY=${3:-MultiTodo-iOSUITests/PersistenceUITests/testDoneItemSurvivesRestart}
case $2 in /*) BUNDLE=$2 ;; *) BUNDLE=$PWD/$2 ;; esac
cd "$(dirname "$0")/../apple"
sh ../scripts/generate-apple.sh
rm -rf "$BUNDLE"
# Start from an empty list: a reused simulator keeps the data of earlier runs, and a long list
# pushes the rows under test off screen.
xcrun simctl uninstall "$1" dev.agentverify.MultiTodo 2>/dev/null || true
exec xcodebuild test -workspace MultiTodo.xcworkspace -scheme MultiTodo-iOS \
  -destination "platform=iOS Simulator,id=$1" -derivedDataPath build/dd \
  -only-testing:"$ONLY" -resultBundlePath "$BUNDLE"
