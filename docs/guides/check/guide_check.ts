// The program of the guide "Check an application": it splits a bill. This is how it is after
// the guide has repaired guide_check_first.

import { run, type Ui } from "nativane";

/** 0 for a text that is not a number. */
function number(text: string): number {
  return Number(text) || 0;
}

function build(ui: Ui): void {
  const amount = ui.state("40");
  const people = ui.state("2");
  const hasTip = ui.state(false);

  // snippet: share
  // The line follows all three, so no handler has to think of it.
  const share = amount
    .combine(people, (amount, people) => number(amount) / number(people))
    .combine(hasTip, (share, hasTip) => `Each pays ${(share * (hasTip ? 1.1 : 1)).toFixed(2)}`);
  // end: share

  // snippet: amount
  const amountField = ui.textInput()
    .id("amount")
    .accessibleLabel("Amount")
    .grow(1)
    .value(amount)
    .onChange((text) => amount.set(text));
  // end: amount
  const peopleField = ui.select()
    .id("people")
    .accessibleLabel("People")
    .options(["1", "2", "3", "4"])
    .value(people)
    .onChange((chosen) => people.set(chosen));
  const tip = ui.checkbox()
    .id("tip")
    .text("Add 10% tip")
    .checked(hasTip)
    .onChange((isChecked) => hasTip.set(isChecked));

  ui.window().id("main").title("Split the bill").width(360).child(
    ui.column()
      .padding(16)
      .gap(12)
      .align("stretch")
      .child(ui.row().gap(8).align("center").child(ui.label().text("Amount")).child(amountField))
      .child(ui.row().gap(8).align("center").child(ui.label().text("People")).child(peopleField))
      .child(tip)
      .child(ui.label().id("share").text(share)),
  );
}

await run("dev.nativane.GuideCheck", build);
