#!/usr/bin/env python3
"""Run ESP-IDF's own on-target tests, the Unity test apps its CI runs on real chips, on the
emulator: an oracle that does not come from us. A test that fails here is a bug of ours unless
scripts/idf-tests/expected.toml says why a bare board cannot pass it.

    python3 scripts/idf-tests.py esp32s3                      # every app of apps.toml for the S3
    python3 scripts/idf-tests.py esp32 gptimer spi/test_apps  # the apps whose path contains these
    python3 scripts/idf-tests.py esp32 ledc -t 'fade'         # the tests whose name matches
    python3 scripts/idf-tests.py esp32 --subset nightly       # the apps marked so in apps.toml
    python3 scripts/idf-tests.py esp32 pcnt --list            # an app's menu

Apps. scripts/idf-tests/apps.toml lists them: a directory under ESP-IDF's components/, the SoCs,
and what an app needs (its fields are described there). Each is built once in the Docker image
espressif/idf:TAG (--idf) with the sdkconfig.ci variant Espressif's CI runs (`release` when there
is one) into --cache as <target>/<app>.<config>.bin and .elf; --rebuild builds it anew. The build
tree goes away with its container; ccache's files stay in the cache directory.

Runs. The emulator boots the app on the bare board of scripts/idf-tests/boards.toml, reads Unity's
menu, and forks one run per test (m5emu --branches), so each test starts from a fresh boot, where
Espressif's CI runs an app's tests one after another; the few that need an earlier one have it in
`before`. A test in stages goes through its resets. `[ignore]` tests are left out, as Espressif's CI leaves them,
and so are the tests for several boards.

Verdict. Each test is PASS, FAIL, IGNORE (Unity's own skip), CRASH (the chip reset) or TIMEOUT.
Exits non-zero when a test not listed in expected.toml does not pass, or a listed one does.
Logs go to --out (default target/idf-tests/<target>/<app>/), with results.json beside them.
"""
import argparse, json, os, re, shutil, subprocess, sys, tempfile, time, tomllib
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
DATA = ROOT / "scripts" / "idf-tests"
PROMPT = "Press ENTER to see the list of tests"
DONE = "Enter next test, or 'enter' to see menu"
MENU_LINE = re.compile(r'^\((\d+)\)\t"(.*)" (.*)$')
STAGE_LINE = re.compile(r'^\t\((\d+)\)\t"(.*)"$')
ANSI = re.compile(r"\x1b\[[0-9;]*m")


def apps(target, patterns, subset):
    """The apps of apps.toml for `target` whose path contains one of `patterns`."""
    found = []
    for app in tomllib.loads((DATA / "apps.toml").read_text())["app"]:
        if target not in app["targets"]: continue
        if subset and subset not in app.get("subset", []): continue
        if patterns and not any(p in app["path"] for p in patterns): continue
        found.append(app)
    return found


def app_name(app):
    """The name of an app's files: its path without the directories every app has."""
    name = "-".join(p for p in app["path"].split("/") if p != "test_apps")
    return f"{name}.{app['config']}" if app.get("config") else name


BUILD = r"""
. /opt/esp/idf/export.sh >/dev/null 2>&1
cd "/opt/esp/idf/components/$APP" || exit 2
CI=
if [ -n "$CONFIG" ]; then CI=sdkconfig.ci.$CONFIG
else for c in release default defaults; do [ -f sdkconfig.ci.$c ] && { CI=sdkconfig.ci.$c; break; }; done; fi
[ -f sdkconfig.defaults ] || touch sdkconfig.defaults
printf '%s\n' "$EXTRA" > /tmp/extra
set -- -B /tmp/build -D SDKCONFIG=/tmp/sdkconfig -D "SDKCONFIG_DEFAULTS=sdkconfig.defaults;$CI;/tmp/extra"
(idf.py "$@" --preview set-target $TARGET && idf.py "$@" --preview build) > /w/build.log 2>&1 || exit 1
cd /tmp/build && esptool.py --chip $TARGET merge_bin -o /w/app.bin @flash_args >> /w/build.log 2>&1 || exit 1
cp /tmp/build/*.elf /w/app.elf && cp /tmp/sdkconfig /w/app.sdkconfig
"""


def build(app, args):
    """The app's merged image, built when the cache has none; `None` when the build fails."""
    image = args.cache / args.target / (app_name(app) + ".bin")
    if image.exists() and not args.rebuild: return image
    if args.no_build:
        print(f"{app['path']}: not in the cache"); return None
    image.parent.mkdir(parents=True, exist_ok=True)
    ccache = args.cache / "ccache"
    ccache.mkdir(exist_ok=True)
    started = time.time()
    with tempfile.TemporaryDirectory(dir=args.cache) as work:
        env = {"APP": app["path"], "TARGET": args.target, "CONFIG": app.get("config", ""), "EXTRA": "\n".join(app.get("sdkconfig", [])),
               "IDF_CCACHE_ENABLE": "1", "CCACHE_DIR": "/ccache", "CCACHE_MAXSIZE": "1500M", "CCACHE_SLOPPINESS": "time_macros,include_file_mtime,include_file_ctime"}
        cmd = ["docker", "run", "--rm", f"--cpus={args.build_cpus}", "-v", f"{work}:/w", "-v", f"{ccache.resolve()}:/ccache"]
        for k, v in env.items(): cmd += ["-e", f"{k}={v}"]
        own = f"; r=$?; chown -R {os.getuid()}:{os.getgid()} /w /ccache; exit $r"
        r = subprocess.run(cmd + [f"espressif/idf:{args.idf}", "bash", "-c", f"({BUILD}){own}"], capture_output=True, text=True)
        log = Path(work, "build.log")
        if r.returncode != 0:
            kept = image.with_suffix(".build.log")
            if log.exists(): shutil.copy(log, kept)
            print(f"{app['path']}: the build failed: {kept if log.exists() else r.stderr.strip()[-500:]}"); return None
        for ext in ("elf", "sdkconfig", "bin"): shutil.move(Path(work, "app." + ext), image.with_suffix("." + ext))
    print(f"{app['path']}: built in {time.time() - started:.0f} s")
    return image


def emulator(args, image, app):
    board = args.target + (f"-{app['board']}" if app.get("board") else "")
    cmd = [str(args.bin), "--device", f"{DATA / 'boards.toml'}:{board}", "--no-web", "--fast", "--no-internet", "--console", "uart0", "--seed", "1", "--epoch", "1700000000"]
    return cmd + app.get("options", []) + args.emu_arg + [str(image)]


def read_menu(args, image, app, out):
    """Boot the app and ask for Unity's menu: when it prompted, and its cases."""
    script = out / "menu.txt"
    script.write_text(f"0.01 waituart0 60 {PROMPT}\n0.02 uart0 \n0.02 waituart0 30 Enter test for running.\n0.03 stop\n")
    cmd = emulator(args, image, app)
    r = subprocess.run(cmd[:-1] + ["--seconds", "95", "--script", str(script), cmd[-1]], capture_output=True, text=True, errors="replace")
    (out / "menu.out").write_text(r.stdout); (out / "menu.err").write_text(r.stderr)
    when = re.search(r"\[script\] t=([\d.]+)s wait uart0 matched", r.stderr)
    if not when or "Here's the test menu" not in r.stdout: return None, []
    cases = []
    for line in r.stdout[r.stdout.rindex("Here's the test menu"):].splitlines():
        line = ANSI.sub("", line.rstrip("\r"))
        if m := MENU_LINE.match(line): cases.append({"index": int(m[1]), "name": m[2], "tags": m[3], "stages": 0})
        elif (m := STAGE_LINE.match(line)) and cases: cases[-1]["stages"] += 1
    return float(when[1]), cases


def selected(case, app, args):
    """Why Espressif's CI would not run the case on a single bare board, or None."""
    tags = re.findall(r"\[([^\]]*)\]", case["tags"])
    attributes = dict(t.split("=", 1) for t in tags if "=" in t)
    if "multi_device" in tags: return "several boards"
    if "ignore" in tags and not args.ignored: return "[ignore]"
    if "group" in app and app["group"] not in tags: return f"not [{app['group']}]"
    if "test_env" in attributes and attributes["test_env"] not in app.get("test_env", []): return f"test_env={attributes['test_env']}"
    return None


def script_of(case, app, t0, timeout, cases=()):
    """What is typed to run a case. Every line has the same time: `waituart0` shifts what follows."""
    end = f"waituart0 {timeout} {DONE} || {PROMPT}"
    lines = []
    for name in app.get("before", {}).get(case["name"], []):
        lines += [f"uart0 {next(c['index'] for c in cases if c['name'] == name)}", f"waituart0 {timeout} {DONE}"]
    for stage in range(1, max(case["stages"], 1) + 1):
        lines.append(f"uart0 {case['index']}")
        for prompt, answer in app.get("answers", []): lines += [f"waituart0 10 {prompt}", f"uart0 {answer}"]
        if case["stages"]:
            lines += [f"waituart0 10 ({case['stages']})", f"uart0 {stage}"]
        lines.append(end if stage >= case["stages"] else f"waituart0 {timeout} {PROMPT}")
    # the prompt comes before the console's receiver is read again
    at, text = t0, []
    for line in lines + ["stop"]:
        if line.startswith(("uart0", "stop")): at += 0.02
        text.append(f"{at:.3f} {line}")
    return "\n".join(text) + "\n"


def verdict(text, case):
    """What Unity said about the case, with its message; `text` is what followed the prompt."""
    text = ANSI.sub("", text)
    line = re.compile(r"^.*?:(?P<line>\d+):" + re.escape(case["name"]) + r":(PASS|FAIL|IGNORE)(?::? ?(.*?))?\r?$", re.M)
    last = None
    for last in line.finditer(text): pass
    failure = next((m for m in line.finditer(text) if m[2] == "FAIL"), None)
    if failure: return "FAIL", f"line {failure[1]}: {failure[3] or str()}"
    panic = re.search(r"(Guru Meditation Error.*|abort\(\) was called.*|assert failed.*|.*_esp_error_check.*|Interrupt wdt timeout.*|.*Stack canary.*)", text)
    if last and last[2] in ("PASS", "IGNORE"): return last[2], last[3] or ""
    if text.count(PROMPT) > (case["stages"] - 1 if case["stages"] else 0): return "CRASH", panic[1].strip() if panic else "the chip reset"
    return "TIMEOUT", panic[1].strip() if panic else ""


def run_menu(app, args, image, out, left_out):
    """An app with Unity's menu: a run for each of its cases, or None when it has none."""
    t0, cases = read_menu(args, image, app, out)
    if t0 is None:
        print(f"{app['path']}: no menu, see {out}/menu.out and menu.err")
        return None
    chosen = []
    for c in cases:
        why = selected(c, app, args)
        if args.test and not re.search(args.test, c["name"]): continue
        if args.list: print(f"{c['index']:4} {c['name']}  {c['tags']}  {why or ''}")
        if why: left_out[why] = left_out.get(why, 0) + 1
        else: chosen.append(c)
    if args.list or not chosen: return []
    branches = []
    for c in chosen:
        limit = re.search(r"\[timeout=(\d+)\]", c["tags"])
        timeout = max(int(limit[1]) if limit else 0, app.get("timeout", 60))
        base = out / f"{c['index']:03}"
        base.with_suffix(".txt").write_text(script_of(c, app, t0, timeout, cases))
        branches.append(json.dumps({"name": c["name"], "seconds": t0 + timeout * max(c["stages"], 1) + 5, "script": str(base) + ".txt", "stdout": str(base) + ".out", "stderr": str(base) + ".err"}))
    (out / "branches.jsonl").write_text("\n".join(branches) + "\n")
    cmd = emulator(args, image, app)
    with open(out / "trunk.err", "w") as err:
        subprocess.run(cmd[:-1] + ["--branches", str(out / "branches.jsonl"), "--branch-jobs", str(args.jobs), cmd[-1]], stdout=subprocess.DEVNULL, stderr=err)
    found = []
    for c in chosen:
        base = out / f"{c['index']:03}"
        text = base.with_suffix(".out").read_text(errors="replace") if base.with_suffix(".out").exists() else ""
        found.append((c, *verdict(text.partition(PROMPT)[2], c)))
    return found


def run_fixture(app, args, image, out):
    """An app of Unity's fixture runs all its tests at boot and has no menu."""
    timeout = app.get("timeout", 60)
    (out / "run.txt").write_text(f"0.01 waituart0 {timeout} Tests finished\n0.02 stop\n")
    cmd = emulator(args, image, app)
    r = subprocess.run(cmd[:-1] + ["--seconds", str(timeout + 1), "--script", str(out / "run.txt"), cmd[-1]], capture_output=True, text=True, errors="replace")
    (out / "run.out").write_text(r.stdout); (out / "run.err").write_text(r.stderr)
    text = ANSI.sub("", r.stdout.replace("\r", ""))
    parts = re.split(r"^(?:IGNORE_)?TEST\((\w+, \w+)\)", text, flags=re.M)
    found = []
    for i in range(1, len(parts), 2):
        name, body = parts[i], parts[i + 1]
        failure = re.search(r":(\d+)::?FAIL:? ?(.*?)(?:MALLOC_CAP.*)?$", body, re.M)
        if failure: said = "FAIL", f"line {failure[1]}: {failure[2]}"
        elif re.search(r"^ PASS$", body, re.M): said = "PASS", ""
        else: said = ("CRASH" if "rst:0x" in body or "Guru Meditation" in body else "TIMEOUT"), ""
        found.append(({"index": i // 2 + 1, "name": name}, *said))
    return found


def run_app(app, args, expected):
    out = args.out / args.target / app_name(app)
    shutil.rmtree(out, ignore_errors=True); out.mkdir(parents=True)
    image = build(app, args)
    if image is None: return [{"app": app["path"], "test": "(build)", "result": "BUILD", "message": "", "ok": False, "reason": None}]
    started = time.time()
    left_out = {}
    found = run_fixture(app, args, image, out) if app.get("fixture") else run_menu(app, args, image, out, left_out)
    if found is None: return [{"app": app["path"], "test": "(boot)", "result": "CRASH", "message": "no menu", "ok": False, "reason": None}]
    if not found: return []
    results, seen = [], {}
    for c, result, message in found:
        # names repeat within an app: the second is told apart by its number of the name
        seen[c["name"]] = n = seen.get(c["name"], 0) + 1
        name = c["name"] if n == 1 else f"{c['name']} #{n}"
        listed = next((e for e in expected if e["app"] == app["path"] and name in e["tests"] and args.target in e.get("targets", [args.target])), None)
        passed = result in ("PASS", "IGNORE")
        results.append({"app": app["path"], "test": name, "index": c["index"], "result": result, "message": message, "reason": listed and listed["reason"], "ok": passed != bool(listed)})
    count = lambda r: sum(x["result"] == r for x in results)
    note = "".join(f", {n} {why}" for why, n in left_out.items())
    print(f"{app['path']}: {count('PASS')} pass, {sum(not r['ok'] for r in results)} wrong, {sum(bool(r['reason']) for r in results)} expected failures, {count('IGNORE')} ignored by Unity{note} ({time.time() - started:.0f} s)")
    for r in results:
        if not r["ok"]: print(f"  {r['result']:7} {r['index']:3} {r['test']}: " + (f"passes, but is listed: {r['reason']}" if r["reason"] else r["message"]))
    return results


def main():
    sys.stdout.reconfigure(line_buffering=True)
    a = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    a.add_argument("target"); a.add_argument("apps", nargs="*")
    a.add_argument("-t", "--test", help="only tests whose name matches this regular expression")
    a.add_argument("--subset", help="only apps with this name in their `subset`")
    a.add_argument("--list", action="store_true", help="print the apps' menus and run nothing")
    a.add_argument("--ignored", action="store_true", help="run [ignore] tests too")
    a.add_argument("--idf", help="tag of the image espressif/idf (default v5.5; v6.1 for the ESP32-S31, which it added)")
    a.add_argument("--cache", type=Path, default=ROOT / "target" / "idf-tests-cache", help="where built apps and ccache's files stay")
    a.add_argument("--rebuild", action="store_true"); a.add_argument("--no-build", action="store_true", help="run only what the cache has")
    a.add_argument("--build-only", action="store_true")
    a.add_argument("--build-cpus", default="4", help="processors a build may use (default 4)")
    a.add_argument("-j", "--jobs", type=int, default=2, help="tests at once (default 2)")
    a.add_argument("--bin", type=Path, help="the emulator (default: target/fast or target/release, the newer)")
    a.add_argument("--out", type=Path, default=ROOT / "target" / "idf-tests")
    a.add_argument("--emu-arg", action="append", default=[], help="another option for m5emu (repeatable)")
    args = a.parse_args()
    args.idf = args.idf or {"esp32s31": "v6.1"}.get(args.target, "v5.5")
    args.cache = args.cache.resolve(); args.out = args.out.resolve()
    if args.bin is None:
        built = [p for p in (ROOT / "target/fast/m5emu", ROOT / "target/release/m5emu") if p.exists()]
        if not built and not args.build_only: sys.exit("no m5emu in target/: cargo build --profile fast -p m5emu")
        args.bin = max(built, key=lambda p: p.stat().st_mtime, default=None)
    chosen = apps(args.target, args.apps, args.subset)
    if not chosen: sys.exit(f"no app of apps.toml for {args.target} matches")
    if args.build_only: sys.exit(not all([build(app, args) for app in chosen]))
    expected = tomllib.loads((DATA / "expected.toml").read_text()).get("expected", [])
    results = [r for app in chosen for r in run_app(app, args, expected)]
    if args.list: return
    args.out.mkdir(parents=True, exist_ok=True)
    (args.out / args.target / "results.json").write_text(json.dumps(results, indent=1))
    wrong = sum(not r["ok"] for r in results)
    print(f"{args.target}: {len(chosen)} apps, {len(results)} tests: {sum(r['result'] == 'PASS' for r in results)} pass, {sum(bool(r['reason']) for r in results)} cannot on this board, {wrong} wrong")
    sys.exit(1 if wrong else 0)


if __name__ == "__main__":
    main()
