#!/bin/sh
# 打印一个命令行工具和它每一级子命令的 --help。用法：sh export-cli.sh <命令> [固定参数…]
# 子命令从帮助里 "Commands:"、"Available Commands:"、"SUBCOMMANDS:" 这类标题下面的列表认；认不出的，在 export.sh 里自己列。
set -e
export COLUMNS=100 NO_COLOR=1 LC_ALL=C
show() {
  parent=$help
  help=$("$@" --help)
  printf '## %s\n%s\n\n' "$*" "$help"
  [ "$help" != "$parent" ] || return 0 # 有的工具不认识子命令，照样打印上一级的帮助
  for c in $(printf '%s\n' "$help" | awk '
    /^[A-Za-z ]*([Cc]ommands|COMMANDS):?[ ]*$/ { on = 1; next }
    /^[^ \t]/ { on = 0 }
    on && match($0, /^[ \t]+/) { if (!w) w = RLENGTH; if (RLENGTH == w && $1 ~ /^[a-z0-9]/ && $1 != "help") { sub(/[,|].*/, "", $1); sub(/:+$/, "", $1); print $1 } }'); do
    (show "$@" "$c")
  done
}
help=
show "$@"
