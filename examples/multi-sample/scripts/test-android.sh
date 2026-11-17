#!/bin/sh
# Unit and integration tests for the Android end. The list logic is plain Java, so the tests run on the
# host JVM with JUnit 4 from the local Maven repository; no Gradle, no emulator.
set -eu
cd "$(dirname "$0")/../android"
M2=${M2_REPO:-$HOME/.m2/repository}
JUNIT=$M2/junit/junit/4.13.2/junit-4.13.2.jar
HAMCREST=$M2/org/hamcrest/hamcrest/2.2/hamcrest-2.2.jar
for jar in "$JUNIT" "$HAMCREST"; do
  [ -f "$jar" ] || { echo "missing $jar: fetch junit:junit:4.13.2 and org.hamcrest:hamcrest:2.2 into your Maven repository" >&2; exit 2; }
done
OUT=build/test-classes
rm -rf "$OUT" && mkdir -p "$OUT"
javac -d "$OUT" -classpath "$JUNIT" src/dev/agentverify/todo/TodoList.java $(find test -name '*.java')
CLASSES=$(cd test && find . -name '*Test.java' | sed 's|^\./||; s|\.java$||; s|/|.|g')
exec java -classpath "$OUT:$JUNIT:$HAMCREST" org.junit.runner.JUnitCore $CLASSES
