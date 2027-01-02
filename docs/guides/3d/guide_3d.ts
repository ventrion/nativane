// The program of the guide "Show 3D": a crystal that the graphics card draws, and nodes that
// turn and paint it. What draws it is in C, in a file for each platform.

import { run, type Ui } from "nativane";

import { Solid } from "./solid.ts";

const COLORS = new Map<string, [number, number, number]>([
  ["Amber", [1.0, 0.62, 0.16]],
  ["Sea", [0.13, 0.62, 0.8]],
  ["Rose", [0.9, 0.3, 0.45]],
]);

function build(ui: Ui): void {
  // snippet: angle
  const angle = ui.state(20);
  // The user has turned it, or it has turned by itself.
  const solid = new Solid("Crystal", (degrees) => angle.set(degrees));
  // end: angle

  // snippet: host
  const turns = ui.state(false);
  const color = ui.state("Amber");
  const host = ui.nativeHost()
    .id("solid")
    .minWidth(240)
    .minHeight(240)
    .grow(1)
    .content(solid.widget)
    .follow(angle, (degrees) => solid.show(degrees))
    .follow(color, (name) => solid.paint(...COLORS.get(name)!))
    .follow(turns, (on) => solid.turn(on));
  // end: host

  const controls = ui.column()
    .gap(12)
    .width(180)
    .child(
      ui.label()
        .id("degrees")
        .text(angle.map((degrees) => `Turned by ${degrees.toFixed(0)}°`)),
    )
    .child(
      ui.slider()
        .id("angle")
        .accessibleLabel("Angle")
        .maximum(360)
        .value(angle)
        .onChange((value) => angle.set(value)),
    )
    .child(
      ui.checkbox()
        .id("turns")
        .text("Turn by itself")
        .checked(turns)
        .onChange((on) => turns.set(on)),
    )
    .child(
      ui.select()
        .id("color")
        .accessibleLabel("Color")
        .options([...COLORS.keys()])
        .value(color)
        .onChange((chosen) => color.set(chosen)),
    );
  ui.window().id("main").title("A crystal").child(
    ui.row().padding(16).gap(16).align("stretch").child(host).child(controls),
  );
}

await run("dev.nativane.Guide3d", build);
