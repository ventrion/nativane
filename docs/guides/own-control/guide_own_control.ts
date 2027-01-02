// The program of the guide "A control of your own": a rating with stars that the
// application draws itself. The control is in C, in a file for each platform.

import { run, type Part, type Ui } from "nativane";

import { Stars } from "./stars.ts";

/** What a number of stars is called. */
function inWords(stars: number): string {
  if (stars === 0) return "No stars";
  return stars === 1 ? "1 star" : `${stars} stars`;
}

function build(ui: Ui): void {
  // snippet: rating
  const rating = ui.state(3);
  // The control has changed by itself when it calls this.
  const stars = new Stars("Rating", (value) => rating.set(value));
  // end: rating

  // snippet: host
  const isLocked = ui.state(false);
  const host = ui.nativeHost()
    .id("stars")
    .enabled(isLocked.map((isLocked) => !isLocked))
    .content(stars.widget)
    // Every change gets to the control through these, wherever it comes from.
    .follow(rating, (value) => stars.show(value))
    .follow(isLocked, (isLocked) => stars.enable(!isLocked));
  // end: host

  // snippet: agent
  // What the user can do with the mouse and the keys, an agent does with these.
  const choose = (value: string) => {
    if (/^[0-5]$/.test(value)) rating.set(Number(value));
  };

  const star = (value: number): Part => ({
    name: String(value),
    text: inWords(value),
    frame: { x: (value - 1) * 28, y: 0, width: 24, height: 24 },
  });

  host.kindName("Rating")
    .value(rating.map(String))
    .onSetValue(choose)
    .parts(() => [1, 2, 3, 4, 5].map(star))
    .onClickPart(choose);
  // end: agent

  const lock = ui.checkbox()
    .id("locked")
    .text("Keep this rating")
    .checked(isLocked)
    .onChange((on) => isLocked.set(on));
  const clear = ui.button().id("clear").text("Clear").onClick(() => rating.set(0));
  const words = ui.label().id("rating").text(rating.map(inWords));
  ui.window().id("main").title("Rate a film").width(320).child(
    ui.column()
      .padding(16)
      .gap(12)
      .child(ui.label().text("Metropolis (1927)"))
      .child(ui.row().gap(12).align("center").child(host).child(words))
      .child(lock)
      .child(clear),
  );
}

await run("dev.nativane.GuideOwnControl", build);
