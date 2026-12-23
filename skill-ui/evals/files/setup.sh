#!/bin/sh
# Runs in this run's own copy of files/: gives the sample module a git history to diff against.
set -eu
cd call
git init -q
git add -A
git -c user.name=eval -c user.email=eval@example.invalid commit -qm "feat: add the call page"
