# 模板库：很多项目都要守的要求，现成的约束

## 有哪些

| 模板 | 守什么 | 适合什么项目 | 怎么判 |
|---|---|---|---|
| [module-deps](module-deps/README.md) | 模块之间谁依赖谁，和写下的表一致 | 分了模块，方向反了会出事：Tuist、Cargo、SwiftPM、Gradle（Java、Kotlin）、TypeScript | 机器 |
| [module-duty](module-duty/README.md) | 每个模块只做自己负责的事 | 写下过模块负责什么、不负责什么 | 机器加语义 |
| [interface](interface/README.md) | 对外接口的结构和含义变了，都看得见 | 有别人在用的命令行、库或接口 | 机器加语义 |
| [state-enum](state-enum/README.md) | 新增和修改的状态定义清楚 | 有状态流转，或把别处的状态显示给用户 | 语义 |
| [no-leak](no-leak/README.md) | 密码、正文、文件名这类敏感内容，不写进日志，也不从别的出口流出去 | 会写日志、处理用户内容的 App；机器检查支持 Swift、Objective-C，别的语言只能用语义部分，或自己换读源码的那一段 | 机器加语义 |
| [skill-cli](skill-cli/README.md) | skill 里写的用法照着做得通 | 同时交付 skill 和命令行工具 | 语义 |

## 怎么用

照[把模板搬进项目](adopt.md)做：先看用不用得上，再换成项目自己的内容，最后证明真的拦得住。

## 语义部分

- 样例和盲判照 [spec-review](../references/means/spec-review.md)，模板不代替这一步。模板里的例子只有一句话，落成样例时换成这个项目的情形，配一小段代码；盲判判错了，改要求的写法，不改样例。
- 交付时由没参与改动的 agent 逐处给结论，每处说得出违反哪一句。
- 几条语义约束由同一个 agent 一次判完，不各开一个。
- 判完再看一遍有没有漏：改动里每个新增的操作、状态、对外的东西，都落在某一处结论里。
- 拿不准的列给用户，不替他定。
