# MultiTodo

The same small todo list on four ends — iOS, macOS, web and Android — used as the demo project for agent-verify. `REQUIREMENTS.md` is what the app should do; `.agents/verify/` holds its constraints, one directory each:

| Constraint | Type | What it shows |
|---|---|---|
| `arch/logic-no-ui` | `static` | A code constraint across four ends: the list logic uses no UI framework. Samples in all five dimensions. |
| `todo/open-count` | `test` | A requirement (R6) guarded by an existing unit test, named in `tests`. `.agents/verify/tests.sh` runs the `av_` tests once and writes a JUnit record; agent-verify's `required.py` checks the named test ran and passed. Needs `node`. |
| `apple/core-no-force-unwrap` | `static` | An ast-grep rule: the Apple logic layer has no force unwraps, with known bypasses as samples and two accepted gaps (samples still in the older patch form). |
| `todo/done-survives-restart` | `ui-test` | R7 on an iOS simulator through XCUITest; the check builds and borrows the device itself. |
| `todo/add-at-end` | `ui-test` | R1 on iOS and Android with one fixed Maestro flow. |
| `arch/ui-no-list-rules` | `spec-review` | A module-responsibility rule in words: the Apple UI layer does not re-implement list rules. The agent judges the diff against it; text samples, judged blind, test that the wording is clear. |
| `todo/first-use` | `e2e` | A first-time user, explored freely by the agent with agent-device against listed checkpoints. |
| `todo/done-strikethrough` | `human` | A look (R4) that a person judges from screenshots of the four ends. |

| End | UI | List logic | Unit and integration tests |
|---|---|---|---|
| iOS | `apple/Shared` (SwiftUI) | `apple/Core` (Swift package) | `sh scripts/test-ios.sh <simulator udid>` |
| macOS | `apple/Shared` (SwiftUI) | `apple/Core` (Swift package) | `sh scripts/test-macos.sh` |
| Web | `web/index.html` | `web/todo.mjs` | `sh scripts/test-web.sh` |
| Android | `android/src/.../MainActivity.java`, `android/res/layout` | `android/src/.../TodoList.java` (plain Java) | `sh scripts/test-android.sh` |

## Building and UI tests

The Apple project is generated with [Tuist](https://tuist.dev) from `apple/Project.swift`: both apps compile `apple/Shared` and the `TodoCore` sources directly, and `MultiTodo-iOSUITests` holds the XCUITests. The generated `MultiTodo.xcworkspace`, `MultiTodo.xcodeproj` and `Derived/` are not checked in; `build-ios.sh`, `build-macos.sh` and `ui-test-ios.sh` regenerate them first through `scripts/generate-apple.sh`. The Android APK is built from `android/` with the SDK tools, without Gradle.

Scripts only build, install and run. Device ids come in as arguments; borrowing and returning devices is up to the caller.

| Script | What it does |
|---|---|
| `scripts/build-ios.sh` | Builds the iOS app for the simulator; prints the `.app` path |
| `scripts/build-macos.sh` | Builds the macOS app; prints the `.app` path |
| `scripts/build-android.sh` | Builds and signs `android/build/multitodo.apk`; prints its path |
| `scripts/ui-test-ios.sh <udid> <result bundle> [test id]` | Runs XCUITests on a simulator, by default only R7 (`PersistenceUITests/testDoneItemSurvivesRestart`) |
| `scripts/e2e-ios.sh <udid> <out dir> [flow]` | Installs the built iOS app and runs a Maestro flow (default `e2e/r1-add.yaml`, R1) |
| `scripts/e2e-android.sh <serial> <out dir> [flow]` | Reinstalls the built APK and runs the same Maestro flow on an emulator |

Read the XCUITest counts with `xcrun xcresulttool get test-results summary --path <result bundle>`; the Maestro scripts write `junit.xml` into the out dir.

## Element ids

The same control has the same id on every end, so one Maestro flow drives both iOS and Android (`id` matches the accessibilityIdentifier on iOS and the resource-id on Android). Ids use underscores because Android resource names cannot contain hyphens.

| Control | iOS and macOS `accessibilityIdentifier` | Android resource-id | Web `data-testid` |
|---|---|---|---|
| Input field | `new_item` | `new_item` | `new_item` |
| Add | `add` | `add` | `add` |
| "N items" | `count` | `count` | `count` |
| Open only | `open_only` | `open_only` | `open_only` |
| Clear done | `clear_done` | `clear_done` | `clear_done` |
| Row title | `item_title` | `item_title` | `item_title` |
| Row Done / Undo | `item_toggle` | `item_toggle` | `item_toggle` |
| Row Delete | `item_delete` | `item_delete` | `item_delete` |

Every row reuses the same three ids. An Android resource-id is fixed at build time and cannot carry the title, so a test picks a row by id plus its title text (`id: item_title, text: milk`) and orders rows with `below`; XCUITest picks the list cell that contains that title element.
