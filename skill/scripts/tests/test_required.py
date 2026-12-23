"""Tests of skill/scripts/required.py: python3 -I -m unittest discover skill/scripts/tests

Each test builds a project in a temp dir with a fake `av` (it prints a prepared `list --json`)
and a `tests.sh` that points at a real record from records/ (taken from real runs of
xcodebuild, cargo test, node --test and pytest).
"""

import json
import os
import shutil
import subprocess
import sys
import tempfile
import unittest

HERE = os.path.dirname(os.path.abspath(__file__))
SCRIPT = os.path.join(os.path.dirname(HERE), "required.py")
RECORDS = os.path.join(HERE, "records")


def constraint(cid, kind, **fields):
    c = {
        "id": cid,
        "type": kind,
        "path": f".agents/verify/constraints/{cid}",
        "constraint": f"{cid} 的要求",
        "why": "w",
        "command": None,
        "setup": None,
        "skip_when": None,
        "update_when": None,
        "remove_when": None,
        "existing": None,
        "gaps": None,
        "tests": None,
    }
    c.update(fields)
    return c


class Project:
    def __init__(self, constraints, tests_sh=None, av_exit=0):
        self.dir = tempfile.mkdtemp(prefix="required-")
        self.root = os.path.join(self.dir, "repo")
        self.out = os.path.join(self.dir, "out")
        os.makedirs(os.path.join(self.root, ".agents", "verify"))
        listing = os.path.join(self.dir, "list.json")
        with open(listing, "w") as f:
            json.dump(constraints, f)
        self.av = os.path.join(self.dir, "av")
        with open(self.av, "w") as f:
            f.write(f"#!/bin/sh\ncat '{listing}'\nexit {av_exit}\n")
        os.chmod(self.av, 0o755)
        if tests_sh is not None:
            self.write(".agents/verify/tests.sh", tests_sh)

    def write(self, rel, text):
        p = os.path.join(self.root, rel)
        os.makedirs(os.path.dirname(p), exist_ok=True)
        with open(p, "w") as f:
            f.write(text)

    def record(self, name, as_name=None):
        dst = os.path.join(self.root, as_name or name)
        shutil.copy(os.path.join(RECORDS, name), dst)
        return as_name or name

    def run(self, *extra):
        r = subprocess.run(
            [sys.executable, "-I", SCRIPT, "--root", self.root, "--out", self.out, "--av", self.av, *extra],
            capture_output=True,
            text=True,
        )
        return r

    def tsv(self):
        with open(os.path.join(self.out, "results.tsv")) as f:
            return [l.split("\t") for l in f.read().splitlines()[1:]]

    def close(self):
        shutil.rmtree(self.dir, ignore_errors=True)


def tests_sh(*records, exit_code=0, counter=None):
    lines = ["#!/bin/sh"]
    if counter:
        lines.append(f"echo x >> '{counter}'")
    lines += [f"touch '{p}'" for p, f in records]  # a real run writes its record now
    lines += [f"echo 'record={p} format={f}'" for p, f in records]
    lines.append(f"exit {exit_code}")
    return "\n".join(lines) + "\n"


class Base(unittest.TestCase):
    def project(self, *a, **k):
        p = Project(*a, **k)
        self.addCleanup(p.close)
        return p


class U1OneRunForAll(Base):
    def test_u1_a_thousand_constraints_run_the_tests_once(self):
        counter = tempfile.mktemp()
        self.addCleanup(lambda: os.path.exists(counter) and os.remove(counter))
        cs = [constraint(f"t/c{i:04d}", "test", tests=["av_todo_open_count_a"]) for i in range(1000)]
        p = self.project(cs)
        p.write("r.xml", "<testsuite><testcase name='av_todo_open_count_a'/></testsuite>")
        p.write(".agents/verify/tests.sh", tests_sh(("r.xml", "junit"), counter=counter))
        r = p.run()
        self.assertEqual(r.returncode, 0, r.stdout + r.stderr)
        with open(counter) as f:
            self.assertEqual(len(f.read().splitlines()), 1)
        with open(os.path.join(p.out, "pass.txt")) as f:
            self.assertEqual(len(f.read().splitlines()), 1000)
        self.assertIn("test 1000 条｜过 1000｜拦 0｜出错 0", r.stdout)
        self.assertIn(" record <编号> $(cat ", r.stdout)


class U2Codes(Base):
    def test_script_usage_when_tests_sh_is_missing(self):
        p = self.project([constraint("t/a", "test", tests=["av_x"])])
        r = p.run()
        self.assertEqual(r.returncode, 3)
        self.assertIn("[script-usage]", r.stderr)
        self.assertIn("tests.sh", r.stderr)

    def test_script_usage_when_av_refuses(self):
        p = self.project([], av_exit=3)
        r = p.run()
        self.assertEqual(r.returncode, 3)
        self.assertIn("av list --json 失败", r.stderr)

    def test_script_usage_for_an_unknown_or_optional_only(self):
        p = self.project([constraint("u/a", "device-flow", command="true")])
        self.assertIn("没有这条约束", p.run("--only", "x/y").stderr)
        self.assertIn("不归批量脚本跑", p.run("--only", "u/a").stderr)

    def test_static_pass_and_block_with_locations(self):
        p = self.project(
            [
                constraint("s/ok", "static", command="true"),
                constraint(
                    "s/no",
                    "static",
                    command="printf 'no-ui: 界面框架进了 Core\\nCore/B.swift:7 import SwiftUI\\nCore/A.swift:42 调用了 UIColor\\n'; exit 1",
                ),
            ]
        )
        r = p.run()
        self.assertEqual(r.returncode, 1, r.stdout)
        self.assertIn("static  s/no  [static-block]", r.stdout)
        self.assertIn("  Core/A.swift:42  调用了 UIColor", r.stdout)
        self.assertIn("约束原文：s/no 的要求", r.stdout)
        self.assertIn("→ 改代码", r.stdout)
        with open(os.path.join(p.out, "pass.txt")) as f:
            self.assertEqual(f.read(), "s/ok\n")
        rows = p.tsv()
        self.assertIn(["s/ok", "static", "过", "", "", "", "", "", ""], rows)
        self.assertTrue(any(r[0] == "s/no" and r[4] == "Core/A.swift:42" for r in rows))

    def test_static_broken(self):
        p = self.project([constraint("s/gone", "static", command="echo 'python3: not found' >&2; exit 127")])
        r = p.run()
        self.assertEqual(r.returncode, 2)
        self.assertIn("[static-broken]", r.stdout)
        self.assertIn("退出码 127", r.stdout)
        self.assertIn("修不了才登记跑不了", r.stdout)

    def test_run_failed_is_one_entry_and_static_still_judged(self):
        cs = [constraint(f"t/c{i}", "test", tests=["av_x"]) for i in range(3)]
        cs.append(constraint("s/ok", "static", command="true"))
        p = self.project(cs, tests_sh="#!/bin/sh\necho 'error: could not compile'\nexit 101\n")
        r = p.run()
        self.assertEqual(r.returncode, 2, r.stdout)
        self.assertEqual(r.stdout.count("[run-failed]"), 1, r.stdout)
        self.assertIn("test  全部 3 条  [run-failed]", r.stdout)
        self.assertIn("could not compile", r.stdout)
        self.assertIn("过 1｜拦 0｜出错 3", r.stdout)
        self.assertIn(["s/ok", "static", "过", "", "", "", "", "", ""], p.tsv())

    def test_run_failed_when_the_record_has_no_test(self):
        # cargo writes its compile error into the record file and exits 101: one run-failed, not
        # a test-missing per constraint.
        cs = [constraint(f"t/c{i}", "test", tests=["av_x"]) for i in range(2)]
        p = self.project(cs)
        p.write("out.txt", "error[E0425]: cannot find value `x`\nerror: could not compile `sp`\n")
        p.write(".agents/verify/tests.sh", "#!/bin/sh\necho 'error: could not compile'\n" + tests_sh(("out.txt", "cargo-text"), exit_code=101).split("\n", 1)[1])
        r = p.run()
        self.assertEqual(r.returncode, 2, r.stdout)
        self.assertEqual(r.stdout.count("[run-failed]"), 1, r.stdout)
        self.assertNotIn("test-missing", r.stdout)
        p.write(".agents/verify/tests.sh", tests_sh(("out.txt", "cargo-text")))
        self.assertIn("[record-unreadable]", p.run().stdout)

    def test_record_unreadable(self):
        p = self.project([constraint("t/a", "test", tests=["av_x"])], tests_sh="#!/bin/sh\necho done\n")
        r = p.run()
        self.assertEqual(r.returncode, 2)
        self.assertIn("[record-unreadable]", r.stdout)
        p2 = self.project(
            [constraint("t/a", "test", tests=["av_x"])], tests_sh="#!/bin/sh\necho 'record=nowhere.xml format=junit'\n"
        )
        r2 = p2.run()
        self.assertIn("[record-unreadable]", r2.stdout)
        self.assertIn("记录不存在：nowhere.xml", r2.stdout)

    def test_test_codes_from_junit(self):
        p = self.project(
            [
                constraint("t/ok", "test", tests=["av_todo_open_count_skipped"]),
                constraint("t/fail", "test", tests=["av_todo_open_count_fails"]),
                constraint("t/todo", "test", tests=["av_todo_open_count_todo"]),
                constraint("t/miss", "test", tests=["av_todo_open_count_renamed"]),
            ]
        )
        rec = p.record("node-junit.xml")
        p.write(".agents/verify/tests.sh", tests_sh((rec, "junit"), exit_code=1))
        r = p.run()
        self.assertEqual(r.returncode, 1, r.stdout)
        out = r.stdout
        self.assertIn("t/ok  [test-skipped]", out)
        self.assertIn("t/fail  [test-failed]", out)
        self.assertIn("1 == 2", out)
        self.assertIn("t/todo  [test-expected-failure]", out)
        self.assertIn("t/miss  [test-missing]", out)
        self.assertIn("av_todo_open_count_renamed  没有执行", out)
        self.assertIn("更新名单并 av record --change", out)

    def test_ambiguous_and_empty_list_are_errors(self):
        p = self.project(
            [
                constraint("t/dup", "test", tests=["av_dup"]),
                constraint("t/empty", "test", tests=[]),
            ]
        )
        p.write(
            "dup.xml",
            '<testsuites><testsuite><testcase classname="A" name="av_dup"/>'
            '<testcase classname="B" name="av_dup"/></testsuite></testsuites>',
        )
        p.write(".agents/verify/tests.sh", tests_sh(("dup.xml", "junit")))
        r = p.run()
        self.assertEqual(r.returncode, 2, r.stdout)
        self.assertIn("t/dup  [test-ambiguous]", r.stdout)
        self.assertIn("t/empty  [test-empty-list]", r.stdout)

    def test_block_and_error_on_one_constraint_counts_as_error(self):
        p = self.project([constraint("t/both", "test", tests=["av_dup", "av_gone"])])
        p.write(
            "dup.xml",
            '<testsuites><testsuite><testcase name="av_dup"/><testcase name="av_dup"/></testsuite></testsuites>',
        )
        p.write(".agents/verify/tests.sh", tests_sh(("dup.xml", "junit")))
        r = p.run()
        self.assertEqual(r.returncode, 2)
        self.assertIn("拦 0｜出错 1", r.stdout)
        self.assertIn("t/both  [test-ambiguous, test-missing]", r.stdout)

    def test_pytest_junit(self):
        p = self.project([constraint("t/py", "test", tests=["test_av_todo_open_count_a", "test_av_todo_open_count_b"])])
        rec = p.record("pytest-junit.xml")
        p.write(".agents/verify/tests.sh", tests_sh((rec, "junit")))
        r = p.run()
        self.assertEqual(r.returncode, 1)
        self.assertIn("test_av_todo_open_count_b  跳过", r.stdout)


class ReviewFindings(Base):
    def test_a_record_left_from_an_earlier_run_is_not_this_run(self):
        p = self.project([constraint("c/ok", "test", tests=["av_todo_open_count_a"])])
        rec = p.record("cargo.txt")
        os.utime(os.path.join(p.root, rec), (1, 1))
        p.write(".agents/verify/tests.sh", f"#!/bin/sh\necho 'error: could not compile'\necho 'record={rec} format=cargo-text'\nexit 101\n")
        r = p.run()
        self.assertEqual(r.returncode, 2, r.stdout)
        self.assertIn("[run-failed]", r.stdout)
        self.assertIn("这次运行之前写的", r.stdout)
        self.assertFalse(os.path.exists(os.path.join(p.out, "pass.txt")))

    def test_one_stack_failing_to_build_is_a_run_error(self):
        p = self.project(
            [
                constraint("w/ok", "test", tests=["av_todo_open_count_fails"]),
                constraint("r/ok", "test", tests=["av_todo_open_count_a"]),
            ]
        )
        web = p.record("node-junit.xml")
        p.write("rs.txt", "error: could not compile `sp` (lib) due to 1 previous error\n")
        p.write(".agents/verify/tests.sh", tests_sh((web, "junit"), ("rs.txt", "cargo-text"), exit_code=101))
        r = p.run()
        self.assertEqual(r.returncode, 2, r.stdout)
        self.assertEqual(r.stdout.count("[run-failed]"), 1)
        self.assertIn("could not compile", r.stdout)
        self.assertNotIn("test-missing", r.stdout)

    def test_cargo_should_panic_and_pytest_xfail(self):
        p = self.project([constraint("c/p", "test", tests=["av_panics"]), constraint("c/x", "test", tests=["test_av_xf"])])
        p.write("c.txt", "test av_panics - should panic ... ok\n")
        p.write("x.xml", '<testsuites><testsuite><testcase name="test_av_xf"><skipped type="pytest.xfail" message="known"/></testcase></testsuite></testsuites>')
        p.write(".agents/verify/tests.sh", tests_sh(("c.txt", "cargo-text"), ("x.xml", "junit")))
        r = p.run()
        self.assertEqual(r.returncode, 1, r.stdout)
        self.assertNotIn("c/p", r.stdout)
        self.assertIn("c/x  [test-expected-failure]", r.stdout)

    def test_only_given_twice_keeps_both(self):
        p = self.project([constraint("s/a", "static", command="true"), constraint("s/b", "static", command="true"), constraint("s/c", "static", command="exit 1")])
        r = p.run("--only", "s/a", "--only", "s/b")
        self.assertEqual(r.returncode, 0, r.stdout)
        self.assertIn("static 2 条", r.stdout)

    def test_bad_out_and_nothing_to_run_are_usage_and_keep_old_evidence(self):
        p = self.project([constraint("s/a", "static", command="true")])
        self.assertEqual(p.run().returncode, 0)
        self.assertEqual(p.run("--only", "x/y").returncode, 3)
        self.assertTrue(os.path.exists(os.path.join(p.out, "pass.txt")))
        p.write("file", "x")
        r = subprocess.run([sys.executable, "-I", SCRIPT, "--root", p.root, "--out", os.path.join(p.root, "file"), "--av", p.av], capture_output=True, text=True)
        self.assertEqual(r.returncode, 3, r.stderr)
        empty = self.project([constraint("u/a", "device-flow", command="true")])
        r = empty.run()
        self.assertEqual(r.returncode, 3)
        self.assertNotIn(" record ", r.stdout)


class EveryPlatform(Base):
    """One record per platform, the same test in each: it has to pass on every one."""

    def run_with(self, ios, macos):
        p = self.project([constraint("core/same", "test", tests=["av_same"])])
        for name, inner in (("ios.xml", ios), ("macos.xml", macos)):
            p.write(name, f"<testsuites><testsuite>{inner}</testsuite></testsuites>")
        p.write(".agents/verify/tests.sh", tests_sh(("ios.xml", "junit"), ("macos.xml", "junit"), exit_code=int("<failure" in ios + macos)))
        return p.run()

    PASS = '<testcase name="av_same"/>'

    def test_passing_on_every_platform_passes(self):
        r = self.run_with(self.PASS, self.PASS)
        self.assertEqual(r.returncode, 0, r.stdout)

    def test_failing_on_either_platform_blocks_and_names_the_record(self):
        fail = '<testcase name="av_same"><failure message="1 != 2"/></testcase>'
        for ios, macos, bad in ((fail, self.PASS, "ios.xml"), (self.PASS, fail, "macos.xml")):
            r = self.run_with(ios, macos)
            self.assertEqual(r.returncode, 1, r.stdout)
            self.assertIn("core/same  [test-failed]", r.stdout)
            self.assertIn(f"失败（记录 {bad}）：1 != 2", r.stdout)

    def test_skipped_on_one_platform_blocks(self):
        r = self.run_with(self.PASS, '<testcase name="av_same"><skipped/></testcase>')
        self.assertEqual(r.returncode, 1, r.stdout)
        self.assertIn("跳过（记录 macos.xml）", r.stdout)

    def test_a_platform_that_never_ran_is_a_run_error(self):
        # macOS failed to build and printed no record; iOS alone passing is not enough.
        p = self.project([constraint("core/same", "test", tests=["av_same"])])
        p.write("ios.xml", f"<testsuites><testsuite>{self.PASS}</testsuite></testsuites>")
        p.write(".agents/verify/tests.sh", tests_sh(("ios.xml", "junit"), exit_code=65))
        r = p.run()
        self.assertEqual(r.returncode, 2, r.stdout)
        self.assertIn("[run-failed]", r.stdout)
        self.assertIn("没有失败的测试", r.stdout)

    def test_an_unnamed_failure_does_not_stand_in_for_a_platform_that_never_ran(self):
        # iOS has a failing test nobody named; Android did not compile and printed no record.
        p = self.project([constraint("core/same", "test", tests=["av_same"]), constraint("core/two", "test", tests=["av_two"])])
        other = '<testcase name="other"><failure message="x"/></testcase><testcase name="av_two"/>'
        p.write("ios.xml", f"<testsuites><testsuite>{self.PASS}{other}</testsuite></testsuites>")
        p.write(".agents/verify/tests.sh", tests_sh(("ios.xml", "junit"), exit_code=1))
        r = p.run()
        self.assertEqual(r.returncode, 2, r.stdout)
        self.assertIn("[run-failed]", r.stdout)
        self.assertIn("other", r.stdout)
        # One constraint tried alone is judged by its own tests.
        self.assertEqual(p.run("--only", "core/same").returncode, 0)

    def test_twice_in_one_record_is_still_ambiguous(self):
        r = self.run_with(self.PASS * 2, self.PASS)
        self.assertEqual(r.returncode, 2, r.stdout)
        self.assertIn("[test-ambiguous]", r.stdout)


class U3Xcresult(Base):
    def test_swift_test_with_arguments_is_listed_without_its_labels(self):
        def case(name, result):
            return {"nodeType": "Test Case", "name": name, "result": result}

        nodes = [case("av_formats(_:)", "Passed"), case("av_waits(_:reason:)", "Failed"), case("av_plain()", "Passed")]
        p = self.project([constraint("t/ok", "test", tests=["av_formats", "av_plain"]), constraint("t/bad", "test", tests=["av_waits"])])
        p.write("r.json", json.dumps({"testNodes": nodes}))
        p.write(".agents/verify/tests.sh", tests_sh(("r.json", "xcresult"), exit_code=65))
        p.run()
        rows = {(r[0], r[2], r[3]) for r in p.tsv()}
        self.assertIn(("t/ok", "过", ""), rows)
        self.assertIn(("t/bad", "拦", "test-failed"), rows)

    def test_u3_skipped_and_expected_failure_block(self):
        p = self.project(
            [
                constraint("x/pass", "test", tests=["test_av_todo_open_count_a", "av_todo_open_count_st"]),
                constraint("x/skip", "test", tests=["test_av_todo_open_count_skip"]),
                constraint("x/disabled", "test", tests=["av_todo_open_count_dis"]),
                constraint("x/known", "test", tests=["av_todo_open_count_known"]),
                constraint("x/fail", "test", tests=["test_av_todo_open_count_fails"]),
            ]
        )
        rec = p.record("xcresult.json")
        p.write(".agents/verify/tests.sh", tests_sh((rec, "xcresult"), exit_code=65))
        r = p.run()
        out = r.stdout
        self.assertEqual(r.returncode, 1, out)
        self.assertIn("x/skip  [test-skipped]", out)
        self.assertIn("x/disabled  [test-skipped]", out)
        self.assertIn("x/known  [test-expected-failure]", out)
        self.assertIn("x/fail  [test-failed]", out)
        self.assertIn("open count", out)
        self.assertNotIn("x/pass", out)
        self.assertTrue(os.path.exists(os.path.join(p.out, "test-record-1.json")))


class U4Cargo(Base):
    def test_u4_cargo_names_and_missing(self):
        p = self.project(
            [
                constraint("c/ok", "test", tests=["av_todo_open_count_a", "av_lib_inner_ok"]),
                constraint("c/ignored", "test", tests=["av_todo_open_count_b"]),
                constraint("c/fail", "test", tests=["av_todo_open_count_c"]),
                constraint("c/none", "test", tests=["av_todo_open_count_zero"]),
            ]
        )
        rec = p.record("cargo.txt")
        p.write(".agents/verify/tests.sh", tests_sh((rec, "cargo-text"), exit_code=101))
        r = p.run()
        out = r.stdout
        self.assertEqual(r.returncode, 1, out)
        self.assertIn("c/ignored  [test-skipped]", out)
        self.assertIn("c/fail  [test-failed]", out)
        self.assertIn("left: 1", out)
        self.assertIn("c/none  [test-missing]", out)
        self.assertNotIn("c/ok", out)


class NextStep(Base):
    """The output ends with commands that can be run as they are."""

    def commands(self, r):
        return [l.split("：", 1)[-1].strip() for l in r.stdout.splitlines() if "record 1222-01" in l]

    def test_u7_all_pass_gives_one_command(self):
        p = self.project([constraint("a/x", "static", command="true"), constraint("a/y", "static", command="true")])
        r = p.run("--run", "1222-01")
        self.assertEqual(r.returncode, 0, r.stdout + r.stderr)
        (cmd,) = self.commands(r)
        self.assertIn("--pass", cmd)
        # The command, run by a shell with a fake av on PATH, names every constraint and real evidence.
        shown = subprocess.run(["sh", "-c", cmd.replace(p.av, "printf '%s\\n'", 1)], capture_output=True, text=True).stdout.split()
        self.assertEqual(shown[2:6], ["record", "1222-01", "a/x", "a/y"])
        self.assertTrue(os.path.isfile(os.path.join(shown[-1], "results.tsv")))

    def test_u7_block_says_rerun_and_shows_when_the_constraint_is_outdated(self):
        p = self.project([
            constraint("a/bad", "static", command="echo 坏了; exit 1", update_when="换了存储", remove_when="不再有存储"),
            constraint("a/ok", "static", command="true"),
        ])
        r = p.run("--run", "1222-01")
        self.assertEqual(r.returncode, 1)
        self.assertIn("该更新：换了存储", r.stdout)
        self.assertIn("该删除：不再有存储", r.stdout)
        self.assertIn("整批重跑：python3 -I ", r.stdout)
        # The change may be exactly what makes the constraint outdated: not "change the code" alone.
        arrow = next(l for l in r.stdout.splitlines() if l.strip().startswith("→"))
        self.assertIn("改约束", arrow)
        self.assertLess(r.stdout.index("该更新："), r.stdout.index(arrow))
        look = [c for c in self.commands(r) if "--look" in c]
        self.assertTrue(look and "a/ok" not in look[0], r.stdout)

    def test_u7_partly_broken_records_both_sides(self):
        p = self.project([constraint("a/broken", "static", command="exit 2"), constraint("a/ok", "static", command="true")])
        r = p.run("--run", "1222-01")
        self.assertEqual(r.returncode, 2)
        cmds = self.commands(r)
        err = [c for c in cmds if "--error" in c]
        ok = [c for c in cmds if "--pass" in c]
        self.assertTrue(err and "a/broken" in err[0] and "a/ok" not in err[0], r.stdout)
        self.assertEqual(len(ok), 1, r.stdout)
        with open(os.path.join(p.out, "pass.txt")) as f:
            self.assertEqual(f.read().split(), ["a/ok"])

    def test_out_is_chosen_when_not_given(self):
        p = self.project([constraint("a/x", "static", command="true")])
        r = subprocess.run([sys.executable, "-I", SCRIPT, "--root", p.root, "--av", p.av, "--run", "1222-01"], capture_output=True, text=True)
        self.assertEqual(r.returncode, 0, r.stdout + r.stderr)
        out = self.commands(r)[0].split("--evidence ")[1]
        self.addCleanup(shutil.rmtree, out, True)
        self.assertTrue(os.path.isfile(os.path.join(out, "run.log")))


class Locations(Base):
    def test_grep_style_lines_give_the_place_and_the_text(self):
        p = self.project([constraint("a/x", "static", command="echo 坏了; echo 'src/ui.py:1:import sqlite'; exit 1")])
        self.assertIn("  src/ui.py:1  import sqlite", p.run().stdout)


class Bytes(Base):
    def test_output_that_is_no_utf8_is_still_judged(self):
        p = self.project([constraint("a/bad", "static", command="printf '\\377 x\\n'; exit 1")], tests_sh="printf '\\377'\nexit 0\n")
        r = p.run()
        self.assertEqual(r.returncode, 1, r.stdout + r.stderr)
        self.assertIn("static-block", r.stdout)


class ProjectFlow(Base):
    """tests.sh is the project's own build and test run: static checks rely on it having run."""

    def test_u14_a_failed_build_fails_the_batch_without_any_test_constraint(self):
        p = self.project([constraint("a/ok", "static", command="true")], tests_sh="echo 'error: 编不过' >&2\nexit 65\n")
        r = p.run("--run", "1222-01")
        self.assertEqual(r.returncode, 2, r.stdout + r.stderr)
        self.assertIn("run-failed", r.stdout)
        self.assertIn("项目流程没跑通", r.stdout.splitlines()[0])
        self.assertIn("编不过", r.stdout)
        self.assertNotIn("--pass", r.stdout)

    def test_a_blocked_constraint_is_never_offered_as_an_environment_problem(self):
        p = self.project(
            [constraint("a/bad", "static", command="echo 坏了; exit 1"), constraint("a/ok", "static", command="true")],
            tests_sh="exit 65\n",
        )
        r = p.run("--run", "1222-01")
        cmd = next(l for l in r.stdout.splitlines() if "--error" in l and "record 1222-01" in l)
        self.assertIn("a/ok", cmd)
        self.assertNotIn("a/bad", cmd)

    def test_commands_name_the_project_when_run_from_elsewhere(self):
        p = self.project([constraint("a/ok", "static", command="true")])
        self.assertIn(f"--root {os.path.realpath(p.root)} record", p.run("--run", "1222-01").stdout.replace(p.root, os.path.realpath(p.root)))

    def junit(self, p, ok):
        body = "" if ok else "<failure message='SyntaxError'/>"
        p.write("r.xml", f"<testsuite><testcase name='av_x'>{body}</testcase></testsuite>")

    def test_a_syntax_error_reported_as_a_failing_test_still_fails_a_static_only_batch(self):
        # node reports a file that does not parse as one failing test, with a record and exit 1.
        p = self.project([constraint("a/ok", "static", command="true")])
        self.junit(p, ok=False)
        p.write(".agents/verify/tests.sh", tests_sh(("r.xml", "junit"), exit_code=1))
        r = p.run()
        self.assertEqual(r.returncode, 2, r.stdout)
        self.assertIn("[run-failed]", r.stdout)

    def test_a_swallowed_exit_code_is_the_scripts_fault(self):
        for cs in ([constraint("a/ok", "static", command="true")], [constraint("t/y", "test", tests=["av_y"])]):
            p = self.project(cs)
            self.junit(p, ok=False)
            p.write(".agents/verify/tests.sh", tests_sh(("r.xml", "junit"), exit_code=0))
            r = p.run()
            self.assertEqual(r.returncode, 2, r.stdout)
            self.assertIn("[exit-swallowed]", r.stdout)

    def test_without_an_entry_it_says_nothing_was_built(self):
        p = self.project([constraint("a/ok", "static", command="true")])
        r = p.run()
        self.assertEqual(r.returncode, 0)
        self.assertIn("这次没有编译和测试", r.stdout)
        p.write(".agents/verify/tests.sh", "exit 0\n")
        self.assertNotIn("这次没有编译和测试", p.run().stdout)

    def test_the_entry_runs_even_when_there_is_nothing_else_to_run(self):
        # Onboarding tries the entry before the first constraint; later all may be optional.
        for cs in ([], [constraint("e/x", "e2e")]):
            p = self.project(cs, tests_sh="exit 65\n")
            r = p.run("--run", "1222-01")
            self.assertEqual(r.returncode, 2, r.stdout + r.stderr)
            self.assertIn("[run-failed]", r.stdout)
            self.assertIn("record 1222-01 --temp", r.stdout)
            p.write(".agents/verify/tests.sh", "exit 0\n")
            r = p.run("--run", "1222-01")
            self.assertEqual(r.returncode, 0, r.stdout + r.stderr)
            self.assertIn('record 1222-01 --temp "', r.stdout)
            self.assertNotIn("pass.txt", r.stdout)

    def test_a_good_run_needs_no_record_when_no_test_is_named(self):
        p = self.project([constraint("a/ok", "static", command="true")], tests_sh="exit 0\n")
        self.assertEqual(p.run().returncode, 0)

    def test_it_runs_before_the_checks_and_not_for_a_single_static(self):
        p = self.project([constraint("a/ok", "static", command="test -f built")], tests_sh="touch built\n")
        self.assertEqual(p.run("--only", "a/ok").returncode, 1)
        self.assertFalse(os.path.exists(os.path.join(p.root, "built")))
        self.assertEqual(p.run().returncode, 0)


class Determinism(Base):
    def test_same_input_same_output(self):
        p = self.project(
            [
                constraint("t/miss", "test", tests=["av_nope"]),
                constraint("s/no", "static", command="printf 'x: y\\nb.c:2 z\\na.c:1 z\\n'; exit 1"),
            ]
        )
        rec = p.record("cargo.txt")
        p.write(".agents/verify/tests.sh", tests_sh((rec, "cargo-text")))
        first = p.run().stdout
        tsv = p.tsv()
        self.assertEqual(first, p.run().stdout)
        self.assertEqual(tsv, p.tsv())


if __name__ == "__main__":
    unittest.main()
