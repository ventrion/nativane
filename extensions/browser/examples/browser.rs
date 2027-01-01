//! A small browser: an address, a page, and what the user does there. "Notes" shows HTML of
//! the application instead, which sends what is typed in it.

// snippet: program
use nativane::{App, RunError};
use nativane_browser::browser;

const NOTES: &str = "<!DOCTYPE html><title>Notes</title>
    <p><label>Note <input id=note autofocus></label> <output id=length></output>
    <p><a href='https://example.org'>A link</a> leads out of here.
    <script>
        note.oninput = () => nativane.send(note.value);
        nativane.onmessage = (text) => {
            length.value = text;
            document.title = 'Notes: ' + text;
        };
        note.oninput();
    </script>";

fn main() -> Result<(), RunError> {
    App::new("dev.nativane.Browser").run(|ui| {
        // Without an address on the command line it begins with the notes.
        let address = ui.state(std::env::args().nth(1).unwrap_or_default());
        let typed = ui.state(address.get());
        let title = ui.state(String::new());
        let problem = ui.state(String::new());

        let page = browser(ui)
            .id("page")
            .accessible_label("Page")
            .address(address)
            .grow(1);
        if address.get().is_empty() {
            page.html(NOTES);
        }
        page.on_address(move |now| {
            address.set(now.clone());
            typed.set(now);
            problem.set(String::new());
        })
        .on_title(move |now| title.set(now))
        .on_error(move |why| problem.set(why))
        // It opens no window; here the page takes the place of the one before.
        .on_new_window(move |wanted| address.set(wanted))
        .on_message(move |note| {
            page.send(&format!("{} characters", note.chars().count()));
        });

        let go = ui
            .text_input()
            .id("address")
            .accessible_label("Address")
            .value(typed)
            .on_change(move |text| typed.set(text))
            .on_submit(move || {
                problem.set(String::new());
                match typed.get() == address.get() {
                    true => _ = page.reload(),
                    false => address.set(typed.get()),
                }
            })
            .grow(1);
        let button = |id: &str, text: &str| ui.button().id(id).text(text);
        let bar = ui
            .row()
            .gap(8)
            .child(button("back", "Back").on_click(move || _ = page.back()))
            .child(button("forward", "Forward").on_click(move || _ = page.forward()))
            .child(button("reload", "Reload").on_click(move || _ = page.reload()))
            .child(go)
            .child(button("notes", "Notes").on_click(move || {
                typed.set(String::new());
                address.set(String::new());
                page.html(NOTES);
            }));
        let status = ui.label().id("problem").text(problem);
        ui.window()
            .id("main")
            .title(title)
            .width(720)
            .height(520)
            .child(
                ui.column()
                    .padding(12)
                    .gap(8)
                    .child(bar)
                    .child(page)
                    .child(status),
            );
    })
}
// end: program
