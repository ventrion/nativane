"""The program of the guide "A control of your own": a rating with stars that the
application draws itself. The control is in a file for each platform."""

import sys
from functools import partial

from nativane import Align, App, Ui

# snippet: platforms
if sys.platform == "win32":
    from stars_win32 import Stars
elif sys.platform == "darwin":
    from stars_appkit import Stars
else:
    from stars_gtk import Stars
# end: platforms


def in_words(stars: int) -> str:
    """What a number of stars is called."""
    if stars == 0:
        return "No stars"
    return "1 star" if stars == 1 else f"{stars} stars"


def build(ui: Ui) -> None:
    # snippet: rating
    rating = ui.state(3)
    # The control has changed by itself when it calls this.
    stars = Stars("Rating", rating.set)
    # end: rating

    # snippet: menu
    # What the user can do with the mouse and the keys, an agent does with these.
    menu = ui.menu()
    for value in range(6):
        menu.child(
            ui.menu_item()
            .id(f"rate-{value}")
            .text(in_words(value))
            .on_click(partial(rating.set, value))
        )
    # end: menu

    # snippet: host
    is_locked = ui.state(False)
    host = (
        ui.native_host()
        .id("stars")
        .enabled(is_locked.map(lambda is_locked: not is_locked))
        .context_menu(menu)
        .content(stars.widget)
        # Every change gets to the control through these, wherever it comes from.
        .follow(rating, stars.show)
        .follow(is_locked, lambda is_locked: stars.enable(not is_locked))
    )
    # end: host

    lock = (
        ui.checkbox()
        .id("locked")
        .text("Keep this rating")
        .checked(is_locked)
        .on_change(is_locked.set)
    )
    clear = ui.button().id("clear").text("Clear").on_click(lambda: rating.set(0))
    words = ui.label().id("rating").text(rating.map(in_words))
    ui.window().id("main").title("Rate a film").width(320).child(
        ui.column()
        .padding(16)
        .gap(12)
        .child(ui.label().text("Metropolis (1927)"))
        .child(ui.row().gap(12).align(Align.CENTER).child(host).child(words))
        .child(lock)
        .child(clear)
    )


if __name__ == "__main__":
    App("dev.nativane.GuideOwnControl").run(build)
