#!/bin/sh
# Unit and integration tests for the web end. localStorage is Node's own, backed by a throwaway file.
set -eu
cd "$(dirname "$0")/../web"
DB=$(mktemp -d)/localstorage.db
# One file at a time: the test files share this localStorage.
exec node --localstorage-file="$DB" --test --test-concurrency=1 "$@"
