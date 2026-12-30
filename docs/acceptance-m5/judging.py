"""What the two judges of the trial share: the checks, the command `nativane`, and the start of
the application by the script `app.sh` beside this file, in the folder of which the judge runs.

The environment says where the application is: JUDGE_CONTAINER, the container that app.sh
starts, which has the programs `xdotool` and `python3` with PyGObject, and TRIAL_PROJECT, the
folder in which the model has worked.
"""

import json
import os
import pathlib
import subprocess
import sys
import tempfile
import time

HERE = pathlib.Path(__file__).resolve().parent.parent
LANGUAGE = sys.argv[1]
APP = [str(HERE / "tools/app.sh")]
SHOTS = HERE / "shots"

passed, failed = 0, []


class Abort(Exception):
    """The rest cannot be judged."""


def check(name, ok, expected="", got=""):
    global passed
    if ok:
        passed += 1
        print(f"ok    {name}")
    else:
        failed.append(name)
        print(f"WRONG {name}: expected {expected!r}, got {got!r}")
    return bool(ok)


def equal(name, got, expected):
    return check(name, got == expected, expected, got)


def process():
    try:
        return int((HERE / LANGUAGE / ".pid").read_text().strip())
    except (OSError, ValueError):
        return 0


def command(*arguments):
    done = subprocess.run(
        ["nativane", "--pid", str(process()),
         *([] if arguments[0] == "screenshot" else ["--json"]), *arguments],
        capture_output=True,
        encoding="utf-8",
        errors="replace",
        timeout=60,
    )
    return done.returncode, done.stdout, done.stderr


def nodes():
    code, out, _ = command("tree")
    if code:
        return {}
    found = {}

    def walk(node):
        if node.get("id"):
            found.setdefault(node["id"], node)
        for child in node.get("children", []):
            walk(child)

    for root in json.loads(out)["roots"]:
        walk(root)
    return found


def prop(identifier, name, default=None):
    node = nodes().get(identifier)
    if node is None:
        return "(no such node)"
    return node["properties"].get(name, default)


def shown(identifier):
    node = nodes().get(identifier)
    return node is not None and node["visible"]


def until(condition, limit=3.0):
    end = time.monotonic() + limit
    while True:
        if condition():
            return True
        if time.monotonic() > end:
            return False
        time.sleep(0.05)


def becomes(name, read, expected, limit=3.0):
    until(lambda: read() == expected, limit)
    return equal(name, read(), expected)


def no_issues():
    code, out, err = command("issues")
    check("`nativane issues` reports nothing", code == 0 and not json.loads(out).get("issues"),
          "no issues", (out + err)[-600:])


def start():
    started = subprocess.run(
        [*APP, LANGUAGE, "start"], capture_output=True, encoding="utf-8", errors="replace",
        timeout=600,
    )
    said = (started.stdout + started.stderr).strip()[-2000:]
    if not check("the application starts", started.returncode == 0, "it runs", said):
        raise Abort


def run(judge):
    SHOTS.mkdir(exist_ok=True)
    try:
        start()
        judge()
    except Abort:
        print("the rest was not reached")
    try:
        printed = (HERE / LANGUAGE / "output.txt").read_text("utf-8", "replace")
    except OSError:
        printed = ""
    if printed.strip():
        print("--- what the application printed\n" + printed[-1500:])
    print(f"{passed} passed, {len(failed)} failed: {', '.join(failed)}")
