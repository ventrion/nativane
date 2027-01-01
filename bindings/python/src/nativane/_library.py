"""The library with the C ABI: how it is found, and how its functions are called."""

from __future__ import annotations

import ctypes
import os
import sys
from collections.abc import Callable
from typing import Any, Final

from ._abi import ABI_VERSION, CALLBACKS, FUNCTIONS
from ._errors import RunError

VARIABLE: Final = "NATIVANE_LIBRARY"

_NAMES = {"win32": "nativane_ffi.dll", "darwin": "libnativane_ffi.dylib"}
NAME: Final = _NAMES.get(sys.platform, "libnativane_ffi.so")

# Where macOS looks, in place of its loader: that also looks for a bare name in the
# present directory, where anybody may put a file.
_PLACES: Final = ("/usr/local/lib", "/opt/homebrew/lib")

# Handles are numbers in C too. A text that comes as a parameter of a callback is
# an address, since `c_char_p` would end it at the first NUL.
_TYPES: Final[dict[str, Any]] = {
    "None": None,
    "Status": ctypes.c_int32,
    "App": ctypes.c_uint64,
    "Node": ctypes.c_uint64,
    "Signal": ctypes.c_uint64,
    "Effect": ctypes.c_uint64,
    "Value": ctypes.c_uint64,
    "Bool": ctypes.c_int32,
    "F64": ctypes.c_double,
    "I32": ctypes.c_int32,
    "U32": ctypes.c_uint32,
    "Size": ctypes.c_size_t,
    "Text": ctypes.c_char_p,
    "TextList": ctypes.POINTER(ctypes.c_char_p),
    "Lengths": ctypes.POINTER(ctypes.c_size_t),
    "Places": ctypes.POINTER(ctypes.c_int64),
    "Number": ctypes.POINTER(ctypes.c_int32),
    "Length": ctypes.POINTER(ctypes.c_double),
    "Signals": ctypes.POINTER(ctypes.c_uint64),
    "GtkWidget": ctypes.c_void_p,
    "Window": ctypes.c_void_p,
    "NSView": ctypes.c_void_p,
    "UserData": ctypes.c_void_p,
    "Data": ctypes.c_void_p,
}

# The functions that take their time, so that other threads run meanwhile. All
# others keep the interpreter lock, for they return within microseconds: a thread
# that computes would otherwise take the lock at every property that is set, and
# give it back only after the switch interval of 5 ms.
_SLOW: Final = frozenset(
    {
        "nva_app_new",
        "nva_app_run",
        "nva_app_start",
        "nva_app_quit_now",
        "nva_app_destroy",
    }
)


def _signature(text: str, types: dict[str, Any]) -> tuple[Any, list[Any]]:
    """Reads a signature such as ``Status(Node, Bool)``."""
    returns, _, parameters = text.rstrip(")").partition("(")
    names = parameters.split(", ") if parameters else []
    return types[returns], [types[name] for name in names]


def _callback_types() -> dict[str, Any]:
    texts = ctypes.POINTER(ctypes.c_void_p)
    types = {**_TYPES, "Text": ctypes.c_void_p, "TextList": texts}
    made = {}
    for name, signature in CALLBACKS.items():
        returns, parameters = _signature(signature, types)
        made[name] = ctypes.CFUNCTYPE(returns, *parameters)
    return made


CALLBACK_TYPES: Final = _callback_types()
_ALL_TYPES: Final = {**_TYPES, **CALLBACK_TYPES}


class _Library:
    """The functions of the library as attributes. It is loaded when the first one
    is used, so ``import nativane`` needs neither a library nor GTK."""

    def __getattr__(self, name: str) -> Callable[..., Any]:
        if name not in FUNCTIONS:
            raise AttributeError(name)
        quick, slow = self._load()
        function = getattr(slow if name in _SLOW else quick, name)
        function.restype, function.argtypes = _signature(FUNCTIONS[name], _ALL_TYPES)
        # The next use finds the function without this method.
        setattr(self, name, function)
        found: Callable[..., Any] = function
        return found

    def _load(self) -> tuple[ctypes.CDLL, ctypes.CDLL]:
        loaded = self.__dict__.get("_loaded")
        if loaded is None:
            loaded = self.__dict__["_loaded"] = _open()
        return loaded


def _open() -> tuple[ctypes.CDLL, ctypes.CDLL]:
    _check_interpreter()
    path = _path()
    try:
        # Both are the same library.
        quick, slow = ctypes.PyDLL(path), ctypes.CDLL(path)
    except OSError as error:
        raise RunError(_not_loaded(path, error)) from None
    try:
        version_of = quick.nva_abi_version
    except AttributeError:
        raise RunError(f"{path} is not the library of Nativane") from None
    version_of.restype = ctypes.c_uint32
    version = version_of()
    if version != ABI_VERSION:
        raise RunError(
            f"{path} has the ABI version {_shown(version)}, but this package needs "
            f"{_shown(ABI_VERSION)}: both have to be of the same version of Nativane"
        )
    return quick, slow


def _path() -> str:
    given = os.environ.get(VARIABLE)
    if given:
        return given
    beside = os.path.join(os.path.dirname(os.path.abspath(__file__)), NAME)
    if os.path.exists(beside):
        return beside
    if sys.platform == "darwin":
        for place in _PLACES:
            path = os.path.join(place, NAME)
            if os.path.exists(path):
                return path
        raise RunError(
            "the library of Nativane cannot be loaded: it is neither in the directory "
            f"of the package nor in {' or '.join(_PLACES)}. "
            f"The variable {VARIABLE} can name the file."
        )
    # Otherwise the loader of the system looks for it, not in the present directory:
    # on Windows next to python.exe and in the directories of `os.add_dll_directory`,
    # but not in PATH.
    return NAME


def _not_loaded(path: str, error: OSError) -> str:
    message = f"the library of Nativane cannot be loaded: {error}".removesuffix(".")
    if path == NAME:
        return (
            f"{message}. It is not in the directory of the package, and the system "
            f"does not find it either. The variable {VARIABLE} can name the file."
        )
    if "gtk" in str(error):
        message += ". It needs GTK 4.14 or later, which the system has to provide."
    return message


def _shown(version: int) -> str:
    return f"{version >> 16}.{version & 0xFFFF}"


def _check_interpreter() -> None:
    # Callbacks of ctypes run in the main interpreter, and GTK belongs to one
    # thread of the process.
    api = ctypes.pythonapi
    present, main = api.PyInterpreterState_Get, api.PyInterpreterState_Main
    present.restype = main.restype = ctypes.c_void_p
    if present() != main():
        raise RunError("Nativane works only in the main interpreter of a process")


library: Final = _Library()


def last_error() -> str:
    """What was wrong with the last failed call on this thread."""
    message: bytes = library.nva_last_error_message()
    return message.decode()
