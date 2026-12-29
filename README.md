<div align="center">

# agent-verify

**Constraints your project must keep, each with its own check, verified by your coding agent before every delivery.**

The agent runs every constraint and logs each result with evidence through the `av` CLI.<br>
An independent review signs off, and you get a one-screen report instead of "done, trust me".

[![Release](https://img.shields.io/github/v/release/xiatiandeairen/agent-verify?color=2b7bb9)](https://github.com/xiatiandeairen/agent-verify/releases)
[![Rust](https://img.shields.io/badge/rust-CLI-orange?logo=rust)](cli/)
[![Claude Code skill](https://img.shields.io/badge/Claude%20Code-skill-d97757)](skill/SKILL.md)
[![License](https://img.shields.io/badge/license-MIT%20%2F%20Apache--2.0-blue)](#license)

English · [简体中文](README.zh-CN.md)

[Quick start](#quick-start) · [Usage](#usage) · [How it works](#how-it-works) · [FAQ](#faq)

</div>

<br>

```console
$ av end 1224-01 --title "The web app keeps 1000 todos"
可信｜The web app keeps 1000 todos
等你定 1 件｜没验证 1 处｜10 条约束：过 3、跑不了 1、跳过 6｜证据不全 1 项

等你定 1 件
1. 跑不了：iOS 和 Android 界面上输入标题点 Add：这一条出现在列表末尾…（todo/add-at-end）
   No simulator was borrowed for this demo. Run it on one before merging

没验证 1 处
- 1000 todos on real iOS and Android devices；现在靠：automated tests on the web only

说法和证据 1 项
T1 Web: a list of 1000 todos comes back whole and in order after a reload
   - 1000 read back, in the order they were stored → reload-1000.txt
   - Scrolls smoothly in a phone browser → 没留证据

长期约束 10 条
机器自动判的都过：static 2、test 1
跳过 6 条
- Apple 界面层（apple/Shared/）只负责展示和把用户操作转给…（arch/ui-no-list-rules）：No code changed in this run
- 列表里一条未完成的 milk，在 iOS、macOS、网页…（todo/done-strikethrough）：No code changed in this run
- iOS 端依次添加两条、只点第一条的 Done、重启 App…（todo/done-survives-restart）：No code changed in this run
- iOS 上第一次打开 App（数据已清空）…（todo/first-use）：No code changed in this run
- iOS 列表里 milk、eggs 都未完成，点 milk 那一行的 Done…（ui/row-done-intent）：No code changed in this run
- iOS 列表里 milk 已完成、eggs 和一条长标题未完成，浅色和深色下…（ui/row-done-look）：No code changed in this run

审视：可信
  Constraints and the temporary test cover the run; reran arch/logic-no-ui, same result; "scrolls smoothly" is one sentence with no evidence

网页：file://…/runs/1224-01/report.html
```

<sub>Real `av` output on `examples/multi-sample`. The three cheap checks and the 1000-item reload really ran and passed; "scrolls smoothly" was left without evidence on purpose, to show how that reads; the device constraints were skipped or marked as not runnable; the review was written by hand for this sample. `av` prints its labels in Chinese; the first two lines read "trusted | what was done" and "1 for you to decide | 1 not verified | 10 constraints: 3 passed, 1 could not run, 6 skipped | 1 claim short of evidence"; the sections below are "for you to decide", "not verified", "claims and evidence" (`没留证据` is "no evidence kept"), "constraints" (decided by a machine, skipped) and "review". This is what `av` records; on the page the agent then puts first what is yours to decide and quotes the lines that prove each step.</sub>

## Contents

- [Why agent-verify](#why-agent-verify)
- [Features](#features)
- [Quick start](#quick-start)
- [Install](#install)
- [Usage](#usage)
- [How it works](#how-it-works)
- [What it runs](#what-it-runs)
- [FAQ](#faq)
- [Contributing](#contributing)
- [License](#license)

## Why agent-verify

You hand a feature or a bug to a coding agent and it comes back with "done". Sometimes it is. Sometimes it forgot a decision you made last week, quietly loosened something you had settled, or never ran the test that would have caught it. Written constraints the agent is asked to self-check do not hold up: in a replay experiment it fixed only 2 of 11 cases. agent-verify turns each constraint into a check kept in the repo and makes every run leave a trail you can audit:

| Problem | What agent-verify does |
| --- | --- |
| Constraints live in chat history or a prompt and get forgotten | Each constraint is kept in the repo: the requirement, why it exists, how it is checked, when to skip, update or delete it; `av` reads and writes it, so the agent never has to know the file format |
| A check silently stops catching what it should | Each check is tested against samples it must block and samples it must pass, whenever the constraint is added or changed: small standalone files for `static`; a list of what to break, applied in a scratch copy, for `test`, `render` and `device-flow`; text judged by an agent that does not know the answer for `spec-review`, `e2e` and `human` |
| The agent says "all good" without running anything | `av end` refuses to produce a report until every existing constraint has a recorded result and an independent review is in |
| Skips and constraint edits slip by unnoticed | Every skip needs a reason; constraint additions, edits and deletions are computed from git and shown in the report next to the agent's explanation |
| You have to read the whole session to know whether to trust it | `av` writes the report as recorded: a text version for the terminal and a page in one column, readable in a narrow window. Before handing over, the agent works on the page: what is yours to decide and why the verdict is what it is come first, what nobody verified is sorted by what you have to do about it, and under every step are the lines of the log that prove it. Nothing recorded is dropped; a step without evidence says so |

Boundary: `av` is only a ledger. It runs no checks, judges no results and never calls a model; the agent runs the checks and makes the `spec-review` and `e2e` calls, and a separate review session re-checks them. Where constraints come from, whether a plan is good, and CI scheduling are out of scope.

## Features

- **Constraints travel with the code.** A constraint is a plain directory with the requirement, its own check script and its samples, reviewed in the same PR as the code it guards.
- **Constraints are written by answering questions.** `av set` asks what each type needs and says how to fix a wrong answer; an edit touches only the items you change and leaves every other line as it was.
- **Seven kinds of check.** `static`, `test`, `render`, `device-flow`, `spec-review`, `e2e` and `human`; the skill tells the agent when each fits, what makes a good check and which tools to use ([`skill/references/means/`](skill/references/means/common.md)).
- **Ready-made constraints.** The [template library](skill/library/README.md) covers what many projects need to hold: module dependencies against a written table (Tuist, Cargo, SwiftPM, Gradle, TypeScript), module duties, the public interface, state definitions, sensitive content kept out of logs and other exits (the script reads Swift and Objective-C), and a skill that matches its CLI. The agent suggests the ones that fit; after you agree, it copies them into your project and they are yours to change.
- **See a screen without launching the app.** `render` draws a real page of an iOS project inside its unit tests: a picture, the font and colour each view ended up with, and what a tap changed ([`means/render.md`](skill/references/means/render.md)).
- **Build a screen to match a design.** A second skill, `/agent-verify-ui`, which only you can start: the agent works from the design, looks at the real screen as it goes, and accounts for every difference when it hands over ([`skill-ui/SKILL.md`](skill-ui/SKILL.md)).
- **Small changes stay cheap.** The cheap ones (`static`, `test`) run in a single batch; of the expensive ones, only those the change touches run, and the rest are recorded as skipped with reasons you can read.
- **"Could not reproduce" is not the end.** States you cannot reach by normal use (server errors, expiry, no network) are produced in a scratch copy, and the report says which part was simulated.
- **No "failed" state.** A failing check means fix the code and run again; what reaches the report is pass, skipped, can't run (environment or the check itself is broken) or needs your look.
- **Independent review built in.** A separate read-only session replays the records, evidence and constraint changes, reruns a few cheap checks, and its verdict is required before the run can end.
- **Every claim next to its evidence.** The agent writes what it saw step by step, each with the screenshot or log that shows it. A step without evidence is accepted and shown as such, and an empty file is called empty. `av` puts the pictures under their steps and links every file; which lines of a log prove a step is a judgment, so the agent quotes them into the page afterwards, with their line numbers, and the reviewer checks that the page still says what was recorded. Whether evidence is good enough is up to the reviewer, whose objections appear on the claim itself. The page links the files in `evidence/` next to it, so it is sent together with that folder.

## Quick start

```bash
git clone https://github.com/xiatiandeairen/agent-verify
cd agent-verify
cargo install --path cli                          # puts `av` on your PATH
mkdir -p ~/.claude/skills
ln -s "$PWD/skill" ~/.claude/skills/agent-verify  # gives Claude Code the skill
ln -s "$PWD/skill-ui" ~/.claude/skills/agent-verify-ui  # optional: /agent-verify-ui, for building screens
```

Then, in Claude Code inside your project, state a constraint ("the web list logic must never touch the DOM, make it a constraint") or ask for verification before delivery ("verify before you hand this over"). The first time, the agent onboards the project: it collects what the project promises and writes the build-and-test entry. From then on every delivery is based on the `av end` report.

To see it on a ready-made project first: `cd examples/multi-sample && av start`.

## Install

### Requirements

- A Rust toolchain to build `av`. Your project does not have to use `git`; without it the report has no code version and no constraint changes, and says so
- A coding agent that can read the skill and run shell commands; the skill and its scenario evals target Claude Code
- Whatever tools your own checks call (linters, test runners, simulators). `av` itself needs none of them.

### The `av` command

From a clone:

```bash
cargo install --path cli
```

Or straight from GitHub, without cloning:

```bash
cargo install --git https://github.com/xiatiandeairen/agent-verify
```

To stay on a release instead of the latest commit, run `git checkout v0.1.0` in the clone before installing. `av` and the skills have to come from the same version.

### The skills

```bash
mkdir -p ~/.claude/skills
ln -s "$PWD/skill" ~/.claude/skills/agent-verify
ln -s "$PWD/skill-ui" ~/.claude/skills/agent-verify-ui   # optional
```

The skill (`skill/`) is Markdown plus a few scripts: [`SKILL.md`](skill/SKILL.md), one file per step — onboarding ([`onboard.md`](skill/references/onboard.md)), deciding where each requirement goes ([`decide.md`](skill/references/decide.md)), writing constraints and checks ([`write.md`](skill/references/write.md)), running and recording ([`run.md`](skill/references/run.md)), review and report ([`report.md`](skill/references/report.md)) — one file per kind of check ([`means/`](skill/references/means/common.md)), and the batch script [`scripts/required.py`](skill/scripts/required.py) (Python standard library only), which runs every `static` and `test` constraint in one go; and the [template library](skill/library/README.md), whose checks may need the tools of the project they are copied into (`ast-grep`, the build tool, or `npx`). It does not install `av`. For agents other than Claude Code, point them at `skill/SKILL.md`, for example from your `AGENTS.md`.

`skill-ui/` is one Markdown file for building or changing a screen from a design. It never starts by itself; type `/agent-verify-ui`. It renders pages through agent-verify's `render` when that skill is installed and looks at the running app otherwise.

## Usage

The agent drives these commands; you mostly read the final report.

```bash
av list                                       # every constraint; --json is for the batch script
av projects                                   # every project that ever ran, its latest results; --json is for other programs
av set <constraint> [--type <type>]           # show one, or what a new one must answer; --fill saves from stdin
av sample <constraint> [--block|--pass "<note>"]  # show samples and how to run them, or add one
av remove <constraint>                        # delete a constraint

av start                                      # new run id; one batch command for the required, what to do for each optional one
python3 -I <skill>/scripts/required.py --root . --run <id>   # build, tests and every required constraint in one go
av record <id> <constraint>... --pass|--skip|--look|--error …  # passed, skipped, needs a person, can't run
av record <id> --temp "<what was checked, result>"           # a one-off test that is not a constraint
  … --step "<what was seen>" [evidence path]  # after either of the above, one per step; leave the path out when there is none
av record <id> --gap "<not verified>" "<what stands in for it>"  # something this run did not verify
av record <id> --change <constraint> "<why>"  # this run edited or deleted a constraint
av review <id> <可信|部分可信|不可信> "<notes>"  # the reviewer's verdict: trusted / partly trusted / not trusted; --doubt <item> "<why>" per claim
av end <id> --title "<what was achieved>"     # check completeness, print the report, write the page the agent then works on
```

Every command prints the next step; `av --help` has the full syntax. `av` looks for `.agents/verify/` from the current directory upward; `--root <dir>` points it elsewhere. Recording the same constraint again replaces the earlier result, and the report shows how many times it was recorded.

### A constraint

One directory per constraint, `.agents/verify/constraints/<area>/<name>/`; the path is its id. Read and edit it through `av set` (prompts are in Chinese: requirement, why, tests, update when, then what is not filled in yet):

```console
$ av set todo/open-count
todo/open-count（test）

要求：网页端的未完成计数（web/todo.mjs 的 openCount）：等于未完成的条数，已完成的不算，全部完成时是 0
为什么：REQUIREMENTS.md 的 R6：列表上方的 "N items" 直接显示这个数，用户靠它知道还剩几件事
测试：av_todo_open_count_skips_done_items
该更新：REQUIREMENTS.md 的 R6 改了计数口径

没写的：
该删除（可选）：出现什么改动，说明不用再守它
拦不住的（必答）：哪些违反发现不了，一行一条，每条以「- 」开头；没找到的，写查过哪些改法
…
```

Each type answers different questions; `av set <constraint> --type <type>` lists them:

| | `static` | `test` | `render` | `device-flow` | `spec-review` | `e2e` | `human` |
| --- | --- | --- | --- | --- | --- | --- | --- |
| 要求, 为什么 (requirement, why) | must | must | must | must | must | must | must |
| 检查命令 (check command) | may | — | may | may | — | — | — |
| 测试 (test names) | — | must | — | — | — | — | — |
| 造场景 (how to reach the state) | — | — | must | may | — | may | may |
| 可跳过 (skip when) | — | — | may | may | must | may | may |
| 该更新, 该删除 (update when, delete when) | may | may | may | may | may | may | may |
| 拦不住的 (what the check misses) | must | must | must | must | must | must | must |
| 现存违规 (accepted existing violations) | may | — | — | — | — | — | — |

A constraint saved before "what the check misses" was required still runs as it is; the next `av set` that changes it asks for it.

In a pull request you see `constraint.yaml`; the rows above are, in order, `constraint`, `why`, `command`, `tests`, `setup`, `skip_when`, `update_when`, `remove_when`, `gaps` and `existing`, plus `type`. Without a check command, the constraint's own `check.sh` runs: exit 0 is pass, 1 is block, anything else means the check itself broke. A `render` without a check command has no script: the agent judges it from what was drawn. How the project builds and tests lives in `.agents/verify/tests.sh`, which prints `record=<path> format=<xcresult|junit|cargo-text>`; the batch script reads that record to check the named tests.

#### Migrating from older versions

`av start` and `av list` point out everything that no longer fits; fix it with `av set <constraint> --fill` rather than by hand. If a constraint never said what the check misses (`拦不住的`), add it in the same save or nothing is saved:

- `static` and `test` always run and no longer take `skip_when`: write `可跳过：` with nothing after it to drop it.
- `spec-review`, `e2e` and `human` no longer take `command`: write `检查命令：` with nothing after it.
- An old `test` constraint with a `command`: rename the tests it relies on to `av_…`, list them under `测试`, drop the command and its script, and add a `.agents/verify/tests.sh` (see `examples/multi-sample/.agents/verify/tests.sh`).
- The even older ten types: `lint`, `compile` and `script` become `static` (`av set <constraint> --type static` lists what is still to answer); `unit`, `integration` and `white-box` become `test`.
- `ui-test` is now `device-flow` and the old name is refused: `av set <constraint> --type device-flow` in the same way.
- Old samples still load; new ones are named `<block|pass>.<note>`.

### Output

`av start` splits the constraints into required and optional (a real run on `examples/multi-sample`, optional trimmed to one):

```console
$ av start
执行 1222-01｜代码 a2c7a64 + 未提交改动｜8 条约束
进度，换阶段时原样发给用户，后面接一句正在做什么：
  ✓ 开始 ▸ 必跑 0/3 · 可选 0/5 · 临时测试 · 审视 · 交付

必跑 3 条：static 2、test 1（名单共 1 个测试）
  一次跑完：python3 -I <skill>/scripts/required.py --root '…/examples/multi-sample' --run 1222-01（<skill> 换成 agent-verify skill 的目录）

可选 5 条：每条都要登记，不能不管。先对照这次改动看：
  …

arch/ui-no-list-rules（spec-review）
  要求：Apple 界面层（apple/Shared/）只负责展示和把用户操作转给 TodoStore：…
  为什么：列表规则四端各写一份，靠 Core 的单元测试保证一致；界面层另写一份就绕开了这些测试，四端会悄悄分叉
  可跳过：这次改动没碰 apple/Shared/
  该更新：列表规则不再由 TodoStore 提供，或界面层换了位置
  照做：拿要求逐句对照这次的 diff，判每句有没有被违反；证据是逐句的判断和依据
  登记：av record 1222-01 arch/ui-no-list-rules <四选一>
  …
```

The first line is "run 1222-01 | code a2c7a64 + uncommitted changes | 8 constraints"; the next two are the progress line the agent passes on to you as it is; each optional constraint shows its requirement, why, when to skip or update it, what to do and how to record it. Ending too early is refused:

```console
$ av end 1222-01
还有 8 条约束没登记结果，没有结束：
  apple/core-no-force-unwrap
  arch/logic-no-ui
  …
做完一条登记一条；每条的内容看 av set <约束>，登记写法看 av record --help
```

("8 constraints have no recorded result; not ended.") The finished report is the sample at the top of this page.

### Exit codes

| Command | Code | Meaning | Next step |
| --- | --- | --- | --- |
| `start` | 0 | Run started | Run the batch command for the required, then go through the optional one by one |
| `start` | 3 | A constraint file is malformed (all problems listed); nothing created | Fix the constraint files, then `start` again |
| `list`, `set`, `sample`, `remove` | 0 | Listed, saved or deleted | Follow the next step in the output |
| `list`, `set`, `sample`, `remove` | 3 | Malformed file or answer; nothing changed | Fix what the output names and try again |
| `record`, `review` | 0 | Recorded | Continue |
| `record`, `review` | 3 | Rejected, nothing recorded (unknown or ended run, empty reason, `--look` without `--advice`, unknown constraint, missing evidence path, …) | Fix the arguments and record again |
| `end` | 0 | Ended; nothing needs your look and nothing failed to run | Deliver to the user based on the report |
| `end` | 2 | Ended; some constraints need your look or could not run | Deliver to the user based on the report; they decide the listed items |
| `end` | 3 | Not ended: a constraint is unrecorded, the review is missing, or a constraint file is malformed | Record what is missing or add the review, then `end` again |

## How it works

```mermaid
flowchart LR
    R[".agents/verify/<br/>one directory per constraint"] --> S["av start<br/>run id + required and optional"]
    S --> B["required static, test:<br/>required.py runs them all once,<br/>fix and rerun the whole batch"]
    S --> E{"each optional:<br/>delete? → update? → skip?"}
    B --> REC["av record<br/>result + evidence"]
    E -- applies --> X["agent runs the check,<br/>fixes code until it passes"]
    E -- skip --> K["record skip + reason"]
    X --> REC
    K --> REC
    REC --> V["independent review session<br/>av review"]
    V --> END["av end"]
    END -- "3: something missing" --> REC
    END -- "0 / 2" --> U["report to the user"]
```

- Constraints live in the project repo and are the single source of truth. Run records live outside it, under `~/.local/state/agent-verify/<project>/runs/<id>/` (or `$XDG_STATE_HOME`): `run.json`, an append-only `log.jsonl`, `evidence/`, `report.txt`, `report.html` and `report.recorded.html` (the page as `av` wrote it, before the agent worked on it). All worktrees of one repository share the same project directory; without git the project is told apart by its path.
- "Constraint changes" in the report come from git: the diff of `.agents/verify/` against the merge base with the default branch (`origin/HEAD`, falling back to `main` or `master`), uncommitted changes included, with the old and new wording when a requirement changed, and the agent's `--change` note as the reason or "没写" (not given). When that comparison is impossible (no git, no default branch, or a git error), the report says "没法对比" (cannot compare) and why.
- The reviewer is a separate read-only session that answers three questions (are the constraints and temp tests the right ones, was the process sound, do evidence and records match) and reruns the cheapest checks. In a small experiment it caught both planted problems, a fake pass and a loosened check (one try each).

## What it runs

- `av` reads `.agents/verify/`; `av set`, `sample` and `remove` write or delete constraints there; `remove` deletes at once, committed or not. It writes run records to its state directory and, in a git repository, runs read-only `git` commands (`rev-parse`, `status`, `merge-base`, `diff`, `remote get-url`) with your `GIT_*` variables removed. It sends no telemetry and makes no network requests of its own.
- The checks are run by the agent, not by `av`: the project's test entry, each constraint's check command, plus the preparation it describes under 造场景 (builds, borrowing a simulator, changing inputs in a scratch copy). To see exactly what a constraint runs, use `av set <constraint>` and read its check script.

## FAQ

<details>
<summary><b>Does <code>av</code> run my checks or decide whether they passed?</b></summary>

No. It records what the agent reports, refuses to end while something is missing, and prints the report. Trust comes from complete records, evidence, visible constraint changes and the independent review, not from `av` judging anything.
</details>

<details>
<summary><b>What stops the agent from recording a fake "pass"?</b></summary>

`av` cannot. The review session checks that each pass has matching evidence and reruns a few cheap checks itself. A well-forged log may still get past it.
</details>

<details>
<summary><b>Why is there no "failed" result?</b></summary>

A failing check means the agent fixes the code and runs it again. If it keeps failing with no new idea, or the agent thinks the constraint is wrong, it stops on that constraint and hands it to you instead of loosening the check.
</details>

<details>
<summary><b>Why is the output in Chinese?</b></summary>

`av`'s messages, the skill and the design notes are currently written in Chinese. Constraint files and the free text you pass (reasons, advice, notes) can be in any language, as in the sample at the top.
</details>

<details>
<summary><b>Do I need the example project's iOS and Android tooling?</b></summary>

Only to run its device constraints (`render`, `device-flow`, `e2e`). The `static` and `test` constraints in `examples/multi-sample` need `node` and `ast-grep`; `av` itself needs nothing else.
</details>

## Contributing

Issues and pull requests are welcome. Before sending a change:

- In `cli/`: `cargo test`, `cargo clippy --all-targets -- -D warnings` and `cargo fmt --check` must all pass.
- Run a verification on this repository with the `av` you just built, following [`skill/references/run.md`](skill/references/run.md) and [`report.md`](skill/references/report.md): `cli/target/debug/av --root . start`. `av end` must exit 0 or 2 with a review verdict of 可信 (trusted).
- If you change `skill/`, compare behavior before and after on the affected scenarios in [`evals/evals.json`](evals/evals.json); the maintainer runs them with an external skill eval runner.
- Read [`AGENTS.md`](AGENTS.md) for the scope and the hard constraints.

How versions are numbered and released is in [RELEASING.md](RELEASING.md).

## License

Licensed under either of [Apache License, Version 2.0](LICENSE-APACHE) or [MIT license](LICENSE-MIT) at your option.
