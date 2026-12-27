"""Windows of Win32 in a NativeHost, with the library for Windows."""

from __future__ import annotations

import ctypes
import sys
import unittest
from collections.abc import Iterator
from typing import Any

from support import ID, described, run

from nativane import App, Error, InterfaceError, Ui
from nativane._library import library
from nativane.win32 import control

IS_WINDOWS = sys.platform == "win32"
HAS_WINDOWS = hasattr(library, "nva_win32_control")

WS_OVERLAPPED = 0
WS_TABSTOP = 0x00010000
HWND = ctypes.c_void_p
# OCM__BASE + WM_COMMAND, and EN_CHANGE in the upper half of its first parameter.
OCM_COMMAND, EN_CHANGE = 0x2000 + 0x0111, 0x0300


def user32(name: str, *arguments: object) -> Any:
    function = getattr(getattr(ctypes, "windll").user32, name)
    function.restype = HWND if name == "CreateWindowExW" else ctypes.c_int
    return function(*arguments)


def is_shown(window: int) -> bool:
    return bool(user32("IsWindowVisible", HWND(window)))


@unittest.skipUnless(IS_WINDOWS and not HAS_WINDOWS, "has another platform")
class WithoutWindows(unittest.TestCase):
    def test_there_is_no_place_for_a_window(self) -> None:
        def build(ui: Ui) -> None:
            self.assertEqual(control(ui, "Static", "", 0, 10, 10), 0)
            ui.window().child(ui.native_host().content(5))
            ui.native_host().remove_content()

        with self.assertRaises(InterfaceError) as raised:
            App(ID).run(build)
        errors = [str(e).split(": ", 1)[1] for e in raised.exception.exceptions]
        missing = 'the backend does not have the capability "native_host"'
        self.assertEqual(
            errors,
            [
                f"win32.control: {missing}",
                f"NativeHost.content: {missing}",
                f"NativeHost.remove_content: {missing}",
            ],
        )


@unittest.skipUnless(HAS_WINDOWS, "the library has no windows of Win32")
class WithWindows(unittest.TestCase):
    def test_a_control_is_shown_and_can_be_used_again(self) -> None:
        windows: list[int] = []

        def interface(ui: Ui) -> Iterator[None]:
            first, second = ui.native_host().id("a"), ui.native_host().id("b")
            ui.window().child(ui.column().children([first, second]))
            window = control(ui, "SysMonthCal32", "", WS_TABSTOP, 230, 165)
            windows.append(window)
            first.content(window)
            yield
            yield
            self.assertTrue(is_shown(window))
            first.remove_content()
            self.assertFalse(is_shown(window))
            # As ctypes has it.
            second.content(HWND(window))
            self.assertTrue(is_shown(window))
            second.destroy()
            yield
            self.assertFalse(is_shown(window))

        run(interface)
        # It belongs to the application.
        self.assertTrue(user32("DestroyWindow", HWND(windows[0])))

    def test_the_example_of_the_skill(self) -> None:
        def build(ui: Ui) -> None:
            # snippet: win32
            # The class of the control, its text, its styles, and its natural size.
            ws_tabstop = 0x00010000
            calendar = control(ui, "SysMonthCal32", "", ws_tabstop, 230, 165)
            host = ui.native_host().accessible_label("Calendar").content(calendar)
            # end: win32
            ui.window().child(host)
            ui.quit()

        App(ID).run(build)

    def test_what_a_control_tells_reaches_the_interface(self) -> None:
        # Its procedure is a function of Python, as `SetWindowSubclass` takes it.
        size = ctypes.c_size_t
        windll: Any = getattr(ctypes, "windll")
        make: Any = getattr(ctypes, "WINFUNCTYPE")
        pointer = ctypes.c_ssize_t
        procedure_type = make(pointer, HWND, ctypes.c_uint, size, pointer, size, size)
        forward = windll.comctl32.DefSubclassProc
        forward.restype = pointer
        forward.argtypes = [HWND, ctypes.c_uint, size, pointer]

        def interface(ui: Ui) -> Iterator[None]:
            changes = ui.state(0)
            field = control(ui, "Edit", "Gr\u00fc\u00dfe", WS_TABSTOP, 100, 20)

            @procedure_type  # type: ignore[untyped-decorator, unused-ignore]
            def procedure(*of: int) -> int:
                window, message, word, more, _id, _data = of
                if message == OCM_COMMAND and word >> 16 == EN_CHANGE:
                    changes.update(lambda n: n + 1)
                result: int = forward(window, message, word, more)
                return result

            set_subclass = windll.comctl32.SetWindowSubclass
            set_subclass.argtypes = [HWND, procedure_type, size, size]
            self.assertTrue(set_subclass(field, procedure, 1, 0))
            label = ui.label().text(changes.map(str))
            ui.window().child(
                ui.column().children([ui.native_host().content(field), label])
            )
            yield
            yield
            text = ctypes.create_unicode_buffer(16)
            user32("GetWindowTextW", HWND(field), text, 16)
            self.assertEqual(text.value, "Gr\u00fc\u00dfe")
            user32("SetWindowTextW", HWND(field), "typed")
            yield
            self.assertEqual(described(label), 'Label text=String("1")')
            self.assertTrue(user32("DestroyWindow", HWND(field)))

        run(interface)

    def test_what_is_no_free_window_is_refused(self) -> None:
        errors: list[Error] = []

        def build(ui: Ui) -> None:
            host = ui.native_host()
            ui.window().child(host)
            host.content("a text")  # type: ignore[arg-type, unused-ignore]
            host.content(None)  # type: ignore[arg-type, unused-ignore]
            host.content(True)
            host.content(0)
            host.content(3)
            own = [0, "Static", "", WS_OVERLAPPED, 0, 0, 9, 9, None, None, None, None]
            window = user32("CreateWindowExW", *own)
            host.content(window)
            user32("DestroyWindow", HWND(window))
            control(ui, "NoSuchClass", "", 0, 10, 10)
            control(ui, "Static", 5, 0, 10, 10)  # type: ignore[arg-type]
            control(ui, "Static", "", "0", 10, 10)  # type: ignore[arg-type]
            control(ui, "Static", "", 0, float("nan"), 10)

        with self.assertRaises(InterfaceError) as raised:
            App(ID).on_error(errors.append).run(build)
        messages = [str(e).split(": ", 1)[1] for e in raised.exception.exceptions]
        self.assertEqual(len(messages), 10)
        for message in messages[:3]:
            self.assertRegex(message, "^NativeHost.content: takes the HWND of a window")
        self.assertEqual(messages[3], "NativeHost.content: the window is NULL")
        for message in messages[4:6]:
            self.assertRegex(message, "^NativeHost.content: .*cannot be hosted")
        for message in messages[6:]:
            self.assertRegex(message, "^win32.control: ")
        self.assertIn("NoSuchClass", messages[6])


if __name__ == "__main__":
    unittest.main()
