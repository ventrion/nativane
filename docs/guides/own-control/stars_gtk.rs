//! The rating on Linux: a widget of GTK4.

use nativane::NativeHost;
use nativane::gtk::HostContent;
use nativane::gtk::gtk4;

use gtk4::prelude::*;
use gtk4::subclass::prelude::*;
use gtk4::{accessible, gdk, glib, gsk};

/// What the rest of the application has of the control.
#[derive(Clone)]
pub struct Stars(Widget);

glib::wrapper! {
    pub struct Widget(ObjectSubclass<imp::Widget>)
        @extends gtk4::Widget,
        @implements gtk4::Accessible, gtk4::AccessibleRange, gtk4::Buildable, gtk4::ConstraintTarget;
}

impl Stars {
    /// `on_change` is called when the user has changed the value.
    pub fn new(name: &str, on_change: impl Fn(u32) + 'static) -> Stars {
        let widget: Widget = glib::Object::new();
        widget.imp().on_change.replace(Some(Box::new(on_change)));
        // snippet: names
        // The role is in `class_init`. The value follows in `show`.
        widget.update_property(&[
            accessible::Property::Label(name),
            accessible::Property::ValueMin(0.0),
            accessible::Property::ValueMax(5.0),
        ]);
        // end: names
        Stars(widget)
    }

    pub fn put_into(&self, host: NativeHost) {
        host.content(&self.0);
    }

    // snippet: value
    /// Shows a value, without a call of `on_change`.
    pub fn show(&self, value: u32) {
        self.0.imp().value.set(value);
        self.0.update_property(&[
            accessible::Property::ValueNow(value.into()),
            accessible::Property::ValueText(&format!("{value} of 5")),
        ]);
        fill(&self.0);
    }

    /// GTK takes the input from what is in a host that is disabled, but tells screen
    /// readers only of the widget itself.
    pub fn enable(&self, on: bool) {
        self.0.set_sensitive(on);
    }
    // end: value
}

mod imp {
    use std::cell::{Cell, RefCell};

    use super::*;

    type OnChange = Box<dyn Fn(u32)>;

    // snippet: widget
    #[derive(Default)]
    pub struct Widget {
        pub value: Cell<u32>,
        /// How many stars are filled just now, while that changes.
        pub filled: Cell<f64>,
        pub is_filling: Cell<bool>,
        pub on_change: RefCell<Option<OnChange>>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Widget {
        const NAME: &'static str = "OwnStars";
        type Type = super::Widget;
        type ParentType = gtk4::Widget;
        type Interfaces = (gtk4::AccessibleRange,);

        fn class_init(class: &mut Self::Class) {
            class.set_css_name("own-stars");
            class.set_accessible_role(gtk4::AccessibleRole::Slider);
        }
    }

    impl WidgetImpl for Widget {
        fn measure(&self, orientation: gtk4::Orientation, _: i32) -> (i32, i32, i32, i32) {
            let size = match orientation {
                gtk4::Orientation::Horizontal => 5 * 28 - 4,
                _ => 24,
            };
            (size, size, -1, -1)
        }

        fn snapshot(&self, snapshot: &gtk4::Snapshot) {
            draw(snapshot, &self.obj().color(), self.filled.get());
        }
    }
    // end: widget

    impl ObjectImpl for Widget {
        fn constructed(&self) {
            self.parent_constructed();
            let widget = self.obj();
            follow_the_theme(&widget.display());

            // snippet: input
            widget.set_focusable(true);
            let click = gtk4::GestureClick::new();
            click.connect_pressed(|click, _, x, _| {
                if let Some(widget) = click.widget().and_downcast::<super::Widget>() {
                    widget.grab_focus();
                    widget.imp().choose((x / 28.0) as i64 + 1);
                }
            });
            widget.add_controller(click);

            let keys = gtk4::EventControllerKey::new();
            keys.connect_key_pressed(|keys, key, _, held| {
                let Some(widget) = keys.widget().and_downcast::<super::Widget>() else {
                    return glib::Propagation::Proceed;
                };
                let now = i64::from(widget.imp().value.get());
                let wanted = match key {
                    // The shortcuts are for others.
                    _ if held.intersects(
                        gdk::ModifierType::CONTROL_MASK | gdk::ModifierType::ALT_MASK,
                    ) =>
                    {
                        return glib::Propagation::Proceed;
                    }
                    gdk::Key::Left | gdk::Key::Down => now - 1,
                    gdk::Key::Right | gdk::Key::Up => now + 1,
                    gdk::Key::Home => 0,
                    gdk::Key::End => 5,
                    _ => match key.to_unicode().and_then(|digit| digit.to_digit(6)) {
                        Some(digit) => digit.into(),
                        // And so is Tab.
                        None => return glib::Propagation::Proceed,
                    },
                };
                widget.imp().choose(wanted);
                glib::Propagation::Stop
            });
            widget.add_controller(keys);
            // end: input
        }
    }

    impl Widget {
        // snippet: value
        /// The user wants this value.
        fn choose(&self, wanted: i64) {
            let wanted = wanted.clamp(0, 5) as u32;
            if wanted == self.value.get() {
                return;
            }
            Stars(self.obj().clone()).show(wanted);
            if let Some(on_change) = &*self.on_change.borrow() {
                on_change(wanted);
            }
        }
        // end: value
    }

    impl AccessibleImpl for Widget {}

    // snippet: names
    /// A screen reader can set the value, too.
    impl AccessibleRangeImpl for Widget {
        fn set_current_value(&self, value: f64) -> bool {
            self.choose(value.round() as i64);
            true
        }
    }
    // end: names
}

// snippet: animation
/// Fills the stars one after the other, each in 40 ms. The time is that of the picture, so
/// it takes as long on every screen, and nothing runs once `value` is reached.
fn fill(widget: &Widget) {
    let own = widget.imp();
    // Not before it is seen, and not if the user has switched animations off.
    if !widget.is_mapped() || !widget.settings().is_gtk_enable_animations() {
        own.filled.set(own.value.get().into());
        widget.queue_draw();
    } else if !own.is_filling.replace(true) {
        let last = std::cell::Cell::new(None);
        widget.add_tick_callback(move |widget, clock| {
            let own = widget.imp();
            let now = clock.frame_time();
            let step = (now - last.replace(Some(now)).unwrap_or(now)) as f64 / 40_000.0;
            let rest = f64::from(own.value.get()) - own.filled.get();
            // Exactly the value at the end, which a sum would miss by a hair.
            own.filled
                .set(f64::from(own.value.get()) - (rest - rest.clamp(-step, step)));
            widget.queue_draw();
            own.is_filling.set(rest.abs() > step);
            glib::ControlFlow::from(rest.abs() > step)
        });
    }
}
// end: animation

// snippet: drawing
/// Draws five stars of 24 by 24, 28 from one to the next, in logical pixels: GTK
/// brings them to the scale of the screen.
fn draw(snapshot: &gtk4::Snapshot, color: &gdk::RGBA, filled: f64) {
    let line = gsk::Stroke::new(1.5);
    line.set_line_join(gsk::LineJoin::Round);
    for star in 0..5 {
        let path = gsk::PathBuilder::new();
        for corner in 0..10 {
            // The first one is at the top, and each second one further inside.
            let angle = (corner as f32 * 36.0 - 90.0).to_radians();
            let radius = if corner % 2 == 0 { 10.5 } else { 4.8 };
            let x = 28.0 * star as f32 + 12.0 + radius * angle.cos();
            let y = 12.6 + radius * angle.sin();
            match corner {
                0 => path.move_to(x, y),
                _ => path.line_to(x, y),
            }
        }
        path.close();
        let path = path.to_path();
        // One that is just being filled is seen through.
        let part = (filled as f32 - star as f32).clamp(0.0, 1.0);
        let inside = color.with_alpha(color.alpha() * part);
        snapshot.append_fill(&path, gsk::FillRule::Winding, &inside);
        snapshot.append_stroke(&path, &line, color);
    }
}
// end: drawing

// snippet: colors
/// The colours are those of the theme, also when it changes, because GTK gives them to
/// the widget by its name in CSS. It draws the outline by itself.
fn follow_the_theme(display: &gdk::Display) {
    thread_local!(static STYLE: gtk4::CssProvider = {
        let style = gtk4::CssProvider::new();
        style.load_from_string(
            // Nearer to the text, so that it is light enough where the theme is dark.
            "own-stars { color: mix(@theme_selected_bg_color, @theme_fg_color, 0.3); }
             own-stars:disabled { color: @insensitive_fg_color; }
             own-stars:focus-visible { outline: 2px solid alpha(currentColor, 0.5);
                 outline-offset: 3px; border-radius: 4px; }",
        );
        style
    });
    let priority = gtk4::STYLE_PROVIDER_PRIORITY_APPLICATION;
    // Without effect for one that is there already.
    STYLE.with(|style| gtk4::style_context_add_provider_for_display(display, style, priority));
}
// end: colors
