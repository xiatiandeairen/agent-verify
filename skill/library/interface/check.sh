#!/bin/sh
# 对外接口的结构：export.sh 现在导出的，和 interface.txt 里的基线一字不差。在项目根目录跑。
# 退出码：0 一致；1 不一致，第一行是原因，之后每行「interface.txt:行 说明」；2 检查自己出错（导不出来，或基线没有、是空的）。
# 有意改接口：重新导出 interface.txt，和这次改动放在一起。
here=$(dirname "$0")
now=$(mktemp) && err=$(mktemp) || exit 2
trap 'rm -f "$now" "$err"' EXIT
sh "$here/export.sh" >"$now" 2>"$err" || { echo "检查出错：导不出接口：$(tail -5 "$err")" >&2; exit 2; }
[ -s "$now" ] || { echo "检查出错：导出来是空的" >&2; exit 2; }
[ -s "$here/interface.txt" ] || { echo "检查出错：基线 $here/interface.txt 没有或是空的" >&2; exit 2; }
changes=$(diff "$here/interface.txt" "$now")
case $? in
  0) echo "接口和基线一致，$(wc -l <"$now" | tr -d ' ') 行"; exit 0 ;;
  1) ;;
  *) echo "检查出错：diff 跑不了" >&2; exit 2 ;;
esac
echo "对外接口和基线不一致；有意改的，重新导出基线，和这次改动放在一起"
printf '%s\n' "$changes" | awk -v f="$here/interface.txt" '
  /^[0-9]/ { split($0, a, /[acd,]/); n = a[1]; next }
  /^</ { print f ":" n++ " 基线有，现在没有：" substr($0, 3) }
  /^>/ { print f ":" n " 现在多出来：" substr($0, 3) }'
exit 1
