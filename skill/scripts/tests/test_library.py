"""Tests of the checks in skill/library/: python3 -I -m unittest discover skill/scripts/tests

Each test builds a small project in a temp dir, copies a template into it the way a user would,
and runs its check.sh from the project root. The module-deps projects run the real build tools
(tuist, cargo, swift, gradle, npx); a missing tool fails the test, it is never skipped.
Gradle comes from PATH or from the wrapper cache in ~/.gradle.
"""

import concurrent.futures
import glob
import json
import os
import shutil
import subprocess
import tempfile
import unittest

HERE = os.path.dirname(os.path.abspath(__file__))
LIBRARY = os.path.join(os.path.dirname(os.path.dirname(HERE)), "library")
AT = ".agents/verify/constraints/arch/x"


def project(files, template, config):
    """A project with the template copied in; config files replace the template's own."""
    root = os.path.realpath(tempfile.mkdtemp())
    shutil.copytree(os.path.join(LIBRARY, template), os.path.join(root, AT))
    for path, text in {**files, **{f"{AT}/{k}": v for k, v in config.items()}}.items():
        full = os.path.join(root, path)
        os.makedirs(os.path.dirname(full), exist_ok=True)
        with open(full, "w") as f:
            f.write(text)
        if text.startswith("#!"):
            os.chmod(full, 0o755)
    return root


def check(root, **env):
    r = subprocess.run(["sh", f"{AT}/check.sh"], cwd=root, capture_output=True, text=True, env={**os.environ, **env})
    return r.returncode, r.stdout + r.stderr


def once(files, template, config, **env):
    root = project(files, template, config)
    try:
        return check(root, **env)
    finally:
        shutil.rmtree(root, ignore_errors=True)


# Looked up when it runs, so a machine without Gradle fails only the Gradle tests.
GRADLEW = """#!/bin/sh
gradle=$(command -v gradle || ls -d "$HOME"/.gradle/wrapper/dists/*/*/*/bin/gradle | sort | tail -1)
exec "$gradle" "$@"
"""


def crate(name, deps=""):
    return {f"{name}/Cargo.toml": f'[package]\nname = "{name}"\nversion = "0.1.0"\nedition = "2021"\n[dependencies]\n{deps}', f"{name}/src/lib.rs": ""}


def tuist_project(core="", extra=""):
    target = '.target(name: "{}", destinations: .macOS, product: .staticFramework, bundleId: "x.{}", sources: ["{}/**"], dependencies: [{}])'
    body = ", ".join([target.format("Core", "core", "Core", core), target.format("UI", "ui", "UI", '.target(name: "Core")' if not core else "")] + ([target.format("Extra", "extra", "Extra", "")] if extra else []))
    return {"Tuist.swift": "import ProjectDescription\nlet tuist = Tuist()\n", "Project.swift": f'import ProjectDescription\nlet project = Project(name: "P", targets: [{body}])\n', "Core/a.swift": "", "UI/a.swift": "", "Extra/a.swift": ""}


def spm(core="", ui='"Core"', extra=""):
    return {
        "Package.swift": f'// swift-tools-version:5.9\nimport PackageDescription\nlet package = Package(name: "P", targets: [\n.target(name: "Core", dependencies: [{core}]),\n.target(name: "UI", dependencies: [{ui}]),\n{extra}])\n',
        **{f"Sources/{m}/a.swift": "" for m in ("Core", "UI", "Extra")},
    }


def gradle_project(core="", ui='implementation(project(":core"))', more=""):
    return {
        "gradlew": GRADLEW,
        "settings.gradle.kts": f'rootProject.name = "p"\ninclude(":core", ":ui"{more})\n',
        "core/build.gradle.kts": f"plugins {{ `java-library` }}\ndependencies {{ {core} }}\n",
        "ui/build.gradle.kts": f"plugins {{ `java-library` }}\ndependencies {{ {ui} }}\n",
        "extra/build.gradle.kts": "plugins { `java-library` }\n",
    }


TS = {"tsconfig.json": '{"compilerOptions":{"baseUrl":".","paths":{"@/*":["src/*"]}}}', "package.json": '{"name":"p"}', "src/core/a.ts": "export const a = 1;\n", "src/ui/b.ts": 'import { a } from "@/core/a";\nexport const b = a;\n'}
TS_TABLE = {"source": "typescript", "src": "src", "modules": {"core": ["src/core"], "ui": ["src/ui"]}, "allow": {"core": [], "ui": ["core"]}}
TWO = {"Core": [], "UI": ["Core"]}

# source: (table, normal project, core depends on ui, a module the table does not list, what each block must name)
SOURCES = {
    "tuist": ({"source": "tuist", "allow": TWO}, tuist_project(), tuist_project(core='.target(name: "UI")'), tuist_project(extra="y"), "Core → UI", "Extra"),
    "cargo": (
        {"source": "cargo", "allow": {"core1": [], "ui1": ["core1"]}},
        # core1 uses ui1 in its tests only: not a dependency of the module
        {"Cargo.toml": '[workspace]\nresolver = "2"\nmembers = ["core1", "ui1"]\n', **crate("core1", '[dev-dependencies]\nui1 = { path = "../ui1" }\n'), **crate("ui1", 'core1 = { path = "../core1" }\n')},
        {"Cargo.toml": '[workspace]\nresolver = "2"\nmembers = ["core1", "ui1"]\n', **crate("core1", 'ui1 = { path = "../ui1" }\n'), **crate("ui1")},
        {"Cargo.toml": '[workspace]\nresolver = "2"\nmembers = ["core1", "ui1", "extra1"]\n', **crate("core1"), **crate("ui1", 'core1 = { path = "../core1" }\n'), **crate("extra1")},
        "core1 → ui1",
        "extra1",
    ),
    "swiftpm": ({"source": "swiftpm", "allow": TWO}, spm(), spm(core='"UI"', ui=""), spm(extra='.target(name: "Extra"),\n'), "Core → UI", "Extra"),
    "gradle": (
        {"source": "gradle", "allow": {":core": [], ":ui": [":core"]}},
        gradle_project(ui='compileOnly(project(":core"))'),
        gradle_project(core='implementation(project(":ui"))', ui=""),
        gradle_project(more=', ":extra"'),
        ":core → :ui",
        ":extra",
    ),
    "typescript": (
        TS_TABLE,
        TS,
        {**TS, "src/core/a.ts": 'import { b } from "@/ui/b";\nexport const a = b;\n', "src/ui/b.ts": "export const b = 1;\n"},
        {**TS, "src/extra.ts": "export const c = 1;\n"},
        "core → ui",
        "src/extra.ts",
    ),
}


class ModuleDeps(unittest.TestCase):
    """U1, U2."""

    @classmethod
    def setUpClass(cls):
        with concurrent.futures.ThreadPoolExecutor(4) as pool:
            jobs = {(s, k): pool.submit(once, SOURCES[s][k], "module-deps", {"deps.json": json.dumps(SOURCES[s][0])}) for s in SOURCES for k in (1, 2, 3)}
            cls.got = {k: j.result() for k, j in jobs.items()}

    def built(self, *key):
        """The result of a real project. The check itself breaking says nothing about the templates: an error, not a failure."""
        code, out = self.got[key]
        if code == 2:
            raise RuntimeError(out)
        return code, out

    def test_a_project_that_matches_its_table_passes(self):
        for s in SOURCES:
            with self.subTest(s):
                code, out = self.built(s, 1)
                self.assertEqual(code, 0, out)

    def test_a_reverse_dependency_is_blocked(self):
        for s in SOURCES:
            with self.subTest(s):
                code, out = self.built(s, 2)
                self.assertEqual(code, 1, out)
                self.assertIn(SOURCES[s][4], out)

    def test_a_module_missing_from_the_table_is_blocked(self):
        for s in SOURCES:
            with self.subTest(s):
                code, out = self.built(s, 3)
                self.assertEqual(code, 1, out)
                self.assertIn(SOURCES[s][5], out)

    def table(self, table, graph):
        return once({"graph.json": json.dumps(graph)}, "module-deps", {"deps.json": table if isinstance(table, str) else json.dumps(table), "check.sh": '#!/bin/sh\nexec python3 -I "$(dirname "$0")/check.py" --graph graph.json\n'})

    def test_layers_allow_what_the_layer_lists_and_nothing_else(self):
        table = {"source": "cargo", "layers": {"low": ["a", "b"], "high": ["c"]}, "allow": {"low": [], "high": ["low"]}}
        self.assertEqual(self.table(table, {"a": [], "b": [], "c": ["a", "b"]})[0], 0)
        code, out = self.table(table, {"a": ["b"], "b": [], "c": ["a"]})
        self.assertEqual((code, "a → b" in out), (1, True), out)

    def test_table_entries_the_project_does_not_have_are_blocked(self):
        code, out = self.table({"source": "cargo", "allow": {"a": [], "b": ["a"]}}, {"a": [], "b": []})
        self.assertEqual((code, "b → a" in out), (1, True), out)
        code, out = self.table({"source": "cargo", "allow": {"a": [], "gone": []}}, {"a": []})
        self.assertEqual((code, "gone" in out), (1, True), out)

    def test_a_layer_entry_nothing_uses_is_blocked(self):
        table = {"source": "cargo", "layers": {"low": ["a"], "high": ["b", "c"]}, "allow": {"low": ["high"], "high": ["low"]}}
        code, out = self.table(table, {"a": [], "b": ["a"], "c": []})
        self.assertEqual((code, "low → high" in out, "high → low" in out), (1, True, False), out)

    def test_a_broken_table_is_a_check_error(self):
        graph = {"a": [], "b": []}
        for name, table in {
            "not json": "{",
            "unknown source": {"source": "maven", "allow": {"a": [], "b": []}},
            "no allow": {"source": "cargo"},
            "misspelled name": {"source": "cargo", "allow": {"a": ["bb"], "b": []}},
            "module in two layers": {"source": "cargo", "layers": {"x": ["a", "b"], "y": ["a"]}, "allow": {"x": [], "y": []}},
        }.items():
            with self.subTest(name):
                code, out = self.table(table, graph)
                self.assertEqual(code, 2, out)
        self.assertEqual(self.table({"source": "cargo", "allow": {}}, {})[0], 2)

    def test_a_graph_from_the_projects_own_reader_needs_no_source(self):
        root = project({"graph.json": '{"core": ["ui"], "ui": []}'}, "module-deps", {"deps.json": '{"allow": {"core": [], "ui": []}}'})
        self.addCleanup(shutil.rmtree, root, True)
        r = subprocess.run(["python3", "-I", f"{AT}/check.py", "--graph", "graph.json"], cwd=root, capture_output=True, text=True)
        self.assertEqual((r.returncode, "core → ui" in r.stdout), (1, True), r.stdout + r.stderr)

    def test_a_missing_or_failing_tool_is_a_check_error(self):
        table, files = SOURCES["cargo"][:2]
        with tempfile.TemporaryDirectory() as d:
            for tool in ("python3", "sh", "dirname"):
                os.symlink(shutil.which(tool), os.path.join(d, tool))
            code, out = once(files, "module-deps", {"deps.json": json.dumps(table)}, PATH=d)
        self.assertEqual((code, "cargo" in out), (2, True), out)
        code, out = once({**files, "Cargo.toml": "[workspace"}, "module-deps", {"deps.json": json.dumps(table)})
        self.assertEqual(code, 2, out)

    def test_cargo_follows_crates_outside_the_workspace(self):
        files = {
            "app/Cargo.toml": '[package]\nname = "app"\nversion = "0.1.0"\nedition = "2021"\n[workspace]\n[dependencies]\nlow = { path = "../low" }\n',
            "app/src/lib.rs": "",
            **crate("low", 'up = { path = "../up" }\n'),
            **crate("up"),
        }
        for low, expected in ((["up"], 0), ([], 1)):
            root = project(files, "module-deps", {"deps.json": json.dumps({"source": "cargo", "allow": {"app": ["low"], "low": low, "up": []}})})
            self.addCleanup(shutil.rmtree, root, True)
            r = subprocess.run(["sh", f"../{AT}/check.sh"], cwd=f"{root}/app", capture_output=True, text=True)
            self.assertEqual(r.returncode, expected, r.stdout + r.stderr)

    def test_cargo_build_and_patched_dependencies_count(self):
        root = '[workspace]\nresolver = "2"\nmembers = ["core1", "ui1"]\n'
        for name, files in {
            "build dependency": {"Cargo.toml": root, **crate("core1", '[build-dependencies]\nui1 = { path = "../ui1" }\n'), **crate("ui1")},
            "registry name patched to a local crate": {"Cargo.toml": root + '[patch.crates-io]\nui1 = { path = "ui1" }\n', **crate("core1", 'ui1 = "0.1"\n'), **crate("ui1")},
        }.items():
            with self.subTest(name):
                code, out = once(files, "module-deps", {"deps.json": json.dumps({"source": "cargo", "allow": {"core1": [], "ui1": []}})})
                self.assertEqual((code, "core1 → ui1" in out), (1, True), out)

    def test_a_registry_crate_named_like_a_local_one_does_not_count(self):
        files = {"Cargo.toml": '[workspace]\nresolver = "2"\nmembers = ["app", "semver"]\n[patch.crates-io]\nother = { path = "other" }\n', **crate("app", 'semver = "1"\n'), **crate("semver"), **crate("other", "[workspace]\n")}
        code, out = once(files, "module-deps", {"deps.json": json.dumps({"source": "cargo", "allow": {"app": [], "semver": []}})})
        self.assertEqual(code, 0, out)

    def test_two_crates_with_one_name_are_a_check_error(self):
        files = {
            "Cargo.toml": '[workspace]\nresolver = "2"\nmembers = ["app"]\nexclude = ["a", "b"]\n',
            **crate("app", 'x = { path = "../a/x" }\ny = { path = "../b/x", package = "x" }\n'),
            **{f"{d}/{k}": v for d in "ab" for k, v in crate("x", "[workspace]\n").items()},
        }
        code, out = once(files, "module-deps", {"deps.json": json.dumps({"source": "cargo", "allow": {"app": ["x"], "x": []}})})
        self.assertEqual((code, "两个包都叫 x" in out), (2, True), out)

    def test_gradle_modules_may_depend_on_the_root_project(self):
        files = {**gradle_project(core='implementation(project(":"))'), "build.gradle.kts": "plugins { `java-library` }\n"}
        code, out = once(files, "module-deps", {"deps.json": json.dumps({"source": "gradle", "allow": {":": [], ":core": [":"], ":ui": [":core"]}})})
        self.assertEqual(code, 0, out)

    def test_a_gradle_module_without_a_build_file_counts_and_nothing_is_left_behind(self):
        files = {**gradle_project(more=', ":bare", ":group:leaf"'), "bare/src/main/java/A.java": "class A {}\n", "group/leaf/build.gradle.kts": ""}
        root = project(files, "module-deps", {"deps.json": json.dumps({"source": "gradle", "allow": {":core": [], ":ui": [":core"], ":group:leaf": []}})})
        self.addCleanup(shutil.rmtree, root, True)
        code, out = check(root)
        self.assertEqual((code, ":bare" in out, ":group：" in out), (1, True, False), out)
        self.assertFalse(os.path.exists(f"{root}/.gradle"))

    def test_typescript_tests_beside_the_source_do_not_count(self):
        files = {**TS, "src/core/a.test.ts": 'import { b } from "../ui/b";\nb;\n', "src/core/__tests__/c.ts": 'import { h } from "../../../test/helper";\nh;\n', "test/helper.ts": 'import { b } from "../src/ui/b";\nexport const h = b;\n'}
        code, out = once(files, "module-deps", {"deps.json": json.dumps(TS_TABLE)})
        self.assertEqual(code, 0, out)

    def test_typescript_files_outside_src_do_not_hide_a_dependency(self):
        files = {**TS, "src/core/a.ts": 'import { s } from "../../shared/x";\nexport const a = s;\n', "shared/x.ts": 'import { b } from "../src/ui/b";\nexport const s = b;\n', "src/ui/b.ts": 'import p from "../../package.json";\nexport const b = p;\n'}
        table = {**TS_TABLE, "allow": {"core": [], "ui": []}}
        code, out = once(files, "module-deps", {"deps.json": json.dumps(table)})
        self.assertEqual((code, "shared/x.ts：项目里有，表里没写" in out, "package.json" in out), (1, True, False), out)
        table = {**table, "modules": {**table["modules"], "shared": ["shared"]}, "allow": {"core": ["shared"], "shared": [], "ui": []}}
        code, out = once(files, "module-deps", {"deps.json": json.dumps(table)})
        self.assertEqual((code, "shared → ui" in out), (1, True), out)

    def test_a_tsconfig_in_a_subdirectory_resolves_its_own_aliases(self):
        files = {f"web/{k}": v for k, v in TS.items()}
        for allow, expected in ((["core"], 0), ([], 1)):
            table = {"source": "typescript", "src": "web/src", "tsconfig": "web/tsconfig.json", "modules": {"core": ["web/src/core"], "ui": ["web/src/ui"]}, "allow": {"core": [], "ui": allow}}
            code, out = once(files, "module-deps", {"deps.json": json.dumps(table)})
            self.assertEqual(code, expected, out)

    def test_a_typescript_library_named_like_a_file_is_not_a_module(self):
        files = {**TS, "package.json": '{"name":"p","dependencies":{"chart.js":"4","lodash":"4"}}', "src/core/a.ts": 'import C from "chart.js";\nimport f from "lodash/fp.js";\nexport const a = [C, f];\n'}
        code, out = once(files, "module-deps", {"deps.json": json.dumps(TS_TABLE)})
        self.assertEqual(code, 0, out)

    def test_swiftpm_follows_packages_referenced_by_path(self):
        files = {
            "Package.swift": '// swift-tools-version:5.9\nimport PackageDescription\nlet package = Package(name: "P", dependencies: [.package(path: "Packages/Net")], targets: [.target(name: "App", dependencies: [.product(name: "NetKit", package: "Net")])])\n',
            "Packages/Net/Package.swift": '// swift-tools-version:5.9\nimport PackageDescription\nlet package = Package(name: "Net", products: [.library(name: "NetKit", targets: ["Net"])], targets: [.target(name: "Net")])\n',
            "Sources/App/a.swift": "",
            "Packages/Net/Sources/Net/a.swift": "",
        }
        for deps, expected in ((["Net"], 0), ([], 1)):
            code, out = once(files, "module-deps", {"deps.json": json.dumps({"source": "swiftpm", "allow": {"App": deps, "Net": []}})})
            self.assertEqual(code, expected, out)

    def test_typescript_sources_it_cannot_follow_are_a_check_error(self):
        for name, files in {
            "missing file": {**TS, "src/ui/b.ts": 'import { a } from "./gone";\nexport const b = a;\n'},
            "workspace package not installed": {**TS, "packages/z/package.json": '{"name":"@p/z"}', "src/ui/b.ts": 'import { a } from "@p/z";\nimport { c } from "@/core/a";\nexport const b = a;\n'},
            "alias defined somewhere the table does not say": {k: v for k, v in TS.items() if k != "tsconfig.json"},
            "vue": {**TS, "src/ui/c.vue": "<script>\nimport '../core/a'\n</script>\n"},
        }.items():
            with self.subTest(name):
                code, out = once(files, "module-deps", {"deps.json": json.dumps(TS_TABLE)})
                self.assertEqual(code, 2, out)


RULE = "id: core-no-ui\nlanguage: swift\nseverity: error\nmessage: Core does not import the UI framework\nfiles: ['Sources/Core/**']\nrule: {kind: import_declaration, regex: 'SwiftUI'}\n"


class ModuleDuty(unittest.TestCase):
    """U3."""

    def run_rule(self, code, rule=RULE, path="Sources/Core/a.swift", **more):
        return once({path: code, **more}, "module-duty", {"rules/core-no-ui.yml": rule})

    def test_clean_code_passes(self):
        code, out = self.run_rule("// import SwiftUI\nimport Foundation\nlet s = \"import SwiftUI\"\n", **{"Sources/UI/b.swift": "import SwiftUI\n"})
        self.assertEqual(code, 0, out)

    def test_a_hit_is_blocked_with_its_line(self):
        code, out = self.run_rule("import Foundation\nimport SwiftUI\n")
        self.assertEqual((code, "Sources/Core/a.swift:2" in out), (1, True), out)

    def test_a_skip_comment_is_blocked(self):
        for comment in ("// ast-grep-ignore", "// ast-grep-ignore: core-no-ui"):
            with self.subTest(comment):
                code, out = self.run_rule(f"import Foundation\n{comment}\nimport SwiftUI\n")
                self.assertEqual((code, "Sources/Core/a.swift:2" in out), (1, True), out)

    def test_a_rule_without_severity_still_blocks(self):
        for severity in ("", "severity: off\n"):
            code, out = self.run_rule("import SwiftUI\n", RULE.replace("severity: error\n", severity))
            self.assertEqual((code, "Sources/Core/a.swift:1" in out), (1, True), out)

    def test_files_git_ignores_are_scanned(self):
        root = project({"Sources/Core/a.swift": "import SwiftUI\n", ".gitignore": "Sources/\n"}, "module-duty", {"rules/core-no-ui.yml": RULE})
        self.addCleanup(shutil.rmtree, root, True)
        subprocess.run(["git", "init", "-q"], cwd=root, check=True)  # ignore files only count inside a repository
        code, out = check(root)
        self.assertEqual((code, "Sources/Core/a.swift:1" in out), (1, True), out)

    def test_a_rule_that_covers_no_file_is_blocked(self):
        code, out = self.run_rule("import Foundation\n", path="Sources/Kernel/a.swift")
        self.assertEqual((code, "core-no-ui" in out), (1, True), out)

    def test_every_directory_of_a_rule_must_still_exist(self):
        moved = {"Sources/Kernel2/b.swift": "import SwiftUI\n"}
        for name, files in {"on one line": "files: ['Sources/Core/**', \"Sources/Kernel/**\"]  # both\n", "in braces": "files: ['Sources/{Core,Kernel}/**']\n", "key with a space": "files : ['Sources/Core/**', 'Sources/Kernel/**']\n", "quoted key": "\"files\":\n- Sources/{Core,Kernel}/**\n", "one per line": "files:\n  - Sources/Core/**  # core\n\n# moved often\n  - 'Sources/Kernel/**'\n"}.items():
            with self.subTest(name):
                rule = RULE.replace("files: ['Sources/Core/**']\n", files)
                code, out = self.run_rule("import Foundation\n", rule, **moved)
                self.assertEqual((code, "Sources/Kernel 一个文件都没管到" in out, "Sources/Core 一个" in out), (1, True, False), out)
                code, out = self.run_rule("import Foundation\n", rule, **{"Sources/Kernel/b.swift": "import Foundation\n"})
                self.assertEqual(code, 0, out)

    def test_a_directory_the_rule_ignores_on_purpose_is_not_missing(self):
        rule = RULE.replace("files: ['Sources/Core/**']\n", "files: ['Sources/{Core,App}/**']\nignores: ['Sources/App/**']\n")
        code, out = self.run_rule("import Foundation\n", rule, **{"Sources/App/b.swift": "import SwiftUI\n"})
        self.assertEqual(code, 0, out)

    def test_a_file_extension_nobody_uses_is_not_a_missing_directory(self):
        rule = RULE.replace("Sources/Core/**", "Sources/Core/**/*.{swift,swiftinterface}")
        code, out = self.run_rule("import Foundation\n", rule)
        self.assertEqual(code, 0, out)

    def test_files_written_in_a_way_it_cannot_read_are_a_check_error(self):
        rule = RULE.replace("files: ['Sources/Core/**']\n", "files:\n  - glob: Sources/Core/**\n    caseInsensitive: true\n")
        code, out = self.run_rule("import Foundation\n", rule)
        self.assertEqual((code, "files" in out), (2, True), out)

    def test_a_rule_file_named_yaml_counts(self):
        code, out = once({"Sources/Core/a.swift": "import SwiftUI\n"}, "module-duty", {"rules/core-no-ui.yml": RULE.replace("SwiftUI", "AppKit"), "rules/z.yaml": RULE.replace("core-no-ui", "z")})
        self.assertEqual(code, 1, out)

    def test_broken_or_absent_rules_are_a_check_error(self):
        self.assertEqual(self.run_rule("import Foundation\n", "id: core-no-ui\nlanguage: [")[0], 2)
        root = project({"Sources/Core/a.swift": ""}, "module-duty", {})
        for f in glob.glob(f"{root}/{AT}/rules/*"):
            os.remove(f)
        self.assertEqual(check(root)[0], 2)
        shutil.rmtree(root)


CLI = """#!/bin/sh
case "$1" in
  run) printf 'Run a task\\n\\nOptions:\\n  {wait} <secs>  Seconds to wait\\n' ;;
  *) printf 'Tool\\n\\nCommands:\\n  run   Run a task\\n  help  Print help\\n\\nOptions:\\n  -h\\n' ;;
esac
# {inside}
"""


class Interface(unittest.TestCase):
    """U4."""

    def setUp(self):
        self.root = project({"tool": CLI.format(wait="--wait", inside="v1")}, "interface", {})
        self.addCleanup(shutil.rmtree, self.root, True)
        self.export = f"{self.root}/{AT}/export.sh"
        with open(self.export, "w") as f:
            f.write(f'exec sh "$(dirname "$0")/export-cli.sh" ./tool\n')
        with open(f"{self.root}/{AT}/interface.txt", "w") as f:
            f.write(subprocess.run(["sh", self.export], cwd=self.root, capture_output=True, text=True, check=True).stdout)

    def change(self, **kw):
        with open(f"{self.root}/tool", "w") as f:
            f.write(CLI.format(**{"wait": "--wait", "inside": "v1", **kw}))

    def test_an_inside_change_passes(self):
        self.assertEqual(check(self.root)[0], 0)
        self.change(inside="v2")
        self.assertEqual(check(self.root)[0], 0)

    def test_a_renamed_option_is_blocked_until_the_baseline_moves(self):
        self.change(wait="--wait-secs")
        code, out = check(self.root)
        self.assertEqual((code, "--wait-secs" in out, "interface.txt:" in out), (1, True, True), out)

    def test_a_tool_that_ignores_unknown_subcommands_does_not_loop(self):
        with open(f"{self.root}/tool", "w") as f:
            f.write("#!/bin/sh\nprintf 'Tool\\n\\nCommands:\\n  run   Run a task\\n'\n")
        out = subprocess.run(["sh", self.export], cwd=self.root, capture_output=True, text=True, timeout=20).stdout
        self.assertEqual(out.count("## "), 2, out)

    def test_subcommands_listed_with_a_colon_are_exported(self):
        with open(f"{self.root}/tool", "w") as f:
            f.write(CLI.format(wait="--wait", inside="v1").replace("  run   Run", "  run:  Run"))
        out = subprocess.run(["sh", self.export], cwd=self.root, capture_output=True, text=True).stdout
        self.assertIn("--wait", out)

    def test_a_subcommand_listed_with_its_alias_is_exported(self):
        for listed in ("  run|r   Run", "  run, r  Run"):
            with self.subTest(listed):
                with open(f"{self.root}/tool", "w") as f:
                    f.write(CLI.format(wait="--wait", inside="v1").replace("  run   Run", listed))
                out = subprocess.run(["sh", self.export], cwd=self.root, capture_output=True, text=True).stdout
                self.assertIn("--wait", out)

    def test_a_subcommand_with_a_colon_in_its_name_keeps_it(self):
        tool = """#!/bin/sh
case "$1" in
auth:login) printf 'Log in\\n\\nOptions:\\n  --token\\n' ;;
auth) printf 'Auth\\n\\nOptions:\\n  --who\\n' ;;
*) printf 'Tool\\n\\nCommands:\\n  auth        About auth\\n  auth:login  Log in\\n' ;;
esac
"""
        with open(f"{self.root}/tool", "w") as f:
            f.write(tool)
        out = subprocess.run(["sh", self.export], cwd=self.root, capture_output=True, text=True).stdout
        self.assertEqual(("--token" in out, out.count("## ./tool auth\n")), (True, 1), out)

    def test_no_interface_or_no_baseline_is_a_check_error(self):
        os.remove(f"{self.root}/tool")
        self.assertEqual(check(self.root)[0], 2)
        self.change()
        open(f"{self.root}/{AT}/interface.txt", "w").close()
        self.assertEqual(check(self.root)[0], 2)
        os.remove(f"{self.root}/{AT}/interface.txt")
        self.assertEqual(check(self.root)[0], 2)


KINDS = "密码和验证码 登录凭证 密钥 正文 推送载荷 整个请求或响应 邮箱、手机号、人名 设备标识 文件名和路径 搜索词 位置 带参数的链接 原始报错".split()
# One call per exit in the template's exits.tsv: an exit the source never uses is a check error.
EVERY_EXIT = 'Log.info("n \\(a.count)"); print("x"); NSLog("x"); os_log("x")\n'


class NoLeak(unittest.TestCase):
    def run_on(self, source, kinds=None, config=None, args=(), path="Sources/A.swift"):
        """Every kind is decided as sensitive unless `kinds` says otherwise; None leaves the kind out."""
        decided = {**{k: "敏感" for k in KINDS}, **(kinds or {})}
        table = "".join(f"{k}\t{d}\t用户\t\n" for k, d in decided.items() if d)
        root = project({path: source}, "no-leak", {"kinds.tsv": table, **(config or {})})
        try:
            r = subprocess.run(["sh", f"{AT}/check.sh", *args], cwd=root, capture_output=True, text=True)
            return r.returncode, r.stdout + r.stderr
        finally:
            shutil.rmtree(root, ignore_errors=True)

    def expect(self, code, source, **kw):
        got, out = self.run_on(source, **kw)
        self.assertEqual(got, code, out)
        return out

    def test_sensitive_content_in_a_log_is_blocked_with_its_line(self):
        for line in (
            'Log.info("t=\\(user.token)")',
            'Log.info("t=\\(\n  self.password\n)")',
            'Log.debug("b=\\(String(data: body, encoding: .utf8) ?? "")")',
            'NSLog("%@", email)',
            'Log.info("\\(deviceId)")',
            'Log.info("\\(token.prefix(8))")',
            '#if DEBUG\nLog.info("x")\n#else\nLog.info("\\(token)")\n#endif',
            'Log.info("x", log: token)',
            'Log.info("\\(user.displayName())")',
            'Log.info("\\(token.trimmingCharacters(in: .whitespaces))")',
            'Log.info("\\(password.replacingOccurrences(of: "a", with: "b"))")',
            'Log.info("\\(token.data(using: .utf8)!.base64EncodedString())")',
            'Log.info("\\(keychain.token(for: id))")',
            'Log.info("\\(token.dropFirst())")',
            'Log.info("\\(String(token.reversed()))")',
            'Log.info("\\(token.utf8)")',
            'Log.info("\\(token.split(separator: ".").first)")',
            '#if !DEBUG\nLog.info("\\(token)")\n#endif',
            '#if DEBUG || BETA\nLog.info("\\(token)")\n#endif',
            'Log.info(#"t=\\#(token)"#)',
            '/* a /* b */ c */ Log.info("\\(token)")',
        ):
            with self.subTest(line):
                self.assertIn("Sources/A.swift:", self.expect(1, EVERY_EXIT + line + "\n"))

    def test_objective_c_is_read_in_every_kind_of_file(self):
        config = {"exits.tsv": "NSLog\t\\bNSLog\\s*\\(\tany\n"}
        for path in ("Sources/A.m", "Sources/A.mm", "Sources/A.h"):
            for line in ('NSLog(@"%@", self.token);', 'NSLog(@"%@", [self token]);', 'NSLog(@"%@", [store read:token]);', 'NSLog(@"%@", flag ? [self token] : @"");'):
                with self.subTest(path=path, line=line):
                    self.expect(1, line + "\n", path=path, config=config)
        for line in ('NSLog(@"%lu", (unsigned long)[token length]);', 'NSLog(@"%lu", [[self token] length]);', 'NSLog(@"token");'):
            with self.subTest(line):
                self.expect(0, line + "\n", path="Sources/A.m", config=config)

    def test_an_objective_c_exit_that_ends_in_a_colon_is_read_to_its_bracket(self):
        config = {"exits.tsv": "AppLog\t\\[AppLog\\s+info\\s*:\tobjc\n"}
        self.expect(1, '[AppLog info:self.token];\n', path="Sources/A.m", config=config)
        self.expect(0, '[AppLog info:@"x"]; [self send:token];\n', path="Sources/A.m", config=config)

    def test_only_directories_named_in_skip_are_skipped(self):
        for path, code in (("Sources/Tests/B.swift", 0), ("Sources/TestsHelper/B.swift", 1)):
            with self.subTest(path):
                root = project({"Sources/A.swift": EVERY_EXIT, path: 'print("\\(token)")\n'}, "no-leak", {"kinds.tsv": "".join(f"{k}\t敏感\t用户\t\n" for k in KINDS)})
                try:
                    got, out = check(root)
                    self.assertEqual(got, code, out)
                finally:
                    shutil.rmtree(root, ignore_errors=True)

    def test_a_directory_it_cannot_open_is_a_check_error(self):
        root = project({"Sources/A.swift": EVERY_EXIT, "Sources/Locked/B.swift": ""}, "no-leak", {"kinds.tsv": "".join(f"{k}\t敏感\t用户\t\n" for k in KINDS)})
        locked = os.path.join(root, "Sources/Locked")
        try:
            os.chmod(locked, 0)
            self.assertEqual(check(root)[0], 2)
        finally:
            os.chmod(locked, 0o755)
            shutil.rmtree(root, ignore_errors=True)

    def test_a_file_it_cannot_decode_is_a_check_error(self):
        root = project({"Sources/A.swift": EVERY_EXIT}, "no-leak", {"kinds.tsv": "".join(f"{k}\t敏感\t用户\t\n" for k in KINDS)})
        try:
            with open(os.path.join(root, "Sources/B.swift"), "wb") as f:
                f.write(b'print("\xff\xfe")\n')
            self.assertEqual(check(root)[0], 2)
        finally:
            shutil.rmtree(root, ignore_errors=True)

    def test_lengths_types_comments_and_debug_only_lines_pass(self):
        for line in (
            'Log.info("n=\\(token.count) e=\\(token.isEmpty)")',
            '// Log.info("\\(token)")',
            'Log.info("token missing")',
            'Log.info("\\(token == nil)")',
            '#if DEBUG\nLog.info("\\(token)")\n#endif',
            'Log.info("\\(hasToken) \\(uuid)")',
            "send(token)",
            'Log.info("\\(type(of: token))")',
            'Log.info("\\(token.hasPrefix("a")) \\(token.contains("b")) \\(token.expires(in: 3)) \\(response.statusCode(for: x))")',
            '/* Log.info("\\(token)") /* b */ Log.info("\\(token)") */',
        ):
            with self.subTest(line):
                self.expect(0, EVERY_EXIT + line + "\n")

    def test_a_kind_nobody_decided_is_a_check_error(self):
        for decision in ("待定", None, "也许"):
            with self.subTest(decision):
                self.expect(2, EVERY_EXIT, kinds={"设备标识": decision})
        self.expect(2, EVERY_EXIT, config={"kinds.tsv": "".join(f"{k}\t敏感\t听说\t\n" for k in KINDS)})

    def test_a_kind_decided_as_allowed_passes(self):
        self.expect(0, EVERY_EXIT + 'Log.info("\\(deviceId)")\n', kinds={"设备标识": "允许"})

    def test_reading_nothing_or_a_broken_config_is_a_check_error(self):
        self.expect(2, "let a = 1\n")
        for config in ({"project.json": '{"sources":["Sources","Gone"],"skip":[]}'}, {"project.json": '{"sources":["Gone"],"skip":[]}'}, {"names.tsv": "写错的类\tx\n"}, {"project.json": "{"}):
            with self.subTest(config):
                self.expect(2, EVERY_EXIT, config=config)

    def test_an_exit_the_source_no_longer_has_is_a_check_error(self):
        self.expect(2, EVERY_EXIT, config={"exits.tsv": "Log\t\\bLog\\.info\\(\tswift\nOld\t\\bOldLog\\(\tswift\n"})

    def test_an_accepted_leak_passes_once_and_a_second_copy_is_blocked(self):
        leak = 'Log.info("\\(token)")\n'
        out = self.expect(0, EVERY_EXIT + leak, args=["--fingerprints"])
        accepted = {"existing.tsv": next(x for x in out.splitlines() if x.count("\t") == 3) + "\n"}
        self.expect(0, "\n\n" + EVERY_EXIT + leak, config=accepted)
        self.expect(1, EVERY_EXIT + leak + leak, config=accepted)
        self.expect(1, EVERY_EXIT + leak, config=accepted, args=["--all"])

    def test_only_a_mask_the_project_lists_counts(self):
        source = EVERY_EXIT + 'Log.info("\\(mask(token))")\n'
        self.expect(1, source)
        self.expect(0, source, config={"safe.tsv": "\\bmask\\([^()]*\\)\t遮盖\n"})


if __name__ == "__main__":
    unittest.main()
