"""Ctrl-C and other signals of the operating system, each in a program of its own."""

from __future__ import annotations

import signal
import subprocess
import threading
import unittest

from support import output_of, start

# Python ends itself with the signal after a KeyboardInterrupt that nobody
# catches, so that a shell sees it.
INTERRUPTED = -signal.SIGINT

START = """
import os, signal, sys, threading
from nativane import App

def say(text):
    # Not `print`, which a handler for a signal must not call inside another one.
    os.write(1, f"{text}\\n".encode())

def spin():
    say("ready")
    while True:
        pass
"""


@unittest.skipIf(not hasattr(signal, "SIGUSR1"), "sends signals as on Unix")
class Interrupts(unittest.TestCase):
    def signalled(
        self, program: str, *signals: signal.Signals
    ) -> tuple[int, list[str], str]:
        """What a program does that says "ready" before each of these signals."""
        process: subprocess.Popen[str] = start(START + program)
        assert process.stdout is not None
        # One that does not say anything ends here.
        limit = threading.Timer(30, process.kill)
        limit.start()
        self.addCleanup(limit.cancel)
        for number in signals:
            line = process.stdout.readline()
            if line != "ready\n":
                process.kill()
                self.fail(f"{line!r}{output_of(process)}")
            process.send_signal(number)
        status, out, err = output_of(process)
        return status, out.splitlines(), err

    def test_ctrl_c_ends_an_application_that_waits(self) -> None:
        status, out, err = self.signalled(
            """
def build(ui):
    window = ui.window().on_closed(lambda: say("closed"))
    window.on_close_requested(lambda: say("asked"))
    ui.post(say, "ready")
App("dev.nativane.Test").run(build)
say("not here")
""",
            signal.SIGINT,
        )
        self.assertEqual((status, out), (INTERRUPTED, ["closed"]))
        self.assertTrue(err.endswith("\nKeyboardInterrupt\n"), err)
        self.assertNotIn("ignored", err)

    def test_ctrl_c_ends_a_handler_that_computes(self) -> None:
        status, out, err = self.signalled(
            """
def build(ui):
    ui.window().on_closed(lambda: say("closed"))
    ui.post(spin)
try:
    App("dev.nativane.Test").run(build)
except KeyboardInterrupt:
    say("caught")
""",
            signal.SIGINT,
        )
        self.assertEqual((status, out, err), (0, ["closed", "caught"], ""))

    def test_ctrl_c_ends_a_function_that_builds(self) -> None:
        status, out, err = self.signalled(
            """
def build(ui):
    ui.window().on_closed(lambda: say("closed"))
    spin()
App("dev.nativane.Test").run(build)
""",
            signal.SIGINT,
        )
        # Nothing was shown, so nothing was closed.
        self.assertEqual((status, out), (INTERRUPTED, []))
        self.assertIn("in spin", err)

    def test_the_handler_of_the_application_stays(self) -> None:
        status, out, err = self.signalled(
            """
count = 0
def on_signal(number, frame):
    global count
    count += 1
    say("ready" if count < 3 else "enough")
    if count == 3:
        ui.quit()
signal.signal(signal.SIGINT, on_signal)
def build(new):
    global ui
    ui = new
    ui.window()
    ui.post(say, "ready")
App("dev.nativane.Test").run(build)
assert signal.getsignal(signal.SIGINT) is on_signal
""",
            signal.SIGINT,
            signal.SIGINT,
            signal.SIGINT,
        )
        self.assertEqual((status, out, err), (0, ["enough"], ""))

    def test_a_handler_for_another_signal_may_raise(self) -> None:
        status, out, err = self.signalled(
            """
signal.signal(signal.SIGTERM, lambda *_: sys.exit(5))
def build(ui):
    ui.window().on_closed(lambda: say("closed"))
    ui.post(say, "ready")
App("dev.nativane.Test").run(build)
""",
            signal.SIGTERM,
        )
        self.assertEqual((status, out, err), (5, ["closed"], ""))

    def test_it_may_raise_while_the_application_is_busy(self) -> None:
        # The signal then mostly arrives as the library calls a function of Python,
        # before the first statement of that.
        status, out, err = self.signalled(
            """
signal.signal(signal.SIGTERM, lambda *_: sys.exit(5))
def build(ui):
    count = ui.state(0)
    label = ui.label().text(count.map(str))
    ui.window().child(label).on_closed(lambda: say("closed"))
    def again():
        count.update(lambda n: n + 1)
        ui.post(again)
    for _ in range(20):
        ui.post(again)
    ui.post(say, "ready")
App("dev.nativane.Test").run(build)
""",
            signal.SIGTERM,
        )
        self.assertEqual((status, out, err), (5, ["closed"], ""))

    def test_everything_is_as_before_afterwards(self) -> None:
        status, _out, err = output_of(
            start(
                """
import os, signal, sys, threading
from nativane import App
fds = lambda: len(os.listdir("/proc/self/fd")) if os.path.isdir("/proc/self/fd") else 0
_, mine = os.pipe()
os.set_blocking(mine, False)
signal.set_wakeup_fd(mine)
def run():
    App("dev.nativane.Test").run(lambda ui: (ui.window(), ui.quit()))
run()
before = fds()
run()
assert fds() == before
assert signal.getsignal(signal.SIGINT) is signal.default_int_handler
assert signal.set_wakeup_fd(-1) == mine
assert sys.unraisablehook is sys.__unraisablehook__
assert threading.active_count() == 1
"""
            )
        )
        self.assertEqual((status, err), (0, ""))

    def test_an_event_loop_around_it_learns_of_its_signals(self) -> None:
        status, out, err = self.signalled(
            """
import asyncio
def build(ui):
    ui.window()
    signal.signal(signal.SIGUSR2, lambda *_: ui.quit())
    ui.post(say, "ready")
async def main():
    came = asyncio.Event()
    asyncio.get_running_loop().add_signal_handler(signal.SIGUSR1, came.set)
    def ending(ui):
        build(ui)
        ui.post(signal.raise_signal, signal.SIGUSR1)
    App("dev.nativane.Test").run(ending)
    await asyncio.wait_for(came.wait(), 20)
    say("came")
asyncio.run(main())
""",
            signal.SIGUSR2,
        )
        self.assertEqual((status, out, err), (0, ["came"], ""))

    def test_an_application_on_another_thread_is_ended_by_the_main_one(self) -> None:
        status, out, err = self.signalled(
            """
def build(new):
    global ui
    ui = new
    ui.window().on_closed(lambda: say("closed"))
    ui.post(built.set)
built, ended = threading.Event(), threading.Event()
def run():
    App("dev.nativane.Test").run(build)
    ended.set()
threading.Thread(target=run).start()
try:
    built.wait()
    # Only here, where the exception is caught.
    say("ready")
    # With a limit, as Python 3.14 without the GIL can miss a signal that comes
    # just before a wait begins, also in a program without Nativane.
    while not ended.wait(0.1):
        pass
except KeyboardInterrupt:
    ui.quit()
""",
            signal.SIGINT,
        )
        self.assertEqual((status, out, err), (0, ["closed"], ""))


if __name__ == "__main__":
    unittest.main()
