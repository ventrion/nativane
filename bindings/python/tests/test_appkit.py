"""Views of AppKit in a NativeHost, with the library for macOS. They come from the
runtime of Objective-C, so the tests need no PyObjC; if it is there, a view of it is
tried too."""

from __future__ import annotations

import ctypes
import importlib.util
import signal
import sys
import threading
import unittest
from collections.abc import Iterator
from typing import Any

from support import HAS_APPKIT, ID, kill, output_of, run, start

from nativane import App, Error, InterfaceError, RunError, Ui

HAS_PYOBJC = importlib.util.find_spec("AppKit") is not None


class Objects:
    """The runtime of Objective-C."""

    def __init__(self) -> None:
        self._objc = ctypes.CDLL("/usr/lib/libobjc.A.dylib")
        for function in (self._objc.objc_getClass, self._objc.sel_registerName):
            function.restype = ctypes.c_void_p
            function.argtypes = [ctypes.c_char_p]

    def send(self, to: ctypes.c_void_p, message: str) -> int:
        """Sends a message without arguments, whose result fits into a register."""
        pointer = ctypes.c_void_p
        prototype = ctypes.CFUNCTYPE(ctypes.c_size_t, pointer, pointer)
        function = prototype(("objc_msgSend", self._objc))
        name = self._objc.sel_registerName(message.encode())
        result: int = function(to, name)
        return result

    def new(self, name: str) -> ctypes.c_void_p:
        """An object that the caller releases."""
        of = ctypes.c_void_p(self._objc.objc_getClass(name.encode()))
        return ctypes.c_void_p(self.send(of, "new"))


class LikePyObjC:
    """What an object of PyObjC offers to `ctypes`."""

    def __init__(self, pointer: ctypes.c_void_p) -> None:
        self._pointer = pointer

    def __c_void_p__(self) -> ctypes.c_void_p:
        return self._pointer


@unittest.skipUnless(sys.platform == "darwin" and not HAS_APPKIT, "has other widgets")
class WithoutViews(unittest.TestCase):
    def test_there_is_no_place_for_a_view(self) -> None:
        def build(ui: Ui) -> None:
            ui.window().child(ui.native_host().content(ctypes.c_void_p(5)))
            ui.native_host().remove_content()

        with self.assertRaises(InterfaceError) as raised:
            App(ID).run(build)
        errors = [str(e).split(": ", 1)[1] for e in raised.exception.exceptions]
        missing = 'the backend does not have the capability "native_host"'
        self.assertEqual(
            errors,
            [f"NativeHost.content: {missing}", f"NativeHost.remove_content: {missing}"],
        )


@unittest.skipUnless(HAS_APPKIT, "the library has no views of AppKit")
class WithViews(unittest.TestCase):
    def test_a_view_is_shown_and_can_be_used_again(self) -> None:
        objects = Objects()
        view = objects.new("NSView")

        def interface(ui: Ui) -> Iterator[None]:
            first, second = ui.native_host().id("a"), ui.native_host().id("b")
            ui.window().child(ui.column().children([first, second]))
            first.content(view)
            yield
            yield
            self.assertTrue(objects.send(view, "window"))
            first.remove_content()
            self.assertFalse(objects.send(view, "superview"))
            second.content(LikePyObjC(view))
            self.assertTrue(objects.send(view, "window"))
            second.destroy()
            yield
            self.assertFalse(objects.send(view, "superview"))

        run(interface)
        # Only this test has it still.
        self.assertEqual(objects.send(view, "retainCount"), 1)
        objects.send(view, "release")

    def test_what_is_no_free_view_is_refused(self) -> None:
        objects = Objects()
        other, view = objects.new("NSObject"), objects.new("NSView")
        errors: list[Error] = []

        def build(ui: Ui) -> None:
            host = ui.native_host()
            ui.window().child(host)
            host.content(None)
            host.content("a text")
            host.content(LikePyObjC)
            # Not even the right one, as nothing could tell a wrong one from it.
            host.content(view.value or 0)
            host.content(ctypes.c_void_p())
            host.content(other)
            host.content(view)
            ui.native_host().content(view)

        with self.assertRaises(InterfaceError) as raised:
            App(ID).on_error(errors.append).run(build)
        messages = [str(e).split(": ", 1)[1] for e in raised.exception.exceptions]
        self.assertEqual(len(messages), 7)
        for message in messages[:4]:
            self.assertRegex(
                message, r"^NativeHost\.content: takes an NSView of PyObjC"
            )
            self.assertIn("as a ctypes.c_void_p, not ", message)
        self.assertEqual(messages[4], "NativeHost.content: the view is NULL")
        self.assertEqual(messages[5], "NativeHost.content: the object is not an NSView")
        self.assertRegex(messages[6], "it has a parent already")
        objects.send(other, "release")
        objects.send(view, "release")

    def test_another_thread_than_the_main_one_is_refused(self) -> None:
        said: list[str] = []

        def work() -> None:
            try:
                App(ID).run(lambda ui: ui.window())
            except RunError as error:
                said.append(str(error))

        thread = threading.Thread(target=work)
        thread.start()
        thread.join()
        self.assertEqual(len(said), 1)
        self.assertRegex(said[0], "main thread")

    def test_the_library_stays_loaded(self) -> None:
        # The runtime of Objective-C keeps the classes that it has registered.
        status, out, err = output_of(
            start(
                """
import _ctypes, nativane
from nativane._library import library
def run():
    nativane.App("dev.nativane.Test").run(lambda ui: (ui.window(), ui.quit()))
run()
for loaded in library._load() * 10:
    _ctypes.dlclose(loaded._handle)
run()
print("ran again")
"""
            )
        )
        self.assertEqual((status, out, err), (0, "ran again\n", ""))

    def test_ctrl_c_ends_an_application_with_an_open_menu(self) -> None:
        process = start(
            """
import ctypes
from ctypes import c_bool, c_double, c_void_p
from nativane import App

objc = ctypes.CDLL("/usr/lib/libobjc.A.dylib")
objc.objc_getClass.restype = objc.sel_registerName.restype = c_void_p

def send(to, name, *arguments, returns=c_void_p, types=()):
    prototype = ctypes.CFUNCTYPE(returns, c_void_p, c_void_p, *types)
    function = prototype(("objc_msgSend", objc))
    return function(to, objc.sel_registerName(name), *arguments)

class Point(ctypes.Structure):
    _fields_ = [("x", c_double), ("y", c_double)]

def new(name):
    return send(objc.objc_getClass(name), b"new")

def say(text):
    print(text, flush=True)

# As a view of the application does it, when the loop calls that.
@ctypes.CFUNCTYPE(None, c_void_p)
def open_menu(_):
    # It runs in a turn while the menu is open.
    ui.post(say, "ready")
    send(menu, b"popUpMenuPositioningItem:atLocation:inView:", None, Point(0, 0), view,
         returns=c_bool, types=(c_void_p, Point, c_void_p))
    say("the menu is closed")

def later():
    system = ctypes.CDLL(None)
    queue = ctypes.addressof(ctypes.c_char.in_dll(system, "_dispatch_main_q"))
    system.dispatch_async_f(c_void_p(queue), None, open_menu)

def build(new_ui):
    global ui, menu, view
    ui = new_ui
    # AppKit has come with the library, which is loaded by now.
    menu, view = new(b"NSMenu"), new(b"NSView")
    send(menu, b"addItem:", new(b"NSMenuItem"), types=(c_void_p,))
    host = ui.native_host().width(100).height(100).content(c_void_p(view))
    ui.window().child(host).on_closed(lambda: say("closed"))
    ui.post(ui.post, later)

try:
    App("dev.nativane.Test").run(build)
except KeyboardInterrupt:
    say("ended")
"""
        )
        self.addCleanup(kill, process)
        assert process.stdout is not None
        limit = threading.Timer(30, kill, [process])
        limit.start()
        self.addCleanup(limit.cancel)
        self.assertEqual(process.stdout.readline(), "ready\n")
        process.send_signal(signal.SIGINT)
        status, out, err = output_of(process)
        self.assertEqual((status, err), (0, ""))
        self.assertEqual(
            sorted(out.splitlines()), ["closed", "ended", "the menu is closed"]
        )


@unittest.skipUnless(HAS_APPKIT and HAS_PYOBJC, "there is no PyObjC")
class WithPyObjC(unittest.TestCase):
    def test_a_view_of_it_is_shown(self) -> None:
        import AppKit as module

        AppKit: Any = module

        def interface(ui: Ui) -> Iterator[None]:
            view = AppKit.NSDatePicker.alloc().init()
            host = ui.native_host().content(view)
            ui.window().child(host)
            yield
            yield
            self.assertIsNotNone(view.window())
            host.remove_content()
            self.assertIsNone(view.superview())

        run(interface)


if __name__ == "__main__":
    unittest.main()
