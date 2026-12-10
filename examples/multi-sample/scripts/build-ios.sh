#!/bin/sh
# Build the iOS app for the simulator (no device needed). Prints the .app path on the last line;
# scripts/e2e-ios.sh installs it from there.
set -eu
cd "$(dirname "$0")/../apple"
sh ../scripts/generate-apple.sh
xcodebuild build -workspace MultiTodo.xcworkspace -scheme MultiTodo-iOS \
  -destination 'generic/platform=iOS Simulator' -derivedDataPath build/dd -quiet
echo "$PWD/build/dd/Build/Products/Debug-iphonesimulator/MultiTodo.app"
