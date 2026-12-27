"""Runs the applications of the second milestone on Windows or macOS, and lets their judge
operate them:

    python docs/acceptance-m3/run.py [python] [cpp] [go]

It builds the library, the command `nativane` and each application from the files in
docs/acceptance-m2 as they are, in target/acceptance-m3. The applications show their windows with
the controls of the system and are started with NATIVANE_INSPECT=1, on macOS also with
NATIVANE_BACKGROUND=1, so that their windows stay behind those of others.

It needs Rust, the Python that runs it (3.11 or later), for C++ CMake with Visual Studio or the
compiler of Xcode, and for Go also a C compiler, on Windows a GCC such as MinGW-w64.
"""

import json
import os
import pathlib
import shutil
import signal
import subprocess
import sys
import tempfile
import time

ROOT = pathlib.Path(__file__).resolve().parents[2]
APPS = ROOT / "docs/acceptance-m2"
TARGET = pathlib.Path(os.environ.get("CARGO_TARGET_DIR", ROOT / "target")).resolve()
WORK = TARGET / "acceptance-m3"
WINDOWS = sys.platform == "win32"
EXE = ".exe" if WINDOWS else ""
LIBRARY = "nativane_ffi.dll" if WINDOWS else "libnativane_ffi.dylib"
CARGO_FLAGS = ["--release"]
PROFILE = "release"
LANGUAGES = ["python", "cpp", "go"]
# Not a launcher that starts another process, as that of a virtual environment on Windows does: the
# command `nativane` looks for the process that was started.
PYTHON = getattr(sys, "_base_executable", None) or sys.executable
# Seconds.
BUILD_LIMIT = 900
START_LIMIT = 60
END_LIMIT = 15
JUDGE_LIMIT = 300


def run(command, **options):
    print("running", subprocess.list2cmdline([str(part) for part in command]), flush=True)
    subprocess.run(command, check=True, timeout=BUILD_LIMIT, **options)


def build_library():
    cargo = ["cargo", "build", "--locked", *CARGO_FLAGS]
    run([*cargo, "-p", "nativane-ffi"], cwd=ROOT)
    run([*cargo, "-p", "nativane-cli"], cwd=ROOT)
    return TARGET / PROFILE / LIBRARY


# Each builds an application in `folder` and returns how to start it: the command, and the
# variables that it needs.


def build_python(folder, library):
    shutil.copy(APPS / "app.py", folder)
    variables = {
        "PYTHONPATH": str(ROOT / "bindings/python/src"),
        "PYTHONPYCACHEPREFIX": str(folder / "pycache"),
        "NATIVANE_LIBRARY": str(library),
    }
    return [PYTHON, str(folder / "app.py")], variables


def build_cpp(folder, library):
    # As the reference for C++ in skills/nativane says it.
    shutil.copy(APPS / "main.cpp", folder)
    shutil.copy(ROOT / "docs/reference/apps/CMakeLists.txt", folder)
    release = "-DCMAKE_BUILD_TYPE=Release"
    binding, installed, build = folder / "build-nativane", folder / "installed", folder / "build"
    run(
        [
            "cmake",
            "-S",
            ROOT / "bindings/cpp",
            "-B",
            binding,
            release,
            f"-DNATIVANE_LIBRARY={library.as_posix()}",
        ]
    )
    run(["cmake", "--install", binding, "--prefix", installed])
    run(
        ["cmake", "-S", folder, "-B", build, release, f"-DCMAKE_PREFIX_PATH={installed.as_posix()}"]
    )
    run(["cmake", "--build", build, "--config", "Release"])
    # Visual Studio has a directory for each configuration.
    program = build / "Release" / f"notes{EXE}"
    return [str(program if program.exists() else build / f"notes{EXE}")], {}


def build_go(folder, library):
    shutil.copy(APPS / "main.go", folder)
    # Alone in its directory: next to it, cargo leaves a static library that the linker would take
    # instead.
    libraries = folder / "lib"
    libraries.mkdir()
    shutil.copy(library, libraries)
    environment = dict(
        os.environ,
        GOCACHE=str(TARGET / "go-cache"),
        GOTOOLCHAIN="local",
        GOPROXY="off",
        CGO_ENABLED="1",
        # Go splits it at spaces, but not what is in quotes of its own.
        CGO_LDFLAGS=f'"-L{libraries.as_posix()}"'
        + ("" if WINDOWS else f' "-Wl,-rpath,{libraries.as_posix()}"'),
    )
    binding = "github.com/ventrion/nativane/bindings/go"
    program = folder / f"trip{EXE}"
    for command in [
        ["go", "mod", "init", "example.com/trip"],
        [
            "go",
            "mod",
            "edit",
            "-require",
            f"{binding}@v0.0.0",
            "-replace",
            f"{binding}={(ROOT / 'bindings/go').as_posix()}",
        ],
        ["go", "build", "-o", str(program), "."],
    ]:
        run(command, cwd=folder, env=environment)
    variables = {}
    if WINDOWS:
        # Windows looks for the library here, or next to the program.
        variables["PATH"] = f"{libraries}{os.pathsep}{os.environ['PATH']}"
    return [str(program)], variables


BUILD = {"python": build_python, "cpp": build_cpp, "go": build_go}


# What the judge calls in place of tools/app.sh: `run.py app <language> start|stop`. A third
# process, `run.py keep <language>`, stays with the application and notes how it ended, which
# neither of the two others could tell.


def records(folder):
    """One for each application that has ended."""
    try:
        lines = (folder / "runs.jsonl").read_text(encoding="utf-8").splitlines()
    except FileNotFoundError:
        return []
    return [json.loads(line) for line in lines]


def wait_for(condition, limit):
    end = time.monotonic() + limit
    while time.monotonic() < end:
        if condition():
            return True
        time.sleep(0.02)
    return condition()


def starts(folder):
    try:
        return int((folder / "starts").read_text())
    except FileNotFoundError:
        return 0


def end_last(folder):
    """Waits for the application that was started last, and ends it if it stays."""
    number = starts(folder)
    if not number or wait_for(lambda: len(records(folder)) >= number, END_LIMIT):
        return
    try:
        os.kill(int((folder / ".pid").read_text()), signal.SIGTERM)
    except (OSError, ValueError):
        pass
    wait_for(lambda: len(records(folder)) >= number, END_LIMIT)


def start(folder, language):
    # Before output.txt and .pid are used again.
    end_last(folder)
    pid_file = folder / ".pid"
    pid_file.unlink(missing_ok=True)
    number = starts(folder) + 1
    (folder / "starts").write_text(str(number))
    # Without handles of the judge, which would otherwise wait for the application.
    subprocess.Popen(
        [sys.executable, __file__, "keep", language],
        stdin=subprocess.DEVNULL,
        stdout=subprocess.DEVNULL,
        stderr=subprocess.DEVNULL,
    )

    def answers():
        if not pid_file.exists():
            return False
        tree = subprocess.run(
            [f"nativane{EXE}", "--pid", pid_file.read_text(), "tree"],
            check=False,
            capture_output=True,
            timeout=30,
        )
        return tree.returncode == 0

    def ended():
        return len(records(folder)) >= number

    wait_for(lambda: ended() or answers(), START_LIMIT)
    if ended() or not answers():
        end_last(folder)
        sys.exit(f"the application cannot be reached\n{records(folder)[number - 1 :]}")


def keep(folder):
    spec = json.loads((folder / "start.json").read_text(encoding="utf-8"))
    output = folder / "output.txt"
    with open(output, "wb") as out:
        try:
            process = subprocess.Popen(
                spec["command"],
                cwd=folder,
                env=dict(os.environ, **spec["variables"]),
                stdin=subprocess.DEVNULL,
                stdout=out,
                stderr=out,
            )
        except OSError as error:
            status, pid = str(error), None
        else:
            pid = process.pid
            (folder / ".pid.new").write_text(str(pid))
            os.replace(folder / ".pid.new", folder / ".pid")
            status = process.wait()
    record = {"pid": pid, "status": status, "output": output.read_text("utf-8", "replace")}
    with open(folder / "runs.jsonl", "a", encoding="utf-8") as runs:
        runs.write(json.dumps(record) + "\n")


def judge(language, command, variables):
    """Whether every check of the judge has passed and every application has ended by itself."""
    folder = WORK / language
    spec = {"command": command, "variables": dict(variables, NATIVANE_INSPECT="1")}
    if sys.platform == "darwin":
        spec["variables"]["NATIVANE_BACKGROUND"] = "1"
    (folder / "start.json").write_text(json.dumps(spec), encoding="utf-8")
    environment = dict(
        os.environ,
        PATH=f"{TARGET / PROFILE}{os.pathsep}{os.environ['PATH']}",
        NATIVANE_JUDGE_APP=json.dumps(
            [sys.executable, str(pathlib.Path(__file__).resolve()), "app"]
        ),
        PYTHONUTF8="1",
    )
    # A directory for the sockets that no other application uses. That of macOS has to be short.
    if WINDOWS:
        sockets = folder / "sockets"
        sockets.mkdir()
        environment["LOCALAPPDATA"] = str(sockets)
    else:
        sockets = pathlib.Path(tempfile.mkdtemp(prefix="nva-", dir="/tmp"))
        environment["XDG_RUNTIME_DIR"] = str(sockets)
    print(f"== the judge operates the application in {language}", flush=True)
    try:
        verdict = subprocess.run(
            [sys.executable, str(WORK / "tools/judge.py"), language],
            env=environment,
            check=False,
            capture_output=True,
            encoding="utf-8",
            errors="replace",
            timeout=JUDGE_LIMIT,
        )
        code, printed = verdict.returncode, verdict.stdout + verdict.stderr
    except subprocess.TimeoutExpired as error:
        code, printed = "timeout", str(error)
    print(printed, flush=True)
    end_last(folder)
    if not WINDOWS:
        shutil.rmtree(sockets, ignore_errors=True)

    lines = printed.strip().splitlines()
    checks = sum(line.startswith("ok ") for line in lines)
    passed = code == 0 and checks > 0 and lines[-1] == f"{language}: {checks} of {checks}"
    runs = records(folder)
    ended_well = len(runs) == starts(folder) and all(run["status"] == 0 for run in runs)
    if not passed or not ended_well:
        for number, record in enumerate(runs, 1):
            print(f"-- start {number} ended with status {record['status']} and has printed:")
            print(record["output"])
        if len(runs) != starts(folder):
            print(f"-- {starts(folder)} starts, but {len(runs)} applications have ended")
    return passed and ended_well


def main(languages):
    shutil.rmtree(WORK, ignore_errors=True)
    (WORK / "tools").mkdir(parents=True)
    shutil.copy(APPS / "judge.py", WORK / "tools")
    library = build_library()
    results = {}
    for language in languages:
        folder = WORK / language
        folder.mkdir()
        try:
            command, variables = BUILD[language](folder, library)
        except (OSError, subprocess.SubprocessError) as error:
            print(f"the application in {language} is not built: {error}", flush=True)
            results[language] = False
            continue
        results[language] = judge(language, command, variables)
    for language, passed in results.items():
        print(f"{language}: {'passed' if passed else 'FAILED'}")
    sys.exit(0 if all(results.values()) else 1)


if __name__ == "__main__":
    arguments = sys.argv[1:]
    if arguments[:1] == ["app"]:
        language, what = arguments[1:]
        if what == "start":
            start(WORK / language, language)
        else:
            end_last(WORK / language)
    elif arguments[:1] == ["keep"]:
        keep(WORK / arguments[1])
    elif set(arguments) <= set(LANGUAGES):
        main(arguments or LANGUAGES)
    else:
        sys.exit(__doc__)
