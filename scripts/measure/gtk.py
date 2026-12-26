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
TREE = b'{"jsonrpc":"2.0","id":1,"method":"tree"}\n'


def placed(path):
    """Whether the application answers with a frame of the window's content that
    has a size. Before the first picture GTK shows every node as 0 x 0."""
    with socket.socket(socket.AF_UNIX) as client:
        try:
            client.connect(path)
        except (FileNotFoundError, ConnectionRefusedError):
            return False
        client.sendall(TREE)
        roots = json.loads(client.makefile("rb").readline())["result"]["roots"]
        frame = roots and roots[0]["children"] and roots[0]["children"][0]["frame"]
        return bool(frame and frame[2] > 0 and frame[3] > 0)


def memory(pid):
    """PSS and private memory in KiB."""
    fields = {}
    for line in pathlib.Path(f"/proc/{pid}/smaps_rollup").read_text().splitlines()[1:]:
        name, value = line.split()[:2]
        fields[name.rstrip(":")] = int(value)
    return fields["Pss"], fields["Private_Clean"] + fields["Private_Dirty"]


def run(binary, inspected):
    """One start: milliseconds to the first frame, PSS and private memory."""
    with tempfile.TemporaryDirectory() as directory:
        environment = dict(os.environ, XDG_RUNTIME_DIR=directory)
        if inspected:
            environment["NATIVANE_INSPECT"] = "1"
        start = time.monotonic()
        process = subprocess.Popen(
            [binary], env=environment, stdout=None if inspected else subprocess.PIPE
        )
        try:
            if inspected:
                path = f"{directory}/nativane/{process.pid}.sock"
                while not placed(path):
                    assert process.poll() is None, f"{binary} has ended"
                    assert time.monotonic() - start < 30, f"{binary} does not answer"
                    time.sleep(0.0005)
            else:
                assert process.stdout.readline(), f"{binary} has printed nothing"
            took = (time.monotonic() - start) * 1000
            time.sleep(SETTLE)
            return (took, *memory(process.pid))
        finally:
            process.kill()
            process.wait()


def main():
    builds = pathlib.Path(sys.argv[1])
    print("sizes in bytes")
    for binary in sorted(builds.iterdir()):
        print(f"  {binary.name:24} {binary.stat().st_size}")
    measured = [b for b in sorted(builds.iterdir()) if b.name.endswith(("-inspect", "-baseline"))]
    for binary in measured:
        inspected = binary.name.endswith("-inspect")
        run(binary, inspected)  # warms the caches of the disk
        before = os.getloadavg()[0]
        times, pss, private = zip(*(run(binary, inspected) for _ in range(RUNS)))
        print(
            f"{binary.name}: startup median {statistics.median(times):.0f} ms "
            f"(min {min(times):.0f}, max {max(times):.0f}); "
            f"PSS median {statistics.median(pss) / 1024:.1f} MiB; "
            f"private median {statistics.median(private) / 1024:.1f} MiB; "
            f"load {before:.2f} before, {os.getloadavg()[0]:.2f} after"
        )


main()
