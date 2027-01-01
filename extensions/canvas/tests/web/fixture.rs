//! What the browser tests of the canvas show, `canvas.spec.js` of `nativane-web`: the page
//! names a scenario in `window.SCENARIO`.

#[cfg(not(target_arch = "wasm32"))]
fn main() {}

#[cfg(target_arch = "wasm32")]
fn main() -> Result<(), nativane::RunError> {
    page::run()
}

#[cfg(target_arch = "wasm32")]
mod page {
    use nativane::{App, RunError, State, Ui};
    use nativane_canvas::{Canvas, Color, Pen, Rect, canvas};

    const BLUE: Color = Color::Own(0x0000ff, 0x0000ff);
    const RED: Color = Color::Own(0xff0000, 0xff0000);
    const GREEN: Color = Color::Own(0x00ff00, 0x00ff00);

    /// Each shape and role at a place of its own.
    fn shapes(pen: &mut Pen, _: &()) {
        pen.fill(RED).rect(Rect::new(10.0, 10.0, 40.0, 30.0));
        pen.stroke(RED, 4.0).rect(Rect::new(70.0, 10.0, 40.0, 30.0));
        pen.fill(RED)
            .round_rect(Rect::new(130.0, 10.0, 40.0, 30.0), 10.0);
        pen.fill(RED).circle(30.0, 80.0, 20.0);
        pen.stroke(RED, 4.0).circle(90.0, 80.0, 20.0);
        pen.stroke(RED, 6.0)
            .polyline(&[(130.0, 60.0), (170.0, 60.0), (170.0, 100.0)]);
        pen.fill(RED)
            .polygon(&[(10.0, 120.0), (50.0, 120.0), (10.0, 160.0)]);
        pen.stroke(RED, 4.0)
            .polygon(&[(70.0, 120.0), (110.0, 120.0), (70.0, 160.0)]);
        // Nothing of these, as something is less than nothing or a line has no width. They
        // are where nothing else is drawn, which would cover them.
        pen.fill(RED).rect(Rect::new(194.0, 5.0, -14.0, 10.0));
        pen.fill(RED).rect(Rect::new(180.0, 30.0, 14.0, -10.0));
        pen.stroke(RED, 4.0)
            .rect(Rect::new(194.0, 35.0, -14.0, 10.0));
        pen.stroke(RED, 0.0)
            .rect(Rect::new(180.0, 50.0, 14.0, 10.0));
        pen.fill(RED)
            .round_rect(Rect::new(180.0, 65.0, 14.0, 10.0), -1.0);
        pen.stroke(RED, 4.0)
            .round_rect(Rect::new(180.0, 80.0, 14.0, 7.0), -1.0);
        pen.fill(RED).circle(55.0, 55.0, -8.0);
        pen.stroke(RED, 4.0).circle(55.0, 95.0, -8.0);
        // Half through, and one on top of another.
        pen.fill(BLUE).rect(Rect::new(130.0, 120.0, 40.0, 30.0));
        pen.fill(RED.opacity(0.5))
            .rect(Rect::new(150.0, 120.0, 40.0, 30.0));
        // The roles, in a row.
        let roles = [
            Color::Accent,
            Color::Text,
            Color::Muted,
            Color::Background,
            Color::Separator,
            Color::Own(0x102030, 0x405060),
        ];
        for (at, role) in roles.into_iter().enumerate() {
            pen.fill(role)
                .rect(Rect::new(10.0 + 30.0 * at as f64, 170.0, 20.0, 20.0));
        }
        // Beyond the edge is nothing.
        pen.fill(GREEN).rect(Rect::new(190.0, 90.0, 40.0, 20.0));
    }

    /// Texts, with the box that `measure` says each has.
    fn texts(pen: &mut Pen, _: &()) {
        for (size, y) in [(0.0, 10.0), (32.0, 50.0)] {
            pen.text_size(size);
            let room = pen.measure("Wgjf.");
            pen.stroke(GREEN, 1.0)
                .rect(Rect::new(20.0, y, room.width, room.height));
            pen.fill(RED).text(20.0, y, "Wgjf.");
        }
        pen.text_size(0.0);
        pen.stroke(RED, 1.0).text(20.0, 120.0, "Outline");
        pen.fill(RED).text(120.0, 120.0, "two\nlines");
    }

    /// A letter that begins before its place.
    fn letter(pen: &mut Pen, _: &()) {
        pen.text_size(80.0);
        pen.fill(RED).text(0.0, 0.0, "jf");
        // Its room is beyond the edge, so it is cut off there.
        pen.fill(RED).text(90.0, 0.0, "WWWW");
    }

    /// Where the parts are, which a button moves.
    fn parts(pen: &mut Pen, at: &f64) {
        // The second lies over the first, and the third sticks out to the right.
        for (name, x, width) in [("a", 10.0, 60.0), ("b", 50.0, 60.0), ("c", 170.0, 60.0)] {
            let frame = Rect::new(x + at, 10.0, width, 40.0);
            let color = match pen.part(name, &format!("Part {name}"), frame) {
                true => RED,
                false => BLUE,
            };
            pen.fill(color).rect(frame);
        }
    }

    /// Parts that go beyond the edges, and some that lie wholly outside.
    fn beyond(pen: &mut Pen, _: &()) {
        for (name, x, y) in [
            ("over", 170.0, 40.0),
            ("right", 3000.0, 10.0),
            ("below", 10.0, 2000.0),
            ("before", -500.0, -500.0),
        ] {
            let frame = Rect::new(x, y, 60.0, 40.0);
            pen.part(name, name, frame);
            pen.fill(Color::Muted).rect(frame);
        }
    }

    /// Texts on filled places, in roles and in colours of the application.
    fn patches(pen: &mut Pen, _: &()) {
        let white = Color::Own(0xffffff, 0xffffff);
        for (at, (fill, text)) in [
            (Color::Accent, Color::Text),
            (BLUE, white),
            (Color::Text, Color::Background),
            (BLUE, Color::Text),
        ]
        .into_iter()
        .enumerate()
        {
            let y = 10.0 + 40.0 * at as f64;
            pen.fill(fill).rect(Rect::new(10.0, y, 100.0, 30.0));
            pen.fill(text).text(20.0, y + 5.0, "MMMM");
        }
    }

    /// A bar as `bar`, with an error as long as the number is below 0.
    fn late_bar(pen: &mut Pen, width: &f64) {
        let wrong = if *width < 0.0 { f64::NAN } else { 0.0 };
        let now = pen.glide("width", width.max(0.0), 0.5);
        pen.fill(RED).rect(Rect::new(wrong, 0.0, now, 20.0));
    }

    fn two(pen: &mut Pen, _: &()) {
        for (x, name) in [(5.0, "a"), (60.0, "b")] {
            let frame = Rect::new(x, 5.0, 40.0, 40.0);
            let color = match pen.part(name, name, frame) {
                true => Color::Accent,
                false => Color::Muted,
            };
            pen.fill(color).rect(frame);
        }
    }

    fn nothing(pen: &mut Pen, _: &()) {
        pen.fill(Color::Muted).circle(10.0, 10.0, 5.0);
    }

    /// A bar that glides to its width.
    fn bar(pen: &mut Pen, width: &f64) {
        let now = pen.glide("width", *width, 0.5);
        pen.fill(RED).rect(Rect::new(0.0, 0.0, now, 20.0));
    }

    /// The whole canvas in blue with a green edge of one pixel inside.
    fn whole(pen: &mut Pen, _: &()) {
        let (width, height) = (pen.width(), pen.height());
        pen.fill(GREEN).rect(Rect::new(0.0, 0.0, width, height));
        pen.fill(BLUE)
            .rect(Rect::new(1.0, 1.0, width - 2.0, height - 2.0));
    }

    /// A drawing with an error as soon as the number is below 0.
    fn wrong(pen: &mut Pen, number: &f64) {
        let width = if *number < 0.0 { f64::NAN } else { *number };
        pen.fill(RED).rect(Rect::new(0.0, 0.0, width, 20.0));
    }

    fn sized(new: Canvas, width: i32, height: i32) -> Canvas {
        new.width(width).height(height)
    }

    /// A button that changes a state.
    fn button<T: Clone + PartialEq + 'static>(
        ui: Ui,
        id: &str,
        state: State<T>,
        change: fn(&mut T),
    ) -> nativane::Button {
        ui.button()
            .id(id)
            .text(id)
            .on_click(move || state.update(change))
    }

    fn label_of(ui: Ui, chosen: State<String>) -> nativane::Label {
        let words = chosen.map(|chosen| format!("chosen {chosen}"));
        ui.label().id("words").text(words)
    }

    pub fn run() -> Result<(), RunError> {
        let global = js_sys::global();
        let scenario = js_sys::Reflect::get(&global, &"SCENARIO".into());
        let scenario = scenario.ok().and_then(|value| value.as_string());
        let scenario = scenario.unwrap_or_default();
        App::new("dev.nativane.CanvasTests").run(move |ui| {
            let none = ui.state(());
            let column = ui
                .column()
                .padding(40)
                .gap(10)
                .align(nativane::Align::Start);
            let window = ui.window().id("main").title("Canvas");
            match scenario.as_str() {
                "shapes" | "texts" | "letter" => {
                    let draw: fn(&mut Pen, &()) = match scenario.as_str() {
                        "shapes" => shapes,
                        "texts" => texts,
                        _ => letter,
                    };
                    let new = sized(canvas(ui, none, draw), 200, 200).id("c");
                    let is_on = ui.state(true);
                    new.enabled(is_on).accessible_label("Shapes");
                    let toggle = button(ui, "enable", is_on, |is| *is = !*is);
                    column.child(new).child(toggle);
                }
                "parts" => {
                    let (at, chosen) = (ui.state(0.0), ui.state(String::new()));
                    let new = sized(canvas(ui, at, parts), 200, 60)
                        .id("c")
                        .accessible_label("Letters")
                        .value(chosen)
                        .on_change(move |name| chosen.set(name));
                    let is_on = ui.state(true);
                    new.enabled(is_on);
                    column
                        .child(ui.button().id("before").text("before"))
                        .child(new)
                        .child(
                            ui.button()
                                .id("after")
                                .text("after")
                                .primary(true)
                                .on_click(move || chosen.set("pressed".into())),
                        )
                        .child(label_of(ui, chosen))
                        .child(button(ui, "move", at, |at| *at += 10.0))
                        .child(button(ui, "enable", is_on, |is| *is = !*is))
                        .child(button(ui, "choose", chosen, |name| *name = "c".into()));
                }
                "dialog" | "dialog-empty" => {
                    let draw: fn(&mut Pen, &()) = match scenario.as_str() {
                        "dialog" => two,
                        _ => nothing,
                    };
                    let open = move || {
                        let all = ui.column().padding(10);
                        all.child(sized(canvas(ui, ui.state(()), draw), 120, 50))
                            .child(ui.button().text("Keep"));
                        ui.dialog().title("Asked").child(all).open(window);
                    };
                    column.child(ui.button().id("open").text("open").on_click(open));
                }
                "focus" | "focus-empty" => {
                    let draw: fn(&mut Pen, &()) = match scenario.as_str() {
                        "focus" => two,
                        _ => nothing,
                    };
                    let new = sized(canvas(ui, none, draw), 120, 50);
                    column.child(ui.text_input()).child(new);
                    window.child(column);
                    new.focus();
                    return Ok(());
                }
                "beyond" => {
                    let chosen = ui.state(String::new());
                    let new = sized(canvas(ui, none, beyond), 200, 60)
                        .id("c")
                        .value(chosen)
                        .on_change(move |name| chosen.set(name));
                    let (down, across) = (ui.scroll_view(), ui.scroll_view());
                    across.axis(nativane::ScrollAxis::Horizontal).child(new);
                    column
                        .child(down.child(across).width(240).height(100))
                        .child(label_of(ui, chosen));
                }
                "patches" => {
                    let is_on = ui.state(true);
                    let new = sized(canvas(ui, none, patches), 200, 200).id("c");
                    new.enabled(is_on);
                    column
                        .child(new)
                        .child(button(ui, "enable", is_on, |is| *is = !*is));
                }
                "twice" => {
                    for id in ["one", "other"] {
                        let chosen = ui.state(String::new());
                        let new = sized(canvas(ui, none, two), 120, 50)
                            .id(id)
                            .accessible_label(id)
                            .value(chosen)
                            .on_change(move |name| chosen.set(name));
                        column.child(new);
                    }
                }
                "wrong-first" => {
                    let width = ui.state(-1.0);
                    let new = sized(canvas(ui, width, late_bar), 200, 20);
                    column
                        .child(new)
                        .child(button(ui, "mend", width, |width| *width = 40.0))
                        .child(button(ui, "grow", width, |width| *width = 160.0));
                }
                "glide" => {
                    let (width, is_shown) = (ui.state(40.0), ui.state(true));
                    let new = sized(canvas(ui, width, bar), 200, 20).visible(is_shown);
                    let scroll = ui.scroll_view().height(60);
                    let inside = ui.column().gap(10);
                    inside.child(new).child(ui.column().height(300));
                    column
                        .child(button(ui, "grow", width, |width| *width = 160.0))
                        .child(button(ui, "shrink", width, |width| *width = 40.0))
                        .child(button(ui, "hide", is_shown, |is| *is = !*is))
                        .child(scroll.child(inside).width(220));
                }
                "resize" => {
                    let width = ui.state(100);
                    let new = canvas(ui, none, whole).height(40).width(width);
                    let wider = button(ui, "wider", width, |width| *width += 37);
                    let both = button(ui, "narrower", width, |width| *width -= 20);
                    column.child(new).child(wider).child(both);
                }
                "wrong" => {
                    let number = ui.state(50.0);
                    let new = sized(canvas(ui, number, wrong), 100, 20);
                    column
                        .child(new)
                        .child(button(ui, "break", number, |number| *number = -1.0));
                }
                other => return Err(format!("there is no scenario {other:?}").into()),
            }
            window.child(column);
            Ok(())
        })
    }
}
