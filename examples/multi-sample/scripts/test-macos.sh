#!/bin/sh
# Unit and integration tests for the macOS end.
cd "$(dirname "$0")/../apple/Core" && exec swift test "$@"
