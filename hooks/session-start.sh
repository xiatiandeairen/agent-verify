#!/bin/bash
# 插件的 SessionStart hook：本机没装 av 时告诉 agent 怎么装，装了就什么都不说。只读检查，不安装、不联网。
command -v av >/dev/null 2>&1 && exit 0
msg='The agent-verify skill is enabled but the av command is not installed. Before using it, tell the user to install it with: brew install xiatiandeairen/tap/agent-verify'
printf '{"hookSpecificOutput":{"hookEventName":"SessionStart","additionalContext":"%s"}}\n' "$msg"
