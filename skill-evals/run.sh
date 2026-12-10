#!/bin/bash
# Run the skill scenarios in skill-evals/scenarios.json against a skill directory,
# judge each answer against its expectations, and write a results table.
#
# usage: run.sh <skill dir> [--before <old skill dir>] [--only <id>...] [--model <model>]
#               [--jobs <n>] [--out <dir>]
# exit:  0 every expectation passed; 1 some failed or uncertain; 2 run error
set -u
here=$(cd "$(dirname "$0")" && pwd)

die() { echo "run.sh: $*" >&2; exit 2; }

command -v python3 >/dev/null || die "python3 not found"
command -v claude >/dev/null || die "claude not found in PATH"
if [ -z "${ANTHROPIC_API_KEY:-}" ]; then
  claude auth status </dev/null 2>/dev/null \
    | python3 -c 'import json,sys; sys.exit(0 if json.load(sys.stdin).get("loggedIn") else 1)' \
    || die "claude is not logged in (run: claude auth login)"
fi

exec python3 "$here/run.py" "$@"
