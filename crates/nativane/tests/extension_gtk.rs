//! The handle of `extension.rs` around a widget of GTK4: that it is shown, that what the
//! user does with it arrives, and that it goes with its node. GTK runs on the main thread
//! only, so this is a program of its own.

#[cfg(all(target_os = "linux", feature = "gtk"))]
#[path = "extension/control_gtk.rs"]
mod control;
#[cfg(all(target_os = "linux", feature = "gtk"))]
#[path = "extension/stepper.rs"]
mod stepper;

#[cfg(all(target_os = "linux", feature = "gtk"))]
fn main() -> Result<(), nativane::RunError> {
    use std::cell::{Cell, OnceCell};
    use std::rc::Rc;

    use nativane::gtk::gtk4::prelude::*;
    use nativane::{App, Sender};
    use stepper::Tone;

    let is_done = Rc::new(Cell::new(false));
    let done = Rc::clone(&is_done);
    App::new("dev.nativane.Extension")
        .on_error(|error| panic!("{error}"))
        .run(move |ui| {
            let amount = ui.state(3.0);
            let number = stepper::stepper(ui).amount(amount).width(150);
            number.on_change(move |now| amount.set(now));
            // What the widget does not show, of every type of value.
            let wraps = ui.state(false);
            let unit = ui.state(String::from("m"));
            let look = ui.state(Tone::Plain);
            number.wraps(wraps).unit(unit).tone(look);
            number
                .on_wraps_change(move |now| wraps.set(now))
                .on_unit_change(move |now| unit.set(now))
                .on_tone_change(move |now| look.set(now));
            ui.window().child(ui.column().child(number));

            // Each step sends the next, so that a turn is between them.
            let next: Rc<OnceCell<Sender<u32>>> = Rc::default();
            let steps = Rc::clone(&next);
            let sender = ui.sender(move |step| {
                let button = control::MADE.with_borrow(|made| made.upgrade());
                match step {
                    // The interface may not be shown yet.
                    0 if button.as_ref().is_some_and(|b| !b.is_mapped()) => {
                        assert!(steps.get().is_some_and(|s| s.send(0).is_ok()));
                        return;
                    }
                    0 => {
                        let button = button.as_ref().map(|b| (b.value(), b.width() >= 100));
                        assert_eq!(button, Some((3.0, true)));
                    }
                    1 => {
                        // What the user does reaches the state in a later turn.
                        button.into_iter().for_each(|b| b.set_value(7.0));
                        assert_eq!(amount.get(), 3.0);
                        number.wrap(true).rename("km").paint(Tone::Strong);
                    }
                    2 => {
                        assert_eq!(amount.get(), 7.0);
                        assert_eq!(
                            (wraps.get(), unit.get(), look.get()),
                            (true, "km".to_string(), Tone::Strong)
                        );
                        number.reset().amount(4);
                        // Not before the event of `reset` was handled.
                        assert_eq!(button.map(|b| b.value()), Some(0.0));
                    }
                    3 => {
                        assert_eq!(button.map(|b| b.value()), Some(4.0));
                        number.destroy();
                    }
                    // GTK lets go of it with an iteration of its loop.
                    4 if button.is_some() => {
                        assert!(steps.get().is_some_and(|s| s.send(4).is_ok()));
                        return;
                    }
                    _ => {
                        done.set(true);
                        ui.quit();
                        return;
                    }
                }
                assert!(steps.get().is_some_and(|s| s.send(step + 1).is_ok()));
            });
            assert!(sender.send(0).is_ok());
            assert!(next.set(sender).is_ok());
        })?;
    assert!(is_done.get());
    Ok(())
}

#[cfg(not(all(target_os = "linux", feature = "gtk")))]
fn main() {}
