// A rating with stars.

import { run } from "nativane";
import { canvas, type Pen } from "@nativane/canvas";

function corner(star: number, n: number): [x: number, y: number] {
  const angle = (n * 36 - 90) * Math.PI / 180;
  const radius = n % 2 ? 4.8 : 10.5;
  const x = 28 * star + 12 + radius * Math.cos(angle);
  return [x, 12.6 + radius * Math.sin(angle)];
}

const inWords = (stars: number): string => stars === 1 ? "1 star" : `${stars} stars`;

function draw(pen: Pen, rating: number): void {
  const filled = pen.glide("filled", rating, 0.2);
  for (let star = 0; star < 5; star += 1) {
    const frame = { x: 28 * star, y: 0, width: 28, height: 26 };
    pen.part(String(star + 1), inWords(star + 1), frame);
    const points = Array.from({ length: 10 }, (_, n) => corner(star, n));
    const full = Math.min(Math.max(filled - star, 0), 1);
    pen.fill("accent", full).polygon(points);
    pen.stroke("accent", 1.5).polygon(points);
  }
}

await run("dev.nativane.Stars", (ui) => {
  const rating = ui.state(3);
  const isOpen = ui.state(true);
  const stars = canvas(ui, rating, draw)
    .id("rating")
    .value(rating.map(String))
    .onChange((key) => rating.set(Number(key)))
    .accessibleLabel("Rating")
    .enabled(isOpen)
    .width(140)
    .height(26);

  ui.window().id("main").title("Stars").width(240).child(
    ui.column()
      .padding(16)
      .gap(12)
      .child(stars)
      .child(ui.label().id("words").text(rating.map(inWords)))
      .child(ui.button().id("none").text("None").onClick(() => rating.set(0)))
      .child(
        ui.checkbox()
          .id("open")
          .text("Open")
          .checked(isOpen)
          .onChange((now) => isOpen.set(now)),
      ),
  );
});
