"""Judges the control of task-level.md on Linux with GTK4: `judge_level.py <language>`,
started as judging.py says. Keys and mouse are those of the X server (XTEST), and the screen
reader asks over the bus of AT-SPI, as `crates/nativane/tests/user` does. The pictures stay in
the folder `shots` of the run, to be looked at."""

import json
import os
import subprocess
import time

from judging import (SHOTS, Abort, becomes, check, command, equal, no_issues, nodes, process,
                     prop, run, until)

NAME = "Recording level"

# Runs in the container of the application, with its display and its bus.
INSIDE = r'''
import json, os, subprocess, sys
pid = int(open("/state-pid/pid").read())
for entry in open(f"/proc/{pid}/environ", "rb").read().split(b"\0"):
    if entry:
        key, _, value = entry.decode("utf-8", "replace").partition("=")
        os.environ[key] = value

def xdotool(*arguments):
    return subprocess.run(["xdotool", *arguments], capture_output=True, text=True).stdout

def window():
    """The largest window of the program: its id, place and size."""
    best = None
    for found in xdotool("search", "--pid", str(pid)).split():
        values = dict(l.split("=") for l in xdotool("getwindowgeometry", "--shell", found).split())
        area = [int(values[k]) for k in ("X", "Y", "WIDTH", "HEIGHT")]
        if best is None or area[2] * area[3] > best[1][2] * best[1][3]:
            best = found, area
    return best

def reader(name):
    from gi.repository import Gio, GLib
    def call(bus, owner, path, interface, method, arguments=None):
        try:
            return bus.call_sync(owner, path, interface, method, arguments, None,
                                 Gio.DBusCallFlags.NONE, 5000, None).unpack()
        except GLib.Error:
            return None
    session = Gio.bus_get_sync(Gio.BusType.SESSION)
    address = call(session, "org.a11y.Bus", "/org/a11y/bus", "org.a11y.Bus", "GetAddress")[0]
    bus = Gio.DBusConnection.new_for_address_sync(address,
        Gio.DBusConnectionFlags.AUTHENTICATION_CLIENT
        | Gio.DBusConnectionFlags.MESSAGE_BUS_CONNECTION, None, None)
    accessible = "org.a11y.atspi.Accessible"
    def get(owner, path, interface, what):
        found = call(bus, owner, path, "org.freedesktop.DBus.Properties", "Get",
                     GLib.Variant("(ss)", (interface, what)))
        return None if found is None else found[0]
    def children(owner, path):
        found = call(bus, owner, path, accessible, "GetChildren")
        return found[0] if found else []
    def find(owner, path):
        """All with the name: an application may have given it to the host, too."""
        if get(owner, path, accessible, "Name") == name:
            yield owner, path
        for child in children(owner, path):
            yield from find(*child)
    for owner, path in children("org.a11y.atspi.Registry", "/org/a11y/atspi/accessible/root"):
        found = call(bus, "org.freedesktop.DBus", "/org/freedesktop/DBus",
                     "org.freedesktop.DBus", "GetConnectionUnixProcessID",
                     GLib.Variant("(s)", (owner,)))
        if found and found[0] == pid:
            named = [(call(bus, *one, accessible, "GetRoleName"), one) for one in find(owner, path)]
            if named:
                role, control = next((n for n in named if n[0] and n[0][0] == "slider"), named[0])
                state = call(bus, *control, accessible, "GetState")
                return {"role": role[0] if role else None,
                        "value": get(*control, "org.a11y.atspi.Value", "CurrentValue"),
                        "sensitive": bool(state and state[0][0] & (1 << 24))}
    return None

what, arguments = sys.argv[1], json.loads(sys.argv[2])
if what == "reader":
    print(json.dumps(reader(arguments)))
elif what == "window":
    print(json.dumps(window()[1]))
else:
    xdotool("windowfocus", "--sync", window()[0])
    for one in arguments:
        xdotool(*one)
'''


def inside(what, arguments=None):
    done = subprocess.run(
        ["podman", "exec", "-i", os.environ["JUDGE_CONTAINER"], "python3", "-I", "-", what,
         json.dumps(arguments)],
        input=INSIDE, capture_output=True, text=True, timeout=90,
    )
    try:
        return json.loads(done.stdout) if done.stdout.strip() else None
    except ValueError:
        return None


def key(*names):
    inside("do", [["key", "--delay", "60", name] for name in names])


def place(identifier):
    """The area of a node in the window: x, y, width, height."""
    node = nodes().get(identifier)
    if node is None:
        raise Abort
    # x, y, width and height; `window_frame` is from the corner of the window's content.
    return tuple(node.get("window_frame") or node["frame"])


def drag(start, *through):
    """Presses on the control at this share of its width and drags through the others."""
    left, top, width, height = place("level")
    content = place("main")
    x, y, window_width, window_height = inside("window")
    # Above the content is the title bar.
    above = window_height - content[3]

    def at(share):
        return ["mousemove", "--sync", str(max(0, round(x + left + share * width))),
                str(round(y + above + top + height / 2))]

    steps, last = [at(start), ["mousedown", "1"]], start
    for share in through:
        steps += [at(last + (share - last) * part / 4) for part in (1, 2, 3, 4)]
        last = share
    inside("do", steps + [["mouseup", "1"]])


def level():
    text = prop("value", "text")
    return text


def number():
    text = str(level())
    return int(text[7:]) if text.startswith("Level: ") and text[7:].isdigit() else None


def picture(name):
    path = SHOTS / f"{name}.png"
    path.unlink(missing_ok=True)
    code, _, err = command("screenshot", "level", "--output", str(path))
    if code:
        check(f"a picture can be taken ({name})", False, "a PNG", err[-300:])
        return None
    return path.read_bytes()


def settled(name):
    """The picture once two in a row are the same."""
    last = picture(name)
    for _ in range(20):
        time.sleep(0.1)
        now = picture(name)
        if now == last:
            break
        last = now
    return last


def focused(identifier):
    node = nodes().get(identifier)
    return bool(node and node.get("focused"))


def busy():
    def ticks():
        fields = open(f"/proc/{process()}/stat").read().rsplit(")", 1)[1].split()
        return int(fields[11]) + int(fields[12])

    time.sleep(1.5)
    before = ticks()
    time.sleep(3)
    return (ticks() - before) * 1000 // os.sysconf("SC_CLK_TCK")


def judge():
    no_issues()
    equal("the title", prop("main", "title"), "Level")
    node = nodes().get("level")
    if not check("`level` is there", node is not None, "a node", "none"):
        raise Abort
    equal("it is a control of its own", node["kind"], "NativeHost")
    for identifier in ("value", "reset", "lock"):
        check(f"`{identifier}` is there", identifier in nodes(), "a node", "none")
    becomes("3 at the start", level, "Level: 3")
    (SHOTS / "window.png").unlink(missing_ok=True)
    command("screenshot", "main", "--output", str(SHOTS / "window.png"))
    at_three = settled("at-3")

    heard = inside("reader", NAME)
    if check("a screen reader finds it by its name", heard is not None, NAME, "nothing"):
        equal("as a slider", heard["role"], "slider")
        equal("with its value", heard["value"], 3.0)
        check("as usable", heard["sensitive"], "sensitive", "not")

    # Tab reaches it, from wherever the focus is.
    for _ in range(8):
        if focused("level"):
            break
        key("Tab")
    check("Tab reaches it", focused("level"), "focused", "never")
    for name, expected in (("Right", 4), ("Up", 5), ("Left", 4), ("Down", 3), ("Right", 4)):
        key(name)
        becomes(f"{name} gives {expected}", level, f"Level: {expected}")
    at_four = settled("at-4")
    check("the drawing changes with the value", at_three != at_four, "another picture", "same")
    heard = inside("reader", NAME)
    equal("a screen reader hears the new value", heard and heard["value"], 4.0)

    drag(0.5, 1.3)
    becomes("dragging past the right end gives 10", level, "Level: 10")
    at_ten = settled("at-10")
    key("Right", "Up")
    becomes("it stops at 10", level, "Level: 10")
    drag(0.5, -0.3)
    becomes("dragging past the left end gives 0", level, "Level: 0")
    at_zero = settled("at-0")
    check("0 and 10 look different", at_zero != at_ten, "another picture", "same")
    key("Left", "Down")
    becomes("it stops at 0", level, "Level: 0")
    seen = []
    places = ((0.22, (1, 2, 3)), (0.48, (4, 5, 6)), (0.77, (7, 8, 9)))
    for share, near in places:
        drag(share)
        until(lambda: number() in near)
        seen.append(number())
    check("a press sets the level where the pointer is",
          all(one in near for one, (_, near) in zip(seen, places)), "about 2, 5, 8", seen)
    # It ends far from where it was, so an answer that comes too early cannot pass.
    drag(0.8, 0.5, 0.25)
    until(lambda: number() in (2, 3, 4))
    check("dragging follows the pointer", number() in (2, 3, 4), "about 3", number())

    command("click", "reset")
    becomes("Reset gives 3", level, "Level: 3")
    until(lambda: not focused("level"), 1)
    again = settled("after-reset")
    check("the drawing follows the reset", again == at_three, "the picture of 3", "another")
    heard = inside("reader", NAME)
    equal("a screen reader hears of the reset", heard and heard["value"], 3.0)

    command("toggle", "lock")
    becomes("Lock disables it", lambda: nodes().get("level", {}).get("enabled"), False)
    locked = settled("locked")
    check("it looks disabled", locked != at_three, "another picture", "the same")
    heard = inside("reader", NAME)
    check("a screen reader hears that it is disabled", heard and not heard["sensitive"],
          "not sensitive", heard)
    drag(0.5, 1.3)
    key("Right", "Up")
    until(lambda: level() != "Level: 3", 1)
    equal("neither mouse nor keys change it then", level(), "Level: 3")
    command("toggle", "lock")
    becomes("unlocked again", lambda: nodes().get("level", {}).get("enabled"), True)
    drag(0.5, 1.3)
    becomes("and usable again", level, "Level: 10")

    command("click", "reset")
    for _ in range(8):
        if focused("level"):
            break
        key("Tab")
    key("Right")
    used = busy()
    check("no processor time while nothing changes", used <= 60, "at most 60 ms in 3 s",
          f"{used} ms")
    no_issues()


run(judge)
