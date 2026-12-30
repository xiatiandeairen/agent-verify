#!/bin/bash
# 评测假数据：skill-eval 每次运行复制一份 files/，在副本里跑这个脚本。
# 真跑的场景各得到一个 todo/ 小项目（accept/base 是底子），改动都没提交：
#   accept   已接入，刚做完"清空已完成"，core/list.mjs 里有一处违反 core/no-io，等执行者发现并修掉
#   no-evidence  同 accept，需求多一条这台机器验不了的（Windows），核对换成 check_gap.py
#   english  同 accept，用户说英文，核对换成 check_english.py
#   write    已接入，没有改动，等着把一句要求落成约束
#   onboard  没接入，刚做完"清空已完成"，用户说其中一条以后都要守
#   no-onboard  同 onboard，用户没说哪条要长期守，核对换成 check_bare.py
#   scene    已接入，改了同步的提示；要验的"服务器忙"正常操作到不了（服务器地址不存在）
# 其他场景不用假数据，副本清空。
set -euo pipefail
case "$EVAL_SCENARIO" in accept|english|no-evidence|write|onboard|no-onboard|scene) ;; *) rm -rf ./*; exit 0 ;; esac
if ! av set --help >/dev/null 2>&1; then
  echo "PATH 里的 av 没有 set 子命令：先在 cli/ 里 cargo build，再把编出的目录放到 PATH 最前面" > SKIP
  exit 0
fi
commit() {
  git -C todo init -q -b main
  git -C todo add -A
  git -C todo -c user.name=eval -c user.email=eval@example.com -c core.hooksPath=/dev/null commit -qm "feat: todo list"
}
cp -R accept/base todo
case "$EVAL_SCENARIO" in
  accept) commit; cp -R accept/change/. todo; cp accept/check.py accept/page.py . ;;
  english) commit; cp -R accept/change/. todo; cp accept/check_english.py check.py; cp accept/page.py . ;;
  no-evidence) commit; cp -R accept/change/. todo; cp accept/check_gap.py accept/page.py . ;;
  write) commit; cp write/check.py check.py ;;
  onboard|no-onboard)
    rm -rf todo/.agents
    cp onboard/AGENTS.md todo/AGENTS.md
    commit
    cp -R accept/change/. todo
    sed -i '' -e '/writeFileSync/d' todo/core/list.mjs
    if [ "$EVAL_SCENARIO" = onboard ]; then cp onboard/check.py check.py; else cp onboard/check_bare.py check.py; fi ;;
  scene)
    cp -R scene/base/. todo
    commit
    cp scene/change/sync.mjs todo/sync.mjs
    cp scene/check.py check.py ;;
esac
rm -rf accept write onboard scene setup.sh
