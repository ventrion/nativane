"""Sizes, startup time and memory of the builds that scripts/measure/run.sh has
made. Runs in the GTK container, under the virtual display."""

import json
import os
import pathlib
import socket
import statistics
import subprocess
import sys
import tempfile
import time

RUNS = 10
# Memory is read this long after the first frame, when nothing moves any more.
SETTLE = 2.0
# What `measure` has found, by name.
RESULTS = {}
TREE = b'{"jsonrpc":"2.0","id":1,"method":"tree"}\n'


def answered(path):
    """Whether the application has answered. It does so once its window is drawn,
    so the content has a size."""
    with socket.socket(socket.AF_UNIX) as client:
        try:
            client.connect(path)
        except (FileNotFoundError, ConnectionRefusedError):
            return False
        client.sendall(TREE)
        [root] = json.loads(client.makefile("rb").readline())["result"]["roots"]
        # A menu has no size of its own.
        content = next(node for node in root["children"] if node["kind"] != "Menu")
        frame = content["frame"]
        assert "outdated" not in root and frame[2] > 0 and frame[3] > 0, root
        return True


def memory(pid):
    """PSS and private memory in KiB."""
    fields = {}
    for line in pathlib.Path(f"/proc/{pid}/smaps_rollup").read_text().splitlines()[1:]:
        name, value = line.split()[:2]
        fields[name.rstrip(":")] = int(value)
    return fields["Pss"], fields["Private_Clean"] + fields["Private_Dirty"]


def run(command, inspected, variables={}):
    """One start: milliseconds to the first frame, PSS and private memory."""
    with tempfile.TemporaryDirectory() as directory:
        environment = dict(os.environ, XDG_RUNTIME_DIR=directory, **variables)
        if inspected:
            environment["NATIVANE_INSPECT"] = "1"
        start = time.monotonic()
        process = subprocess.Popen(
            command, env=environment, stdout=None if inspected else subprocess.PIPE
        )
        try:
            if inspected:
                path = f"{directory}/nativane/{process.pid}.sock"
                while not answered(path):
                    assert process.poll() is None, f"{command} has ended"
                    assert time.monotonic() - start < 30, f"{command} does not answer"
                    time.sleep(0.0005)
            else:
                assert process.stdout.readline(), f"{command} has printed nothing"
            took = (time.monotonic() - start) * 1000
            time.sleep(SETTLE)
            return (took, *memory(process.pid))
        finally:
            process.kill()
            process.wait()


def write_json(builds, programs, extra={}):
    """The numbers in the form of docs/acceptance-m4/measurements.json. `programs` has
    for each measured name the program, the language and the file."""
    rows = [
        {
            "program": program,
            "language": language,
            **RESULTS[name],
            "program_bytes": file.stat().st_size,
            "program_bytes_stripped": None if file.suffix == ".py" else stripped(file),
        }
        for name, program, language, file in programs
    ]
    machine = f"{os.cpu_count()} logical processors, {os.uname().machine}, in the GTK container"
    linux = {"platform": "linux", "machine": machine, "programs": rows, **extra}
    revision = os.environ.get("NATIVANE_REVISION") or None
    text = json.dumps({"revision": revision, "platforms": [linux]}, indent=2)
    (builds / "measurements.json").write_text(text + "\n")


def measure(name, command, inspected, variables={}):
    run(command, inspected, variables)  # warms the caches of the disk
    before = os.getloadavg()[0]
    times, pss, private = zip(*(run(command, inspected, variables) for _ in range(RUNS)))
    RESULTS[name] = {
        "startup_ms": {
            "median": round(statistics.median(times)),
            "min": round(min(times)),
            "max": round(max(times)),
        },
        "memory_mib": {
            "pss": round(statistics.median(pss) / 1024, 1),
            "private": round(statistics.median(private) / 1024, 1),
        },
    }
    print(
        f"{name}: startup median {statistics.median(times):.0f} ms "
        f"(min {min(times):.0f}, max {max(times):.0f}); "
        f"PSS median {statistics.median(pss) / 1024:.1f} MiB; "
        f"private median {statistics.median(private) / 1024:.1f} MiB; "
        f"load {before:.2f} before, {os.getloadavg()[0]:.2f} after"
    )


def stripped(binary):
    """The size of a binary without its symbols."""
    with tempfile.NamedTemporaryFile() as copy:
        subprocess.run(["strip", "-o", copy.name, binary], check=True)
        return os.stat(copy.name).st_size


def bindings(builds):
    """The counter in each language, the address book in Rust, and the empty window."""
    print("sizes in bytes, as built and stripped")
    binaries = ["rust-counter", "cpp-counter", "go-counter", "libnativane_ffi.so", "rust-contacts"]
    if (builds / "baseline").exists():
        binaries.append("baseline")
    for name in binaries:
        print(f"  {name:24} {(builds / name).stat().st_size} {stripped(builds / name)}")
    package = sum(f.stat().st_size for f in (builds / "python/nativane").iterdir())
    print(f"  {'python package':24} {package}")
    print(f"  {'python-counter.py':24} {(builds / 'python-counter.py').stat().st_size}")
    builds = builds.resolve()
    python = {
        "PYTHONPATH": str(builds / "python"),
        "PYTHONPYCACHEPREFIX": "/tmp/pycache",
        "NATIVANE_LIBRARY": str(builds / "libnativane_ffi.so"),
    }
    measure("rust", [str(builds / "rust-counter")], True)
    measure("cpp", [str(builds / "cpp-counter")], True)
    measure("python", ["python3", str(builds / "python-counter.py")], True, python)
    measure("go", [str(builds / "go-counter")], True)
    measure("contacts", [str(builds / "rust-contacts")], True)
    if (builds / "baseline").exists():
        measure("baseline", [str(builds / "baseline")], False)
    programs = [
        (name, "counter", name, builds / f"{name}-counter") for name in ("rust", "cpp", "go")
    ]
    programs.insert(2, ("python", "counter", "python", builds / "python-counter.py"))
    programs.append(("contacts", "contacts", "rust", builds / "rust-contacts"))
    if (builds / "baseline").exists():
        programs.append(("baseline", "empty window", None, builds / "baseline"))
    library = builds / "libnativane_ffi.so"
    extra = {
        "library": {
            "file": library.name,
            "bytes": library.stat().st_size,
            "bytes_stripped": stripped(library),
        },
        "python_package_bytes": package,
    }
    write_json(builds, programs, extra)
    subprocess.run(["python3", "--version"], check=True)
    subprocess.run(["go", "version"], check=True)
    subprocess.run(["g++", "--version"], check=True)
    subprocess.run(["rustc", "--version"], check=True)


def main():
    if sys.argv[1] == "--bindings":
        bindings(pathlib.Path(sys.argv[2]))
        return
    builds = pathlib.Path(sys.argv[1])
    print("sizes in bytes")
    for binary in sorted(builds.iterdir()):
        print(f"  {binary.name:24} {binary.stat().st_size}")
    builds = builds.resolve()
    measured = [b for b in sorted(builds.iterdir()) if b.name.endswith(("-inspect", "-baseline"))]
    for binary in measured:
        measure(binary.name, [str(binary.resolve())], binary.name.endswith("-inspect"))
    # The name of a build says what it is, such as `small-counter-inspect`.
    write_json(builds, [(b.name, b.name, "rust", b) for b in measured])


main()
