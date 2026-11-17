# MultiTodo

The same small todo list on four ends — iOS, macOS, web and Android — used as the demo environment for the agent-verify skill. `REQUIREMENTS.md` is what the app should do. The case table the skill maintains for it lives outside the repo, at `~/.local/share/agent-verify/multi-sample-972d/cases.md` (its "环境" section says how to test, build and launch each end).

| End | UI | List logic | Unit and integration tests |
|---|---|---|---|
| iOS | `apple/Shared` (SwiftUI) | `apple/Core` (Swift package) | `sh scripts/test-ios.sh <simulator udid>` |
| macOS | `apple/Shared` (SwiftUI) | `apple/Core` (Swift package) | `sh scripts/test-macos.sh` |
| Web | `web/index.html` | `web/todo.mjs` | `sh scripts/test-web.sh` |
| Android | `android/src/.../MainActivity.java` | `android/src/.../TodoList.java` (plain Java) | `sh scripts/test-android.sh` |

The Apple project is generated with `xcodegen` from `apple/project.yml`; the Android APK is built without Gradle by `scripts/build-android.sh`. Tests that guard a row of `cases.md` carry its id in their name, so searching for the id finds them.
