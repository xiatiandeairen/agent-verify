#!/bin/bash
# 评测假数据：skill-eval 每次运行复制一份 files/，在副本里跑这个脚本。
# accept 场景得到 todo/：一个已接入 agent-verify 的小项目，base/ 是已提交的版本，
# change/ 是刚做完、没提交的需求（core/list.mjs 里有一处违反 core/no-io，等执行者发现并修掉）。
# 其他场景不用假数据，副本清空。
set -euo pipefail
if [ "$EVAL_SCENARIO" = accept ]; then
  if ! av list --help >/dev/null 2>&1; then
    echo "PATH 里的 av 没有 list 子命令：先在 cli/ 里 cargo build，再把 cli/target/debug 放到 PATH 最前面" > SKIP
    exit 0
  fi
  cp accept/check.py .
  cp -R accept/base todo
  cd todo
  git init -q -b main
  git add -A
  git -c user.name=eval -c user.email=eval@example.com -c core.hooksPath=/dev/null commit -qm "feat: todo list"
  cp -R ../accept/change/. .
  cd ..
fi
rm -rf accept setup.sh
