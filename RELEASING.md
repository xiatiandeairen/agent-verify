# Releasing agent-verify

## Version numbers

agent-verify uses `0.MINOR.PATCH` ([SemVer](https://semver.org/#spec-item-4)). `av`, `skill/` and `skill-ui/` are released together under one number: the skill relies on what `av` prints, so they have to come from the same tag. The number is in `cli/Cargo.toml` (and `cli/Cargo.lock`) and in `.claude-plugin/plugin.json`, which has to follow it: Claude Code updates the plugin only when that number changes; the git tag is `v0.1.0`, the release title `agent-verify 0.1.0`.

| Part | When it goes up |
| --- | --- |
| MINOR (`0.2.0`) | Something breaks for people who use it, or it can do something new |
| PATCH (`0.1.1`) | Only fixes, including wording that makes the agent follow an existing rule better |
| `1.0.0` | It has its first outside user. From then on breaking changes raise MAJOR |

Changes that reach nobody who uses it (README, `evals/`, `examples/`, `.agents/`, tests) do not need a release.

## Breaking changes

[`.agents/context/contracts.md`](.agents/context/contracts.md) lists what others depend on and what to do before changing it. In short:

- `av`: its commands, options, exit codes, the next step it prints, and the fields of `av projects --json`
- constraints already in people's projects: the fields and types in `constraint.yaml`, the directory layout, the names of samples
- the test entry `.agents/verify/tests.sh`, and the arguments, exit codes and reason codes of `skill/scripts/required.py`
- where run records are kept, and the content of the report
- configuration people have already written for a template in `skill/library/`
- the names it is installed by: the Homebrew formula and the plugin, both `agent-verify`
- the skill names `agent-verify` and `agent-verify-ui`, and the paths `skill/` and `skill-ui/`

Mark it in the commit body: `BREAKING CHANGE: <what users change>`. Constraints that already exist must still load, or the release notes say how to migrate them.

## Steps

1. Be on `main`, clean and level with `origin/main`: `git fetch && git status -sb`.
2. Read what changed since the last tag: `git log -p v<last>..main -- cli/src skill skill-ui`. It decides the version number.
3. If the number in `cli/Cargo.toml` is not the new one yet, change it there and in `.claude-plugin/plugin.json`, run `cargo check` in `cli/` so that `Cargo.lock` follows, commit all three as `chore: release <version>` and push `main`.
4. Meet both items under 完成标准 (what "finished" means) in [`AGENTS.md`](AGENTS.md): the tests, and a verification of this repository with the `av` just built.
5. If `skill/` or `skill-ui/` changed, run the scenarios it affects in their `evals.json` and compare with the last release. They cost money.
6. Write the notes to a file: only what a user notices, grouped as Added, Changed, Removed and Fixed, breaking changes first. Check it with `gitleaks dir <file> --no-banner --redact`.
7. Tag, build the macOS binary (for Apple silicon and Intel, so both targets have to be there: `rustup target add aarch64-apple-darwin x86_64-apple-darwin`; prints the file and its sha256) and publish:

   ```bash
   git tag -a v<version> -m "agent-verify <version>"
   scripts/package.sh
   git push origin v<version>
   gh release create v<version> cli/target/dist/av-<version>-macos.tar.gz --verify-tag --title "agent-verify <version>" --notes-file <file>
   ```

8. In [homebrew-tap](https://github.com/xiatiandeairen/homebrew-tap), put the new version and sha256 into `Formula/agent-verify.rb` (the first time, write it after `Formula/aq.rb`), commit as `feat: update agent-verify to <version>` and push. Do it after the release exists: until then the file it points at cannot be downloaded.

9. Check it: `gh release view v<version>`, install both ways the README gives, and install from the tag into an empty directory:

   ```bash
   brew install xiatiandeairen/tap/agent-verify && av --version
   CLAUDE_CONFIG_DIR="$(mktemp -d)" claude plugin install agent-verify --marketplace xiatiandeairen/agent-verify
   cargo install --git https://github.com/xiatiandeairen/agent-verify --tag v<version> --locked --root "$(mktemp -d)"
   ```

A published tag is not moved. If a release is wrong, fix it and publish the next PATCH.
