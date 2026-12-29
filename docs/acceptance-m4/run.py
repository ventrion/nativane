"""Runs applications of the fourth milestone on Windows or macOS, and lets their judge operate
them:

    python docs/acceptance-m4/run.py [folder ...]

A folder holds an application in app.py, main.cpp or main.go, or one in each. Without a folder it
takes that of this file. It builds the library, the command `nativane` and each application as it
is, in target/acceptance-m4, and writes what the judge says to <language>.log there. The
applications show their windows with the controls of the system and are started with
NATIVANE_INSPECT=1, on macOS also with NATIVANE_BACKGROUND=1, so that their windows stay behind
those of others and they have a clipboard of their own. All that it writes is under target, also
the files of the applications and, on macOS, the sockets.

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
import time

HERE = pathlib.Path(__file__).resolve().parent
ROOT = HERE.parents[1]
TARGET = pathlib.Path(os.environ.get("CARGO_TARGET_DIR", ROOT / "target")).resolve()
WORK = TARGET / "acceptance-m4"
WINDOWS = sys.platform == "win32"
EXE = ".exe" if WINDOWS else ""
LIBRARY = "nativane_ffi.dll" if WINDOWS else "libnativane_ffi.dylib"
SOURCES = {"python": "app.py", "cpp": "main.cpp", "go": "main.go"}
# Not a launcher that starts another process, as that of a virtual environment on Windows does: the
# command `nativane` looks for the process that was started.
PYTHON = getattr(sys, "_base_executable", None) or sys.executable
CMAKE_LISTS = """cmake_minimum_required(VERSION 3.21)
project(app LANGUAGES CXX)
find_package(nativane REQUIRED)
add_executable(app main.cpp)
target_link_libraries(app PRIVATE nativane::nativane)
"""
# Seconds.
BUILD_LIMIT = 900
START_LIMIT = 60
END_LIMIT = 15
JUDGE_LIMIT = 300


def run(command, **options):
    print("running", subprocess.list2cmdline([str(part) for part in command]), flush=True)
    subprocess.run(command, check=True, timeout=BUILD_LIMIT, **options)


def build_library():
    cargo = ["cargo", "build", "--locked", "--release"]
    run([*cargo, "-p", "nativane-ffi"], cwd=ROOT)
    run([*cargo, "-p", "nativane-cli"], cwd=ROOT)
    return TARGET / "release" / LIBRARY


# Each builds the application of `source` in `folder` and returns how to start it: the command, and
# the variables that it needs.


def build_python(source, folder, library):
    shutil.copy(source, folder)
    variables = {
        "PYTHONPATH": str(ROOT / "bindings/python/src"),
        "PYTHONPYCACHEPREFIX": str(folder / "pycache"),
        "NATIVANE_LIBRARY": str(library),
    }
    return [PYTHON, str(folder / "app.py")], variables


def build_cpp(source, folder, library):
    shutil.copy(source, folder)
    (folder / "CMakeLists.txt").write_text(CMAKE_LISTS, encoding="utf-8")
    release = "-DCMAKE_BUILD_TYPE=Release"
    # The binding is built once for all applications.
    binding, installed = WORK / "build-nativane", WORK / "installed"
    build = folder / "build"
    if not installed.exists():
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
    program = build / "Release" / f"app{EXE}"
    program = program if program.exists() else build / f"app{EXE}"
    variables = {}
    if WINDOWS and not (program.parent / LIBRARY).exists():
        variables["PATH"] = f"{library.parent}{os.pathsep}{os.environ['PATH']}"
    return [str(program)], variables


def build_go(source, folder, library):
    shutil.copy(source, folder)
    # Alone in its directory: next to it, cargo leaves a static library that the linker would take
    # instead.
    libraries = WORK / "lib"
    libraries.mkdir(exist_ok=True)
    shutil.copy(library, libraries)
    environment = dict(
        os.environ,
        GOCACHE=str(TARGET / "go-cache"),
        GOTOOLCHAIN="local",
        GOPROXY="off",
        GOFLAGS="-mod=mod",
        CGO_ENABLED="1",
        # Go splits it at spaces, but not what is in quotes of its own.
        CGO_LDFLAGS=f'"-L{libraries.as_posix()}"'
        + ("" if WINDOWS else f' "-Wl,-rpath,{libraries.as_posix()}"'),
    )
    binding = "github.com/ventrion/nativane/bindings/go"
    (folder / "go.mod").write_text(
        "module example.com/app\n\ngo 1.24\n\n"
        f"require {binding} v0.0.0\n\n"
        f"replace {binding} => {(ROOT / 'bindings/go').as_posix()}\n",
        encoding="utf-8",
    )
    program = folder / f"app{EXE}"
    run(["go", "build", "-o", str(program), "."], cwd=folder, env=environment)
    variables = {}
    if WINDOWS:
        # Windows looks for the library here, or next to the program.
        variables["PATH"] = f"{libraries}{os.pathsep}{os.environ['PATH']}"
    return [str(program)], variables


BUILD = {"python": build_python, "cpp": build_cpp, "go": build_go}


# What the judge calls in place of tools/app.sh: `run.py app <name> <language> start|stop`. A
# further process, `run.py keep <name> <language>`, stays with the application and notes how it
# ended, which neither of the two others could tell.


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
    if not number or wait_for(lambda: len(records(folder)) >= number, 3):
        return
    try:
        pid = int((folder / ".pid").read_text())
        # Noted, as such an end says nothing about the application.
        with open(folder / "ended", "a", encoding="utf-8") as ended:
            ended.write(f"{pid}\n")
        os.kill(pid, signal.SIGTERM)
    except (OSError, ValueError):
        pass
    wait_for(lambda: len(records(folder)) >= number, END_LIMIT)


def start(name, language):
    folder = WORK / name / language
    # Before output.txt and .pid are used again.
    end_last(folder)
    pid_file = folder / ".pid"
    pid_file.unlink(missing_ok=True)
    number = starts(folder) + 1
    (folder / "starts").write_text(str(number))
    # Without handles of the judge, which would otherwise wait for the application.
    subprocess.Popen(
        [sys.executable, __file__, "keep", name, language],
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


def judge(name, language, command, variables):
    """The last line of the judge, after its checks."""
    folder = WORK / name / language
    spec = {"command": command, "variables": dict(variables, NATIVANE_INSPECT="1")}
    if sys.platform == "darwin":
        spec["variables"]["NATIVANE_BACKGROUND"] = "1"
    (folder / "start.json").write_text(json.dumps(spec), encoding="utf-8")
    files, temporary = folder / "files", folder / "tmp"
    files.mkdir()
    temporary.mkdir()
    environment = dict(
        os.environ,
        PATH=f"{TARGET / 'release'}{os.pathsep}{os.environ['PATH']}",
        NATIVANE_JUDGE_APP=json.dumps(
            [sys.executable, str(pathlib.Path(__file__).resolve()), "app", name]
        ),
        NATIVANE_JUDGE_FILES=str(files),
        PYTHONUTF8="1",
        TMPDIR=str(temporary),
    )
    # A directory for the sockets that no other application uses. That of macOS has to be short.
    if WINDOWS:
        sockets = folder / "sockets"
        environment["LOCALAPPDATA"] = str(sockets)
    else:
        sockets = TARGET / "s"
        environment["XDG_RUNTIME_DIR"] = str(sockets)
    shutil.rmtree(sockets, ignore_errors=True)
    sockets.mkdir(mode=0o700)
    print(f"== the judge operates {name} in {language}", flush=True)
    try:
        verdict = subprocess.run(
            [sys.executable, str(WORK / name / "tools/judge.py"), language],
            env=environment,
            check=False,
            capture_output=True,
            encoding="utf-8",
            errors="replace",
            timeout=JUDGE_LIMIT,
        )
        printed = verdict.stdout + verdict.stderr
    except subprocess.TimeoutExpired as error:
        printed = str(error)
    end_last(folder)
    shutil.rmtree(sockets, ignore_errors=True)
    ended = records(folder)
    # The judge does not see how an application ends: of those that it has not been made to end.
    try:
        made_to = {int(pid) for pid in (folder / "ended").read_text(encoding="utf-8").split()}
    except FileNotFoundError:
        made_to = set()
    badly = [r for r in ended if r["status"] != 0 and r["pid"] not in made_to]
    if badly or len(ended) != starts(folder):
        printed += f"\n{starts(folder)} starts, {len(ended)} ends, badly: {badly}\n"
    (WORK / name / f"{language}.log").write_text(printed, encoding="utf-8")
    print(printed, flush=True)
    lines = [line for line in printed.splitlines() if line.startswith(f"{language}: ")]
    return lines[-1] if lines else "no result"


def main(folders):
    shutil.rmtree(WORK, ignore_errors=True)
    WORK.mkdir(parents=True)
    library = build_library()
    results = []
    for given in folders:
        source = pathlib.Path(given).resolve()
        name = source.name
        (WORK / name / "tools").mkdir(parents=True)
        shutil.copy(HERE / "judge.py", WORK / name / "tools")
        for language, file in SOURCES.items():
            if not (source / file).exists():
                continue
            folder = WORK / name / language
            folder.mkdir()
            try:
                command, variables = BUILD[language](source / file, folder, library)
            except (OSError, subprocess.SubprocessError) as error:
                results.append(f"RESULT {name} {language}: not built: {error}")
                continue
            results.append(f"RESULT {name} {judge(name, language, command, variables)}")
    print("\n".join(results), flush=True)


if __name__ == "__main__":
    arguments = sys.argv[1:]
    if arguments[:1] == ["app"]:
        name, language, what = arguments[1:]
        if what == "start":
            start(name, language)
        else:
            end_last(WORK / name / language)
    elif arguments[:1] == ["keep"]:
        keep(WORK / arguments[1] / arguments[2])
    else:
        main(arguments or [HERE])
