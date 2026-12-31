"""Embedded Windows: a page of Nativane in a program with windows and a loop of its own,
which each platform's part of this file stands in for."""

from __future__ import annotations

import contextlib
import ctypes
import gc
import importlib.util
import io
import sys
import threading
import time
import unittest
from collections.abc import Callable
from typing import Any

from support import ID, _function

from nativane import App, Button, Error, InterfaceError, RunError, Running, Ui, Window
from nativane._library import library

HAS_GTK = hasattr(library, "nva_gtk_window_widget") and bool(
    importlib.util.find_spec("gi")
)
HAS_WIN32 = hasattr(library, "nva_win32_window_widget")
HAS_APPKIT = hasattr(library, "nva_appkit_window_widget")
CAN_EMBED = HAS_GTK or HAS_WIN32 or HAS_APPKIT


if HAS_GTK:
    from gi.repository import GLib

    from nativane import gtk

    widget_of: Callable[[Window], Any] = gtk.widget

    def begin() -> None:
        gtk.Gtk.init()
        # So that no round waits for long.
        GLib.timeout_add(10, lambda: True)

    def pass_() -> None:
        GLib.MainContext.default().iteration(True)

    class Around:
        """A window of the program."""

        def __init__(self) -> None:
            self.window: Any = gtk.Gtk.Window()
            # Held by the window alone: a variable would keep the page with it.
            self.window.set_child(gtk.Gtk.Box())
            self.window.present()

        def put(self, widget: Any) -> None:
            assert self.window is not None
            box: Any = self.window.get_child()
            box.append(widget)

        def end(self) -> None:
            # A destroyed window keeps its widgets as long as a variable has it.
            if self.window is not None:
                self.window.destroy()
                self.window = None

elif HAS_WIN32:
    from ctypes import wintypes

    from nativane import win32

    widget_of = win32.widget

    def user32(name: str, returns: Any, *parameters: Any) -> Any:
        function = getattr(getattr(ctypes, "WinDLL")("user32"), name)
        function.restype, function.argtypes = returns, list(parameters)
        return function

    HWND, UINT, INT = wintypes.HWND, wintypes.UINT, ctypes.c_int
    PROCEDURE = getattr(ctypes, "WINFUNCTYPE")(
        ctypes.c_ssize_t, HWND, UINT, ctypes.c_size_t, ctypes.c_ssize_t
    )

    class Class(ctypes.Structure):
        _fields_ = [
            ("style", UINT),
            ("procedure", PROCEDURE),
            ("class_extra", INT),
            ("window_extra", INT),
            ("instance", wintypes.HINSTANCE),
            ("icon", wintypes.HICON),
            ("cursor", wintypes.HANDLE),
            ("background", wintypes.HBRUSH),
            ("menu", wintypes.LPCWSTR),
            ("name", wintypes.LPCWSTR),
        ]

    default = user32(
        "DefWindowProcW",
        ctypes.c_ssize_t,
        HWND,
        UINT,
        ctypes.c_size_t,
        ctypes.c_ssize_t,
    )

    class Header(ctypes.Structure):
        """``NMHDR``, with which a ``WM_NOTIFY`` begins."""

        _fields_ = [("window", HWND), ("id", ctypes.c_size_t), ("code", UINT)]

    # The widgets that have said that they need another size.
    size_changes: list[int] = []

    def around_procedure(window: int, message: int, wparam: int, lparam: int) -> int:
        if message == 0x004E:  # WM_NOTIFY
            header = Header.from_address(lparam)
            if header.code == win32.SIZE_CHANGED:
                size_changes.append(header.window)
        result: int = default(window, message, wparam, lparam)
        return result

    procedure = PROCEDURE(around_procedure)

    def begin() -> None:
        kind = Class(procedure=procedure, name="Around")
        user32("RegisterClassW", wintypes.ATOM, ctypes.c_void_p)(ctypes.byref(kind))

    def pass_() -> None:
        wait = user32(
            "MsgWaitForMultipleObjects",
            wintypes.DWORD,
            wintypes.DWORD,
            ctypes.c_void_p,
            wintypes.BOOL,
            wintypes.DWORD,
            wintypes.DWORD,
        )
        wait(0, None, False, 10, 0x04FF)  # QS_ALLINPUT
        message = wintypes.MSG()
        pointer = ctypes.POINTER(wintypes.MSG)
        peek = user32("PeekMessageW", wintypes.BOOL, pointer, HWND, UINT, UINT, UINT)
        translate = user32("TranslateMessage", wintypes.BOOL, pointer)
        dispatch = user32("DispatchMessageW", ctypes.c_ssize_t, pointer)
        while peek(ctypes.byref(message), None, 0, 0, 1):  # PM_REMOVE
            translate(ctypes.byref(message))
            dispatch(ctypes.byref(message))

    class Around:  # type: ignore[no-redef]
        """A window of the program."""

        def __init__(self) -> None:
            create = user32(
                "CreateWindowExW",
                HWND,
                wintypes.DWORD,
                wintypes.LPCWSTR,
                wintypes.LPCWSTR,
                wintypes.DWORD,
                INT,
                INT,
                INT,
                INT,
                HWND,
                wintypes.HMENU,
                wintypes.HINSTANCE,
                ctypes.c_void_p,
            )
            # WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN
            style = 0x00CF0000 | 0x02000000
            self.window = create(
                0, "Around", "Around", style, 20, 20, 400, 300, None, None, None, None
            )
            user32("ShowWindow", wintypes.BOOL, HWND, INT)(self.window, 4)

        def put(self, widget: Any) -> None:
            user32("SetParent", HWND, HWND, HWND)(widget, self.window)
            move = user32(
                "MoveWindow", wintypes.BOOL, HWND, INT, INT, INT, INT, wintypes.BOOL
            )
            move(widget, 0, 0, 300, 200, True)
            user32("ShowWindow", wintypes.BOOL, HWND, INT)(widget, 5)

        def end(self) -> None:
            user32("DestroyWindow", wintypes.BOOL, HWND)(self.window)

elif HAS_APPKIT:
    from test_appkit import Objects

    from nativane import appkit
    from nativane._embedded import autorelease_pool
    from nativane._host import _view

    widget_of = appkit.widget

    class Rectangle(ctypes.Structure):
        _fields_ = [(name, ctypes.c_double) for name in ("x", "y", "width", "height")]

    OBJECTS = Objects()
    POINTER = ctypes.c_void_p

    def send(
        to: Any, message: str, *arguments: Any, types: Any = (), returns: Any = POINTER
    ) -> Any:
        prototype = ctypes.CFUNCTYPE(returns, POINTER, POINTER, *types)
        function = prototype(("objc_msgSend", OBJECTS._objc))
        return function(
            to, OBJECTS._objc.sel_registerName(message.encode()), *arguments
        )

    def class_(name: str) -> Any:
        return OBJECTS._objc.objc_getClass(name.encode())

    def string(text: str) -> Any:
        return send(
            class_("NSString"),
            "stringWithUTF8String:",
            text.encode(),
            types=(ctypes.c_char_p,),
        )

    def application() -> Any:
        return send(class_("NSApplication"), "sharedApplication")

    def begin() -> None:
        with autorelease_pool():
            # NSApplicationActivationPolicyAccessory
            send(application(), "setActivationPolicy:", 1, types=(ctypes.c_long,))
            send(application(), "finishLaunching")

    def pass_() -> None:
        with autorelease_pool():
            date = send(
                class_("NSDate"),
                "dateWithTimeIntervalSinceNow:",
                0.01,
                types=(ctypes.c_double,),
            )
            event = send(
                application(),
                "nextEventMatchingMask:untilDate:inMode:dequeue:",
                ctypes.c_ulonglong(-1).value,
                date,
                string("kCFRunLoopDefaultMode"),
                True,
                types=(ctypes.c_ulonglong, POINTER, POINTER, ctypes.c_bool),
            )
            if event:
                send(application(), "sendEvent:", event, types=(POINTER,))

    class Around:  # type: ignore[no-redef]
        """A window of the program."""

        def __init__(self) -> None:
            with autorelease_pool():
                self.window = send(
                    send(class_("NSWindow"), "alloc"),
                    "initWithContentRect:styleMask:backing:defer:",
                    Rectangle(0, 0, 300, 200),
                    1,  # titled
                    2,  # buffered
                    False,
                    types=(Rectangle, ctypes.c_ulong, ctypes.c_ulong, ctypes.c_bool),
                )
                send(
                    self.window, "setReleasedWhenClosed:", False, types=(ctypes.c_bool,)
                )
                send(self.window, "orderBack:", None, types=(POINTER,))

        def put(self, widget: Any) -> None:
            with autorelease_pool():
                view = _view(widget)
                bounds = Rectangle(0, 0, 300, 200)
                send(view, "setFrame:", bounds, types=(Rectangle,))
                content = send(self.window, "contentView")
                send(content, "addSubview:", view, types=(POINTER,))

        def end(self) -> None:
            with autorelease_pool():
                send(self.window, "close")
                send(self.window, "release")


def loop_until(holds: Callable[[], bool]) -> None:
    since = time.monotonic()
    while not holds():
        assert time.monotonic() - since < 20, "the loop of the program waits in vain"
        pass_()


def turns(count: int = 20) -> None:
    for _ in range(count):
        pass_()


def line() -> int:
    return sys._getframe(1).f_lineno


class Page:
    widget: Any
    window: Window
    button: Button

    def __init__(self) -> None:
        self.errors: list[Error] = []
        self.clicks = 0
        self.closed = 0
        self.act: Callable[[], object] | None = None
        self.app = App(ID).on_error(self.errors.append)

    def build(self, ui: Ui, around: Any) -> None:
        self.ui = ui
        self.button = ui.button().text("Save").on_click(self._clicked)
        self.window = ui.window().child(self.button).on_closed(self._closed)
        widget = widget_of(self.window)
        assert widget
        if HAS_WIN32:
            # A number. That of GTK, in a variable, would keep the page open.
            self.widget = widget
        assert widget_of(self.window) == widget or HAS_APPKIT
        around.put(widget)

    def start(self, around: Any) -> Running:
        return self.app.start(lambda ui: self.build(ui, around))

    def click(self) -> None:
        """The click comes once the page is on the screen."""
        act = _function(
            "nva_test_perform", ctypes.c_int32, ctypes.c_uint64, ctypes.c_char_p
        )
        before = self.clicks
        loop_until(lambda: act(self.button.node_id, b"click") == 0)
        loop_until(lambda: self.clicks > before)
        self.errors.clear()  # Those of clicks that came before the page was shown.

    def perform(self) -> None:
        """Clicks, and leaves the errors of the handler."""
        act = _function(
            "nva_test_perform", ctypes.c_int32, ctypes.c_uint64, ctypes.c_char_p
        )
        loop_until(lambda: act(self.button.node_id, b"click") == 0)

    def _clicked(self) -> None:
        self.clicks += 1
        if self.act is not None:
            self.act()

    def _closed(self) -> None:
        self.closed += 1


HAS_WIDGETS = any(
    hasattr(library, f"nva_{platform}_window_widget")
    for platform in ("gtk", "win32", "appkit")
)


class OnADaemonThread(unittest.TestCase):
    def test_start_refuses_it(self) -> None:
        said: list[str] = []

        def start() -> None:
            try:
                App(ID).start(lambda ui: ui.window())
            except RunError as error:
                said.append(str(error))

        thread = threading.Thread(target=start, daemon=True)
        thread.start()
        thread.join()
        self.assertIn("daemon thread", said[0])


@unittest.skipIf(HAS_WIDGETS, "has widgets")
class WithoutAScreen(unittest.TestCase):
    def test_there_is_nothing_to_embed(self) -> None:
        with self.assertRaisesRegex(RunError, "cannot start"):
            App(ID).start(lambda ui: ui.window())


@unittest.skipUnless(CAN_EMBED, "the library embeds nothing")
class Embedded(unittest.TestCase):
    @classmethod
    def setUpClass(cls) -> None:
        begin()

    def setUp(self) -> None:
        self.around = Around()

    def tearDown(self) -> None:
        self.around.end()
        turns()

    def test_the_end_of_a_with_statement_ends_it(self) -> None:
        page = Page()
        with page.start(self.around) as running:
            self.assertTrue(running.is_running)
            page.click()
            self.assertEqual(page.closed, 0)
        self.assertEqual((page.closed, running.is_running), (1, False))
        running.quit()
        self.assertEqual(page.closed, 1)
        self.assertIsNone(page.ui.application)

    def test_it_ends_with_the_window_around(self) -> None:
        around = Around()
        page = Page()
        running = page.start(around)
        page.click()
        around.end()
        loop_until(lambda: not running.is_running)
        self.assertEqual(page.closed, 1)

        # Without the handle, too.
        around = Around()
        other = Page()
        other.start(around)
        gc.collect()
        other.click()
        self.assertEqual(other.closed, 0)
        around.end()
        loop_until(lambda: other.closed == 1)

    def test_a_handler_or_a_thread_quits(self) -> None:
        page = Page()
        running = page.start(self.around)
        during: list[tuple[bool, int]] = []

        def quit() -> None:
            running.quit()
            during.append((running.is_running, page.closed))

        page.act = quit
        page.click()
        loop_until(lambda: not running.is_running)
        self.assertEqual((during, page.closed), ([(True, 0)], 1))

        other = Page()
        running = other.start(self.around)
        thread = threading.Thread(target=running.quit)
        thread.start()
        thread.join()
        # The end comes after the handlers of its windows.
        loop_until(lambda: not running.is_running)
        self.assertEqual(other.closed, 1)

    def test_a_thread_cannot_ask_for_the_widget(self) -> None:
        page = Page()
        with page.start(self.around):
            thread = threading.Thread(target=widget_of, args=(page.window,))
            thread.start()
            thread.join()
            loop_until(lambda: bool(page.errors))
        self.assertRegex(str(page.errors[0]), "widget: .*thread")

    def test_a_system_exit_of_a_handler_ends_it_and_is_raised_by_quit(self) -> None:
        page = Page()
        running = page.start(self.around)
        page.act = sys.exit
        page.click()
        loop_until(lambda: not running.is_running)
        self.assertEqual(page.closed, 1)
        with self.assertRaises(SystemExit):
            running.quit()
        running.quit()

        # Without a handle it is said instead.
        other = Page()
        other.act = sys.exit
        other.start(self.around)
        said = io.StringIO()
        with contextlib.redirect_stderr(said):
            other.click()
            loop_until(lambda: other.closed == 1)
            turns()
        self.assertIn("SystemExit", said.getvalue())

    def test_a_system_exit_is_printed_when_the_handle_goes(self) -> None:
        page = Page()
        handles = [page.start(self.around)]
        page.act = sys.exit
        page.click()
        loop_until(lambda: not handles[0].is_running)
        said = io.StringIO()
        with contextlib.redirect_stderr(said):
            handles.clear()
            gc.collect()
        self.assertIn("SystemExit", said.getvalue())

    def test_what_a_handler_or_the_body_of_a_with_raises(self) -> None:
        page = Page()

        def fails() -> None:
            raise ValueError("no such profile")

        with self.assertRaisesRegex(KeyError, "gone"):
            with page.start(self.around) as running:
                page.click()
                page.act = fails
                page.perform()
                loop_until(lambda: bool(page.errors))
                # The page goes on.
                self.assertTrue(running.is_running)
                raise KeyError("gone")
        self.assertIn("no such profile", str(page.errors[-1]))
        self.assertEqual((page.closed, running.is_running), (1, False))

    @unittest.skipUnless(HAS_WIN32, "only Windows asks no window for its size")
    def test_the_sizes_and_the_notice_that_they_have_changed(self) -> None:
        page = Page()
        with page.start(self.around):
            before = win32.sizes(page.widget)
            self.assertTrue(0 < before.least_width <= before.natural_width, before)
            self.assertTrue(0 < before.least_height <= before.natural_height, before)

            def widen() -> None:
                page.button.text("Save as a name that is much longer than before")

            page.act = widen
            size_changes.clear()
            page.click()
            loop_until(lambda: page.widget in size_changes)
            after = win32.sizes(page.widget)
            self.assertGreater(after.natural_width, before.natural_width)
            wide = win32.sizes(page.widget, 1000)
            self.assertEqual(wide.least_width, after.least_width)
        self.assertEqual(win32.sizes(page.widget), win32.Sizes(0, 0, 0, 0))

    def test_errors_say_where(self) -> None:
        def wrong(ui: Ui) -> None:
            window = ui.window().child(ui.label())
            window.child(ui.label())

        with self.assertRaises(InterfaceError) as raised:
            App(ID).start(wrong)
        [error] = raised.exception.exceptions
        first = wrong.__code__.co_firstlineno
        self.assertIn(f"test_embedded.py:{first + 2}", str(error))

        def fails(ui: Ui) -> None:
            ui.window()
            raise KeyError("no settings")

        with self.assertRaisesRegex(KeyError, "no settings"):
            App(ID).start(fails)
        with self.assertRaisesRegex(RunError, r"make one with `ui\.window\(\)`"):
            App(ID).start(lambda ui: None)
        with self.assertRaisesRegex(RunError, "is not an application id"):
            App("Page").start(lambda ui: ui.window())
        with self.assertRaisesRegex(RunError, "takes the function"):
            App(ID).start(5)  # type: ignore[arg-type]

    def test_a_widget_that_cannot_be_had(self) -> None:
        page = Page()
        seen: list[object] = []
        gone: list[tuple[Window, Any]] = []
        with page.start(self.around):

            def late() -> None:
                with self.assertRaises(TypeError):
                    widget_of(5)  # type: ignore[arg-type]
                # Its turn has shown it in a window of the library.
                seen.append(widget_of(page.window))

                window = page.ui.window().child(page.ui.label())
                second = Around()
                second.put(widget_of(window))
                window.on_closed(lambda: gone.append((window, second)))
                window.close()

            page.act = late
            act = _function(
                "nva_test_perform", ctypes.c_int32, ctypes.c_uint64, ctypes.c_char_p
            )
            loop_until(lambda: act(page.button.node_id, b"click") == 0)
            loop_until(lambda: bool(gone))
            [(window, second)] = gone
            seen.append(widget_of(window))
            second.end()
        # The widget of the first turn is the same, and there is none for a Window
        # that is gone.
        self.assertTrue(seen[0])
        self.assertFalse(seen[1])
        self.assertIn("widget: ", str(page.errors[-1]))
        self.assertIn("test_embedded.py:", str(page.errors[-1]))

        # One that is started without asking is shown by the library itself.
        shown: list[Window] = []
        other = Page()
        with other.app.start(lambda ui: shown.append(ui.window().child(ui.label()))):
            self.assertFalse(widget_of(shown[0]))
            expected = line() - 1
        self.assertIn("widget: ", str(other.errors[0]))
        self.assertIn(f"test_embedded.py:{expected}", str(other.errors[0]))

    def test_two_applications(self) -> None:
        first, second = Page(), Page()
        around = Around()
        running: list[Running] = []
        first.act = lambda: running.append(second.start(around))
        one = first.start(self.around)
        first.click()
        first.act = None
        second.click()
        errors: list[str] = []

        def run_another() -> None:
            try:
                App(ID).run(lambda ui: ui.window())
            except RunError as error:
                errors.append(str(error))

        second.act = run_another
        second.click()
        self.assertRegex(errors[0], "inside a handler")

        second.act = one.quit
        second.click()
        loop_until(lambda: first.closed == 1)
        self.assertEqual(second.closed, 0)
        running[0].quit()
        self.assertEqual(second.closed, 1)
        around.end()


if __name__ == "__main__":
    unittest.main()
