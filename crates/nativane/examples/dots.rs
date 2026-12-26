//! A widget of the platform inside the interface: a field with dots that the
//! application draws itself. A click adds one, and so does the space bar while
//! the field has the focus.

use nativane::{Align, App, RunError, Ui};

fn main() -> Result<(), RunError> {
    App::new("dev.nativane.Dots").run(build)
}

fn build(ui: &Ui) {
    let dots = ui.state(3);
    let has_help = ui.state(false);
    let ask = has_help.clone();

    let host = ui
        .native_host()
        .id("field")
        .accessible_label("Dots")
        .grow(1)
        .min_width(200)
        .min_height(120);
    let redraw = field::put_into(&host, &dots);
    let clear = {
        let dots = dots.clone();
        move || {
            dots.set(0);
            redraw();
        }
    };

    ui.window()
        .id("main")
        .title("Dots")
        .width(360)
        .height(300)
        .child(
            ui.column()
                .padding(16)
                .gap(12)
                .align(Align::Stretch)
                .child(
                    ui.checkbox()
                        .id("show-help")
                        .text("Show help")
                        .on_change(move |on| ask.set(on)),
                )
                .child(
                    ui.label()
                        .id("help")
                        .text("Click into the field, or press the space bar in it.")
                        .visible(&has_help),
                )
                .child(host)
                .child(
                    ui.row()
                        .gap(12)
                        .align(Align::Center)
                        .child(ui.button().id("clear").text("Clear").on_click(clear))
                        .child(
                            ui.label()
                                .id("count")
                                .text(dots.map(|dots| format!("Dots: {dots}"))),
                        ),
                ),
        );
}

/// With GTK: a drawing area.
#[cfg(all(target_os = "linux", feature = "gtk"))]
mod field {
    use nativane::gtk::HostContent;
    use nativane::gtk::gtk4::prelude::*;
    use nativane::gtk::gtk4::{DrawingArea, EventControllerKey, GestureClick, gdk, glib};
    use nativane::{NativeHost, State};

    /// Puts the field into the host. Call what it returns after a change of
    /// the number.
    pub fn put_into(host: &NativeHost, dots: &State<u32>) -> impl Fn() + 'static {
        let area = DrawingArea::new();
        area.set_focusable(true);
        let count = dots.clone();
        area.set_draw_func(move |area, context, width, height| {
            let color = area.color();
            let [red, green, blue] = [color.red(), color.green(), color.blue()].map(f64::from);
            context.set_source_rgb(red, green, blue);
            context.rectangle(1.0, 1.0, f64::from(width - 2), f64::from(height - 2));
            context.set_line_width(if area.has_focus() { 2.0 } else { 0.5 });
            // Fails only if the surface is broken, and then nothing helps.
            let _ = context.stroke();
            let columns = (width / 20 - 1).max(1) as u32;
            for dot in 0..count.get() {
                let (x, y) = (dot % columns, dot / columns);
                let (x, y) = (f64::from(20 * x + 20), f64::from(20 * y + 20));
                context.arc(x, y, 6.0, 0.0, std::f64::consts::TAU);
                let _ = context.fill();
            }
        });
        area.connect_has_focus_notify(|area| area.queue_draw());

        let click = GestureClick::new();
        let count = dots.clone();
        click.connect_pressed(move |click, _, _, _| {
            count.update(|dots| *dots += 1);
            if let Some(area) = click.widget() {
                area.grab_focus();
                area.queue_draw();
            }
        });
        area.add_controller(click);
        let keys = EventControllerKey::new();
        let count = dots.clone();
        keys.connect_key_pressed(move |keys, key, _, _| {
            if key != gdk::Key::space {
                return glib::Propagation::Proceed;
            }
            count.update(|dots| *dots += 1);
            if let Some(area) = keys.widget() {
                area.queue_draw();
            }
            glib::Propagation::Stop
        });
        area.add_controller(keys);

        host.content(&area);
        // The host has the only strong reference.
        let area = area.downgrade();
        move || {
            if let Some(area) = area.upgrade() {
                area.queue_draw();
            }
        }
    }
}

/// In a browser: a custom element.
#[cfg(all(target_arch = "wasm32", feature = "web"))]
mod field {
    use nativane::web::HostContent;
    use nativane::web::web_sys::Element;
    use nativane::{NativeHost, State};
    use wasm_bindgen::prelude::*;

    #[wasm_bindgen(module = "/examples/dots.js")]
    extern "C" {
        /// Makes the element. It calls `add` for each dot of the user.
        #[wasm_bindgen(js_name = makeField)]
        fn make_field(add: JsValue) -> Element;
    }

    /// Puts the field into the host. Call what it returns after a change of
    /// the number.
    pub fn put_into(host: &NativeHost, dots: &State<u32>) -> impl Fn() + 'static {
        let count = dots.clone();
        // Freed with the element, by the garbage collector.
        let add = Closure::<dyn Fn() -> u32>::new(move || {
            count.update(|dots| *dots += 1);
            count.get()
        });
        let element = make_field(add.into_js_value());
        let count = dots.clone();
        let redraw = {
            let element = element.clone();
            move || {
                // Fails only for a name that is none.
                let _ = element.set_attribute("dots", &count.get().to_string());
            }
        };
        redraw();
        host.content(&element);
        redraw
    }
}

/// Without a screen there is nothing to draw on.
#[cfg(not(any(
    all(target_os = "linux", feature = "gtk"),
    all(target_arch = "wasm32", feature = "web")
)))]
mod field {
    use nativane::{NativeHost, State};

    pub fn put_into(_: &NativeHost, _: &State<u32>) -> impl Fn() + 'static {
        || {}
    }
}
