"""How the library is found, and what is said if that fails."""

from __future__ import annotations

import os
import shutil
import sys
import tempfile
import unittest

from support import output_of, start

from nativane._library import NAME

OTHERS = {
    "linux": "libc.so.6",
    "win32": "kernel32.dll",
    "darwin": "/usr/lib/libSystem.B.dylib",
}

RUN = """
from nativane import App, RunError
try:
    App("dev.nativane.Test").run(lambda ui: (ui.window(), ui.quit()))
except RunError as error:
    print(error)
else:
    print("it has run")
"""


class TheLibrary(unittest.TestCase):
    def said(self, program: str = RUN, **environment: str) -> str:
        status, out, err = output_of(start(program, env=environment))
        self.assertEqual((status, err), (0, ""))
        return out

    def test_it_is_given_by_a_variable(self) -> None:
        self.assertEqual(self.said(), "it has run\n")

    def test_it_is_nowhere(self) -> None:
        said = self.said(NATIVANE_LIBRARY="")
        self.assertIn("cannot be loaded: ", said)
        self.assertIn("NATIVANE_LIBRARY can name the file", said)
        # Windows has another separator, and tells the drive.
        said = self.said(NATIVANE_LIBRARY="/nowhere/it.so")
        self.assertRegex(said, r"[/\\]nowhere[/\\]+it\.so")

    def test_it_is_not_taken_from_the_present_directory(self) -> None:
        # A real one, so that it would run.
        real = os.environ["NATIVANE_LIBRARY"]
        with tempfile.TemporaryDirectory() as place:
            shutil.copy(real, os.path.join(place, NAME))
            status, out, err = output_of(
                start(RUN, env={"NATIVANE_LIBRARY": ""}, cwd=place)
            )
        self.assertEqual((status, err), (0, ""))
        self.assertIn("NATIVANE_LIBRARY can name the file", out)

    @unittest.skipUnless(sys.platform in OTHERS, "names no library of this system")
    def test_it_is_another_library(self) -> None:
        other = OTHERS[sys.platform]
        said = self.said(NATIVANE_LIBRARY=other)
        self.assertEqual(said, f"{other} is not the library of Nativane\n")

    @unittest.skipUnless(sys.platform == "win32", "only Windows has such directories")
    def test_it_is_in_a_directory_that_the_program_names(self) -> None:
        # Nothing looks into PATH, where anybody may put something.
        place = os.path.dirname(os.environ["NATIVANE_LIBRARY"])
        path = f"{place};{os.environ['PATH']}"
        said = self.said(NATIVANE_LIBRARY="", PATH=path)
        self.assertIn("NATIVANE_LIBRARY can name the file", said)
        add = f"import os\nos.add_dll_directory({os.path.abspath(place)!r})\n"
        self.assertEqual(self.said(add + RUN, NATIVANE_LIBRARY=""), "it has run\n")

    def test_it_has_another_version(self) -> None:
        change = "import nativane._library as l\nl.ABI_VERSION = 0x00010003\n"
        said = self.said(change + RUN)
        self.assertRegex(
            said, r"has the ABI version \d+\.\d+, but this package needs 1\.3"
        )

    def test_another_interpreter_is_refused(self) -> None:
        if sys.version_info >= (3, 14):
            make = (
                "from concurrent import interpreters\n"
                "i = interpreters.create()\n"
                "run = lambda text: (i.exec(text), i.close())\n"
            )
        else:
            make = (
                "import warnings\nwarnings.simplefilter('ignore')\n"
                "import _xxsubinterpreters as i\n"
                "run = lambda text: i.run_string(i.create(), text)\n"
            )
            if sys.version_info >= (3, 13):
                make = (
                    "import _interpreters as i\nrun = lambda t: i.exec(i.create(), t)\n"
                )
        flush = "\nimport sys\nsys.stdout.flush()"
        said = self.said(f"{make}run({RUN + flush!r})")
        self.assertEqual(
            said, "Nativane works only in the main interpreter of a process\n"
        )


if __name__ == "__main__":
    unittest.main()
