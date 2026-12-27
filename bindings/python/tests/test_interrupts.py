"""Ctrl-C and other signals of the operating system, each in a program of its own."""

from __future__ import annotations

import os
import signal
import subprocess
import sys
import threading
import unittest

from support import HAS_APPKIT, kill, output_of, start

IS_WINDOWS = sys.platform == "win32"

# Python ends itself with the signal after a KeyboardInterrupt that nobody
# catches, so that a shell sees it. On Windows the status is that of a program that
# Ctrl-C has ended.
INTERRUPTED = 0xC000013A if IS_WINDOWS else -signal.SIGINT

# Another signal that ends a program. A console of Windows has only Ctrl-Break.
TERM: signal.Signals = getattr(signal, "SIGBREAK", signal.SIGTERM)

START = """
import os, signal, sys, threading
from nativane import App

TERM = getattr(signal, "SIGBREAK", signal.SIGTERM)

def say(text):
    # Not `print`, which a handler for a signal must not call inside another one.
    os.write(1, f"{text}\\n".encode())

def spin():
    say("ready")
    while True:
        pass

def interrupt():
    if sys.platform == "win32":
        # There, `os.kill` would end the program.
        signal.raise_signal(signal.SIGINT)
    else:
        os.kill(os.getpid(), signal.SIGINT)

"""

if IS_WINDOWS:
    # The keys go to all programs of a console, so each program has one of its own and
    # is told to press them there. One that was started without Ctrl-C needs it back.
    START += """
import ctypes
ctypes.windll.kernel32.SetConsoleCtrlHandler(None, False)
def press():
    while key := os.read(0, 1):
        ctypes.windll.kernel32.GenerateConsoleCtrlEvent(int(key), 0)
threading.Thread(target=press, daemon=True).start()
"""


class Interrupts(unittest.TestCase):
    def signalled(
        self, program: str, *signals: signal.Signals
    ) -> tuple[int, list[str], str]:
        """What a program does that says "ready" before each of these signals."""
        process: subprocess.Popen[str] = start(START + program, stdin=subprocess.PIPE)
        assert process.stdout is not None and process.stdin is not None
        # One that does not say anything ends here.
        limit = threading.Timer(30, kill, [process])
        limit.start()
        self.addCleanup(limit.cancel)
        for number in signals:
            line = process.stdout.readline()
            if line != "ready\n":
                kill(process)
                self.fail(f"{line!r}{output_of(process)}")
            if IS_WINDOWS:
                process.stdin.write("0" if number == signal.SIGINT else "1")
                process.stdin.flush()
            else:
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
signal.signal(TERM, lambda *_: sys.exit(5))
def build(ui):
    ui.window().on_closed(lambda: say("closed"))
    ui.post(say, "ready")
App("dev.nativane.Test").run(build)
""",
            TERM,
        )
        self.assertEqual((status, out, err), (5, ["closed"], ""))

    def test_it_may_raise_while_the_application_is_busy(self) -> None:
        # The signal then mostly arrives as the library calls a function of Python,
        # before the first statement of that.
        status, out, err = self.signalled(
            """
signal.signal(TERM, lambda *_: sys.exit(5))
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
            TERM,
        )
        self.assertEqual((status, out, err), (5, ["closed"], ""))

    def test_it_may_raise_while_the_application_sets_signals_up(self) -> None:
        # Simulated, as no signal can be sent at exactly these places.
        for place, interruption in {
            "before the thread that reads them is started": """
def interrupted(thread):
    sys.exit(5)
threading.Thread.start = interrupted
""",
            "before the descriptor that was there is noted": """
def interrupted(descriptor, **options):
    signal.set_wakeup_fd = real
    real(descriptor, **options)
    sys.exit(5)
signal.set_wakeup_fd = interrupted
""",
        }.items():
            with self.subTest(place):
                program = f"""
hook, real = sys.unraisablehook, signal.set_wakeup_fd
{interruption}
try:
    App("dev.nativane.Test").run(lambda ui: ui.window())
finally:
    say(signal.getsignal(signal.SIGINT) is signal.default_int_handler)
    say(sys.unraisablehook is hook)
    say(real(-1))
"""
                status, out, err = output_of(start(START + program, "-W", "error"))
                expected = (5, ["True", "True", "-1"], "")
                self.assertEqual((status, out.splitlines(), err), expected)

    def test_it_is_never_lost_while_the_interface_is_built(self) -> None:
        # Many of these come as the library calls a function of Python, before the
        # first statement of that.
        for handler, exception in [
            ("signal.default_int_handler", "KeyboardInterrupt"),
            ("lambda *_: sys.exit(5)", "SystemExit"),
        ]:
            with self.subTest(exception):
                program = f"""
signal.signal(signal.SIGINT, {handler})
def build(ui):
    ui.window().on_closed(lambda: say("closed"))
    count = ui.state(0)
    is_at_it, sent = threading.Event(), threading.Event()
    def send():
        is_at_it.wait()
        interrupt()
        sent.set()
    threading.Thread(target=send).start()
    while not sent.is_set():
        ui.label().text(count.map(str))
        is_at_it.set()
    # It has arrived at the latest with the next call of the system.
    os.getppid()
    for _ in range(10):
        ui.label().text(count.map(str))
    say("goes on")
    ui.quit()
for _ in range(10):
    try:
        App("dev.nativane.Test").run(build)
        say("lost")
    except {exception}:
        pass
"""
                status, out, err = output_of(start(START + program))
                self.assertEqual((status, out, err), (0, "", ""))

    def test_it_ends_the_program_from_the_release_of_what_was_held(self) -> None:
        # Nobody can catch what leaves a `__del__`.
        for wrong, printed in [("", ""), ("ui.row().gap(-1)", "Row.gap: ")]:
            status, out, err = output_of(
                start(
                    START
                    + f"""
class Held:
    def __call__(self):
        pass
    def __del__(self):
        signal.raise_signal(TERM)
signal.signal(TERM, lambda *_: sys.exit(5))
def build(ui):
    ui.window().child(ui.button().on_click(Held()))
    {wrong}
    ui.quit()
App("dev.nativane.Test").run(build)
"""
                )
            )
            with self.subTest(wrong):
                self.assertEqual((status, out), (5, ""))
                self.assertIn(printed, err)
                self.assertNotIn("ignored", err)

    def test_everything_is_as_before_afterwards(self) -> None:
        status, _out, err = output_of(
            start(
                """
import os, signal, sys, threading
from nativane import App
fds = lambda: len(os.listdir("/dev/fd")) if os.path.isdir("/dev/fd") else 0
_, mine = os.pipe()
if hasattr(os, "set_blocking"):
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

    @unittest.skipIf(IS_WINDOWS, "asyncio has no handlers for signals there")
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
        # Before it says that it is ready to quit, which overtakes what waits.
        ui.post(signal.raise_signal, signal.SIGUSR1)
        build(ui)
    App("dev.nativane.Test").run(ending)
    await asyncio.wait_for(came.wait(), 20)
    say("came")
asyncio.run(main())
""",
            getattr(signal, "SIGUSR2", TERM),
        )
        self.assertEqual((status, out, err), (0, ["came"], ""))

    @unittest.skipIf(HAS_APPKIT, "AppKit has only the main thread")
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


@unittest.skipIf(not hasattr(os, "fork"), "forks")
class Forks(unittest.TestCase):
    """The application starts a process that is a copy of its own, as
    `multiprocessing` does on Linux up to Python 3.13."""

    def check(self, program: str, out: list[str], err: str = "") -> None:
        # Python 3.12 and later warn of every fork next to a thread.
        found = output_of(start(START + program, "-W", "ignore"))
        self.assertEqual((found[0], found[1].splitlines()), (0, out), found[2])
        self.assertRegex(found[2], f"^{err}$")

    def test_the_application_ends_before_the_process(self) -> None:
        self.check(
            """
mine, theirs = os.pipe()
def work():
    if os.fork() == 0:
        os.close(theirs)
        os.read(mine, 1)
        os._exit(0)
    ui.quit()
def build(new):
    global ui
    ui = new
    ui.window()
    ui.post(work)
App("dev.nativane.Test").run(build)
say("returned")
os.close(theirs)
os.wait()
""",
            ["returned"],
        )

    def test_the_process_leaves_the_application_alone(self) -> None:
        self.check(
            """
mine, wakeup = os.pipe()
os.set_blocking(mine, False)
os.set_blocking(wakeup, False)
signal.set_wakeup_fd(wakeup)
signal.signal(signal.SIGUSR1, lambda *_: say("signal"))
def work():
    process = os.fork()
    if process == 0:
        signal.raise_signal(signal.SIGUSR1)
        assert signal.set_wakeup_fd(-1) == -1
        assert signal.getsignal(signal.SIGINT) is signal.default_int_handler
        assert sys.unraisablehook is sys.__unraisablehook__
        say(f"{ui.application} {ui.post(say, 'never')} {count.get()}")
        ui.quit()
        button.text("Done")
        count.set(1)
        sys.exit(7)
    say(os.waitstatus_to_exitcode(os.waitpid(process, 0)[1]))
    ui.quit()
def build(new):
    global ui, button, count
    ui = new
    button, count = ui.button().text("Go"), ui.state(0)
    ui.window().child(button).on_closed(lambda: say("closed"))
    ui.post(work)
App("dev.nativane.Test").run(build)
try:
    say(os.read(mine, 9))
except BlockingIOError:
    say("nothing")
""",
            ["signal", "None False 0", "7", "closed", "nothing"],
            r"nativane: <string>:\d+: Button.text: the application belongs to the "
            r"process that this one was forked from\n"
            r"nativane: <string>:\d+: State.set: the application belongs .*\n",
        )

    def test_the_process_runs_nothing_that_waits(self) -> None:
        # Even if the function that has forked returns, which is a mistake.
        self.check(
            """
process = None
def work():
    global process
    count.set(1)
    process = os.fork()
    if process != 0:
        say(os.waitstatus_to_exitcode(os.waitpid(process, 0)[1]))
def after():
    say("after" if process else "after, in the process")
def settled(number):
    # In the turn of `work`, when that has returned.
    if process == 0:
        os._exit(7)
    return str(number)
def start():
    ui.post(work)
    ui.post(after)
    ui.post(ui.quit)
def build(new):
    global ui, count
    ui, count = new, new.state(0)
    label = ui.label().text(count.map(settled))
    ui.window().on_closed(lambda: say("closed")).child(label)
    # Once the window is there: the process has nothing to say to the display.
    ui.post(start)
App("dev.nativane.Test").run(build)
""",
            ["7", "after", "closed"],
        )

    def test_the_process_ends_while_the_interface_is_built(self) -> None:
        self.check(
            """
def build(ui):
    ui.window().child(ui.button().on_click(Held()))
    process = os.fork()
    if process == 0:
        sys.exit(7)
    say(os.waitstatus_to_exitcode(os.waitpid(process, 0)[1]))
    ui.quit()
parent = os.getpid()
class Held:
    def __call__(self):
        pass
    def __del__(self):
        # Released by the library, which the process does not touch.
        if os.getpid() == parent:
            say("released")
        elif not sys.is_finalizing():
            say("released in the process")
App("dev.nativane.Test").run(build)
""",
            ["7", "released"],
        )


if __name__ == "__main__":
    unittest.main()
