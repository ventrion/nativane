"""A page of an application that exists already: the window and what is around the page
are the platform's own, and the page "Appearance" comes from Nativane. The programs
around it are `program_gtk.py` (with PyGObject), `program_win32.py` (with ctypes) and
`program_appkit.py` (with PyObjC)."""

import sys

if sys.platform == "win32":
    from program_win32 import main
elif sys.platform == "darwin":
    from program_appkit import main
else:
    from program_gtk import main

sys.exit(main())
