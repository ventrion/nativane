//! How long a key takes that is typed into a TextArea, with 1,000 lines and with 1 MB in
//! it, a state that follows each edit and a Label that follows the state.
//! `scripts/measure/run.sh text` runs it with GTK4 in the container, and next to it a
//! plain `GtkTextView` with the same text. `text-web` runs it in headless Chromium, with
//! `text-web.js`.
//!
//! With GTK4 the times are those that the processor works for the UI thread until nothing
//! is left to do, with all turns and pictures, as in `table.rs`.

use nativane::{Align, App, RunError, Ui};

fn build(ui: Ui) {
    let notes = ui.state(String::new());
    let count = notes.map(|notes| format!("{} bytes", notes.len()));
    ui.window().title("Measure").width(800).height(600).child(
        ui.column()
            .align(Align::Stretch)
            .child(
                ui.text_area()
                    .accessible_label("Notes")
                    .grow(1)
                    .value(notes)
                    .on_change(move |text| notes.set(text)),
            )
            .child(ui.label().text(count)),
    );
}

#[cfg(all(target_os = "linux", feature = "gtk"))]
#[allow(clippy::unwrap_used)]
mod linux {
    use std::time::{Duration, Instant};

    use nativane::gtk::gtk4;
    use nativane::gtk::gtk4::glib;
    use nativane::gtk::gtk4::prelude::*;

    const RUNS: usize = 15;
    const LINE: &str = "A line of notes as somebody writes them, no longer than that\n";

    fn busy() -> Duration {
        let times = std::fs::read_to_string("/proc/thread-self/schedstat").unwrap();
        let nanoseconds = times.split_whitespace().next().unwrap().parse().unwrap();
        Duration::from_nanos(nanoseconds)
    }

    fn find(widget: &gtk4::Widget) -> Option<gtk4::TextView> {
        if let Some(view) = widget.downcast_ref() {
            return Some(gtk4::TextView::clone(view));
        }
        let children = std::iter::successors(widget.first_child(), WidgetExt::next_sibling);
        children.into_iter().find_map(|child| find(&child))
    }

    /// Until the thread has had nothing to do for a while.
    async fn settle() {
        loop {
            let (before, since) = (busy(), Instant::now());
            glib::timeout_future(Duration::from_millis(150)).await;
            if busy() - before < Duration::from_millis(3) || since.elapsed().as_secs() > 60 {
                return;
            }
        }
    }

    async fn measure(name: &str, view: &gtk4::TextView) {
        let buffer = view.buffer();
        for (what, lines) in [
            ("1,000 lines", 1_000),
            ("100 KB", 100_000 / LINE.len()),
            ("1 MB", 1_000_000 / LINE.len()),
            ("5 MB", 5_000_000 / LINE.len()),
        ] {
            buffer.set_text(&LINE.repeat(lines));
            buffer.place_cursor(&buffer.iter_at_line(lines as i32 / 2).unwrap());
            view.scroll_mark_onscreen(&buffer.get_insert());
            view.grab_focus();
            settle().await;
            let mut times = Vec::new();
            for _ in 0..RUNS {
                let start = busy();
                // What a key that types does.
                view.emit_by_name::<()>("insert-at-cursor", &[&"x"]);
                glib::timeout_future(Duration::from_millis(400)).await;
                times.push(busy() - start);
            }
            times.sort();
            println!(
                "{name:<12} {what:<12} {:>8.1} ms {:>8.1} ms",
                times[RUNS / 2].as_secs_f64() * 1e3,
                times[RUNS - 1].as_secs_f64() * 1e3,
            );
        }
        buffer.set_text("");
        settle().await;
    }

    pub fn drive() {
        glib::timeout_add_local(Duration::from_millis(50), || {
            let windows = gtk4::Window::list_toplevels().into_iter();
            let Some(window) = windows.into_iter().find(|window| window.is_mapped()) else {
                return glib::ControlFlow::Continue;
            };
            let settings = gtk4::Settings::default().unwrap();
            settings.set_gtk_enable_animations(false);
            settings.set_gtk_cursor_blink(false);
            glib::spawn_future_local(async move {
                println!("{:<25} {:>11} {:>11}", "a key in", "median", "longest");
                measure("TextArea", &find(&window).unwrap()).await;
                let plain = gtk4::TextView::new();
                plain.set_wrap_mode(gtk4::WrapMode::WordChar);
                let scrolled = gtk4::ScrolledWindow::new();
                scrolled.set_child(Some(&plain));
                let other = gtk4::Window::new();
                other.set_default_size(800, 600);
                other.set_child(Some(&scrolled));
                other.present();
                settle().await;
                measure("GtkTextView", &plain).await;
                std::process::exit(0);
            });
            glib::ControlFlow::Break
        });
    }
}

fn main() -> Result<(), RunError> {
    App::new("dev.nativane.MeasureText").run(|ui| {
        build(ui);
        #[cfg(all(target_os = "linux", feature = "gtk"))]
        linux::drive();
    })
}
