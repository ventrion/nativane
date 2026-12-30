"""The program of the guide "Show 3D": a crystal that the graphics card draws, and nodes
that turn and paint it. What draws it is in a file for each platform."""

import sys

from nativane import Align, App, Ui

# snippet: platforms
if sys.platform in ("win32", "darwin"):
    from solid_library import Solid
else:
    from solid_gtk import Solid
# end: platforms

COLORS = {
    "Amber": (1.0, 0.62, 0.16),
    "Sea": (0.13, 0.62, 0.8),
    "Rose": (0.9, 0.3, 0.45),
}


def build(ui: Ui) -> None:
    # snippet: angle
    angle = ui.state(20.0)
    # The user has turned it, or it has turned by itself.
    solid = Solid("Crystal", angle.set)
    # end: angle

    # snippet: host
    turns = ui.state(False)
    color = ui.state("Amber")
    host = (
        ui.native_host()
        .id("solid")
        .min_width(240)
        .min_height(240)
        .grow(1)
        .content(solid.widget)
        .follow(angle, solid.show)
        .follow(color, lambda name: solid.paint(*COLORS[name]))
        .follow(turns, solid.turn)
    )
    # end: host

    controls = (
        ui.column()
        .gap(12)
        .width(180)
        .child(
            ui.label()
            .id("degrees")
            .text(angle.map(lambda degrees: f"Turned by {degrees:.0f}°"))
        )
        .child(
            ui.slider()
            .id("angle")
            .accessible_label("Angle")
            .maximum(360)
            .value(angle)
            .on_change(angle.set)
        )
        .child(
            ui.checkbox()
            .id("turns")
            .text("Turn by itself")
            .checked(turns)
            .on_change(turns.set)
        )
        .child(
            ui.select()
            .id("color")
            .accessible_label("Color")
            .options(list(COLORS))
            .value(color)
            .on_change(color.set)
        )
    )
    ui.window().id("main").title("A crystal").child(
        ui.row().padding(16).gap(16).align(Align.STRETCH).child(host).child(controls)
    )


if __name__ == "__main__":
    App("dev.nativane.Guide3d").run(build)
