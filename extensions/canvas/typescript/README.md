# @nativane/canvas

A canvas shows what a function of your application draws, in an application with [Nativane](https://nativane.dev): a chart, a rating or a diagram. It draws with GTK4 on Linux, Direct2D on Windows and Core Graphics on macOS, sharp at every scale, with the fonts and the colours of the platform. The user chooses its parts with the mouse, the keyboard or a screen reader.

**This is an alpha.** The API still changes, and a new version may break an application: name the exact version that you use.

```sh
npm install --save-exact nativane @nativane/canvas
```

What was sold in each month, of which the user chooses one:

```ts
// What was sold in each month, of which the user chooses one.

import { run } from "nativane";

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

const chosenWords = (months: readonly Month[], chosen: string): string => {
  const month = months.find((one) => one.name === chosen);
  return month === undefined ? "" : words(month);
};

await run("dev.nativane.Chart", (ui) => {
  const sold: [string, number][] = [["Jan", 40], ["Feb", 65], ["Mar", 82], ["Apr", 54]];
  const months = ui.state(sold.map(([name, each]): Month => ({ name, sold: each })));
  const chosen = ui.state("Mar");

  const chart = canvas(ui, months, draw)
    .id("sales")
    .value(chosen)
    .onChange((now) => chosen.set(now))
    .accessibleLabel("Sold in a month")
    .width(268)
    .height(112);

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
```

[The canvas](https://nativane.dev/docs/canvas/) has the whole guide.

Licence: Apache-2.0. Source, documents and issues: [github.com/ventrion/nativane](https://github.com/ventrion/nativane).
