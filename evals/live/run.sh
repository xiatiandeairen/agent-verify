#!/bin/sh
# Live scenario tests of agent-verify; see README.md.
exec python3 -I "$(dirname "$0")/run.py" "$@"
