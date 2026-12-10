#!/bin/sh
# Build the macOS app (own derived data, so it can run next to the iOS scripts). Prints the .app path on the last line.
set -eu
cd "$(dirname "$0")/../apple"
sh ../scripts/generate-apple.sh
xcodebuild build -workspace MultiTodo.xcworkspace -scheme MultiTodo-macOS \
  -destination 'platform=macOS,arch=arm64' -derivedDataPath build/macos -quiet
echo "$PWD/build/macos/Build/Products/Debug/MultiTodo.app"
