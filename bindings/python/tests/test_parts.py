"""``parts`` of a ``NativeHost``: the contract in section 6 of the architecture
document."""

from __future__ import annotations

import unittest
from collections.abc import Iterator
from typing import Any

from support import parts, perform, run

from nativane import Error, Part, Rect, Ui


class Parts(unittest.TestCase):
    def test_they_are_asked_for_when_somebody_looks(self) -> None:
        def interface(ui: Ui) -> Iterator[None]:
            clicked: list[str] = []
            wide = ui.state(20)
            asked = 0

            def tell() -> Iterator[Part]:
                nonlocal asked
                asked += 1
                yield Part("a", "W\u00f6rter", Rect(0, 0, wide.get(), 10))
                yield Part("b", "", Rect(20.5, 0, 20, 10))

            host = ui.native_host()
            ui.window().child(host)
            self.assertEqual(parts(host), "nobody tells them")
            self.assertIs(host.parts(tell).on_click_part(clicked.append), host)
            yield
            self.assertEqual(asked, 0)
            self.assertEqual(parts(host), "a=W\u00f6rter 0,0,20,10; b= 20.5,0,20,10")
            wide.set(30)
            self.assertEqual(parts(host), "a=W\u00f6rter 0,0,30,10; b= 20.5,0,20,10")
            self.assertEqual(asked, 2)
            perform(host, "part b")
            yield
            self.assertEqual(clicked, ["b"])
            host.parts(list)
            self.assertEqual(parts(host), "")

        run(interface)

    def test_what_is_wrong_is_told_and_left_out(self) -> None:
        told: list[Error] = []

        def interface(ui: Ui) -> Iterator[None]:
            state = ui.state(0)
            here = Rect(0, 0, 1, 1)
            odd: Any = ["a", (1, "", here), ("c", "", None), ("d", "", ("x", 0, 0, 0))]

            def raises() -> list[Part]:
                state.set(1)
                raise LookupError("no parts today")

            host = ui.native_host().parts(lambda: [*odd, Part("e", "", here)])
            ui.window().child(host)
            yield
            self.assertEqual(parts(host), "e= 0,0,1,1")
            yield
            self.assertEqual([error.method for error in told], ["parts"] * 4)
            self.assertIn("each with a name, a text and a Rect", told[0].message)
            self.assertIn("a str for the name", told[1].message)
            self.assertIn("each with a name, a text and a Rect", told[2].message)
            self.assertIn("numbers for the frame", told[3].message)
            told.clear()
            host.parts(raises)
            self.assertEqual(parts(host), "")
            yield
            self.assertEqual([error.method for error in told], ["set", "parts"])
            self.assertIsInstance(told[1].__cause__, LookupError)
            told.clear()
            wrong: Any = None
            host.parts(wrong)
            self.assertIn("takes a function, not None", told[0].message)

        run(interface, told.append)


if __name__ == "__main__":
    unittest.main()
