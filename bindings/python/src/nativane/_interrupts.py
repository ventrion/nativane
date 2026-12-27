"""Signals of the operating system while the application waits, above all Ctrl-C.

Python runs the handler of a signal in its own code only, on the main thread, and
that waits in the library. So Python writes the number of the signal into a pipe
(`signal.set_wakeup_fd`), a thread that reads it posts a task, and with that the
main thread is in Python and runs the handler: that of the application for any
signal, and for Ctrl-C ours in place of the default one. Nothing is polled.
"""

from __future__ import annotations

import os
import signal
import threading
from collections.abc import Generator
from types import FrameType, TracebackType
from typing import TYPE_CHECKING, Any

from ._callbacks import NO_RELEASE, is_in_application, is_in_callback
from ._errors import Call
from ._library import CALLBACK_TYPES, library

if TYPE_CHECKING:
    from ._ui import UiBase

# The applications that run on the main thread, one inside the loop of the other.
_running: list[UiBase] = []


def _interrupt(_signal: int, frame: FrameType | None) -> None:
    """The handler for Ctrl-C while an application runs."""
    for ui in _running:
        if ui._outcome is None:
            ui._outcome = KeyboardInterrupt()
        ui.quit()
    # A handler that computes for a long time ends as Python programs do. If the
    # application is waiting, there is nobody to raise it for.
    if is_in_callback(frame) and is_in_application(frame):
        raise KeyboardInterrupt


class Interrupts:
    """Has signals work in its block, and leaves everything as it was."""

    def __init__(self, ui: UiBase) -> None:
        self._ui = ui
        self._is_main = threading.current_thread() is threading.main_thread()

    def __enter__(self) -> None:
        if not self._is_main:
            return
        self._wake = _wake(self._ui)
        next(self._wake)
        # The library gets the function of the generator itself: see `_wake`.
        self._task = CALLBACK_TYPES["nva_task_fn"](self._wake.send)
        self._output, self._input = os.pipe()
        os.set_blocking(self._input, False)
        self._watcher = threading.Thread(
            target=self._watch, name="nativane-signals", daemon=True
        )
        self._watcher.start()
        self._outer = signal.set_wakeup_fd(self._input, warn_on_full_buffer=False)
        _running.append(self._ui)
        self._is_default = signal.getsignal(signal.SIGINT) is signal.default_int_handler
        if self._is_default:
            signal.signal(signal.SIGINT, _interrupt)

    def __exit__(
        self,
        kind: type[BaseException] | None,
        error: BaseException | None,
        traceback: TracebackType | None,
    ) -> None:
        if not self._is_main:
            return
        # What the application has set meanwhile stays.
        if self._is_default and signal.getsignal(signal.SIGINT) is _interrupt:
            signal.signal(signal.SIGINT, signal.default_int_handler)
        _running.remove(self._ui)
        present = signal.set_wakeup_fd(self._outer)
        if present != self._input:
            signal.set_wakeup_fd(present)
        # Ends the thread.
        os.close(self._input)
        self._watcher.join()
        os.close(self._output)

    def _watch(self) -> None:
        while signals := os.read(self._output, 64):
            library.nva_app_post(self._ui._app, self._task, None, NO_RELEASE)
            if self._outer != -1:
                # Such as asyncio, whose loop has started this one.
                try:
                    os.write(self._outer, signals)
                except OSError:
                    pass


def _wake(ui: UiBase) -> Generator[None, Any, None]:
    """A task without any work: Python runs the handlers of signals before it goes
    on after the `yield`, and so inside the `try`. An ordinary function would run
    them before its first statement, and lose what they raise."""
    while True:
        try:
            while True:
                yield
        except GeneratorExit:
            return
        except BaseException as error:
            ui._failed(Call("App", "run"), error)
