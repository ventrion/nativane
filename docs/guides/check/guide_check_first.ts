// The first try of the program of the guide "Check an application". It splits a bill, and has
// two faults on purpose, which the guide finds.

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
  // A fault: every handler has to call this, and that of the tip does not.
  const share = ui.state("");

  const split = () => {
    const each = (number(amount.get()) * (hasTip.get() ? 1.1 : 1)) / number(people.get());
    share.set(`Each pays ${each.toFixed(2)}`);
  };

  split();
  // end: share

  const setPeople = (chosen: string) => {
    people.set(chosen);
    split();
  };

  // snippet: amount
  const setAmount = (text: string) => {
    amount.set(text);
    split();
  };

  // A fault: the label beside the field does not name it.
  const amountField = ui.textInput().id("amount").grow(1).value(amount).onChange(setAmount);
  // end: amount
  const peopleField = ui.select()
    .id("people")
    .accessibleLabel("People")
    .options(["1", "2", "3", "4"])
    .value(people)
    .onChange(setPeople);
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
