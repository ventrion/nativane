//! How long a drawing takes with GTK4, and how long a user waits for the picture after a key.
//! No check runs it. In the container of the checks:
//!
//! ```sh
//! cargo run --release -p nativane-canvas --example times
//! ```

#[cfg(not(all(target_os = "linux", feature = "widget")))]
fn main() {}

#[cfg(all(target_os = "linux", feature = "widget"))]
fn main() -> Result<(), nativane::RunError> {
    gtk::main()
}

#[cfg(all(target_os = "linux", feature = "widget"))]
mod gtk {
    use std::cell::Cell;
    use std::rc::Rc;
    use std::time::{Duration, Instant};

    use nativane::gtk::gtk4::glib::MainContext;
    use nativane::gtk::gtk4::prelude::*;
    use nativane::gtk::gtk4::{DirectionType, Snapshot, WidgetPaintable, Window, graphene};
    use nativane::{App, RunError};
    use nativane_canvas::{Color, Pen, Rect, canvas};

    /// So often is everything measured. What counts is the shortest time, and for the user
    /// the one in the middle.
    const TIMES: usize = 30;

    /// Nine rectangles, circles and lines for each text, and ten parts, all of which move.
    fn draw(pen: &mut Pen, count: usize, step: i32) {
        let wide = pen.width() / 10.0;
        for at in 0..10 {
            let name = at.to_string();
            let frame = Rect::new(f64::from(at) * wide, 0.0, wide - 4.0, 20.0);
            let is_chosen = pen.part(&name, &name, frame);
            let color = if is_chosen {
                Color::Accent
            } else {
                Color::Muted
            };
            pen.fill(color).rect(frame);
        }
        for at in 0..count {
            let place = at as i32 + step;
            let (x, y) = (
                f64::from(place % 97) * 8.0,
                f64::from(place % 71) * 8.0 + 24.0,
            );
            match at % 10 {
                0 => pen
                    .fill(Color::Text)
                    .text(x, y, &format!("No {}", at % 100)),
                1..=4 => {
                    let frame = Rect::new(x, y, 12.0, 7.0);
                    pen.fill(Color::Accent.opacity(0.5)).round_rect(frame, 2.0)
                }
                5..=7 => pen.fill(Color::Muted).circle(x, y, 4.0),
                _ => {
                    let line = [(x, y), (x + 9.0, y + 5.0)];
                    pen.stroke(Color::Separator, 1.0).polyline(&line)
                }
            }
        }
    }

    fn until(mut is_so: impl FnMut() -> bool) {
        while !is_so() {
            MainContext::default().iteration(true);
        }
    }

    fn in_ms(time: Duration) -> f64 {
        time.as_secs_f64() * 1000.0
    }

    fn shortest(times: &[Duration]) -> f64 {
        times.iter().copied().min().map_or(0.0, in_ms)
    }

    pub fn main() -> Result<(), RunError> {
        println!(
            "| Shapes | drawn in Rust | with the hand-over | GTK builds the picture and its pixels | the pixels of it | from a key to the picture |"
        );
        println!("|---|---|---|---|---|---|");
        for count in [10, 1_000, 10_000] {
            measure(count)?;
        }
        Ok(())
    }

    fn measure(count: usize) -> Result<(), RunError> {
        let (drawn, spent) = (Rc::new(Cell::new(0)), Rc::new(Cell::new(Duration::ZERO)));
        let (number, time) = (Rc::clone(&drawn), Rc::clone(&spent));
        let mut made = None;
        let running = App::new("dev.nativane.Times").start(|ui| {
            let step = ui.state(0);
            let picture = canvas(ui, step, move |pen, step| {
                let start = Instant::now();
                draw(pen, count, *step);
                time.set(start.elapsed());
                number.set(number.get() + 1);
            });
            ui.window().child(picture.width(800).height(600));
            made = Some(step);
        })?;
        let Some(step) = made else {
            return Ok(());
        };
        until(|| drawn.get() > 0);
        let windows = Window::list_toplevels().into_iter();
        let Some(window) = windows.filter(|window| window.is_mapped()).last() else {
            return Ok(());
        };
        let Some(clock) = window.frame_clock() else {
            return Ok(());
        };
        let (painted, paint) = (Rc::new(Cell::new(0)), Rc::new(Cell::new(Duration::ZERO)));
        let began = Rc::new(Cell::new(Instant::now()));
        let start = Rc::clone(&began);
        clock.connect_before_paint(move |_| start.set(Instant::now()));
        // The number of the drawing that a picture shows.
        let (shown, now, time) = (Rc::clone(&painted), Rc::clone(&drawn), Rc::clone(&paint));
        clock.connect_after_paint(move |_| {
            time.set(began.get().elapsed());
            shown.set(now.get());
        });

        let mut times: [Vec<Duration>; 5] = Default::default();
        for round in 1..=TIMES as i32 {
            let before = drawn.get();
            let start = Instant::now();
            step.set(round);
            until(|| drawn.get() > before);
            times[1].push(start.elapsed());
            times[0].push(spent.get());
            until(|| painted.get() > before);
            times[2].push(paint.get());

            let [width, height] = [window.width(), window.height()].map(f64::from);
            let snapshot = Snapshot::new();
            WidgetPaintable::new(Some(&window)).snapshot(&snapshot, width, height);
            let renderer = window.native().and_then(|native| native.renderer());
            if let Some((node, renderer)) = snapshot.to_node().zip(renderer) {
                let all = graphene::Rect::new(0.0, 0.0, width as f32, height as f32);
                let start = Instant::now();
                let texture = renderer.render_texture(&node, Some(&all));
                let stride = texture.width() as usize * 4;
                texture.download(&mut vec![0; stride * texture.height() as usize], stride);
                times[3].push(start.elapsed());
            }

            // The user goes to the next part, and back. Tab brings the focus into the canvas.
            if round == 1 {
                window.child_focus(DirectionType::TabForward);
            }
            while MainContext::default().iteration(false) {}
            let before = drawn.get();
            let start = Instant::now();
            window.child_focus(match round % 2 {
                0 => DirectionType::Left,
                _ => DirectionType::Right,
            });
            until(|| painted.get() > before);
            times[4].push(start.elapsed());
        }
        times[4].sort();
        let [pen, turn, paint, pixels, _] = times.each_ref().map(|times| shortest(times));
        let user = in_ms(times[4][TIMES / 2]);
        println!(
            "| {count} | {pen:.2} ms | {turn:.2} ms | {paint:.1} ms | {pixels:.1} ms | {user:.1} ms |"
        );
        running.quit();
        // GTK lets go of the window with its loop.
        until(|| {
            !Window::list_toplevels()
                .iter()
                .any(|window| window.is_mapped())
        });
        Ok(())
    }
}
