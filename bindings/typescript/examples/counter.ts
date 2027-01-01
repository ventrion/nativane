// A counter.

import { run } from "nativane";

await run("dev.nativane.Counter", (ui) => {
  const count = ui.state(0);

  ui.window().id("main").title("Counter").width(280).child(
    ui.column()
      .padding(16)
      .gap(12)
      .align("stretch")
      .child(ui.label().id("count").text(count.map((n) => `Count: ${n}`)))
      .child(
        ui.row()
          .gap(8)
          .justify("end")
          .child(ui.button().id("reset").text("Reset").onClick(() => count.set(0)))
          .child(
            ui.button()
              .id("increment")
              .text("Increment")
              .onClick(() => count.update((n) => n + 1)),
          ),
      ),
  );
});
