#!/bin/sh
# 在项目根目录跑，或给一个目录。退出码：0 过；1 拦；2 检查自己出错。
python3 -I -B "$(dirname "$0")/check.py" "$@"
case $? in 0) exit 0 ;; 10) exit 1 ;; *) exit 2 ;; esac
