#!/bin/sh
# How this project runs its tests for agent-verify's required.py: run the node tests named av_*,
# write a JUnit record outside the repository and print where it is.
set -u
dir=$(mktemp -d "${TMPDIR:-/tmp}/multi-sample-tests.XXXXXX")
node --test --test-name-pattern='^av_' --test-reporter=junit \
  --test-reporter-destination="$dir/web.xml" web/*.test.mjs
code=$?
echo "record=$dir/web.xml format=junit"
exit $code
