<div align="center">

# agent-verify

**Rules your project must keep, each with its own check, verified by your coding agent before every delivery.**

The agent runs every rule and logs each result with evidence through the `av` CLI.<br>
An independent review signs off, and you get a one-screen report instead of "done, trust me".

[![Version](https://img.shields.io/badge/version-0.1.0-2b7bb9)](cli/Cargo.toml)
[![Rust](https://img.shields.io/badge/rust-CLI-orange?logo=rust)](cli/)
[![Claude Code skill](https://img.shields.io/badge/Claude%20Code-skill-d97757)](skill/SKILL.md)
[![License](https://img.shields.io/badge/license-MIT%20%2F%20Apache--2.0-blue)](#license)

English · [简体中文](README.zh-CN.md)

[Quick start](#quick-start) · [Usage](#usage) · [How it works](#how-it-works) · [FAQ](#faq) · [Design notes](docs/design.md)

</div>

<br>

```console
$ av end 1211-02 --html
可信｜要你决定 1｜过 3 跳过 3 跑不了 1｜临时测试 1｜规则改动 0

要你决定
  todo/add-at-end 跑不了：Environment not available: this demo run borrowed no simulator

跳过
  todo/done-strikethrough：No code changed in this run; nothing under apple/ or android/ was touched
  todo/done-survives-restart：No code changed in this run; nothing under apple/ or android/ was touched
  todo/first-use：No code changed in this run; nothing under apple/ or android/ was touched

审视（可信）：Rules and temp test cover the run; skip reason matches the empty diff; reran arch/logic-no-ui, same result
…/runs/1211-02/report.html
```

<sub>Real `av` output on `examples/multi-sample`. The three cheap checks really ran and passed; the device rules were skipped or marked as not runnable; the review line was written by hand for this sample. `av` prints its labels in Chinese; the first line reads "verdict: trusted | for you to decide 1 | pass 3 skipped 3 can't run 1 | temp tests 1 | rule changes 0".</sub>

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

You hand a feature or a bug to a coding agent and it comes back with "done". Sometimes it is. Sometimes it forgot a decision you made last week, quietly loosened something you had settled, or never ran the test that would have caught it. Written rules the agent is asked to self-check do not hold up: in a replay experiment it fixed only 2 of 11 cases ([design notes](docs/design.md), Chinese). agent-verify turns each rule into a check kept in the repo and makes every run leave a trail you can audit:

| Problem | What agent-verify does |
| --- | --- |
| Rules live in chat history or a prompt and get forgotten | One directory per rule in the repo (`.agents/verify/constraints/<area>/<name>/`): the rule, why it exists, how it is checked, when to skip, update or remove it |
| A check silently stops catching what it should | Each rule carries sample patches that test the check itself; the agent runs them whenever the rule is added or changed |
| The agent says "all good" without running anything | `av end` refuses to produce a report until every existing rule has a recorded result and an independent review is in |
| Skips and rule edits slip by unnoticed | Every skip needs a reason; rule additions, edits and deletions are computed from git and shown in the report next to the agent's explanation |
| You have to read the whole session to know whether to trust it | One-screen text report: verdict first, then only what needs your decision, each with evidence and advice; `--html` for a full page |

Boundary: `av` is only a ledger. It runs no checks, judges no results and never calls a model; the agent runs the checks and a separate review session judges them. Where rules come from, whether a plan is good, and CI scheduling are out of scope.

## Features

- **Rules travel with the code.** A rule is a plain directory with `rule.yaml`, its own check script and its samples, reviewed in the same PR as the code it guards.
- **Nine kinds of check.** `lint`, `compile`, `unit`, `integration`, `white-box`, `ui-test`, `e2e`, `script` and `human`; the skill tells the agent when each fits, what makes a good check and which tools to use ([`skill/means/`](skill/means/common.md)).
- **Small changes stay cheap.** The agent runs only the rules a change touches and records the rest as skipped, with reasons you can read.
- **No "failed" state.** A failing check means fix the code and run again; what reaches the report is pass, skipped, can't run (environment or the check itself is broken) or needs your look.
- **Independent review built in.** A separate read-only session replays the records, evidence and rule changes, reruns a few cheap checks, and its verdict is required before the run can end.
- **Evidence is kept.** Logs and screenshots passed with `--evidence` are copied into the run record, and the HTML report embeds them.

## Quick start

```bash
git clone https://github.com/xiatiandeairen/agent-verify
cd agent-verify
cargo install --path cli                          # puts `av` on your PATH
ln -s "$PWD/skill" ~/.claude/skills/agent-verify  # gives Claude Code the skill
```

Then, in Claude Code inside your project, state a rule ("the web list logic must never touch the DOM, make it a rule") or ask for verification before delivery ("verify before you hand this over"). The agent sets up `.agents/verify/` the first time, and from then on ends each delivery with the `av end` report.

To see it on a ready-made project first: `cd examples/multi-sample && av start`.

## Install

### Requirements

- `git`, and a Rust toolchain to build `av`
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

### The skill

```bash
ln -s "$PWD/skill" ~/.claude/skills/agent-verify
```

The skill (`skill/`) is Markdown only: [`SKILL.md`](skill/SKILL.md) plus how to land rules ([`land.md`](skill/land.md)), how to run, review and deliver ([`run.md`](skill/run.md)), and one file per kind of check ([`means/`](skill/means/common.md)). It runs nothing by itself and does not install `av`; if `av` is missing it tells the agent to ask you to run `cargo install --path cli`. For agents other than Claude Code, point them at `skill/SKILL.md`, for example from your `AGENTS.md`.

## Usage

The agent drives these commands; you mostly read the final report.

```bash
av start                                                  # new run id + every rule with its type, command and conditions
av record <id> <rule> --pass --evidence check.log         # passed, with the log as evidence
av record <id> <rule>... --skip "<reason>"                # skipped; one reason may cover several rules
av record <id> <rule> --look --advice "<advice>"          # needs a person (human rules, or the agent can't judge)
av record <id> <rule> --error "<what and why>"            # can't run: environment missing or the check itself is wrong
av record <id> --temp "<what was checked, result>"        # a one-off test that is not a rule
av record <id> --change <rule> "<what changed and why>"   # the agent edited or deleted a rule
av review <id> <可信|部分可信|不可信> "<notes>"            # the reviewer's verdict: trusted / partly trusted / not trusted
av end <id> [--html]                                      # check completeness, print the report
```

`av` looks for `.agents/verify/` from the current directory upward; `--root <dir>` points it elsewhere. Recording the same rule again replaces the earlier result, and the report shows how many times it was recorded.

### A rule

One directory per rule; the path is its id. `examples/multi-sample/.agents/verify/constraints/todo/open-count/rule.yaml` (translated; rules can be written in any language, this one is in Chinese):

```yaml
rule: Web open count (openCount in web/todo.mjs) equals the number of open items; done items don't count; 0 when all are done
why: REQUIREMENTS.md R6. The "N items" label shows this number directly; users rely on it to know what is left
type: unit
command: sh .agents/verify/constraints/todo/open-count/check.sh
skip_when: this change did not touch web/
update_when: R6 in REQUIREMENTS.md changes how items are counted
```

`rule`, `why` and `type` are required; `command`, `setup`, `skip_when`, `update_when`, `remove_when`, `gaps` and `existing` are optional. A check exits 0 for pass, 1 for block, anything else for "the check itself broke". Sample patches sit in `samples/` as `<dimension>.<expect>.<note>.patch`. Full format: [`skill/land.md`](skill/land.md).

### Output

`av start` lists what the agent must go through (a real run on `examples/multi-sample`, trimmed to two rules):

```console
$ av start
执行 1211-01｜代码 076fa4f｜7 条规则

arch/logic-no-ui（lint）
  command: sh .agents/verify/constraints/arch/logic-no-ui/check.sh
  skip_when: 这次改动没碰 apple/Core/、web/、android/src/
  update_when: 新增一端，或界面层换了位置

todo/add-at-end（ui-test）
  command: sh .agents/verify/constraints/todo/add-at-end/check.sh
  setup: 机器接电源、开盖不休眠；检查脚本自己构建两端 App、经 aq 同时借 iOS 模拟器和 Android 模拟器，单次约 200～330 秒
  …
```

The first line is "run 1211-01 | code 076fa4f | 7 rules". Ending too early is refused:

```console
$ av end 1211-01
还有 7 条规则没登记结果，没有结束：
  apple/core-no-force-unwrap
  arch/logic-no-ui
  …
```

("7 rules have no recorded result; not ended.") The finished report is the sample at the top of this page.

### Exit codes

| Command | Code | Meaning | Next step |
| --- | --- | --- | --- |
| `start` | 0 | Run started | Go through the listed rules one by one |
| `start` | 3 | A rule file is malformed (all problems listed); nothing created | Fix the rule files, then `start` again |
| `record`, `review` | 0 | Recorded | Continue |
| `record`, `review` | 3 | Rejected, nothing recorded (unknown or ended run, empty reason, `--look` without `--advice`, unknown rule, missing evidence path, …) | Fix the arguments and record again |
| `end` | 0 | Ended; nothing needs your look and nothing failed to run | Hand the report to the user as is |
| `end` | 2 | Ended; some rules need your look or could not run | Hand the report to the user as is; they decide the listed items |
| `end` | 3 | Not ended: a rule is unrecorded, the review is missing, or a rule file is malformed | Record what is missing or add the review, then `end` again |

## How it works

```mermaid
flowchart LR
    R[".agents/verify/<br/>one directory per rule"] --> S["av start<br/>run id + rule list"]
    S --> E{"each rule:<br/>remove_when → update_when → skip_when"}
    E -- applies --> X["agent runs the check,<br/>fixes code until it passes"]
    E -- skip --> K["record skip + reason"]
    X --> REC["av record<br/>result + evidence"]
    K --> REC
    REC --> V["independent review session<br/>av review"]
    V --> END["av end"]
    END -- "3: something missing" --> REC
    END -- "0 / 2" --> U["report to the user"]
```

- Rules live in the project repo and are the single source of truth. Run records live outside it, under `~/.local/state/agent-verify/<project>/runs/<id>/` (or `$XDG_STATE_HOME`): `run.json`, an append-only `log.jsonl`, `evidence/`, `report.txt` and `report.html`. All worktrees of one repository share the same project directory.
- "Rule changes" in the report come from git: the diff of `.agents/verify/` against the merge base with the default branch (`origin/HEAD`, falling back to `main` or `master`), uncommitted changes included, each listed next to the agent's `--change` note or "(无)" (none).
- The reviewer is a separate read-only session that answers three questions (are the rules and temp tests the right ones, was the process sound, do evidence and records match) and reruns the cheapest checks. In a small experiment it caught both planted problems, a fake pass and a loosened check (one try each; see [design notes](docs/design.md)).
- The design, decisions and their reasons are in [`docs/design.md`](docs/design.md) (Chinese).

## What it runs

- `av` reads `.agents/verify/`, writes run records to its state directory, and runs read-only `git` commands (`rev-parse`, `status`, `merge-base`, `diff`, `remote get-url`) with your `GIT_*` variables and hooks disabled. It sends no telemetry and makes no network requests of its own.
- The checks are run by the agent, not by `av`: the `command` of each rule, plus whatever its `setup` describes (builds, borrowing a simulator). Read a rule's `rule.yaml` and check script to see exactly what it runs.

## FAQ

<details>
<summary><b>Does <code>av</code> run my checks or decide whether they passed?</b></summary>

No. It records what the agent reports, refuses to end while something is missing, and prints the report. Trust comes from complete records, evidence, visible rule changes and the independent review, not from `av` judging anything.
</details>

<details>
<summary><b>What stops the agent from recording a fake "pass"?</b></summary>

`av` cannot. The review session checks that each pass has matching evidence and reruns a few cheap checks itself. A well-forged log may still get past it; that risk is stated in the [design notes](docs/design.md).
</details>

<details>
<summary><b>Why is there no "failed" result?</b></summary>

A failing check means the agent fixes the code and runs it again. If it keeps failing with no new idea, or the agent thinks the rule is wrong, it stops on that rule and hands it to you instead of loosening the check.
</details>

<details>
<summary><b>Why is the output in Chinese?</b></summary>

`av`'s messages, the skill and the design notes are currently written in Chinese. Rule files and the free text you pass (reasons, advice, notes) can be in any language, as in the sample at the top.
</details>

<details>
<summary><b>Do I need the example project's iOS and Android tooling?</b></summary>

Only to run its device rules (`ui-test`, `e2e`). The `lint` and `unit` rules in `examples/multi-sample` need `node` and `ast-grep`; `av` itself needs only `git`.
</details>

## Contributing

Issues and pull requests are welcome. Before sending a change:

- In `cli/`: `cargo test`, `cargo clippy --all-targets -- -D warnings` and `cargo fmt --check` must all pass.
- Run a verification on this repository with the `av` you just built, following [`skill/run.md`](skill/run.md): `cli/target/debug/av --root . start`. `av end` must exit 0 or 2 with a review verdict of 可信 (trusted).
- If you change `skill/`, compare behavior before and after with [`skill-evals/run.sh`](skill-evals/README.md) on the affected scenarios.
- Read [`AGENTS.md`](AGENTS.md) for the hard constraints and [`docs/design.md`](docs/design.md) for scope and decisions.

## License

Licensed under either of [Apache License, Version 2.0](LICENSE-APACHE) or [MIT license](LICENSE-MIT) at your option.
