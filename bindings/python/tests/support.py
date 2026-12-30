"""What the tests share: they act as the user, with the functions that the feature
`test-support` of the library adds (`crates/nativane-ffi/tests/c/support.h`)."""

from __future__ import annotations

import contextlib
import ctypes
import os
import signal
import subprocess
import sys
import time
from collections.abc import Callable, Iterator
from typing import Any

from nativane import App, Error, Node, Ui
from nativane._library import library

ID = "dev.nativane.Test"

# Works with the first thread of the process only.
HAS_APPKIT = hasattr(library, "nva_appkit_native_host_set_content")

PACKAGE = os.path.join(os.path.dirname(os.path.abspath(__file__)), "../src")


def _function(name: str, returns: Any, *parameters: Any) -> Any:
    quick, _slow = library._load()
    function = getattr(quick, name)
    function.restype, function.argtypes = returns, list(parameters)
    return function


def perform(node: Node, action: str) -> None:
    """Does what a user does: "click", "toggle", "submit", "focus", "close",
    "answer confirm", "type <text>" or "select <key> <key>". The effect is there after
    the next turn."""
    act = _function(
        "nva_test_perform", ctypes.c_int32, ctypes.c_uint64, ctypes.c_char_p
    )
    status = act(node.node_id, action.encode())
    assert status == 0, f"{action} is refused: {library.nva_last_error_message()}"


def described(node: Node) -> str:
    """The node with all that is in it, as the core has it."""
    describe = _function("nva_test_describe", ctypes.c_char_p, ctypes.c_uint64)
    text: bytes = describe(node.node_id)
    return text.decode()


def click_child(node: Node, index: int, action: str = "click") -> None:
    """Does what a user does who clicks on what has no handle here, such as the header
    of a column of a Table or a row of a List. The effect is there after the next
    turn."""
    child = _function(
        "nva_test_child", ctypes.c_uint64, ctypes.c_uint64, ctypes.c_size_t
    )
    act = _function(
        "nva_test_perform", ctypes.c_int32, ctypes.c_uint64, ctypes.c_char_p
    )
    status = act(child(node.node_id, index), action.encode())
    assert status == 0, f"{action} is refused: {library.nva_last_error_message()}"


def has_child(node: Node, index: int) -> bool:
    """Whether there is a child there, such as the row of a List."""
    child = _function(
        "nva_test_child", ctypes.c_uint64, ctypes.c_uint64, ctypes.c_size_t
    )
    return bool(child(node.node_id, index))


def rows(table: Node) -> str:
    """The rows of a Table that the platform was sent: "3 rows, 0-2 in view, a=x|y,
    *b=" with a * for a selected one and a ? for one without texts."""
    describe = _function("nva_test_rows", ctypes.c_char_p, ctypes.c_uint64)
    text: bytes = describe(table.node_id)
    return text.decode()


def parts(host: Node) -> str:
    """The parts that a ``NativeHost`` tells, asked for now: "a=text 0,0,20,10; b=..."
    with the frame of each."""
    describe = _function("nva_test_parts", ctypes.c_char_p, ctypes.c_uint64)
    text: bytes = describe(host.node_id)
    return text.decode()


def until(is_there: Callable[[], bool]) -> Iterator[None]:
    """For a step that looks at what the platform shows, which may be later than the
    turn does it: with GTK the rows in view may be known only with the next picture.
    Goes on in the turn in which it is there, and after 10 s in any case, so that the
    check which follows says what is wrong."""
    end = time.monotonic() + 10
    while not is_there() and time.monotonic() < end:
        yield


def run(
    interface: Callable[[Ui], Iterator[None]],
    on_error: Callable[[Error], object] | None = None,
) -> None:
    """Runs an application that ends by itself. `interface` builds it and goes on
    after each `yield` in a turn of its own. What it raises comes out of here."""
    steps = _Steps(interface)
    app = App(ID)
    if on_error is not None:
        app.on_error(on_error)
    app.run(steps.build)
    if steps.failure is not None:
        raise steps.failure


class _Steps:
    def __init__(self, interface: Callable[[Ui], Iterator[None]]) -> None:
        self._interface = interface
        self.failure: BaseException | None = None

    def build(self, ui: Ui) -> None:
        steps = self._interface(ui)
        next(steps)
        # In the first turn there are no controls yet.
        ui.post(ui.post, self._step, ui, steps)

    def _step(self, ui: Ui, steps: Iterator[None]) -> None:
        try:
            next(steps)
        except StopIteration:
            ui.quit()
        except BaseException as error:
            self.failure = error
            ui.quit()
        else:
            ui.post(self._step, ui, steps)


def _begin() -> None:
    signal.signal(signal.SIGINT, signal.SIG_DFL)
    if sys.platform != "win32":
        # Ends the program if the tests were ended before they could do it.
        signal.alarm(120)


def start(program: str, *options: str, **more: Any) -> subprocess.Popen[str]:
    """Starts a program in Python in a process of its own, to be ended by `kill`."""
    environment = {**os.environ, "PYTHONPATH": PACKAGE, **more.pop("env", {})}
    if sys.platform == "win32":
        # A console of its own, which is not shown, so that Ctrl-C reaches it alone.
        more["creationflags"] = subprocess.CREATE_NO_WINDOW
    else:
        # A script that runs in the background is started without Ctrl-C.
        more["preexec_fn"] = _begin
    return subprocess.Popen(
        [sys.executable, *options, "-c", program],
        env=environment,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        text=True,
        start_new_session=True,
        **more,
    )


def kill(process: subprocess.Popen[str]) -> None:
    """Ends a program and the processes that it has forked, which would keep its
    output open."""
    if sys.platform != "win32":
        # macOS says the second of one that has ended and nobody has waited for.
        with contextlib.suppress(ProcessLookupError, PermissionError):
            os.killpg(process.pid, signal.SIGKILL)
    else:
        process.kill()


def output_of(process: subprocess.Popen[str]) -> tuple[int, str, str]:
    """The status and the output of a program that ends by itself."""
    try:
        out, err = process.communicate(timeout=30)
    except subprocess.TimeoutExpired:
        kill(process)
        out, err = process.communicate()
        raise AssertionError(f"the program does not end:\n{out}\n{err}") from None
    return process.returncode, out, err
