"""The crystal on Windows and macOS: the file in C or Objective-C, as a library.

On Windows, in the prompt of Visual Studio::

    cl /LD /O2 solid_win32.c /link /EXPORT:solid_new /EXPORT:solid_show ^
        /EXPORT:solid_paint /EXPORT:solid_turn /OUT:solid.dll ^
        d3d11.lib d3dcompiler.lib dxgi.lib dxguid.lib gdi32.lib user32.lib

On macOS::

    clang -dynamiclib -fobjc-arc -O2 solid_appkit.m -o libsolid.dylib \
        -framework AppKit -framework Metal -framework MetalKit
"""

from __future__ import annotations

import ctypes
import itertools
import sys
from collections.abc import Callable
from pathlib import Path

# snippet: library
_NAME = "solid.dll" if sys.platform == "win32" else "libsolid.dylib"
_LIBRARY = ctypes.CDLL(str(Path(__file__).with_name(_NAME)))
_TURNED = ctypes.CFUNCTYPE(None, ctypes.c_void_p, ctypes.c_double)
_GONE = ctypes.CFUNCTYPE(None, ctypes.c_void_p)
_LIBRARY.solid_new.argtypes = [ctypes.c_char_p, _TURNED, ctypes.c_void_p, _GONE]
_LIBRARY.solid_new.restype = ctypes.c_void_p
_LIBRARY.solid_show.argtypes = [ctypes.c_void_p, ctypes.c_double]
_LIBRARY.solid_paint.argtypes = [ctypes.c_void_p, *[ctypes.c_float] * 3]
_LIBRARY.solid_turn.argtypes = [ctypes.c_void_p, ctypes.c_int]

# ctypes keeps no function that C has got. So there is one of each for all crystals,
# which are told apart by a number.
_HANDLERS: dict[int, Callable[[float], None]] = {}
_NUMBERS = itertools.count(1)


def _turned(number: int, angle: float) -> None:
    _HANDLERS[number](angle)


def _gone(number: int) -> None:
    del _HANDLERS[number]


_ON_TURNED, _ON_GONE = _TURNED(_turned), _GONE(_gone)


class Solid:
    """``on_turn`` is called when it has been turned, by the user or by itself."""

    def __init__(self, name: str, on_turn: Callable[[float], None]) -> None:
        number = next(_NUMBERS)
        _HANDLERS[number] = on_turn
        made = _LIBRARY.solid_new(name.encode(), _ON_TURNED, number, _ON_GONE)
        self.widget = ctypes.c_void_p(made)

    def show(self, angle: float) -> None:
        _LIBRARY.solid_show(self.widget, angle)

    def paint(self, red: float, green: float, blue: float) -> None:
        _LIBRARY.solid_paint(self.widget, red, green, blue)

    def turn(self, on: bool) -> None:
        _LIBRARY.solid_turn(self.widget, on)


# end: library
