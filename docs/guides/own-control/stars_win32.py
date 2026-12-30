"""The rating on Windows: a trackbar that is drawn in another way, with ctypes. So it
has the keys, and screen readers know what it is and can set it."""

from __future__ import annotations

import ctypes
import math
import sys
import time
import uuid
from collections.abc import Callable
from ctypes import byref, wintypes
from ctypes.wintypes import DWORD, HDC, HWND, RECT, UINT
from typing import Any

assert sys.platform == "win32"

LRESULT, LPARAM, SIZE = ctypes.c_ssize_t, ctypes.c_ssize_t, ctypes.c_size_t
POINTER, FLOAT, INT, BOOL = ctypes.c_void_p, ctypes.c_float, ctypes.c_int, wintypes.BOOL
PROCEDURE = ctypes.WINFUNCTYPE(LRESULT, HWND, UINT, SIZE, LPARAM, SIZE, SIZE)


def _functions(library: str, **types: tuple[Any, ...]) -> Any:
    """A library of Windows: what each function returns, and what it takes. Without
    that, ctypes cuts off handles."""
    found = ctypes.WinDLL(library)
    for name, (result, *takes) in types.items():
        function = getattr(found, name)
        function.restype, function.argtypes = result, takes
    return found


user32 = _functions(
    "user32",
    CreateWindowExW=(
        *(HWND, DWORD, wintypes.LPCWSTR, wintypes.LPCWSTR, DWORD),
        *(INT, INT, INT, INT, HWND, POINTER, POINTER, POINTER),
    ),
    SetWindowPos=(BOOL, HWND, HWND, INT, INT, INT, INT, UINT),
    SendMessageW=(LRESULT, HWND, UINT, SIZE, LPARAM),
    DefWindowProcW=(LRESULT, HWND, UINT, SIZE, LPARAM),
    BeginPaint=(HDC, HWND, POINTER),
    EndPaint=(BOOL, HWND, POINTER),
    InvalidateRect=(BOOL, HWND, POINTER, BOOL),
    FillRect=(INT, HDC, POINTER, POINTER),
    DrawFocusRect=(BOOL, HDC, POINTER),
    GetClientRect=(BOOL, HWND, POINTER),
    GetParent=(HWND, HWND),
    GetFocus=(HWND,),
    SetFocus=(HWND, HWND),
    GetKeyState=(ctypes.c_short, INT),
    EnableWindow=(BOOL, HWND, BOOL),
    IsWindowEnabled=(BOOL, HWND),
    IsWindowVisible=(BOOL, HWND),
    GetDpiForWindow=(UINT, HWND),
    GetSysColor=(DWORD, INT),
    SetTimer=(SIZE, HWND, SIZE, UINT, POINTER),
    KillTimer=(BOOL, HWND, SIZE),
    SystemParametersInfoW=(BOOL, UINT, UINT, POINTER, UINT),
)
comctl32 = _functions(
    "comctl32",
    InitCommonControls=(None,),
    SetWindowSubclass=(BOOL, HWND, PROCEDURE, SIZE, SIZE),
    DefSubclassProc=(LRESULT, HWND, UINT, SIZE, LPARAM),
)
uxtheme = _functions(
    "uxtheme",
    BeginBufferedPaint=(POINTER, HDC, POINTER, INT, POINTER, POINTER),
    EndBufferedPaint=(LRESULT, POINTER, BOOL),
)
gdi32 = _functions("gdi32", GetTextColor=(DWORD, HDC))
gdiplus = _functions(
    "gdiplus",
    GdiplusStartup=(INT, POINTER, POINTER, POINTER),
    GdipCreateFromHDC=(INT, HDC, POINTER),
    GdipSetSmoothingMode=(INT, POINTER, INT),
    GdipCreatePen1=(INT, DWORD, FLOAT, INT, POINTER),
    GdipSetPenLineJoin=(INT, POINTER, INT),
    GdipCreateSolidFill=(INT, DWORD, POINTER),
    GdipFillPolygon=(INT, POINTER, POINTER, POINTER, INT, INT),
    GdipDrawPolygon=(INT, POINTER, POINTER, POINTER, INT),
    GdipDeleteBrush=(INT, POINTER),
    GdipDeletePen=(INT, POINTER),
    GdipDeleteGraphics=(INT, POINTER),
)
ole32 = _functions(
    "ole32", CoCreateInstance=(INT,) + (POINTER, POINTER, DWORD) + (POINTER,) * 2
)

# Messages of a trackbar, and its styles.
TBM_GETPOS, TBM_SETPOS, TBM_SETRANGE, TBM_SETPAGESIZE = 0x400, 0x405, 0x406, 0x415
TBS_NOTICKS, TBS_DOWNISLEFT = 0x10, 0x400
WS_CHILD, WS_VISIBLE, WS_TABSTOP = 0x40000000, 0x10000000, 0x10000
WM_PAINT, WM_ERASEBKGND, WM_NCDESTROY, WM_PRINTCLIENT = 0xF, 0x14, 0x82, 0x318
WM_KEYDOWN, WM_TIMER, WM_QUERYUISTATE, WM_CTLCOLORSTATIC = 0x100, 0x113, 0x129, 0x138
WM_SETFOCUS, WM_KILLFOCUS, WM_UPDATEUISTATE = 0x7, 0x8, 0x128
WM_LBUTTONDOWN, WM_LBUTTONDBLCLK, WM_MOUSEWHEEL = 0x201, 0x203, 0x20A
# The timer that fills the stars.
FILLING = 0x51

# The controls by their windows, each until its window is gone.
_ALL: dict[int, Stars] = {}


# snippet: widget
class Stars:
    """`on_change` is called when the user has changed the value."""

    def __init__(self, name: str, on_change: Callable[[int], object]) -> None:
        self._value = 0
        # How many stars are filled just now, while that changes.
        self._filled = 0.0
        self._last_picture: float | None = None
        self._on_change = on_change
        comctl32.InitCommonControls()
        style = WS_CHILD | WS_VISIBLE | WS_TABSTOP | TBS_NOTICKS | TBS_DOWNISLEFT
        only_messages = -3
        self.widget: int = user32.CreateWindowExW(
            *(0, "msctls_trackbar32", "", style, 0, 0, 0, 0),
            *(only_messages, None, None, None),
        )
        # A window is measured in pixels of the screen. The host takes its size as it
        # is.
        scale = user32.GetDpiForWindow(self.widget) / 96
        size = round((5 * 28 - 4) * scale), round(24 * scale)
        not_moved_or_raised = 0x2 | 0x4 | 0x10
        user32.SetWindowPos(self.widget, None, 0, 0, *size, not_moved_or_raised)
        user32.SendMessageW(self.widget, TBM_SETRANGE, 0, 5 << 16)
        user32.SendMessageW(self.widget, TBM_SETPAGESIZE, 0, 1)
        _ALL[self.widget] = self
        comctl32.SetWindowSubclass(self.widget, _procedure, 1, 0)
        self._set_name(name)

    def _handle(self, message: int, wparam: int, lparam: int) -> int:
        if self._take_input(message, wparam, lparam):
            return 0
        if message == WM_PAINT:
            # A PAINTSTRUCT, of which nothing is needed.
            paint = ctypes.create_string_buffer(72)
            self._draw(user32.BeginPaint(self.widget, paint))
            user32.EndPaint(self.widget, paint)
            return 0
        if message == WM_PRINTCLIENT:  # For a picture of the window.
            self._draw(wparam)
            return 0
        if message == WM_ERASEBKGND:
            return 1
        if message == WM_TIMER and wparam == FILLING:
            self._fill_more()
            return 0
        result: int = comctl32.DefSubclassProc(self.widget, message, wparam, lparam)
        if message == WM_NCDESTROY:
            del _ALL[self.widget]
            return result
        # The line around it comes or goes.
        if message in (WM_SETFOCUS, WM_KILLFOCUS, WM_UPDATEUISTATE):
            user32.InvalidateRect(self.widget, None, False)
        # The trackbar may have moved, by a key or a screen reader.
        self._choose(comctl32.DefSubclassProc(self.widget, TBM_GETPOS, 0, 0))
        return result

    # end: widget

    # snippet: value
    def show(self, value: int) -> None:
        """Shows a value, without a call of `on_change`."""
        self._value = value
        user32.SendMessageW(self.widget, TBM_SETPOS, 1, value)
        self._fill()

    def _choose(self, wanted: int) -> None:
        """The user wants this value."""
        wanted = min(max(wanted, 0), 5)
        if wanted != self._value:
            self.show(wanted)
            self._on_change(wanted)

    def enable(self, on: bool) -> None:
        """Windows disables only the host around it, and draws nothing again."""
        user32.EnableWindow(self.widget, on)
        user32.InvalidateRect(self.widget, None, False)

    # end: value

    # snippet: input
    def _take_input(self, message: int, wparam: int, lparam: int) -> bool:
        """Whether the message was for the control and not for the trackbar."""
        if message in (WM_LBUTTONDOWN, WM_LBUTTONDBLCLK):
            user32.SetFocus(self.widget)
            x = ctypes.c_short(lparam).value * 96 / user32.GetDpiForWindow(self.widget)
            self._choose(int(x // 28) + 1)
        elif message == WM_KEYDOWN and ord("0") <= wparam <= ord("5"):
            # The trackbar has the arrows, and Home and End.
            control = 0x11
            if user32.GetKeyState(control) < 0:
                return False
            self._choose(wparam - ord("0"))
        elif message == WM_MOUSEWHEEL:
            # The wheel scrolls what is around the control and does not change it.
            user32.DefWindowProcW(self.widget, message, wparam, lparam)
        else:
            return False
        return True

    # end: input

    # snippet: names
    def _set_name(self, name: str) -> None:
        """That it is a slider, and its value, a screen reader gets from the
        trackbar."""

        def guid(text: str) -> Any:
            return (ctypes.c_byte * 16).from_buffer_copy(uuid.UUID(text).bytes_le)

        services, in_process = POINTER(), 1
        class_id = guid("b5f8350b-0548-48b1-a6ee-88bd00b4a5e7")  # CLSID_AccPropServices
        interface = guid("6e26e776-04f0-495d-80e4-3330352e3169")  # IID_IAccPropServices
        failed = ole32.CoCreateInstance(
            class_id, None, in_process, interface, byref(services)
        )
        if failed:
            return
        # The methods of an interface have numbers. This one is SetHwndPropStr.
        set_text = ctypes.WINFUNCTYPE(
            *(INT, HWND, DWORD, DWORD, _Guid, wintypes.LPCWSTR)
        )(7, "SetHwndPropStr")
        client, itself = 0xFFFFFFFC, 0
        its_name = _Guid(
            guid("608d3df8-8128-4aa7-a428-f55e49267291")
        )  # PROPID_ACC_NAME
        set_text(services, self.widget, client, itself, its_name, name)
        ctypes.WINFUNCTYPE(DWORD)(2, "Release")(services)

    # end: names

    # snippet: animation
    def _fill(self) -> None:
        is_animated, client_area_animation = BOOL(), 0x1042
        user32.SystemParametersInfoW(client_area_animation, 0, byref(is_animated), 0)
        # Not before it is seen, and not if the user has switched animations off.
        if not is_animated or not user32.IsWindowVisible(self.widget):
            self._filled = self._value
            user32.InvalidateRect(self.widget, None, False)
        elif self._last_picture is None:
            self._last_picture = time.monotonic()
            user32.SetTimer(self.widget, FILLING, 15, None)

    def _fill_more(self) -> None:
        """Fills the stars one after the other, each in 40 ms. The timer ends once
        `value` is reached."""
        if self._last_picture is None:
            return
        now = time.monotonic()
        step = (now - self._last_picture) / 0.04
        rest = self._value - self._filled
        # Exactly the value at the end, which a sum would miss by a hair.
        self._filled = self._value - (rest - min(max(rest, -step), step))
        self._last_picture = now
        if abs(rest) <= step:
            self._last_picture = None
            user32.KillTimer(self.widget, FILLING)
        user32.InvalidateRect(self.widget, None, False)

    # end: animation

    # snippet: colors
    def _color(self, context: int) -> int:
        """The colour for the stars, once the window has set those of `context`."""
        is_enabled = user32.IsWindowEnabled(self.widget)
        hot_light, gray_text, window_text = 26, 17, 8
        # Two that are right with a contrast theme as well.
        color = user32.GetSysColor(hot_light if is_enabled else gray_text)
        parts = [color & 255, color >> 8 & 255, color >> 16 & 255]
        # Windows has no colours for a dark application: there the text has another one
        # than elsewhere, and the stars are half as far from white.
        text = gdi32.GetTextColor(context)
        if is_enabled and text != user32.GetSysColor(window_text):
            parts = [part // 2 + 128 for part in parts]
        red, green, blue = parts
        return red << 16 | green << 8 | blue

    # end: colors

    # snippet: drawing
    def _draw(self, context: int) -> None:
        area, picture, compatible = RECT(), HDC(), 0
        user32.GetClientRect(self.widget, byref(area))
        # First beside the screen, or it would flicker.
        buffer = uxtheme.BeginBufferedPaint(
            context, byref(area), compatible, None, byref(picture)
        )
        if not buffer or picture.value is None:
            return
        # The background of the window around it, also if that is dark.
        around = user32.GetParent(self.widget)
        background = user32.SendMessageW(
            around, WM_CTLCOLORSTATIC, picture.value, self.widget
        )
        user32.FillRect(picture, byref(area), background)
        self._draw_stars(picture.value)
        # Windows hides it until the user takes the keyboard.
        hides = user32.SendMessageW(self.widget, WM_QUERYUISTATE, 0, 0) & 1
        if user32.GetFocus() == self.widget and not hides:
            user32.DrawFocusRect(picture, byref(area))
        uxtheme.EndBufferedPaint(buffer, True)

    def _draw_stars(self, context: int) -> None:
        """Draws five stars of 24 by 24, 28 from one to the next, in logical pixels,
        with GDI+, as GDI has no smooth edges."""
        _start_gdiplus()
        color = self._color(context)
        scale = user32.GetDpiForWindow(self.widget) / 96
        graphics, pen, brush = POINTER(), POINTER(), POINTER()
        anti_alias, pixels, round_joins, winding = 4, 2, 2, 1
        gdiplus.GdipCreateFromHDC(context, byref(graphics))
        gdiplus.GdipSetSmoothingMode(graphics, anti_alias)
        gdiplus.GdipCreatePen1(255 << 24 | color, 1.5 * scale, pixels, byref(pen))
        gdiplus.GdipSetPenLineJoin(pen, round_joins)
        for star in range(5):
            corners = (FLOAT * 20)()
            for corner in range(10):
                # The first one is at the top, and each second one further inside.
                angle = math.radians(corner * 36 - 90)
                radius = 4.8 if corner % 2 else 10.5
                x = 28 * star + 12 + radius * math.cos(angle)
                y = 12.6 + radius * math.sin(angle)
                corners[2 * corner : 2 * corner + 2] = [scale * x, scale * y]
            # One that is just being filled is seen through.
            part = int(255 * min(max(self._filled - star, 0), 1))
            gdiplus.GdipCreateSolidFill(part << 24 | color, byref(brush))
            gdiplus.GdipFillPolygon(graphics, brush, corners, 10, winding)
            gdiplus.GdipDrawPolygon(graphics, pen, corners, 10)
            gdiplus.GdipDeleteBrush(brush)
        gdiplus.GdipDeletePen(pen)
        gdiplus.GdipDeleteGraphics(graphics)

    # end: drawing


class _Guid(ctypes.Structure):
    _fields_ = (("bytes", ctypes.c_byte * 16),)


def _handle(
    window: int, message: int, wparam: int, lparam: int, _id: int, _own: int
) -> int:
    return _ALL[window]._handle(message, wparam, lparam)


# ctypes keeps no function that it gives to Windows, so this does.
_procedure = PROCEDURE(_handle)


_gdiplus = POINTER()


def _start_gdiplus() -> None:
    """It stays started until the program ends."""
    if not _gdiplus:
        version = (ctypes.c_uint64 * 3)(1)
        gdiplus.GdiplusStartup(byref(_gdiplus), version, None)
