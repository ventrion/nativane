"""Signals of the operating system while an application is built, waits and ends,
above all Ctrl-C.

Python runs the handler of a signal in its own code only, on the main thread, and
that waits in the library. So Python writes the number of the signal into a pipe
(`signal.set_wakeup_fd`), a thread that reads it posts a task, and with that the
main thread is in Python and runs the handler: that of the application for any
signal, and for Ctrl-C ours in place of the default one. Nothing is polled. It is the
same on Windows, where a console sends Ctrl-C and Ctrl-Break, and only these.

A handler may raise, as `sys.exit()` in one for SIGTERM does. That often happens
before the first statement of the function that the library has called, where no
`try` helps, and ctypes hands the exception to `sys.unraisablehook`.

A process that the application forks, for a `ProcessPoolExecutor` for example, gets
copies of all this, and of the application. It takes back what is here, so that its
signals do not reach the parent, and leaves the application to it.
"""

from __future__ import annotations

import os
import signal
import sys
import threading
from types import FrameType, TracebackType
from typing import TYPE_CHECKING, Final

from ._errors import Call, is_in_application, is_ours
from ._ui import leave_to_parent

if TYPE_CHECKING:
    from ._ui import UiBase

# Ends the thread that reads the pipe. No signal has this number. The end of the
# file would not do: it comes only when every process has closed its copy.
_STOP: Final = b"\0"

# For the applications of the main thread, one inside the loop of the other.
_running: Final[list[Interrupts]] = []


def _set_blocking(descriptor: int, is_blocking: bool) -> None:
    # Windows gives a signal to a thread of its own, which may wait for the one that
    # reads the pipe. Python before 3.12 has nothing for it there.
    if sys.platform != "win32":
        os.set_blocking(descriptor, is_blocking)


def _interrupt(_signal: int, frame: FrameType | None) -> None:
    """The handler for Ctrl-C from the start of an application to its end."""
    for interrupts in _running:
        if interrupts.ui._collected is None:
            interrupts.end()
    # A function that computes for a long time ends as Python programs do. If the
    # application is waiting, there is nobody to raise it for.
    if is_in_application(frame):
        raise KeyboardInterrupt
    # While the interface is built, the binding raises it when it is back there.
    # If another application runs in there, it comes out of that.
    if _running:
        _running[-1].end()


class Interrupts:
    """Has signals work in its block, and leaves everything as it was."""

    def __init__(self, ui: UiBase, call: Call) -> None:
        self.ui = ui
        self._call = call
        self._is_main = threading.current_thread() is threading.main_thread()
        self._is_default = False
        self._output = self._input = -1
        self._watcher: threading.Thread | None = None
        # The descriptor that signals were written to before.
        self._outer = -1
        self._hook = sys.unraisablehook

    def end(self) -> None:
        """Ends the application with a KeyboardInterrupt."""
        if self.ui._outcome is None:
            self.ui._outcome = KeyboardInterrupt()
        if self.ui._collected is None:
            self.ui.quit()

    def __enter__(self) -> None:
        if not self._is_main:
            return
        try:
            self._start()
        except BaseException:
            self._stop()
            raise

    def __exit__(
        self,
        kind: type[BaseException] | None,
        error: BaseException | None,
        traceback: TracebackType | None,
    ) -> None:
        if not self._is_main:
            return
        try:
            self._stop()
        except BaseException:
            # A handler for a signal has raised in the middle of it.
            self._stop()
            raise

    def _start(self) -> None:
        _running.append(self)
        self._is_default = signal.getsignal(signal.SIGINT) is signal.default_int_handler
        if self._is_default:
            signal.signal(signal.SIGINT, _interrupt)
        self._hook, sys.unraisablehook = sys.unraisablehook, self._catch
        self._output, self._input = os.pipe()
        _set_blocking(self._input, False)
        self._watcher = threading.Thread(
            target=self._watch, name="nativane-signals", daemon=True
        )
        self._watcher.start()
        self._outer = signal.set_wakeup_fd(self._input, warn_on_full_buffer=False)

    def _stop(self) -> None:
        """Takes back what was done of `_start`. What the application has set
        meanwhile stays. It can be called again if it did not get to its end."""
        # Also if a handler has raised before `_start` could note the one before:
        # the pipe, which is closed below, must not stay in its place.
        if self._input != -1:
            present = signal.set_wakeup_fd(self._outer)
            if present != self._input:
                signal.set_wakeup_fd(present)
        if self._watcher is not None:
            # It waits if the pipe is full, for the thread to read.
            _set_blocking(self._input, True)
            os.write(self._input, _STOP)
            # Not if a handler has raised before the thread was started.
            if self._watcher.is_alive():
                self._watcher.join()
            self._watcher = None
        self._outer = -1
        self._close()
        if sys.unraisablehook == self._catch:
            sys.unraisablehook = self._hook
        if self._is_default and signal.getsignal(signal.SIGINT) is _interrupt:
            signal.signal(signal.SIGINT, signal.default_int_handler)
        if self in _running:
            _running.remove(self)

    def _close(self) -> None:
        for end in ("_input", "_output"):
            descriptor = getattr(self, end)
            setattr(self, end, -1)
            if descriptor != -1:
                os.close(descriptor)

    def leave_to_parent(self) -> None:
        """The same in a process that was just forked, where the thread is not."""
        present = signal.set_wakeup_fd(-1)
        if present != self._input:
            signal.set_wakeup_fd(present)
        self._outer, self._watcher = -1, None
        self._stop()

    def _watch(self) -> None:
        while True:
            try:
                read = os.read(self._output, 64)
            except OSError:
                # Closed: `_start` was interrupted as this thread came up.
                return
            signals = read.replace(_STOP, b"")
            if signals:
                self.ui._posted.post(_Nothing())
                if self._outer != -1:
                    # Such as asyncio, whose loop has started this one.
                    try:
                        os.write(self._outer, signals)
                    except OSError:
                        pass
            if signals != read:
                return

    def _catch(self, unraisable: sys.UnraisableHookArgs) -> None:
        """What nobody could catch is handled here if it was raised in this package,
        on its way to the library, or if it is to end the program: then a handler
        for a signal has raised it in a `__del__` of the application."""
        traceback, error = unraisable.exc_traceback, unraisable.exc_value
        is_to_end = (
            isinstance(error, (KeyboardInterrupt, SystemExit))
            and not self.ui._is_other_thread
        )
        is_from_here = traceback is not None and is_ours(traceback.tb_frame)
        if error is not None and (is_to_end or is_from_here):
            # Whatever it was, what waits still has to run.
            self.ui._posted.recover()
            self.ui._failed(self._call, error)
        else:
            self._hook(unraisable)


class _Nothing:
    """A task that only gets the main thread into Python."""

    __slots__ = ()

    def run(self) -> None:
        pass


def _after_fork() -> None:
    # First, so that nothing below reaches the library.
    leave_to_parent()
    # The innermost first, as each has kept what it has found.
    for interrupts in reversed(_running.copy()):
        interrupts.leave_to_parent()


if hasattr(os, "register_at_fork"):
    os.register_at_fork(after_in_child=_after_fork)
