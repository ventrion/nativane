// A small browser: an address, a page, and what the user does there. "Notes" shows HTML of the
// application instead, which sends what is typed in it.

import { run } from "nativane";

// snippet: program
import { browser } from "@nativane/browser";

const NOTES = `<!DOCTYPE html><title>Notes</title>
    <p><label>Note <input id=note autofocus></label> <output id=length></output>
    <p><a href='https://example.org'>A link</a> leads out of here.
    <script>
        note.oninput = () => nativane.send(note.value);
        nativane.onmessage = (text) => {
            length.value = text;
            document.title = 'Notes: ' + text;
        };
        note.oninput();
    </script>`;

await run("dev.nativane.Browser", (ui) => {
  // Without an address on the command line it begins with the notes.
  const first = process.argv[2] ?? "";
  const address = ui.state(first);
  const typed = ui.state(first);
  const title = ui.state("");
  const problem = ui.state("");

  const page = browser(ui).id("page").accessibleLabel("Page").address(address).grow(1);
  if (first === "") page.html(NOTES);
  page
    .onAddress((now) => {
      address.set(now);
      typed.set(now);
      problem.set("");
    })
    .onTitle((now) => title.set(now))
    .onError((why) => problem.set(why))
    // It opens no window; here the page takes the place of the one before.
    .onNewWindow((wanted) => address.set(wanted))
    .onMessage((note) => page.send(`${[...note].length} characters`));

  const enter = () => {
    problem.set("");
    if (typed.get() === address.get()) page.reload();
    else address.set(typed.get());
  };
  const showNotes = () => {
    typed.set("");
    address.set("");
    page.html(NOTES);
  };

  const button = (id: string, text: string) => ui.button().id(id).text(text);
  const bar = ui.row()
    .gap(8)
    .child(button("back", "Back").onClick(() => page.back()))
    .child(button("forward", "Forward").onClick(() => page.forward()))
    .child(button("reload", "Reload").onClick(() => page.reload()))
    .child(
      ui.textInput()
        .id("address")
        .accessibleLabel("Address")
        .value(typed)
        .onChange((now) => typed.set(now))
        .onSubmit(enter)
        .grow(1),
    )
    .child(button("notes", "Notes").onClick(showNotes));
  ui.window().id("main").title(title).width(720).height(520).child(
    ui.column()
      .padding(12)
      .gap(8)
      .child(bar)
      .child(page)
      .child(ui.label().id("problem").text(problem)),
  );
});
// end: program
