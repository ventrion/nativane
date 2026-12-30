"""Measures the example `counter` on Windows or macOS for docs/acceptance-m3.md and -m4.md: size of
the build, startup time and memory, in Rust, C++, Python and Go, all release builds with inspection,
against an empty window of the system (scripts/measure/baseline). Beside it the example `contacts`
in Rust, as an application of some size.

    python scripts/measure/native.py [build|run]

Without an argument it does both. Build first and measure on a machine at rest. It prints a table in
Markdown; everything else goes to stderr. The windows are started with NATIVANE_BACKGROUND=1 on
macOS, so they stay behind those of others.

It needs what docs/acceptance-m3/run.py needs, and CMake for the baseline. On Windows the
applications talk over Unix sockets, for which Python has no module there: this calls Winsock.
"""

import ctypes
import json
import os
import pathlib
import platform
import shutil
import socket
import statistics
import subprocess
import sys
import tempfile
import threading
import time

ROOT = pathlib.Path(__file__).resolve().parents[2]
TARGET = pathlib.Path(os.environ.get("CARGO_TARGET_DIR", ROOT / "target")).resolve()
OUT = TARGET / "measure/native"
WINDOWS = sys.platform == "win32"
EXE = ".exe" if WINDOWS else ""
LIBRARY = "nativane_ffi.dll" if WINDOWS else "libnativane_ffi.dylib"
# Not a launcher that starts another process: the socket has the name of the process id.
PYTHON = getattr(sys, "_base_executable", None) or sys.executable
RUNS = 10
# Memory is read this long after the first frame, when nothing moves any more.
SETTLE = 2.0
# For the first frame.
LIMIT = 30
TREE = b'{"jsonrpc":"2.0","id":1,"method":"tree"}\n'


def run(command, **options):
    print(
        "running",
        subprocess.list2cmdline([str(part) for part in command]),
        file=sys.stderr,
        flush=True,
    )
    subprocess.run(command, check=True, stdout=sys.stderr, **options)


def build():
    shutil.rmtree(OUT, ignore_errors=True)
    OUT.mkdir(parents=True)
    release = "-DCMAKE_BUILD_TYPE=Release"

    run(
        [
            "cargo",
            "build",
            "--locked",
            "--release",
            "-p",
            "nativane",
            "--features",
            "inspect",
            "--example",
            "counter",
            "--example",
            "contacts",
        ],
        cwd=ROOT,
    )
    for example in ["counter", "contacts"]:
        shutil.copy(TARGET / f"release/examples/{example}{EXE}", OUT / f"rust-{example}{EXE}")

    # The library of the C ABI, with its default features: the backend of the system and inspection.
    run(["cargo", "build", "--locked", "--release", "-p", "nativane-ffi"], cwd=ROOT)
    library = TARGET / "release" / LIBRARY
    # Next to the programs, where Windows looks for it.
    shutil.copy(library, OUT / LIBRARY)

    cpp = OUT / "cpp"
    run(
        [
            "cmake",
            "-S",
            ROOT / "bindings/cpp",
            "-B",
            cpp,
            release,
            "-DNATIVANE_TESTS=ON",
            f"-DNATIVANE_LIBRARY={library.as_posix()}",
        ]
    )
    run(["cmake", "--build", cpp, "--config", "Release", "--target", "counter"])
    program = next(path for path in cpp.glob(f"examples/**/counter{EXE}") if path.is_file())
    shutil.copy(program, OUT / f"cpp-counter{EXE}")

    environment = dict(
        os.environ,
        GOCACHE=str(TARGET / "go-cache"),
        GOTOOLCHAIN="local",
        GOFLAGS="-mod=readonly",
        GOPROXY="off",
        CGO_ENABLED="1",
        CGO_LDFLAGS=f'"-L{OUT.as_posix()}"'
        + ("" if WINDOWS else f' "-Wl,-rpath,{OUT.as_posix()}"'),
    )
    go = ["go", "-C", str(ROOT / "bindings/go"), "build"]
    run([*go, "-o", str(OUT / f"go-counter{EXE}"), "./examples/counter"], env=environment)
    if WINDOWS:
        run(
            [
                *go,
                "-ldflags=-s -w",
                "-o",
                str(OUT / "go-counter-without-symbols.exe"),
                "./examples/counter",
            ],
            env=environment,
        )

    package = OUT / "python/nativane"
    package.mkdir(parents=True)
    source = ROOT / "bindings/python/src/nativane"
    for path in [*source.glob("*.py"), source / "py.typed"]:
        shutil.copy(path, package)
    shutil.copy(ROOT / "bindings/python/examples/counter.py", OUT / "python-counter.py")

    baseline = OUT / "cmake-baseline"
    run(["cmake", "-S", ROOT / "scripts/measure/baseline", "-B", baseline, release])
    run(["cmake", "--build", baseline, "--config", "Release"])
    program = next(path for path in baseline.glob(f"**/baseline{EXE}") if path.is_file())
    shutil.copy(program, OUT / f"baseline{EXE}")


class Windows:
    """What Python does not offer of Windows: Unix sockets and the memory of another process."""

    def __init__(self):
        self.ws2 = ctypes.WinDLL("ws2_32", use_last_error=True)
        self.kernel = ctypes.WinDLL("kernel32", use_last_error=True)
        handle = ctypes.c_size_t
        self.ws2.socket.restype = handle
        self.ws2.connect.argtypes = [handle, ctypes.c_void_p, ctypes.c_int]
        self.ws2.send.argtypes = [handle, ctypes.c_char_p, ctypes.c_int, ctypes.c_int]
        self.ws2.recv.argtypes = [handle, ctypes.c_void_p, ctypes.c_int, ctypes.c_int]
        self.ws2.closesocket.argtypes = [handle]
        self.kernel.OpenProcess.restype = handle
        self.kernel.CloseHandle.argtypes = [handle]
        self.kernel.K32GetProcessMemoryInfo.argtypes = [handle, ctypes.c_void_p, ctypes.c_uint32]
        data = ctypes.create_string_buffer(512)
        if self.ws2.WSAStartup(0x0202, data):
            raise OSError("Winsock does not start")

    def ask(self, path, request):
        """The line that the server of a socket answers, or None if there is no server."""

        class Address(ctypes.Structure):
            _fields_ = [("family", ctypes.c_ushort), ("path", ctypes.c_char * 108)]

        # AF_UNIX and SOCK_STREAM.
        address = Address(1, os.fsencode(path))
        client = self.ws2.socket(1, 1, 0)
        try:
            if self.ws2.connect(client, ctypes.byref(address), ctypes.sizeof(address)):
                return None
            if self.ws2.send(client, request, len(request), 0) != len(request):
                raise OSError(f"cannot send: {ctypes.get_last_error()}")
            answer, piece = b"", ctypes.create_string_buffer(65536)
            while not answer.endswith(b"\n"):
                length = self.ws2.recv(client, piece, len(piece), 0)
                if length <= 0:
                    raise OSError(f"the answer ends early: {ctypes.get_last_error()}")
                answer += piece.raw[:length]
            return answer
        finally:
            self.ws2.closesocket(client)

    def memory(self, pid):
        """The private working set and the private bytes."""
        names = [
            "peak_working_set",
            "working_set",
            "peak_paged_pool",
            "paged_pool",
            "peak_non_paged_pool",
            "non_paged_pool",
            "pagefile",
            "peak_pagefile",
            "private_bytes",
            "private_working_set",
        ]

        # PROCESS_MEMORY_COUNTERS_EX2, of Windows 11 and Windows Server 2022 and later.
        class Counters(ctypes.Structure):
            _fields_ = [
                ("size", ctypes.c_uint32),
                ("faults", ctypes.c_uint32),
                *((name, ctypes.c_size_t) for name in names),
                ("shared_commit", ctypes.c_uint64),
            ]

        counters = Counters(size=ctypes.sizeof(Counters))
        # PROCESS_QUERY_LIMITED_INFORMATION
        process = self.kernel.OpenProcess(0x1000, False, pid)
        try:
            if not self.kernel.K32GetProcessMemoryInfo(
                process, ctypes.byref(counters), counters.size
            ):
                raise ctypes.WinError(ctypes.get_last_error())
        finally:
            self.kernel.CloseHandle(process)
        return counters.private_working_set, counters.private_bytes

    def load(self):
        """How busy the processors are over one second."""

        def times():
            idle, kernel, user = ctypes.c_uint64(), ctypes.c_uint64(), ctypes.c_uint64()
            self.kernel.GetSystemTimes(ctypes.byref(idle), ctypes.byref(kernel), ctypes.byref(user))
            # The time of the kernel includes the idle time.
            return idle.value, kernel.value + user.value

        idle, total = times()
        time.sleep(1)
        idle_later, total_later = times()
        return f"{100 * (1 - (idle_later - idle) / (total_later - total)):.0f} % of the processors"


class MacOs:
    def ask(self, path, request):
        with socket.socket(socket.AF_UNIX) as client:
            try:
                client.connect(path)
            except (FileNotFoundError, ConnectionRefusedError):
                return None
            client.sendall(request)
            return client.makefile("rb").readline()

    def memory(self, pid):
        """The physical footprint."""

        # struct rusage_info_v0.
        class Usage(ctypes.Structure):
            _fields_ = [
                ("uuid", ctypes.c_uint8 * 16),
                *(
                    (name, ctypes.c_uint64)
                    for name in (
                        "user_time",
                        "system_time",
                        "idle_wakeups",
                        "interrupt_wakeups",
                        "pageins",
                        "wired",
                        "resident",
                        "footprint",
                        "start",
                        "exit",
                    )
                ),
            ]

        usage = Usage()
        libproc = ctypes.CDLL("/usr/lib/libproc.dylib", use_errno=True)
        if libproc.proc_pid_rusage(pid, 0, ctypes.byref(usage)):
            raise OSError(ctypes.get_errno(), "proc_pid_rusage")
        return (usage.footprint,)

    def load(self):
        return f"a 1-minute load of {os.getloadavg()[0]:.2f}"


def answered(system, directory, pid):
    """Whether the application has answered. It does so once its window is drawn, so the content
    has a size."""
    # An application that runs as administrator, as all do on a runner, has a directory of its own.
    for name in ["nativane", "nativane-elevated"]:
        path = os.path.join(directory, name, f"{pid}.sock")
        if not os.path.lexists(path):
            continue
        answer = system.ask(path, TREE)
        if answer is None:
            return False
        [root] = json.loads(answer)["result"]["roots"]
        # A menu has no size of its own.
        content = next(node for node in root["children"] if node["kind"] != "Menu")
        frame = content["frame"]
        assert "outdated" not in root and frame[2] > 0 and frame[3] > 0, root
        return True
    return False


def start(system, command, inspected, variables):
    """One start: milliseconds to the first frame, and the memory in bytes."""
    with tempfile.TemporaryDirectory(dir=None if WINDOWS else "/tmp") as directory:
        environment = dict(os.environ, **variables)
        environment["LOCALAPPDATA" if WINDOWS else "XDG_RUNTIME_DIR"] = directory
        if not WINDOWS:
            environment["NATIVANE_BACKGROUND"] = "1"
        if inspected:
            environment["NATIVANE_INSPECT"] = "1"
        with tempfile.TemporaryFile() as errors:
            # The clock of `monotonic` is too coarse on Windows.
            began = time.perf_counter()
            process = subprocess.Popen(
                command,
                env=environment,
                stdin=subprocess.DEVNULL,
                stdout=subprocess.DEVNULL if inspected else subprocess.PIPE,
                stderr=errors,
            )
            watchdog = threading.Timer(LIMIT, process.kill)
            watchdog.start()
            try:
                if inspected:
                    while not answered(system, directory, process.pid):
                        if process.poll() is not None:
                            break
                        time.sleep(0.0005)
                else:
                    process.stdout.readline()
                took = (time.perf_counter() - began) * 1000
                watchdog.cancel()
                if process.poll() is not None:
                    errors.seek(0)
                    sys.exit(
                        f"{command} has ended or did not answer:\n"
                        f"{errors.read().decode(errors='replace')}"
                    )
                time.sleep(SETTLE)
                return (took, *system.memory(process.pid))
            finally:
                watchdog.cancel()
                process.kill()
                process.wait()


def stripped(path):
    """The size without symbols. On Windows the compiler of Visual Studio and cargo put them into a
    file of their own, so there is nothing to take out."""
    if WINDOWS:
        return None
    with tempfile.TemporaryDirectory() as directory:
        copy = os.path.join(directory, path.name)
        # A library keeps the symbols that others need.
        local = ["-x"] if path.suffix == ".dylib" else []
        subprocess.run(["strip", *local, "-o", copy, path], check=True)
        return os.stat(copy).st_size


def first_line(command):
    done = subprocess.run(command, check=False, capture_output=True, text=True)
    lines = (done.stdout.strip() or done.stderr.strip()).splitlines()
    return lines[0] if lines else "?"


def compiler():
    """The C++ compiler that CMake has found."""
    for path in (OUT / "cpp/CMakeFiles").glob("*/CMakeCXXCompiler.cmake"):
        values = dict(
            line.removeprefix("set(").removesuffix(")").split(" ", 1)
            for line in path.read_text().splitlines()
            if line.startswith(("set(CMAKE_CXX_COMPILER_ID ", "set(CMAKE_CXX_COMPILER_VERSION "))
        )
        return " ".join(value.strip('"') for value in values.values())
    return "?"


def machine():
    if WINDOWS:
        processor = first_line(
            ["powershell", "-NoProfile", "-Command", "(Get-CimInstance Win32_Processor).Name"]
        )
        system = f"{platform.system()} {platform.release()} ({platform.version()})"
    else:
        processor = first_line(["sysctl", "-n", "machdep.cpu.brand_string"])
        system = f"macOS {platform.mac_ver()[0]}"
    return (
        f"{processor}, {os.cpu_count()} logical processors, {platform.machine()}, {system}; "
        f"{first_line(['rustc', '--version'])}, C++ with {compiler()}, "
        f"Python {platform.python_version()}, {first_line(['go', 'version'])}"
    )


def measure():
    system = Windows() if WINDOWS else MacOs()
    python = {
        "PYTHONPATH": str(OUT / "python"),
        "PYTHONPYCACHEPREFIX": str(OUT / "pycache"),
        "NATIVANE_LIBRARY": str(OUT / LIBRARY),
    }
    # Name, command, whether it is inspected, variables, the program.
    programs = [
        ("empty window (`baseline`)", [str(OUT / f"baseline{EXE}")], False, {}, f"baseline{EXE}"),
        ("Rust", [str(OUT / f"rust-counter{EXE}")], True, {}, f"rust-counter{EXE}"),
        ("C++", [str(OUT / f"cpp-counter{EXE}")], True, {}, f"cpp-counter{EXE}"),
        ("Python", [PYTHON, str(OUT / "python-counter.py")], True, python, "python-counter.py"),
        ("Go", [str(OUT / f"go-counter{EXE}")], True, {}, f"go-counter{EXE}"),
        ("Rust, `contacts`", [str(OUT / f"rust-contacts{EXE}")], True, {}, f"rust-contacts{EXE}"),
    ]
    results = {name: [] for name, *_ in programs}
    before = system.load()
    # In turns, so that the noise of the machine hits all alike. The first round warms the caches.
    for number in range(RUNS + 1):
        for name, command, inspected, variables, _ in programs:
            result = start(system, command, inspected, variables)
            print(
                f"round {number}: {name}: {result[0]:.1f} ms, "
                + ", ".join(f"{bytes_ / 2**20:.1f} MiB" for bytes_ in result[1:]),
                file=sys.stderr,
                flush=True,
            )
            if number:
                results[name].append(result)
    after = system.load()

    write_json(programs, results, memory)
    print(
        f"Taken on {time.strftime('%Y-%m-%d')} on {machine()}. "
        f"Before the first start {before}, after the last one {after}.\n"
    )
    memory = (
        ["Private working set (MiB)", "Private bytes (MiB)"]
        if WINDOWS
        else ["Physical footprint (MiB)"]
    )
    header = [
        "`counter` in",
        "Startup (ms)",
        *memory,
        "Program (bytes)",
        "Program, without symbols",
    ]
    print("| " + " | ".join(header) + " |")
    print("|" + "---|" * len(header))
    for name, _, _, _, program in [*programs[1:], programs[0]]:
        times, *kinds = zip(*results[name])
        path = OUT / program
        if name == "Python":
            sizes = [f"{path.stat().st_size:,} (the script)", ""]
        else:
            small = stripped(path)
            without = OUT / "go-counter-without-symbols.exe"
            if WINDOWS and name == "Go":
                small = without.stat().st_size
            sizes = [f"{path.stat().st_size:,}", "" if small is None else f"{small:,}"]
        cells = [
            name,
            f"{statistics.median(times):.0f} ({min(times):.0f}–{max(times):.0f})",
            *(f"{statistics.median(kind) / 2**20:.1f}" for kind in kinds),
            *sizes,
        ]
        print("| " + " | ".join(cells) + " |")

    library = OUT / LIBRARY
    small = stripped(library)
    package = sum(path.stat().st_size for path in (OUT / "python/nativane").iterdir())
    print(
        f"\nC++, Python and Go need `{LIBRARY}` besides their program: "
        f"{library.stat().st_size:,} bytes"
        + ("" if small is None else f", {small:,} without symbols")
        + f". The Python package, its `.py` files and `py.typed`, is {package:,} bytes."
    )


def revision():
    """The commit that was measured, if this is a checkout."""
    line = first_line(["git", "-C", str(ROOT), "rev-parse", "--short", "HEAD"])
    return line if line.isalnum() else None


def write_json(programs, results, memory):
    """The numbers of this platform in the form of docs/acceptance-m4/measurements.json."""
    # `Private working set (MiB)` is `private_working_set`.
    kinds = [name.split(" (")[0].lower().replace(" ", "_") for name in memory]
    languages = {"Rust": "rust", "C++": "cpp", "Python": "python", "Go": "go"}
    rows = []
    for name, _, _, _, program in [*programs[1:], programs[0]]:
        times, *values = zip(*results[name])
        empty = program.startswith("baseline")
        path = OUT / program
        if name == "Python" or empty and WINDOWS:
            small = None
        else:
            small = stripped(path)
        if WINDOWS and name == "Go":
            small = (OUT / "go-counter-without-symbols.exe").stat().st_size
        rows.append(
            {
                "program": "empty window" if empty else ("contacts" if "contacts" in name else "counter"),
                "language": None if empty else languages[name.split(",")[0]],
                "startup_ms": {
                    "median": round(statistics.median(times)),
                    "min": round(min(times)),
                    "max": round(max(times)),
                },
                "memory_mib": {
                    kind: round(statistics.median(value) / 2**20, 1)
                    for kind, value in zip(kinds, values)
                },
                "program_bytes": path.stat().st_size,
                "program_bytes_stripped": small,
            }
        )
    library = OUT / LIBRARY
    platform_ = {
        "platform": "windows" if WINDOWS else "macos",
        "machine": machine(),
        "programs": rows,
        "library": {
            "file": LIBRARY,
            "bytes": library.stat().st_size,
            "bytes_stripped": stripped(library),
        },
        "python_package_bytes": sum(p.stat().st_size for p in (OUT / "python/nativane").iterdir()),
    }
    text = json.dumps({"revision": revision(), "platforms": [platform_]}, indent=2)
    (OUT / "measurements.json").write_text(text + "\n", encoding="utf-8")
    print(f"wrote {OUT / 'measurements.json'}", file=sys.stderr)


if __name__ == "__main__":
    # The table has characters that the console of Windows may not have.
    sys.stdout.reconfigure(encoding="utf-8")
    arguments = sys.argv[1:]
    if arguments not in ([], ["build"], ["run"]):
        sys.exit(__doc__)
    if arguments != ["run"]:
        build()
    if arguments != ["build"]:
        measure()
