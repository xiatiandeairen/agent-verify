#!/bin/sh
# 不用 Gradle，直接用 Android SDK 的工具编出可安装的 debug APK：android/build/multitodo.apk
set -eu
cd "$(dirname "$0")/../android"
SDK=${ANDROID_HOME:-$HOME/Library/Android/sdk}
BT=$(ls -d "$SDK"/build-tools/* | sort -V | tail -1)
JAR=$(ls -d "$SDK"/platforms/android-* | sort -V | grep -v '\.' | tail -1)/android.jar
rm -rf build && mkdir -p build/gen build/classes build/dex
"$BT/aapt2" compile --dir res -o build/res.zip
"$BT/aapt2" link -I "$JAR" --manifest AndroidManifest.xml -o build/base.apk --java build/gen build/res.zip
javac --release 11 -classpath "$JAR" -d build/classes $(find src build/gen -name '*.java')
"$BT/d8" --lib "$JAR" --min-api 26 --output build/dex $(find build/classes -name '*.class')
cp build/base.apk build/unsigned.apk
(cd build/dex && zip -q ../unsigned.apk classes.dex)
"$BT/zipalign" -f 4 build/unsigned.apk build/aligned.apk
KS=build/debug.keystore
keytool -genkeypair -keystore "$KS" -storepass android -keypass android -alias debug \
  -dname "CN=debug" -keyalg RSA -validity 3650 >/dev/null 2>&1
"$BT/apksigner" sign --ks "$KS" --ks-pass pass:android --out build/multitodo.apk build/aligned.apk
echo "$PWD/build/multitodo.apk"
