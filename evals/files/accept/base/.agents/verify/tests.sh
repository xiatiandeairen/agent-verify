#!/bin/sh
dir=$(mktemp -d)
node --test --test-reporter=junit --test-reporter-destination="$dir/node.xml"
code=$?
echo "record=$dir/node.xml format=junit"
exit $code
