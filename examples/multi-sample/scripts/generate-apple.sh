#!/bin/sh
# Generate the Apple workspace from apple/Project.swift with Tuist: apple/MultiTodo.xcworkspace.
# The generated project is not checked in; the other Apple scripts run this first.
set -eu
cd "$(dirname "$0")/../apple"
exec tuist generate --no-open
