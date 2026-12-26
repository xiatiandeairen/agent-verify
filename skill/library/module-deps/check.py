#!/usr/bin/env python3
"""模块依赖：项目实际的模块依赖，和同目录 deps.json 里的完整表一致。

在项目根目录跑。退出码：0 一致；1 不一致，第一行是原因，之后每行「文件:行 说明」；2 检查自己出错。
算不一致：多一条依赖；项目里有、表里没写的模块；表里写了、实际没有的模块或依赖。
依赖从构建工具读，不扫源码（TypeScript 没有模块声明，从 import 读）。测试目标和第三方库不算。
--graph <文件>：不读项目，改用文件里的 {"模块": ["依赖", …]}，给样例用。
"""
import json
import os
import pathlib
import re
import subprocess
import sys
import tempfile

HERE = pathlib.Path(__file__).resolve().parent
ROOT = pathlib.Path.cwd().resolve()
where = {}  # 模块 → 声明它的依赖的文件；TypeScript 是（模块, 依赖）→ 源文件


class CheckError(Exception):
    pass


def run(*cmd):
    try:
        r = subprocess.run(cmd, cwd=ROOT, capture_output=True, text=True, timeout=900)
    except (OSError, subprocess.TimeoutExpired) as e:
        raise CheckError(f"{cmd[0]} 跑不了：{e}")
    if r.returncode:
        raise CheckError(f"{' '.join(cmd)} 退出码 {r.returncode}：{(r.stderr or r.stdout).strip()[-600:]}")
    return r.stdout


def tuist(_):
    with tempfile.TemporaryDirectory() as d:
        run("tuist", "graph", "--format", "json", "--no-open", "--skip-test-targets", "--output-path", d)
        graph = json.loads(pathlib.Path(d, "graph.json").read_text())
    pairs = lambda flat: zip(flat[::2], flat[1::2])
    own = {}  # （目标名, 工程路径）→ 目标名
    for _, p in pairs(graph["projects"]):
        for name, t in pairs(p["targets"]) if isinstance(p["targets"], list) else p["targets"].items():
            if "local" in p["type"] and t["product"] not in ("unit_tests", "ui_tests"):
                if name in own.values():
                    raise CheckError(f"两个工程里都有叫 {name} 的目标，表里分不开")
                own[name, p["path"]] = name
                where[name] = pathlib.Path(p["path"], "Project.swift")
    key = lambda n: (n.get("target", {}).get("name"), n.get("target", {}).get("path"))
    real = {name: set() for name in own.values()}
    for node, deps in pairs(graph["dependencies"]):
        if key(node) in own:
            real[own[key(node)]] |= {own[key(d)] for d in deps if key(d) in own}
    return real


PATCH = re.compile(r"^\s*\[patch\b.*?(?=^\s*\[(?!patch\b)|\Z)", re.M | re.S)


def cargo(_):
    real, names, patches, todo, seen = {}, {}, "", [str(ROOT / "Cargo.toml")], set()
    while todo:  # 工作区之外、用路径引用的包也读
        manifest = os.path.realpath(todo.pop())
        if manifest in seen:
            continue
        meta = json.loads(run("cargo", "metadata", "--no-deps", "--offline", "--format-version", "1", "--manifest-path", manifest))
        patches += "".join(PATCH.findall(pathlib.Path(meta["workspace_root"], "Cargo.toml").read_text()))
        for p in meta["packages"]:
            path = os.path.realpath(p["manifest_path"])
            if path in seen:
                continue
            if p["name"] in real:
                raise CheckError(f"两个包都叫 {p['name']}，表里分不开")
            seen.add(path)
            where[p["name"]] = path
            deps = [d for d in p["dependencies"] if d["kind"] != "dev"]
            real[p["name"]] = {d["name"] for d in deps if d.get("path")}
            names[p["name"]] = {d["name"] for d in deps} - {p["name"]}
            todo += [os.path.join(d["path"], "Cargo.toml") for d in deps if d.get("path")]
        seen.add(manifest)
    local = {m for m in real if re.search(rf"(?<![\w-]){re.escape(m)}(?![\w-])", patches)}  # [patch] 换成了本地的包，声明里看不出路径
    return {m: ds | (names[m] & local) for m, ds in real.items()}


def swiftpm(_):
    real, products, wants, todo, seen = {}, {}, {}, [str(ROOT)], set()
    with tempfile.TemporaryDirectory() as scratch:
        while todo:
            path = os.path.realpath(todo.pop())
            if path in seen:
                continue
            seen.add(path)
            m = json.loads(run("swift", "package", "--package-path", path, "--scratch-path", scratch, "describe", "--type", "json"))
            todo += [d["path"] for d in m["dependencies"] if d["type"] == "fileSystem"]
            products.update({p["name"]: set(p["targets"]) for p in m["products"]})
            for t in m["targets"]:
                if t["type"] in ("test", "snippet"):
                    continue
                if t["name"] in real:
                    raise CheckError(f"两个本地包里都有叫 {t['name']} 的目标，表里分不开")
                real[t["name"]] = set(t.get("target_dependencies") or [])
                wants[t["name"]] = t.get("product_dependencies") or []
                where[t["name"]] = pathlib.Path(path, "Package.swift")
    for name, ps in wants.items():
        real[name] |= {t for p in ps for t in products.get(p, ()) if t in real}
    return real


def gradle(_):
    with tempfile.TemporaryDirectory() as cache:  # 不在仓库里留 .gradle/
        out = run("sh", "./gradlew", "--offline", "-q", "--no-daemon", "--no-configuration-cache", "--project-cache-dir", cache, "-I", str(HERE / "init.gradle"), "help")
    real = {}
    for _, name, build, deps in (line.split("\t") for line in out.splitlines() if line.startswith("AVDEPS\t")):
        where[name] = build
        real[name] = set(filter(None, deps.split(",")))
    return {**{d: set() for ds in real.values() for d in ds}, **real}  # 根项目自己没有依赖时不打印，被别的模块依赖才算


# 版本写死：换了版本，读出来的依赖可能不同。第一次用要联网下载
CRUISE = ("npx", "--yes", "--prefer-offline", "-p", "typescript@5.9.3", "-p", "dependency-cruiser@16.10.4", "depcruise")
SCRIPT = {".ts", ".tsx", ".mts", ".cts", ".js", ".jsx", ".mjs", ".cjs"}
UNREADABLE = {".vue", ".svelte", ".astro"}
TEST = re.compile(r"(^|/)__tests__/|\.(test|spec)\.\w+$")


def unreadable(files):
    if odd := sorted(f for f in files if pathlib.Path(f).suffix in UNREADABLE):
        raise CheckError(f"读不了这类文件里的 import：{odd[0]} 等 {len(odd)} 个")


def typescript(cfg):
    src = cfg["src"].rstrip("/")
    inside = lambda f: (src == "." or f.startswith(src + "/")) and "node_modules" not in f.split("/") and not TEST.search(f)
    ours = lambda f: inside(f) or (pathlib.Path(f).suffix in SCRIPT | UNREADABLE and not f.endswith(".d.ts") and "node_modules" not in f.split("/") and not TEST.search(f))
    files, packages, declared = set(), set(), set()
    for d, dirs, names in os.walk(ROOT):
        dirs[:] = [x for x in dirs if x not in ("node_modules", ".git")]
        rel = [os.path.relpath(os.path.join(d, n), ROOT) for n in names]
        files |= {f for f in rel if inside(f) and not f.endswith(".d.ts")}
        if "package.json" in names:
            package = json.loads(pathlib.Path(d, "package.json").read_text())
            packages.add(package.get("name"))
            declared |= {n for k in ("dependencies", "devDependencies", "peerDependencies", "optionalDependencies") for n in package.get(k) or {}}
    tsconfig = cfg.get("tsconfig") or ("tsconfig.json" if (ROOT / "tsconfig.json").exists() else None)
    unreadable(files)
    out = run(*CRUISE, "--no-config", "--output-type", "json", "--ts-pre-compilation-deps", *(["--ts-config", str(ROOT / tsconfig)] if tsconfig else []), src)
    known = {m["source"]: m["dependencies"] for m in json.loads(out)["modules"] if ours(m["source"])}
    read, todo = {}, [f for f in known if inside(f)]
    while todo:  # src 之外的源码，被 src 里的非测试文件一路引用到才算
        if (f := todo.pop()) not in read:
            read[f] = known[f]
            todo += [d["resolved"] for d in known[f] if not d["couldNotResolve"] and d["resolved"] in known]
    unreadable(read)
    if lost := sorted(f for f in files - set(read) if pathlib.Path(f).suffix in SCRIPT):
        raise CheckError(f"这些文件没被读到：{'、'.join(lost[:5])}")

    def owner(f):
        hits = [(len(p), name) for name, paths in cfg["modules"].items() for p in paths if f == p or f.startswith(p.rstrip("/") + "/")]
        return max(hits)[1] if hits else f

    def third_party(name):
        """没装的第三方库不影响结论；声明过的才认，别名和本仓库的包认不出就报错。"""
        root = "/".join(name.split("/")[: 2 if name[0] == "@" else 1])
        return ":" in name or (root in declared and root not in packages)

    real = {name: set() for name in map(owner, read)}
    for f, deps in read.items():
        where.setdefault(owner(f), f)
        for d in deps:
            name = d["module"]
            if d["couldNotResolve"]:
                if third_party(name):
                    continue
                raise CheckError(f"{f} 引用的 {name} 找不到：先装好依赖、生成好代码；是别名就在 deps.json 里用 tsconfig 一项指到定义它的文件")
            if d["resolved"] in read and owner(d["resolved"]) != owner(f):
                real[owner(f)].add(owner(d["resolved"]))
                real.setdefault(owner(d["resolved"]), set())
                where.setdefault((owner(f), owner(d["resolved"])), (f, name))
    return real


SOURCES = {"tuist": tuist, "cargo": cargo, "swiftpm": swiftpm, "gradle": gradle, "typescript": typescript}


def at(module, dep=None):
    """说得出的最近位置：声明 module 的文件里第一次提到 dep 的那一行。"""
    path, word = where.get((module, dep)) or (where.get(module, HERE / "deps.json"), (dep or module).split(":")[-1])
    path = ROOT / path
    lines = path.read_text(errors="replace").splitlines() if path.is_file() else []
    line = next((i for i, text in enumerate(lines, 1) if word in text), 1)
    return f"{os.path.relpath(path, ROOT)}:{line}"


def compare(cfg, real):
    layers, allow = cfg.get("layers", {}), cfg["allow"]
    layer = {}
    for name, members in layers.items():
        for m in members:
            if m in layer or m in layers:
                raise CheckError(f"deps.json：{m} 写了不止一处")
            layer[m] = name
    listed = set(layer) | set(allow) - set(layers)
    if odd := sorted({d for ds in allow.values() for d in ds} - listed - set(layers)):
        raise CheckError(f"deps.json：allow 里的 {odd[0]} 既不是模块也不是层，是不是写错了")

    table = lambda m, dep=None: at("deps.json", dep or m)
    where["deps.json"] = HERE / "deps.json"
    bad = [f"{table(m)} {m}：表里有，项目里没有" for m in listed - set(real)]
    for m in real:
        if m not in listed:
            bad.append(f"{at(m)} {m}：项目里有，表里没写")
            continue
        rows = [allow[r] for r in (m, layer.get(m)) if r in allow]
        if not rows:
            raise CheckError(f"deps.json：没写 {m} 可以依赖谁，什么都不依赖就写 []")
        ok = {x for row in rows for d in row for x in layers.get(d, [d])}
        bad += [f"{at(m, d)} {m} → {d}：表里不允许" for d in real[m] - ok]
    for row, ds in allow.items():
        used = set().union(*(real.get(m, ()) for m in layers.get(row, [row])))
        bad += [f"{table(row)} {row} → {d}：表里写了，实际没有" for d in ds if not used & set(layers.get(d, [d]))]
    return sorted(bad)


def main():
    cfg = json.loads((HERE / "deps.json").read_text())
    graph = sys.argv[1:2] == ["--graph"]
    if cfg.get("source") not in SOURCES and not (graph and "source" not in cfg):
        raise CheckError(f"deps.json：source 只能是 {'、'.join(SOURCES)}")
    if graph:
        real = {m: set(ds) for m, ds in json.loads(pathlib.Path(sys.argv[2]).read_text()).items()}
    else:
        real = SOURCES[cfg["source"]](cfg)
    if not real:
        raise CheckError("一个模块都没读到")
    if bad := compare(cfg, real):
        print(f"模块依赖和 deps.json 的表有 {len(bad)} 处不一致", *bad, sep="\n")
        return 1
    print(f"{len(real)} 个模块、{sum(map(len, real.values()))} 条依赖，和表一致")
    return 0


try:
    sys.exit(main())
except CheckError as e:
    print(f"检查出错：{e}", file=sys.stderr)
except Exception as e:
    print(f"检查出错：{type(e).__name__}: {e}", file=sys.stderr)
sys.exit(2)
