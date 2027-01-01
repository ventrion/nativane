"""The program of the guide "A control of your own": a rating with stars that the
application draws itself. The control is in a file for each platform."""

import sys

from nativane import Align, App, Part, Rect, Ui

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

    # snippet: host
    is_locked = ui.state(False)
    host = (
        ui.native_host()
        .id("stars")
        .enabled(is_locked.map(lambda is_locked: not is_locked))
        .content(stars.widget)
        # Every change gets to the control through these, wherever it comes from.
        .follow(rating, stars.show)
        .follow(is_locked, lambda is_locked: stars.enable(not is_locked))
    )
    # end: host

    # snippet: agent
    # What the user can do with the mouse and the keys, an agent does with these.
    def choose(value: str) -> None:
        if value in ("0", "1", "2", "3", "4", "5"):
            rating.set(int(value))

    def star(value: int) -> Part:
        return Part(str(value), in_words(value), Rect((value - 1) * 28, 0, 24, 24))

    (
        host.kind_name("Rating")
        .value(rating.map(str))
        .on_set_value(choose)
        .parts(lambda: [star(value) for value in range(1, 6)])
        .on_click_part(choose)
    )
    # end: agent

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
