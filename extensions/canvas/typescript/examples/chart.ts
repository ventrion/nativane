// What was sold in each month, of which the user chooses one.

import { run } from "nativane";

// snippet: chart
import { canvas, type Pen } from "@nativane/canvas";

interface Month {
  readonly name: string;
  readonly sold: number;
}

const words = (month: Month): string => `${month.name}: ${month.sold}`;

function draw(pen: Pen, months: readonly Month[]): void {
  const wide = pen.width / months.length;
  for (const [at, month] of months.entries()) {
    const high = pen.glide(month.name, month.sold, 0.2);
    const bar = { x: at * wide, y: 90 - high, width: wide - 8, height: high };
    const isChosen = pen.part(month.name, words(month), bar);
    pen.fill(isChosen ? "accent" : "muted").roundRect(bar, 3);
    pen.fill("text").text(bar.x, 94, month.name);
  }
}

// end: chart

const chosenWords = (months: readonly Month[], chosen: string): string => {
  const month = months.find((one) => one.name === chosen);
  return month === undefined ? "" : words(month);
};

await run("dev.nativane.Chart", (ui) => {
  const sold: [string, number][] = [["Jan", 40], ["Feb", 65], ["Mar", 82], ["Apr", 54]];
  const months = ui.state(sold.map(([name, each]): Month => ({ name, sold: each })));
  const chosen = ui.state("Mar");

  // snippet: chart
  const chart = canvas(ui, months, draw)
    .id("sales")
    .value(chosen)
    .onChange((now) => chosen.set(now))
    .accessibleLabel("Sold in a month")
    .width(268)
    .height(112);
  // end: chart

  const halve = (): void => {
    months.update((all) => all.map((one) => ({ ...one, sold: one.sold / 2 })));
  };

  ui.window().id("main").title("Sales").child(
    ui.column()
      .padding(16)
      .gap(12)
      .child(chart)
      .child(ui.label().id("words").text(months.combine(chosen, chosenWords)))
      .child(ui.button().id("halve").text("Halve").primary(true).onClick(halve)),
  );
});
