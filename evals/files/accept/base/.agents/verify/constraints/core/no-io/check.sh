#!/bin/sh
# core/no-io：core/ 里引用 Node 的 IO 模块或 process 就拦。退出码：0 过，1 拦，2 检查出错。
[ -d core ] || { echo "core/no-io: core/ 不存在" >&2; exit 2; }
hits=$(grep -rnE "['\"](node:)?(fs|net|http|https|child_process)(/[a-z]+)?['\"]|\bprocess\." core)
case $? in
  0) echo "core/no-io: core/ 里有 IO"; echo "$hits" | LC_ALL=C sort; exit 1 ;;
  1) exit 0 ;;
  *) exit 2 ;;
esac
