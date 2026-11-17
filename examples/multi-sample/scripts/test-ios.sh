#!/bin/sh
# Unit and integration tests for the iOS end, run inside a simulator: scripts/test-ios.sh <simulator udid>
set -eu
[ $# -ge 1 ] || { echo "usage: $0 <simulator udid>" >&2; exit 2; }
cd "$(dirname "$0")/../apple/Core"
exec xcodebuild test -scheme TodoCore -destination "platform=iOS Simulator,id=$1" -derivedDataPath .build/ios
