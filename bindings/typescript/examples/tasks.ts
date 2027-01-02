// A list of tasks: add one with Enter, tick it off, remove it, count the open ones, and show
// only those.

// snippet: tasks
import { run, type Row, type State, type Ui } from "nativane";

// Whether each task is done, by its number.
type Tasks = ReadonlyMap<number, boolean>;

// One row of the list. A function of its own, so that the handlers see this `number`. What
// removes the row takes its data out of the state too.
function taskRow(
  ui: Ui,
  number: number,
  title: string,
  tasks: State<Tasks>,
  isOpenOnly: State<boolean>,
): Row {
  const row = ui.row().id(`task-${number}`).gap(8).align("center");

  const tick = (isDone: boolean) => tasks.update((all) => new Map(all).set(number, isDone));

  const remove = () => {
    tasks.update((all) => new Map([...all].filter(([other]) => other !== number)));
    row.destroy();
  };

  return row
    .visible(isOpenOnly.combine(tasks, (openOnly, all) => !(openOnly && all.get(number))))
    .child(ui.checkbox().id(`done-${number}`).text(title).grow(1).onChange(tick))
    .child(ui.button().id(`remove-${number}`).text("Remove").onClick(remove));
}

await run("dev.nativane.Tasks", (ui) => {
  const made = ui.state(0);
  const tasks = ui.state<Tasks>(new Map());
  const draft = ui.state("");
  const isOpenOnly = ui.state(false);

  const list = ui.column().id("list").gap(4).align("stretch");
  const input = ui.textInput()
    .id("new")
    .accessibleLabel("New task")
    .placeholder("What is to do?")
    .grow(1)
    .value(draft)
    .onChange((text) => draft.set(text))
    .focus();

  // The same for Enter in the input and for the button.
  const add = () => {
    const title = draft.get().trim();
    if (title === "") return;
    const number = made.get() + 1;
    made.set(number);
    tasks.update((all) => new Map(all).set(number, false));
    list.child(taskRow(ui, number, title, tasks, isOpenOnly));
    draft.set("");
    input.focus();
  };

  input.onSubmit(add);

  const openCount = tasks.map((all) => [...all.values()].filter((isDone) => !isDone).length);

  ui.window().id("main").title("Tasks").width(360).child(
    ui.column()
      .padding(16)
      .gap(12)
      .align("stretch")
      .child(
        ui.row()
          .gap(8)
          .child(input)
          .child(
            ui.button()
              .id("add")
              .text("Add")
              .enabled(draft.map((text) => text.trim() !== ""))
              .onClick(add),
          ),
      )
      .child(list)
      .child(
        ui.row()
          .gap(8)
          .align("center")
          .child(ui.label().id("count").grow(1).text(openCount.map((count) => `${count} open`)))
          .child(
            ui.checkbox()
              .id("open-only")
              .text("Open only")
              .onChange((isChecked) => isOpenOnly.set(isChecked)),
          ),
      ),
  );
});
// end: tasks
