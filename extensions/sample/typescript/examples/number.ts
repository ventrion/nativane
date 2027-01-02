// A number that the application and its user change.

// snippet: program
import { run } from "nativane";
import { stepper } from "@nativane/sample";

await run("dev.nativane.Sample", (ui) => {
  const amount = ui.state(3);
  const number = stepper(ui)
    .id("number")
    .accessibleLabel("Number")
    .amount(amount)
    .onChange((now) => amount.set(now));
  const text = amount.map((now) => `The number is ${now}`);

  ui.window().id("main").title("Sample").width(280).child(
    ui.column()
      .padding(16)
      .gap(12)
      .child(number)
      .child(ui.label().id("shown").text(text))
      .child(ui.button().id("ten").text("Ten").onClick(() => amount.set(10)))
      .child(ui.button().id("reset").text("Reset").onClick(() => number.reset())),
  );
});
// end: program
