"""Holds the pointer and keyboard of a user, from outside of the applications, and takes
pictures of the whole screen. One command per connection on /tmp/seat.sock, see README.md."""
import json
import os
import socket
import struct
import sys
import time
import zlib

import dbus

KEYSYMS = {
    "Return": 0xFF0D, "Escape": 0xFF1B, "Tab": 0xFF09, "BackSpace": 0xFF08, "Delete": 0xFFFF,
    "Left": 0xFF51, "Up": 0xFF52, "Right": 0xFF53, "Down": 0xFF54, "Home": 0xFF50, "End": 0xFF57,
    "space": 0x20, "Control": 0xFFE3, "Shift": 0xFFE1, "Alt": 0xFFE9, "Super": 0xFFEB,
    "Menu": 0xFF67, **{f"F{i}": 0xFFBD + i for i in range(1, 13)},
    "Page_Up": 0xFF55, "Page_Down": 0xFF56, "Insert": 0xFF63,
    # The number pad, which holds the keys of the flat review of Orca.
    "KP_7": 0xFF95, "KP_8": 0xFF97, "KP_9": 0xFF9A, "KP_5": 0xFF9D, "KP_Enter": 0xFF8D,
}
# Codes of the keys of a US keyboard, as the kernel has them.
EVDEV = {
    "Escape": 1, "BackSpace": 14, "Tab": 15, "Return": 28, "Control": 29, "Shift": 42,
    "Alt": 56, "space": 57, "Home": 102, "Up": 103, "Left": 105, "Right": 106, "End": 107,
    "Down": 108, "Delete": 111, "Super": 125, "Menu": 127, "F11": 87, "F12": 88,
    **{f"F{i}": 58 + i for i in range(1, 11)},
}
for row, first in (("1234567890-=", 2), ("qwertyuiop[]", 16), ("asdfghjkl;'`", 30),
                   ("\\zxcvbnm,./", 43)):
    EVDEV.update({char: first + i for i, char in enumerate(row)})
EVDEV[" "] = 57
SHIFTED = dict(zip('!@#$%^&*()_+{}:"~|<>?', "1234567890-=[];'`\\,./"))
BUTTONS = {"left": 272, "right": 273, "middle": 274}


def png(path, width, height, rows):
    """Writes RGB rows as a PNG."""
    def chunk(kind, data):
        return struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data))

    with open(path, "wb") as file:
        file.write(b"\x89PNG\r\n\x1a\n"
                   + chunk(b"IHDR", struct.pack(">IIBBBBB", width, height, 8, 2, 0, 0, 0))
                   + chunk(b"IDAT", zlib.compress(b"".join(b"\0" + row for row in rows), 6))
                   + chunk(b"IEND", b""))


class Gnome:
    def __init__(self, scale):
        self.bus = dbus.SessionBus()
        self.wait("org.gnome.Mutter.RemoteDesktop")
        self.wait("org.gnome.Shell.Screenshot")
        manager = self.object("org.gnome.Mutter.RemoteDesktop", "/org/gnome/Mutter/RemoteDesktop",
                              "org.gnome.Mutter.RemoteDesktop")
        self.session = self.object("org.gnome.Mutter.RemoteDesktop", manager.CreateSession(),
                                   "org.gnome.Mutter.RemoteDesktop.Session")
        self.session.Start()
        self.set_scale(float(scale))
        # A session begins in the overview of the activities, which takes all input.
        for _ in range(100):
            if self.evaluate("Main.layoutManager._startingUp") == "false":
                break
            time.sleep(0.1)
        self.evaluate("Main.overview.hide()")

    def wait(self, name):
        for _ in range(300):
            if self.bus.name_has_owner(name):
                return
            time.sleep(0.1)
        raise RuntimeError(f"no {name} on the bus")

    def object(self, name, path, interface):
        return dbus.Interface(self.bus.get_object(name, path), interface)

    def set_scale(self, scale):
        config = self.object("org.gnome.Mutter.DisplayConfig", "/org/gnome/Mutter/DisplayConfig",
                             "org.gnome.Mutter.DisplayConfig")
        serial, monitors, _, _ = config.GetCurrentState()
        (connector, *_), modes, _ = monitors[0]
        mode = modes[0]
        # Mutter takes only the scales that it offers, such as 1.4984 for 1.5.
        best = min(mode[5], key=lambda offered: abs(offered - scale))
        config.ApplyMonitorsConfig(serial, 1, [(0, 0, dbus.Double(best), 0, True,
                                                [(connector, mode[0], {})])], {})
        print("scale", float(best), flush=True)

    at = None

    def move(self, x, y):
        """Mutter moves a virtual pointer only by a difference: from the corner once."""
        if self.at is None:
            self.session.NotifyPointerMotionRelative(-10000.0, -10000.0)
            self.at = 0.0, 0.0
        self.session.NotifyPointerMotionRelative(float(x) - self.at[0], float(y) - self.at[1])
        self.at = float(x), float(y)

    def button(self, code, down):
        self.session.NotifyPointerButton(dbus.Int32(code), down)

    def wheel(self, steps):
        self.session.NotifyPointerAxisDiscrete(dbus.UInt32(0), dbus.Int32(steps))

    def key(self, name, down):
        sym = KEYSYMS.get(name) or (ord(name) if ord(name) < 256 else 0x01000000 + ord(name))
        self.session.NotifyKeyboardKeysym(dbus.UInt32(sym), down)

    def text(self, text):
        for char in text:
            self.key(char, True)
            self.key(char, False)
            time.sleep(0.01)

    def shot(self, path):
        screenshot = self.object("org.gnome.Shell.Screenshot", "/org/gnome/Shell/Screenshot",
                                 "org.gnome.Shell.Screenshot")
        screenshot.Screenshot(True, False, path)

    def evaluate(self, script):
        shell = self.object("org.gnome.Shell", "/org/gnome/Shell", "org.gnome.Shell")
        ok, result = shell.Eval(script)
        if not ok:
            raise RuntimeError(str(result))
        return str(result)


class Kde:
    """KWin's org_kde_kwin_fake_input, spoken directly over the socket, the screen read from the X server under it."""

    def __init__(self, _scale):
        self.wire = socket.socket(socket.AF_UNIX)
        self.wire.connect(os.path.join(os.environ["XDG_RUNTIME_DIR"], "wayland-0"))
        self.send(1, 1, struct.pack("<I", 2))  # wl_display.get_registry
        self.send(1, 0, struct.pack("<I", 3))  # wl_display.sync
        found, data = None, b""
        while True:
            data += self.wire.recv(65536)
            while len(data) >= 8:
                target, word = struct.unpack("<II", data[:8])
                size, opcode = word >> 16, word & 0xFFFF
                if len(data) < size:
                    break
                body, data = data[8:size], data[size:]
                if target == 2 and opcode == 0:
                    name, length = struct.unpack("<II", body[:8])
                    interface = body[8:8 + length - 1].decode()
                    if interface == "org_kde_kwin_fake_input":
                        version = struct.unpack("<I", body[-4:])[0]
                        found = name, min(version, 4)
                if target == 3:
                    break
            else:
                continue
            break
        if not found:
            raise RuntimeError("KWin offers no org_kde_kwin_fake_input")
        name, version = found
        self.send(2, 0, struct.pack("<I", name) + self.string("org_kde_kwin_fake_input")
                  + struct.pack("<II", version, 4))
        self.send(4, 0, self.string("seat") + self.string("a trial"))

    def send(self, target, opcode, body=b""):
        self.wire.sendall(struct.pack("<II", target, (len(body) + 8) << 16 | opcode) + body)

    @staticmethod
    def string(text):
        data = text.encode() + b"\0"
        return struct.pack("<I", len(data)) + data + b"\0" * (-len(data) % 4)

    @staticmethod
    def fixed(value):
        return struct.pack("<i", int(float(value) * 256))

    def move(self, x, y):
        self.send(4, 9, self.fixed(x) + self.fixed(y))

    def button(self, code, down):
        self.send(4, 2, struct.pack("<II", code, int(down)))

    def wheel(self, steps):
        self.send(4, 3, struct.pack("<I", 0) + self.fixed(15 * steps))

    def key(self, name, down):
        self.send(4, 10, struct.pack("<II", EVDEV[name], int(down)))

    def text(self, text):
        for char in text:
            base = SHIFTED.get(char, char.lower())
            shift = base != char
            if shift:
                self.key("Shift", True)
            self.key(base, True)
            self.key(base, False)
            if shift:
                self.key("Shift", False)
            time.sleep(0.01)

    def shot(self, path):
        """The screen of the X server that KWin draws into, an XWD file of 32-bit pixels."""
        with open("/tmp/fb/Xvfb_screen0", "rb") as file:
            data = file.read()
        header = struct.unpack(">25I", data[:100])
        size, width, height, stride, colors = (header[i] for i in (0, 4, 5, 12, 19))
        start = size + colors * 12
        rows = []
        for y in range(height):
            line = data[start + y * stride:start + y * stride + width * 4]
            rgb = bytearray(width * 3)
            rgb[0::3], rgb[1::3], rgb[2::3] = line[2::4], line[1::4], line[0::4]
            rows.append(bytes(rgb))
        png(path, width, height, rows)

    def evaluate(self, _script):
        raise RuntimeError("only GNOME evaluates")


def chord(seat, keys):
    names = keys.split("+")
    for name in names:
        seat.key(name, True)
        time.sleep(0.02)
    for name in reversed(names):
        seat.key(name, False)
        time.sleep(0.02)


def run(seat, line):
    verb, _, rest = line.partition(" ")
    words = rest.split()
    if verb == "move":
        seat.move(*words)
    elif verb == "click":
        if len(words) >= 2:
            seat.move(words[0], words[1])
            time.sleep(0.1)
        button = BUTTONS[words[2] if len(words) > 2 else "left"]
        seat.button(button, True)
        time.sleep(0.05)
        seat.button(button, False)
    elif verb in ("down", "up"):
        seat.button(BUTTONS[words[0] if words else "left"], verb == "down")
    elif verb == "drag":
        x1, y1, x2, y2 = map(float, words)
        seat.move(x1, y1)
        time.sleep(0.1)
        seat.button(BUTTONS["left"], True)
        for step in range(1, 21):
            seat.move(x1 + (x2 - x1) * step / 20, y1 + (y2 - y1) * step / 20)
            time.sleep(0.02)
        time.sleep(0.2)
        seat.button(BUTTONS["left"], False)
    elif verb == "wheel":
        seat.wheel(int(words[0]))
    elif verb == "key":
        for keys in words:
            chord(seat, keys)
    elif verb in ("press", "release"):
        seat.key(words[0], verb == "press")
    elif verb == "type":
        seat.text(rest)
    elif verb == "shot":
        seat.shot(f"/out/{words[0]}.png")
    elif verb == "eval":
        return seat.evaluate(rest)
    else:
        raise RuntimeError(f"no command {verb}")
    time.sleep(0.15)
    return ""


def main():
    seat = {"gnome": Gnome, "kde": Kde}[sys.argv[1]](sys.argv[2])
    server = socket.socket(socket.AF_UNIX)
    server.bind("/tmp/seat.sock")
    server.listen()
    while True:
        connection, _ = server.accept()
        with connection:
            line = connection.makefile().readline().rstrip("\n")
            try:
                answer = run(seat, line)
            except Exception as error:  # noqa: BLE001 - told to the caller
                answer = f"error: {error}"
            connection.sendall(answer.encode())


main()
