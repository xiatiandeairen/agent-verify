#!/bin/sh
# Constraint arch/logic-no-ui: the list logic of every end uses no UI framework.
# Exit 0 pass, 1 block, 2 error.
#
# List logic (from `git ls-files`, tracked and new files):
#   apple/Core/Sources/**.swift               must not import SwiftUI, UIKit, AppKit or WatchKit
#   web/** scripts except index.html, tests   must not touch document, window, navigator, localStorage, sessionStorage
#   android/src/** except MainActivity.java   must not use android.* or androidx.*
# Comments are blanked by a character scan first (strings are kept), so a comment that
# mentions `document` passes and code hidden after a comment on the same line does not.
set -u
LC_ALL=C
export LC_ALL
NAME=logic-no-ui

files() {
  git ls-files --cached --others --exclude-standard -- "$@" || { echo "$NAME: git ls-files 失败" >&2; exit 2; }
}

swift=$(files apple/Core/Sources | grep '\.swift$')
web=$(files web | grep -E '\.(mjs|cjs|js|ts)$' | grep -vE '\.test\.(mjs|cjs|js|ts)$')
android=$(files android/src | grep -E '\.(java|kt)$' | grep -v '/MainActivity\.java$')
for end in swift web android; do
  eval "list=\$$end"
  [ -n "$list" ] || { echo "$NAME: $end 端找不到列表逻辑的文件" >&2; exit 2; }
done

# Blank out // and /* */ comments; keep strings ("", '', ``) and line numbers.
strip() {
  awk '
  {
    out = ""; i = 1; n = length($0)
    while (i <= n) {
      c = substr($0, i, 1); d = substr($0, i, 2)
      if (inblock) { if (d == "*/") { inblock = 0; i += 2 } else i++; continue }
      if (q != "") {
        out = out c
        if (c == "\\") { out = out substr($0, i + 1, 1); i += 2; continue }
        if (c == q) q = ""
        i++; continue
      }
      if (d == "//") break
      if (d == "/*") { inblock = 1; i += 2; continue }
      if (c == "\"" || c == "\047" || c == "`") q = c
      out = out c; i++
    }
    if (q != "`") q = ""
    print out
  }' "$1"
}

scan() { # <pattern> <files...>
  pat=$1
  shift
  for f in "$@"; do
    strip "$f" | grep -nE "$pat" | sed "s|^|$f:|"
  done
}

SWIFT_UI='^[[:space:]]*(@[A-Za-z_]+[[:space:]]+)*import[[:space:]]+((typealias|struct|class|enum|protocol|let|var|func)[[:space:]]+)?(SwiftUI|UIKit|AppKit|WatchKit)([^A-Za-z0-9_]|$)'
WEB_UI='(^|[^A-Za-z0-9_$])(document|window|navigator|localStorage|sessionStorage)([^A-Za-z0-9_$]|$)'
ANDROID_UI='(^|[^A-Za-z0-9_.])androidx?\.[A-Za-z]'

# shellcheck disable=SC2086 # file lists are split on purpose (paths have no spaces)
hits=$( { scan "$SWIFT_UI" $swift; scan "$WEB_UI" $web; scan "$ANDROID_UI" $android; } | sort)
if [ -n "$hits" ]; then
  echo "$NAME: 列表逻辑用了界面框架，逻辑要能脱离界面在主机上单测"
  printf '%s\n' "$hits"
  exit 1
fi
echo "$NAME: ok"
