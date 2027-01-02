"""Starts Orca, does something as the user and prints what Orca says about it, see README.md."""
import ast
import os
import re
import socket
import subprocess
import sys
import time

LOG = "/out/orca-debug.log"
SAID = re.compile(r"SPEECH OUTPUT: '(.*?)'(?: voice| rate|\s*\{|\s*$)", re.DOTALL)


def seat(line):
    with socket.socket(socket.AF_UNIX) as connection:
        connection.connect("/tmp/seat.sock")
        connection.sendall((line + "\n").encode())
        connection.shutdown(socket.SHUT_WR)
        answer = connection.recv(4096).decode()
    if answer.startswith("error"):
        sys.exit(answer)


def size():
    return os.path.getsize(LOG) if os.path.exists(LOG) else 0


def settle(since, quiet=1.5, limit=20.0):
    """Waits until Orca has said nothing new for a while, and returns what it has said."""
    began = last = time.monotonic()
    said = []
    while True:
        time.sleep(0.1)
        with open(LOG, "rb") as log:
            log.seek(since)
            text = log.read().decode(errors="replace")
        now = [match.group(1) for match in SAID.finditer(text)]
        if len(now) != len(said):
            said, last = now, time.monotonic()
        if time.monotonic() - last >= quiet or time.monotonic() - began >= limit:
            return said


# Orca keeps the lines of its log until there are enough of them: this runs it with a log that
# writes each line at once.
ORCA = """
import builtins, runpy, sys
opened, log = builtins.open, sys.argv[1]
def line_by_line(file, mode="r", *args, **keywords):
    if file == log and "w" in mode:
        keywords["buffering"] = 1
    return opened(file, mode, *args, **keywords)
builtins.open = line_by_line
sys.argv = ["orca", "--replace", "--debug-file=" + log]
runpy.run_path("/usr/bin/orca", run_name="__main__")
"""


def start():
    with open("/tmp/orca.out", "wb") as out:
        subprocess.Popen([sys.executable, "-c", ORCA, LOG], stdout=out, stderr=out,
                         start_new_session=True,
                         # Orca 48 reads the keys with xkbcomp, through Xwayland.
                         env={**os.environ, "DISPLAY": ":0"})
    for _ in range(300):
        if size():
            break
        time.sleep(0.1)
    return settle(0, quiet=4.0, limit=40.0)


def main():
    words = sys.argv[1:]
    if words == ["start"]:
        said = start()
    elif words[:1] == ["wait"]:
        # What Orca says by itself, for some seconds at most.
        said = settle(size(), quiet=float(words[1]), limit=float(words[1]) * 3)
    else:
        since = size()
        if words:
            seat(" ".join(words))
        said = settle(since)
    print("\n".join(f"  > {line}" for line in said) or "  (nothing)")


main()
