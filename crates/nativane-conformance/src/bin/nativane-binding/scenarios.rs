//! Signals, child operations and windows.

use nativane::{Align, Button, Ui, Window};
use nativane_conformance::Log;

/// A button with its id as text. It writes its click to the log and then does
/// `action`.
pub(crate) fn button(ui: Ui, log: Log, id: &'static str, action: impl Fn() + 'static) -> Button {
    ui.button().id(id).text(id).on_click(move || {
        log.event(id, "click");
        action();
    })
}

/// A state, `map`, `combine`, `update`, `set` and `get`, bound properties of
/// each type of value, and text inputs that go through a state.
pub(crate) fn signals(ui: Ui) {
    let log = Log::new(ui);
    let count = ui.state(0);
    let name = ui.state(String::from("Ada"));
    let code = ui.state(String::from("AB"));
    let is_on = ui.state(false);

    let counted = count.map(|n| format!("{n} clicks"));
    let summary = name.combine(&count, |name, n| format!("{name}: {n}"));
    // Its text follows the signal, until the button `fix` sets one.
    let shown = ui.label().id("counted").text(&counted);
    // An f64, insets, a length and an enum that follow.
    let bound = ui
        .column()
        .id("bound")
        .gap(count.map(|&n| f64::from(n)))
        .padding(count.map(|&n| f64::from(n)))
        .width(count.map(|&n| 200 + n))
        .align(is_on.map(|&on| if on { Align::Center } else { Align::Start }));

    // The handler of this one takes what was entered over into the state.
    let by_name = ui
        .text_input()
        .id("name")
        .value(name)
        .on_change(move |text| {
            log.event_with("name", "change", &text);
            name.set(text);
        });
    // And the handler of this one corrects it.
    let by_code = ui
        .text_input()
        .id("code")
        .value(code)
        .on_change(move |text| {
            log.event_with("code", "change", &text);
            code.set(text.to_uppercase());
        });
    let on = ui
        .checkbox()
        .id("on")
        .text("On")
        .checked(is_on)
        .on_change(move |value| {
            log.event_with("on", "change", value);
            is_on.set(value);
        });

    let more = button(ui, log, "more", move || count.update(|n| *n += 1));
    let reset = button(ui, log, "reset", move || count.set(0));
    // A value ends the binding.
    let fix = button(ui, log, "fix", move || {
        shown.text("fixed");
    });
    let copy = ui.label().id("copy");
    let take = button(ui, log, "take", move || {
        copy.text(name.get());
    });

    ui.window().id("main").child(
        ui.column()
            .child(shown)
            .child(ui.label().id("summary").text(summary))
            .child(bound)
            .child(by_name)
            .child(by_code)
            .child(on)
            // A bool that follows.
            .child(ui.label().id("hint").text("On").visible(is_on))
            .child(
                ui.button()
                    .id("off")
                    .text("Off")
                    .enabled(is_on.map(|on| !on)),
            )
            .children([more, reset, fix, take])
            .child(copy)
            .child(log.label()),
    );
}

/// `child`, `children`, `insert`, `clear`, `detach`, `destroy`, moving, and a
/// node that is destroyed in its own handler. Each button does one of them.
pub(crate) fn children(ui: Ui) {
    let log = Log::new(ui);
    let item = |id: &'static str| ui.label().id(id).text(id);
    let [a, b, c, d, e] = ["a", "b", "c", "d", "e"].map(item);
    let list = ui.column().id("list").children([a, b]).child(c);
    let other = ui.row().id("other").children([e]);
    let buttons = [
        button(ui, log, "insert", move || {
            list.insert(1, d);
        }),
        // To another parent, and to the end of the same one.
        button(ui, log, "move", move || {
            other.child(a);
        }),
        button(ui, log, "last", move || {
            list.child(d);
        }),
        // What is taken out keeps its state, and can be a child again.
        button(ui, log, "detach", move || c.detach()),
        button(ui, log, "attach", move || {
            other.insert(0, c);
        }),
        button(ui, log, "destroy", move || b.destroy()),
        button(ui, log, "clear", move || {
            list.clear();
        }),
    ];
    let own = ui.button().id("own").text("own");
    own.on_click(move || {
        log.event("own", "click");
        own.destroy();
    });
    ui.window().id("main").child(
        ui.column()
            .child(list)
            .child(other)
            .children(buttons)
            .child(own)
            .child(log.label()),
    );
}

/// A second window that is made later, `close`, `close_requested`, `closed` and
/// `focus`.
pub(crate) fn windows(ui: Ui) {
    let log = Log::new(ui);
    let second = ui.state(None::<Window>);
    let open = button(ui, log, "open", move || {
        let window = ui.window().id("second").title("Second");
        // With the handler it stays when the user asks to close it.
        window
            .on_close_requested(move || log.event("second", "close_requested"))
            .on_closed(move || log.event("second", "closed"))
            .child(ui.label().id("inside").text("Inside"));
        second.set(Some(window));
    });
    let shut = button(ui, log, "shut", move || {
        if let Some(window) = second.get() {
            window.close();
        }
    });
    let input = ui.text_input().id("input").accessible_label("Input");
    let focus = button(ui, log, "focus", move || {
        input.focus();
    });
    let main = ui.window().id("main").title("Main");
    // Closing the last window ends the application, without asking.
    let end = button(ui, log, "end", move || main.close());
    main.on_close_requested(move || log.event("main", "close_requested"))
        .child(
            ui.column()
                .children([open, shut, focus, end])
                .child(input)
                .child(log.label()),
        );
}

/// A ScrollView with more in it than it shows, and `scroll_into_view`.
pub(crate) fn scrolling(ui: Ui) {
    let log = Log::new(ui);
    let lines: Vec<_> = (0..20)
        .map(|index| ui.label().id(format!("line{index}")).height(50))
        .collect();
    let (first, last) = (lines[0], lines[19]);
    let end = button(ui, log, "end", move || {
        last.scroll_into_view();
    });
    let start = button(ui, log, "start", move || {
        first.scroll_into_view();
    });
    let view = ui.scroll_view().id("view").height(100);
    view.child(ui.column().children(lines));
    ui.window().id("main").child(
        ui.column()
            .children([end, start])
            .child(view)
            .child(log.label()),
    );
}

/// A Label with a context menu, which is replaced and taken away.
pub(crate) fn context_menu(ui: Ui) {
    let log = Log::new(ui);
    let menu = move |id: &'static str| {
        let item = ui.menu_item().id(id).text(id);
        ui.menu()
            .child(item.on_click(move || log.event(id, "click")))
    };
    let label = ui
        .label()
        .id("label")
        .text("Label")
        .context_menu(menu("old"));
    let replace = button(ui, log, "replace", move || {
        label.context_menu(menu("new"));
    });
    let remove = button(ui, log, "remove", move || {
        label.remove_context_menu();
    });
    ui.window().id("main").child(
        ui.column()
            .child(label)
            .children([replace, remove])
            .child(log.label()),
    );
}

/// `quit`, which ends the application although a second window is there that
/// stays when the user asks to close it. The handler hands over work before that,
/// as in `post`, which would end the program with a failure and must not run.
pub(crate) fn quit(ui: Ui) {
    let log = Log::new(ui);
    let open = button(ui, log, "open", move || {
        ui.window()
            .id("second")
            .title("Second")
            .on_close_requested(move || log.event("second", "close_requested"));
    });
    let late = ui.sender(|()| std::process::exit(3));
    let quit = button(ui, log, "quit", move || {
        // Fails only if the application has ended.
        let _ = late.send(());
        ui.quit();
    });
    ui.window()
        .id("main")
        .title("Main")
        .child(ui.column().children([open, quit]).child(log.label()));
}

/// `copy` puts the text of the field `text` on the clipboard, and `paste` reads the text
/// there and adds it to the state `found` as `[<text>]`, which the Label `found` shows.
/// The Checkbox `both` has the handler of `copy` ask for the text as well, after copying it.
pub(crate) fn clipboard(ui: Ui) {
    let log = Log::new(ui);
    let text = ui.state(String::new());
    let is_both = ui.state(false);
    let found = ui.state(String::new());
    let paste = move || {
        ui.paste_text(move |text| found.update(|found| *found += &format!("[{text}]")));
    };
    let input = ui.text_area().id("text").accessible_label("Text");
    let input = input.value(text).on_change(move |value| {
        text.set(value);
        log.event("text", "change");
    });
    let both = ui.checkbox().id("both").text("Both").checked(is_both);
    let both = both.on_change(move |checked| {
        is_both.set(checked);
        log.event("both", "change");
    });
    let copy = button(ui, log, "copy", move || {
        ui.copy_text(text.get());
        if is_both.get() {
            paste();
        }
    });
    ui.window().id("main").title("Main").child(
        ui.column()
            .child(input)
            .child(both)
            .children([copy, button(ui, log, "paste", paste)])
            .child(ui.label().id("found").text(found))
            .child(log.label()),
    );
}

/// A Table of records: `(name, size)`, with the name as the key, and the texts
/// name and `<size> kB`. A click on a header sorts, the buttons `change` (b gets
/// the size 5), `add` (d of size 0) and `remove` (a) change the records, and a
/// Label counts them. What the user selects goes into a state that the Table is
/// bound to.
pub(crate) fn records(ui: Ui) {
    let log = Log::new(ui);
    let files = ui.records(
        [("b", 2), ("a", 3), ("c", 1)].map(|(name, size)| (name.to_owned(), size)),
        |file: &(String, i32)| file.0.clone(),
    );
    let chosen = ui.state(Vec::new());
    let table = ui
        .table()
        .id("files")
        .accessible_label("Files")
        .multiple(true)
        .height(200)
        .width(300)
        .child(
            ui.table_column()
                .id("name")
                .text("Name")
                .grow(1)
                .on_click(move || {
                    log.event("name", "click");
                    files.sort_by(|a, b| a.0.cmp(&b.0));
                }),
        )
        .child(
            ui.table_column()
                .id("size")
                .text("Size")
                .width(90)
                .on_click(move || {
                    log.event("size", "click");
                    files.sort_by(|a, b| a.1.cmp(&b.1));
                }),
        )
        .records(files, |file| [file.0.clone(), format!("{} kB", file.1)])
        .selection(chosen)
        .on_change(move |keys| {
            log.event_with("files", "change", keys.join(" "));
            chosen.set(keys);
        })
        .on_submit(move || log.event("files", "submit"));
    let change = button(ui, log, "change", move || {
        files.update("b", |file| file.1 = 5);
    });
    let add = button(ui, log, "add", move || files.put(("d".to_owned(), 0)));
    let remove = button(ui, log, "remove", move || {
        files.remove("a");
    });
    let count = files.map(|files| format!("{} files", files.len()));
    ui.window().child(
        ui.column()
            .child(table)
            .child(ui.label().id("count").text(count))
            .children([change, add, remove])
            .child(log.label()),
    );
}

/// A List of files, each of which is a name and a size: `b` of 2, `a` of 3 and `c`
/// of 1. The row of each has a Label `name-<name>`, a Label `size-<name>` with the
/// size as `2 kB`, and a Button `double-<name>` that doubles the size. Buttons
/// `sort` (by the name), `add` (d of size 0) and `remove` (a) change the records,
/// and a Label counts them.
pub(crate) fn list(ui: Ui) {
    let log = Log::new(ui);
    let files = ui.records(
        [("b", 2), ("a", 3), ("c", 1)].map(|(name, size)| (name.to_owned(), size)),
        |file: &(String, i32)| file.0.clone(),
    );
    let list = ui
        .list()
        .id("files")
        .accessible_label("Files")
        .row_height(30)
        .height(200)
        .width(300)
        .records(files, move |file| {
            let name = file.get().0;
            let double = format!("double-{name}");
            ui.row()
                .child(
                    ui.label()
                        .id(format!("name-{name}"))
                        .text(file.map(|file| file.0.clone())),
                )
                .child(
                    ui.label()
                        .id(format!("size-{name}"))
                        .text(file.map(|file| format!("{} kB", file.1))),
                )
                .child(
                    ui.button()
                        .id(double.clone())
                        .text("Double")
                        .on_click(move || {
                            log.event(&double, "click");
                            files.update(&file.get().0, |file| file.1 *= 2);
                        }),
                )
        });
    let sort = button(ui, log, "sort", move || files.sort_by(|a, b| a.0.cmp(&b.0)));
    let add = button(ui, log, "add", move || files.put(("d".to_owned(), 0)));
    let remove = button(ui, log, "remove", move || {
        files.remove("a");
    });
    let count = files.map(|files| format!("{} files", files.len()));
    ui.window().child(
        ui.column()
            .child(list)
            .child(ui.label().id("count").text(count))
            .children([sort, add, remove])
            .child(log.label()),
    );
}
