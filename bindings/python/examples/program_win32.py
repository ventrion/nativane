"""The program of Win32 around the page of `embedded.py`, with ctypes."""

from __future__ import annotations

import ctypes
import sys
from typing import Any

from appearance import appearance

from nativane import App, Running, Ui, win32

assert sys.platform == "win32"

from ctypes import wintypes  # noqa: E402

HWND, UINT, INT = wintypes.HWND, wintypes.UINT, ctypes.c_int
WPARAM, LPARAM, BOOL = wintypes.WPARAM, wintypes.LPARAM, wintypes.BOOL
PROCEDURE = ctypes.WINFUNCTYPE(ctypes.c_ssize_t, HWND, UINT, WPARAM, LPARAM)

WS_CHILD, WS_VISIBLE, WS_TABSTOP = 0x40000000, 0x10000000, 0x00010000
WS_BORDER, WS_OVERLAPPEDWINDOW, WS_CLIPCHILDREN = 0x00800000, 0x00CF0000, 0x02000000
LBS_NOTIFY, LBS_NOINTEGRALHEIGHT, LBN_SELCHANGE = 0x0001, 0x0100, 1
WM_DESTROY, WM_SIZE, WM_SETFONT, WM_NOTIFY = 0x0002, 0x0005, 0x0030, 0x004E
WM_COMMAND, LB_ADDSTRING, LB_SETCURSEL, LB_GETCURSEL = 0x0111, 0x0180, 0x0186, 0x0188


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


class Header(ctypes.Structure):
    """``NMHDR``, with which a ``WM_NOTIFY`` begins."""

    _fields_ = [("window", HWND), ("id", ctypes.c_size_t), ("code", UINT)]


class Metrics(ctypes.Structure):
    """``NONCLIENTMETRICSW``, of which only the font of messages is used."""

    # winuser.h: 504 bytes, with ``lfMessageFont``, a ``LOGFONTW`` of 92, at byte 408.
    _fields_ = [
        ("size", UINT),
        ("before", ctypes.c_byte * 404),
        ("message_font", ctypes.c_byte * 92),
        ("after", ctypes.c_byte * 4),
    ]


def function(library: str, name: str, returns: Any, *parameters: Any) -> Any:
    found = getattr(ctypes.WinDLL(library), name)
    found.restype, found.argtypes = returns, list(parameters)
    return found


def user32(name: str, returns: Any, *parameters: Any) -> Any:
    return function("user32", name, returns, *parameters)


DefWindowProc = user32("DefWindowProcW", ctypes.c_ssize_t, HWND, UINT, WPARAM, LPARAM)
CreateWindow = user32(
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
SendMessage = user32("SendMessageW", ctypes.c_ssize_t, HWND, UINT, WPARAM, LPARAM)
SetParent = user32("SetParent", HWND, HWND, HWND)
MoveWindow = user32("MoveWindow", BOOL, HWND, INT, INT, INT, INT, BOOL)
ShowWindow = user32("ShowWindow", BOOL, HWND, INT)
GetClientRect = user32("GetClientRect", BOOL, HWND, ctypes.POINTER(wintypes.RECT))
GetDpiForWindow = user32("GetDpiForWindow", UINT, HWND)
SetWindowPos = user32("SetWindowPos", BOOL, HWND, HWND, INT, INT, INT, INT, UINT)
SystemParametersInfoForDpi = user32(
    "SystemParametersInfoForDpi", BOOL, UINT, UINT, ctypes.c_void_p, UINT, UINT
)
CreateFontIndirect = function(
    "gdi32", "CreateFontIndirectW", wintypes.HFONT, ctypes.c_void_p
)


class Preferences:
    """The window with its list and its own page. ``page`` is that of Nativane."""

    def __init__(self) -> None:
        self.page = 0
        self.procedure = PROCEDURE(self._procedure)
        load = user32(
            "LoadCursorW", wintypes.HANDLE, wintypes.HINSTANCE, ctypes.c_void_p
        )
        kind = Class(
            procedure=self.procedure,
            cursor=load(None, 32512),  # IDC_ARROW
            background=6,  # COLOR_WINDOW + 1
            name="Preferences",
        )
        user32("RegisterClassW", wintypes.ATOM, ctypes.c_void_p)(ctypes.byref(kind))
        self.list = self.general = None
        self.window = CreateWindow(
            0,
            "Preferences",
            "Preferences",
            WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN,
            -2147483648,  # CW_USEDEFAULT
            -2147483648,
            560,
            320,
            None,
            None,
            None,
            None,
        )
        # Sizes are in pixels of the screen, whose scale the window knows once it is
        # there. The flags are SWP_NOMOVE, SWP_NOZORDER and SWP_NOACTIVATE.
        dpi = GetDpiForWindow(self.window)
        width, height = 560 * dpi // 96, 320 * dpi // 96
        SetWindowPos(self.window, None, 0, 0, width, height, 0x0002 | 0x0004 | 0x0010)
        look = Metrics(size=ctypes.sizeof(Metrics))
        # SPI_GETNONCLIENTMETRICS
        SystemParametersInfoForDpi(0x0029, look.size, ctypes.byref(look), 0, dpi)
        # The controls have it until the process ends.
        self.font = CreateFontIndirect(look.message_font)
        style = WS_VISIBLE | WS_TABSTOP | WS_BORDER | LBS_NOTIFY | LBS_NOINTEGRALHEIGHT
        self.list = self._child("ListBox", "", style)
        for name in ("General", "Appearance"):
            text = ctypes.create_unicode_buffer(name)
            SendMessage(self.list, LB_ADDSTRING, 0, ctypes.addressof(text))
        self.general = self._child("Static", "A page of Win32", 0)

    def _child(self, of: str, text: str, style: int) -> int:
        made: int = CreateWindow(
            0,
            of,
            text,
            WS_CHILD | style,
            0,
            0,
            0,
            0,
            self.window,
            None,
            None,
            None,
        )
        SendMessage(made, WM_SETFONT, self.font, 0)
        return made

    # snippet: embedded-win32
    def add_appearance(self) -> Running:
        """Adds the page that Nativane shows."""

        def build(ui: Ui) -> None:
            self.page = win32.widget(appearance(ui))
            SetParent(self.page, self.window)

        return App("dev.nativane.Embedded").start(build)

    def arrange(self) -> None:
        """Gives the list its place, and the pages theirs: in ``WM_SIZE``, and in a
        ``WM_NOTIFY`` with ``win32.SIZE_CHANGED``, when the page needs another size than
        before."""
        area = wintypes.RECT()
        GetClientRect(self.window, ctypes.byref(area))
        side = 160 * GetDpiForWindow(self.window) // 96
        MoveWindow(self.list, 0, 0, side, area.bottom, True)
        # What does not fit is cut off, so the page is never lower than it has to be.
        width = area.right - side
        height = max(area.bottom, win32.sizes(self.page, width).least_height)
        for one in (self.general, self.page):
            MoveWindow(one, side, 0, width, height, True)

    # end: embedded-win32

    def choose(self, chosen: int) -> None:
        """Shows a page and chooses it in the list."""
        SendMessage(self.list, LB_SETCURSEL, chosen, 0)
        ShowWindow(self.general, 5 if chosen == 0 else 0)
        ShowWindow(self.page, 5 if chosen == 1 else 0)

    def _procedure(self, window: int, message: int, wparam: int, lparam: int) -> int:
        if message == WM_SIZE and self.general:
            self.arrange()
            return 0
        if message == WM_NOTIFY and self.general:
            if Header.from_address(lparam).code == win32.SIZE_CHANGED:
                self.arrange()
            return 0
        if message == WM_COMMAND and lparam == self.list:
            if wparam >> 16 == LBN_SELCHANGE:
                self.choose(SendMessage(self.list, LB_GETCURSEL, 0, 0))
            return 0
        if message == WM_DESTROY:
            user32("PostQuitMessage", None, INT)(0)
            return 0
        result: int = DefWindowProc(window, message, wparam, lparam)
        return result


def main() -> int:
    # Most programs say this in their manifest. PER_MONITOR_AWARE_V2.
    user32("SetProcessDpiAwarenessContext", BOOL, ctypes.c_void_p)(-4)
    preferences = Preferences()
    # The page ends with the window.
    running = preferences.add_appearance()
    preferences.arrange()
    preferences.choose(1)
    ShowWindow(preferences.window, 1)
    message = wintypes.MSG()
    pointer = ctypes.POINTER(wintypes.MSG)
    get = user32("GetMessageW", BOOL, pointer, HWND, UINT, UINT)
    is_dialog = user32("IsDialogMessageW", BOOL, HWND, pointer)
    translate = user32("TranslateMessage", BOOL, pointer)
    dispatch = user32("DispatchMessageW", ctypes.c_ssize_t, pointer)
    while get(ctypes.byref(message), None, 0, 0) > 0:
        # Tab goes into the page and out of it, as among the controls of the window.
        if not is_dialog(preferences.window, ctypes.byref(message)):
            translate(ctypes.byref(message))
            dispatch(ctypes.byref(message))
    running.quit()
    return 0
