//! The canvas of GTK4: GSK draws the shapes and Pango the texts. Each part is a widget of its
//! own that shows nothing but the ring of the focus. So GTK moves the focus to it and tells a
//! screen reader its name, its place and whether it is chosen, as with a radio button.
//!
//! Between the canvas and the parts is a layer, which is what a screen reader knows: a group
//! of radio buttons, or a picture where there are no parts. GTK takes no other role for a
//! widget that is shown, so there is another layer when that changes.
//!
//! The clock of GTK makes a picture in steps: the callbacks for the time, the layout, and then
//! the paint. The pen draws at the end of the layout, when the canvas has its size, and the
//! parts get their places in another round of the layout. So the picture shows both.

use std::cell::{Cell, RefCell};
use std::ffi::c_void;
use std::rc::{Rc, Weak};

use gtk4::prelude::*;
use gtk4::subclass::prelude::*;
use gtk4::{accessible, gdk, glib, graphene, gsk, pango};

use crate::library::{CanvasShape, Error, Part, ShapeColor};
use crate::platform::Drawing;

pub use gtk4::Widget;

mod imp {
    use super::*;

    #[derive(Default)]
    pub struct Canvas {
        pub(super) drawing: RefCell<Weak<Drawing>>,
        pub shapes: RefCell<Vec<CanvasShape>>,
        /// Those that can be chosen, which are the children.
        pub parts: RefCell<Vec<super::Place>>,
        pub layer: RefCell<Option<super::Layer>>,
        pub value: RefCell<String>,
        /// None before the first layout.
        pub size: Cell<Option<[i32; 2]>>,
        /// The font at the last layout, on which what `measure` returns depends.
        pub font: RefCell<Option<pango::FontDescription>>,
        /// The size and the font of a drawing with an error before the first layout, which is
        /// no reason for another one if it brings the same.
        pub tried: RefCell<Option<([f64; 2], Option<pango::FontDescription>)>>,
        /// Whether a picture has shown a drawing since the widget came up.
        pub is_seen: Cell<bool>,
        /// The name of the part that the button of the mouse went down on.
        pub pressed: RefCell<Option<String>>,
        /// The clock of the pictures, which tells when a layout is done.
        pub clock: RefCell<Option<(gdk::FrameClock, glib::SignalHandlerId)>>,
        /// What waits for the next picture, and for the loop.
        pub tick: RefCell<Option<gtk4::TickCallbackId>>,
        pub waits: Cell<bool>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Canvas {
        const NAME: &'static str = "NativaneCanvas";
        type Type = super::Canvas;
        type ParentType = gtk4::Widget;

        fn class_init(class: &mut Self::Class) {
            class.set_accessible_role(gtk4::AccessibleRole::Generic);
        }
    }

    impl ObjectImpl for Canvas {
        fn dispose(&self) {
            unparent_children(self.obj().upcast_ref());
        }
    }

    fn unparent_children(of: &gtk4::Widget) {
        while let Some(child) = of.first_child() {
            child.unparent();
        }
    }

    impl WidgetImpl for Canvas {
        fn realize(&self) {
            self.parent_realize();
            // The window has asked before, so its layout is done when this comes.
            let weak = self.obj().downgrade();
            let clock = self.obj().frame_clock().map(|clock| {
                let id = clock.connect_layout(move |_| {
                    if let Some(canvas) = weak.upgrade() {
                        canvas.laid_out();
                    }
                });
                (clock, id)
            });
            self.clock.replace(clock);
        }

        fn unrealize(&self) {
            if let Some((clock, id)) = self.clock.take() {
                clock.disconnect(id);
            }
            self.parent_unrealize();
        }

        fn size_allocate(&self, width: i32, height: i32, _: i32) {
            if let Some(layer) = &*self.layer.borrow() {
                // GTK wants to be asked before it is told.
                layer.measure(gtk4::Orientation::Horizontal, -1);
                layer.allocate(width, height, -1, None);
            }
            let size = Some([width, height]);
            let font = self.obj().pango_context().font_description();
            // GTK lays out anew after a change of the font, too.
            // GTK may have made whole pixels of it.
            let is_near = |of: f64, now: i32| (of - f64::from(now)).abs() < 1.0;
            let is_tried = self.tried.take().is_some_and(|([wide, high], with)| {
                is_near(wide, width) && is_near(high, height) && with == font
            });
            let is_another = self.size.replace(size) != size;
            if (self.font.replace(font.clone()) != font || is_another) && !is_tried {
                self.obj().outdate();
            }
        }

        fn snapshot(&self, snapshot: &gtk4::Snapshot) {
            let canvas = self.obj();
            let is_drawn = canvas.drawing().is_some_and(|drawing| drawing.is_drawn());
            self.is_seen.set(is_drawn);
            // As much as the text of a Label fades.
            let is_faded = !canvas.is_sensitive();
            if is_faded {
                snapshot.push_opacity(0.5);
            }
            draw(&canvas, snapshot, &self.shapes.borrow());
            if is_faded {
                snapshot.pop();
            }
            // The ring is around its part, so also beyond the edge.
            let layer = self.layer.borrow().clone();
            if let Some(layer) = layer {
                canvas.snapshot_child(&layer, snapshot);
            }
        }

        fn state_flags_changed(&self, before: &gtk4::StateFlags) {
            self.parent_state_flags_changed(before);
            self.obj().queue_draw();
        }

        fn unmap(&self) {
            self.parent_unmap();
            self.is_seen.set(false);
            let canvas = self.obj();
            let Some(drawing) = canvas.drawing() else {
                return;
            };
            // No picture comes any more, so what waits for one gets its end now.
            let tick = self.tick.take();
            if let Some(tick) = tick {
                tick.remove();
                drawing.set_due();
            }
            if drawing.is_due() {
                canvas.wake_later();
            }
        }

        fn focus(&self, direction: gtk4::DirectionType) -> bool {
            self.obj().draw_first();
            self.obj().move_focus(direction)
        }

        fn grab_focus(&self) -> bool {
            self.obj().draw_first();
            self.obj().take_focus()
        }
    }

    /// The group of the parts, or a picture. It lies over the whole canvas.
    #[derive(Default)]
    pub struct Layer;

    #[glib::object_subclass]
    impl ObjectSubclass for Layer {
        const NAME: &'static str = "NativaneCanvasLayer";
        type Type = super::Layer;
        type ParentType = gtk4::Widget;
    }

    impl ObjectImpl for Layer {
        fn dispose(&self) {
            unparent_children(self.obj().upcast_ref());
        }
    }

    impl WidgetImpl for Layer {
        fn size_allocate(&self, _: i32, _: i32, _: i32) {
            let mut next = self.obj().first_child();
            while let Some(part) = next {
                next = part.next_sibling();
                if let Some(part) = part.downcast_ref::<super::Place>() {
                    part.allocate_own();
                }
            }
        }

        /// The others show nothing, and there may be many.
        fn snapshot(&self, snapshot: &gtk4::Snapshot) {
            let part = self.obj().focus_child();
            if let Some(part) = part.filter(WidgetExt::is_focus) {
                self.obj().snapshot_child(&part, snapshot);
            }
        }
    }

    #[derive(Default)]
    pub struct Place {
        pub name: RefCell<String>,
        pub text: RefCell<String>,
        pub frame: Cell<[f64; 4]>,
        pub is_chosen: Cell<bool>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Place {
        const NAME: &'static str = "NativaneCanvasPart";
        type Type = super::Place;
        type ParentType = gtk4::Widget;

        fn class_init(class: &mut Self::Class) {
            class.set_accessible_role(gtk4::AccessibleRole::Radio);
            // Which a screen reader has too.
            class.install_action(CHOOSE, None, |part, _, _| {
                let canvas = part.ancestor(super::Canvas::static_type());
                if let Some(canvas) = canvas.and_downcast::<super::Canvas>() {
                    canvas.choose(&part.name());
                }
            });
            for key in [gdk::Key::space, gdk::Key::KP_Space] {
                class.add_binding_action(key, gdk::ModifierType::empty(), CHOOSE);
            }
        }
    }

    const CHOOSE: &str = "part.choose";

    impl ObjectImpl for Place {}

    impl WidgetImpl for Place {
        fn snapshot(&self, snapshot: &gtk4::Snapshot) {
            let part = self.obj();
            if part.has_visible_focus() {
                let [_, _, width, height] = self.frame.get();
                let around = rect([-3.0, -3.0, width + 6.0, height + 6.0]);
                let color = named(&*part, &ACCENT).unwrap_or(part.color());
                let ring = gsk::RoundedRect::from_rect(around, 5.0);
                snapshot.append_border(&ring, &[2.0; 4], &[color; 4]);
            }
        }

        fn state_flags_changed(&self, before: &gtk4::StateFlags) {
            self.parent_state_flags_changed(before);
            let part = self.obj();
            // GTK tells a screen reader this only of the widget that the application has
            // disabled, which the part is in.
            let is_disabled = !part.is_sensitive();
            if before.contains(gtk4::StateFlags::INSENSITIVE) != is_disabled {
                part.update_state(&[accessible::State::Disabled(is_disabled)]);
            }
            // It asks for a picture only where its style changes something, and GTK passes that
            // of a part on only if it was in the picture before.
            part.queue_draw();
            if let Some(layer) = part.parent() {
                layer.queue_draw();
            }
        }
    }
}

glib::wrapper! {
    pub struct Canvas(ObjectSubclass<imp::Canvas>)
        @extends gtk4::Widget,
        @implements gtk4::Accessible, gtk4::Buildable, gtk4::ConstraintTarget;
}

glib::wrapper! {
    pub struct Layer(ObjectSubclass<imp::Layer>)
        @extends gtk4::Widget,
        @implements gtk4::Accessible, gtk4::Buildable, gtk4::ConstraintTarget;
}

glib::wrapper! {
    /// A part that can be chosen.
    pub struct Place(ObjectSubclass<imp::Place>)
        @extends gtk4::Widget,
        @implements gtk4::Accessible, gtk4::Buildable, gtk4::ConstraintTarget;
}

pub struct View(Canvas);

impl View {
    pub fn new() -> Result<View, Error> {
        // The shared library has a `gtk4` of its own, which does not know that the
        // application has done this already.
        gtk4::init().map_err(|e| Error::Platform(e.to_string()))?;
        let canvas: Canvas = glib::Object::new();
        let click = gtk4::GestureClick::new();
        let weak = canvas.downgrade();
        click.connect_pressed(move |_, _, x, y| {
            if let Some(canvas) = weak.upgrade() {
                let part = canvas.part_at(x, y);
                canvas.imp().pressed.replace(part.map(|part| part.name()));
            }
        });
        let weak = canvas.downgrade();
        click.connect_released(move |click, _, x, y| {
            let Some(canvas) = weak.upgrade() else {
                return;
            };
            let pressed = canvas.imp().pressed.take();
            // As a button: with the mouse still on it. The parts may have moved meanwhile, and
            // the name that was pressed is what counts.
            let part = canvas.part_at(x, y);
            if let Some(part) = part.filter(|part| pressed == Some(part.name())) {
                click.set_state(gtk4::EventSequenceState::Claimed);
                part.grab_focus();
                canvas.choose(&part.name());
            }
        });
        canvas.add_controller(click);
        canvas.connect_parent_notify(Canvas::name_layer);
        Ok(View(canvas))
    }

    pub(crate) fn connect(&self, drawing: Weak<Drawing>) {
        self.0.imp().drawing.replace(drawing);
    }

    pub fn widget(&self) -> Widget {
        self.0.clone().upcast()
    }

    pub fn address(&self) -> *mut c_void {
        self.0.as_ptr().cast()
    }

    /// Shows another drawing.
    pub fn show(&self, shapes: Vec<CanvasShape>, parts: Vec<Part>, value: &str) {
        self.0.imp().tried.take();
        self.0.imp().shapes.replace(shapes);
        self.0.set_parts(parts, value);
        self.0.queue_draw();
    }

    /// There was a drawing for this size with an error.
    pub fn tried(&self, size: [f64; 2]) {
        let canvas = self.0.imp();
        if canvas.size.get().is_none() {
            let font = self.0.pango_context().font_description();
            canvas.tried.replace(Some((size, font)));
        }
    }

    /// Shows which part is chosen, as far as the drawing does not.
    pub fn choose(&self, value: &str) {
        self.0.set_value(value);
        // Where the focus in the canvas is.
        if self.0.focused().is_some() && self.0.chosen().is_some() {
            self.0.take_focus();
        }
    }

    /// Has the pen draw before the next picture.
    pub fn draw_later(&self) -> bool {
        self.0.draw_later();
        true
    }

    /// Has the loop tell what waits to be told.
    pub fn wake_later(&self) {
        self.0.wake_later();
    }

    /// That of the last layout, or else the natural one.
    pub fn size(&self) -> [f64; 2] {
        let size = self.0.imp().size.get().unwrap_or_else(|| {
            [gtk4::Orientation::Horizontal, gtk4::Orientation::Vertical]
                .map(|along| self.0.measure(along, -1).1)
        });
        size.map(f64::from)
    }

    pub fn time(&self) -> f64 {
        let clock = self.0.frame_clock();
        let time = clock.map_or_else(glib::monotonic_time, |clock| clock.frame_time());
        time as f64 / 1e6
    }

    pub fn is_animated(&self) -> bool {
        // Before the first picture there is nothing that could move.
        self.0.imp().is_seen.get()
            && self.0.settings().is_gtk_enable_animations()
            && self.0.is_in_view()
    }

    /// Tells the drawing when the next picture comes.
    pub fn animate(&self) {
        if !self.0.is_mapped() {
            // None comes.
            if let Some(drawing) = self.0.drawing() {
                drawing.set_due();
                self.0.wake_later();
            }
            return;
        }
        if self.0.imp().tick.borrow().is_some() {
            return;
        }
        let tick = self.0.add_tick_callback(|canvas, _| {
            // It ends by itself.
            drop(canvas.imp().tick.take());
            if let Some(drawing) = canvas.drawing() {
                drawing.set_due();
                canvas.draw_later();
            }
            glib::ControlFlow::Break
        });
        self.0.imp().tick.replace(Some(tick));
    }

    pub fn measure(&self, text: &str, size: f64) -> [f64; 2] {
        let (width, height) = layout(&self.0, text, size).size();
        [width, height].map(|units| f64::from(units) / f64::from(pango::SCALE))
    }
}

impl Canvas {
    fn drawing(&self) -> Option<Rc<Drawing>> {
        self.imp().drawing.borrow().upgrade()
    }

    /// Another drawing is needed, for the next picture.
    fn outdate(&self) {
        if let Some(drawing) = self.drawing() {
            drawing.set_outdated();
            self.draw_later();
        }
    }

    /// Has the pen draw with the next picture, or if none comes from the loop.
    fn draw_later(&self) {
        let clock = self.imp().clock.borrow().as_ref().map(|one| one.0.clone());
        match clock.filter(|_| self.is_mapped()) {
            Some(clock) => clock.request_phase(gdk::FrameClockPhase::LAYOUT),
            None => self.wake_later(),
        }
    }

    /// The window has laid out what is in it, and paints it next.
    fn laid_out(&self) {
        let has_size = self.is_mapped() && self.imp().size.get().is_some();
        if let Some(drawing) = self.drawing().filter(|_| has_size) {
            drawing.draw();
        }
    }

    /// Somebody wants to know the parts, maybe before there was a layout.
    fn draw_first(&self) {
        if let Some(drawing) = self.drawing() {
            drawing.draw_first();
        }
    }

    fn wake_later(&self) {
        if self.imp().waits.replace(true) {
            return;
        }
        let weak = self.downgrade();
        // Before the next picture.
        glib::idle_add_local_full(glib::Priority::HIGH, move || {
            if let Some(canvas) = weak.upgrade() {
                canvas.imp().waits.set(false);
                if let Some(drawing) = canvas.drawing() {
                    drawing.tell_change();
                    match canvas.is_mapped() {
                        true if drawing.is_due() => canvas.draw_later(),
                        true => {}
                        false => drawing.draw(),
                    }
                }
            }
            glib::ControlFlow::Break
        });
    }

    /// The layer with this role, which is another one if the role is.
    fn layer(&self, role: gtk4::AccessibleRole) -> Layer {
        let now = self.imp().layer.borrow().clone();
        if let Some(layer) = now.filter(|layer| layer.accessible_role() == role) {
            return layer;
        }
        let layer: Layer = glib::Object::builder()
            .property("accessible-role", role)
            .build();
        // The parts may lie beyond the canvas, where they would take the clicks of others. The
        // canvas knows itself which part a click is on.
        layer.set_can_target(false);
        let before = self.imp().layer.replace(Some(layer.clone()));
        if let Some(before) = before {
            before.unparent();
        }
        layer.set_parent(self);
        self.name_layer();
        layer
    }

    /// Names the picture. The name for people is that of the widget around the canvas, as an
    /// application names the node and not the widget in it.
    fn name_layer(&self) {
        let layer = self.imp().layer.borrow().clone();
        let picture = layer.filter(|one| one.accessible_role() == gtk4::AccessibleRole::Img);
        let Some(picture) = picture else {
            return;
        };
        match self.parent() {
            Some(around) => {
                let names: [&gtk4::Accessible; 1] = [around.upcast_ref()];
                picture.update_relation(&[accessible::Relation::LabelledBy(&names)]);
            }
            None => picture.reset_relation(gtk4::AccessibleRelation::LabelledBy),
        }
    }

    /// Whether the user could see something of it.
    fn is_in_view(&self) -> bool {
        let Some(root) = self.root().filter(|_| self.is_mapped()) else {
            return false;
        };
        let surface = self.native().and_then(|native| native.surface());
        let toplevel = surface.and_downcast::<gdk::Toplevel>();
        if toplevel.is_some_and(|top| top.state().contains(gdk::ToplevelState::SUSPENDED)) {
            return false;
        }
        let mut seen = self.compute_bounds(&root);
        let mut around = self.parent();
        while let Some(widget) = around {
            // Such as the view of a ScrollView.
            if widget.overflow() == gtk4::Overflow::Hidden || widget == *root.upcast_ref::<Widget>()
            {
                let frame = widget.compute_bounds(&root);
                seen = seen
                    .zip(frame)
                    .and_then(|(seen, frame)| seen.intersection(&frame));
            }
            around = widget.parent();
        }
        seen.is_some_and(|seen| seen.width() > 0.0 && seen.height() > 0.0)
    }

    fn set_parts(&self, parts: Vec<Part>, value: &str) {
        let places = &self.imp().parts;
        let had_focus = self.focused().is_some();
        let is_same = {
            let places = places.borrow();
            let mut names = places.iter().map(|place| place.imp().name.borrow());
            places.len() == parts.len()
                && parts
                    .iter()
                    .all(|part| names.next().is_some_and(|name| *name == part.name))
        };
        let role = match parts.is_empty() {
            true => gtk4::AccessibleRole::Img,
            false => gtk4::AccessibleRole::RadioGroup,
        };
        // A group that loses its last part stays until that is gone.
        let group = (!parts.is_empty()).then(|| self.layer(role));
        while places.borrow().len() < parts.len() {
            let place: Place = glib::Object::new();
            place.set_focusable(true);
            place.tell_chosen();
            if let Some(group) = &group {
                place.set_parent(group);
            }
            places.borrow_mut().push(place);
        }
        let superfluous = places.borrow_mut().split_off(parts.len());
        let count = i32::try_from(parts.len()).unwrap_or(i32::MAX);
        let mut has_moved = !is_same;
        for (place, (widget, part)) in (1..).zip(places.borrow().iter().zip(parts)) {
            has_moved |= widget.take(part);
            if !is_same {
                widget.update_relation(&[
                    accessible::Relation::PosInSet(place),
                    accessible::Relation::SetSize(count),
                ]);
            }
        }
        self.set_value(value);
        // It stays in the canvas: on the chosen part, or on the first one.
        if had_focus
            && !is_same
            && !self.take_focus()
            && let Some(root) = self.root()
        {
            root.set_focus(None::<&Widget>);
        }
        for place in superfluous {
            place.unparent();
        }
        let layer = self.layer(role);
        if has_moved {
            layer.queue_allocate();
        }
    }

    fn set_value(&self, value: &str) {
        value.clone_into(&mut self.imp().value.borrow_mut());
        for part in &*self.imp().parts.borrow() {
            let is_chosen = *part.imp().name.borrow() == value;
            part.set_chosen(is_chosen);
        }
    }

    fn chosen(&self) -> Option<Place> {
        let parts = self.imp().parts.borrow();
        parts
            .iter()
            .find(|part| part.imp().is_chosen.get())
            .cloned()
    }

    /// Where the keyboard focus is among the parts.
    fn focused(&self) -> Option<usize> {
        self.imp()
            .parts
            .borrow()
            .iter()
            .position(|part| part.is_focus())
    }

    /// Gives the focus to the part that Tab goes to: the chosen one, or else the first.
    fn take_focus(&self) -> bool {
        let first = || self.imp().parts.borrow().first().cloned();
        self.chosen()
            .or_else(first)
            .is_some_and(|part| part.grab_focus())
    }

    /// Tab and the arrow keys, as in a RadioGroup, whether the focus is in the canvas or
    /// comes to it.
    fn move_focus(&self, direction: gtk4::DirectionType) -> bool {
        use gtk4::DirectionType::{Down, Left, Right, TabBackward, TabForward, Up};
        let Some(place) = self.focused() else {
            return self.take_focus();
        };
        let next = match direction {
            TabForward | TabBackward => return false,
            Up | Left => place.checked_sub(1),
            Down | Right => place.checked_add(1),
            _ => None,
        };
        let part = next.and_then(|next| self.imp().parts.borrow().get(next).cloned());
        match part {
            Some(part) => {
                part.grab_focus();
                self.choose(&part.name());
                true
            }
            None => self.keynav_failed(direction),
        }
    }

    /// The user chooses a part.
    fn choose(&self, name: &str) {
        if let Some(drawing) = self.drawing() {
            drawing.choose(name);
        }
    }

    /// The uppermost part at this place, which may lie beyond the canvas while the button of
    /// the mouse is held. There is none then.
    fn part_at(&self, x: f64, y: f64) -> Option<Place> {
        if !self.contains(x, y) {
            return None;
        }
        let parts = self.imp().parts.borrow();
        let is_there = |part: &&Place| {
            let [left, top, width, height] = part.imp().frame.get();
            (left..left + width).contains(&x) && (top..top + height).contains(&y)
        };
        parts.iter().rev().find(is_there).cloned()
    }
}

impl Place {
    fn name(&self) -> String {
        self.imp().name.borrow().clone()
    }

    /// Becomes this part, and returns whether it has another frame.
    fn take(&self, part: Part) -> bool {
        let own = self.imp();
        own.name.replace(part.name);
        if own.text.replace(part.text.clone()) != part.text {
            let text = without_nul(&part.text);
            self.update_property(&[accessible::Property::Label(&text)]);
        }
        let frame = [part.x, part.y, part.width, part.height];
        own.frame.replace(frame) != frame
    }

    fn set_chosen(&self, is_chosen: bool) {
        if self.imp().is_chosen.replace(is_chosen) != is_chosen {
            self.tell_chosen();
        }
    }

    fn tell_chosen(&self) {
        let state = match self.imp().is_chosen.get() {
            true => gtk4::AccessibleTristate::True,
            false => gtk4::AccessibleTristate::False,
        };
        self.update_state(&[accessible::State::Checked(state)]);
    }

    fn allocate_own(&self) {
        let [x, y, width, height] = self.imp().frame.get();
        // GTK wants to be asked before it is told.
        self.measure(gtk4::Orientation::Horizontal, -1);
        let place = gsk::Transform::new().translate(&graphene::Point::new(x as f32, y as f32));
        let whole = |length: f64| length.round() as i32;
        self.allocate(whole(width), whole(height), -1, Some(place));
    }
}

fn rect([x, y, width, height]: [f64; 4]) -> graphene::Rect {
    graphene::Rect::new(x as f32, y as f32, width as f32, height as f32)
}

/// The text without what ends it in C.
fn without_nul(text: &str) -> String {
    text.replace('\0', "")
}

/// A text in the font of a Label, or in another size of it, in logical pixels.
fn layout(canvas: &Canvas, text: &str, size: f64) -> pango::Layout {
    let layout = canvas.create_pango_layout(Some(&without_nul(text)));
    if size > 0.0 {
        let mut font = layout.context().font_description().unwrap_or_default();
        font.set_absolute_size(size * f64::from(pango::SCALE));
        layout.set_font_description(Some(&font));
    }
    layout
}

/// The names that a theme has for a colour, the best one first.
const ACCENT: [&str; 2] = ["accent_bg_color", "theme_selected_bg_color"];
const BACKGROUND: [&str; 2] = ["window_bg_color", "theme_bg_color"];
const SEPARATOR: [&str; 1] = ["borders"];

// GTK has no other way to a colour of the theme that no property of the widget has.
#[allow(deprecated)]
fn named(widget: &impl IsA<Widget>, names: &[&str]) -> Option<gdk::RGBA> {
    let style = widget.style_context();
    names.iter().find_map(|name| style.lookup_color(name))
}

/// The colours of the present look.
struct Palette {
    is_dark: bool,
    /// Accent, text, muted, background and separator.
    roles: [gdk::RGBA; 5],
}

impl Palette {
    fn of(canvas: &Canvas) -> Palette {
        let text = canvas.color();
        let faint = |part: f32| text.with_alpha(text.alpha() * part);
        let background = match is_light(&text) {
            true => gdk::RGBA::BLACK,
            false => gdk::RGBA::WHITE,
        };
        Palette {
            is_dark: is_light(&text),
            roles: [
                named(canvas, &ACCENT).unwrap_or(text),
                text,
                // As the class `dim-label` of GTK.
                faint(0.55),
                named(canvas, &BACKGROUND).unwrap_or(background),
                named(canvas, &SEPARATOR).unwrap_or(faint(0.15)),
            ],
        }
    }

    fn color(&self, [light, dark]: [ShapeColor; 2], opacity: f64) -> gdk::RGBA {
        let color = match if self.is_dark { dark } else { light } {
            // The drawing was refused if there is no such role.
            ShapeColor::Role(role) => {
                let role = self.roles.get(role.saturating_sub(1) as usize);
                role.copied().unwrap_or(gdk::RGBA::TRANSPARENT)
            }
            ShapeColor::Rgba(code) => {
                let [red, green, blue, alpha] =
                    code.to_be_bytes().map(|part| f32::from(part) / 255.0);
                gdk::RGBA::new(red, green, blue, alpha)
            }
        };
        color.with_alpha(color.alpha() * opacity.clamp(0.0, 1.0) as f32)
    }
}

fn is_light(color: &gdk::RGBA) -> bool {
    0.299 * color.red() + 0.587 * color.green() + 0.114 * color.blue() > 0.5
}

fn draw(canvas: &Canvas, snapshot: &gtk4::Snapshot, shapes: &[CanvasShape]) {
    let palette = Palette::of(canvas);
    let size = canvas.imp().size.get().unwrap_or_default().map(f64::from);
    let whole = rect([0.0, 0.0, size[0], size[1]]);
    snapshot.push_clip(&whole);
    for shape in shapes {
        match *shape {
            CanvasShape::Rect {
                color,
                opacity,
                width,
                frame,
            } => rounded(snapshot, &palette.color(color, opacity), width, frame, 0.0),
            CanvasShape::RoundRect {
                color,
                opacity,
                width,
                frame,
                radius,
            } => rounded(
                snapshot,
                &palette.color(color, opacity),
                width,
                frame,
                radius,
            ),
            CanvasShape::Circle {
                color,
                opacity,
                width,
                center: [x, y],
                radius,
            } => {
                let frame = [x - radius, y - radius, 2.0 * radius, 2.0 * radius];
                rounded(
                    snapshot,
                    &palette.color(color, opacity),
                    width,
                    frame,
                    radius,
                );
            }
            CanvasShape::Polyline {
                color,
                opacity,
                width,
                ref points,
            } => {
                let color = palette.color(color, opacity);
                lines(snapshot, &color, width, points, false);
            }
            CanvasShape::Polygon {
                color,
                opacity,
                width,
                ref points,
            } => {
                let color = palette.color(color, opacity);
                lines(snapshot, &color, width, points, true);
            }
            CanvasShape::Text {
                color,
                opacity,
                width,
                at: [x, y],
                size: font,
                ref text,
            } => {
                let layout = layout(canvas, text, font);
                let color = palette.color(color, opacity);
                let wider = around_letters(&layout, [x, y], size);
                if let Some(wider) = &wider {
                    snapshot.pop();
                    snapshot.push_clip(wider);
                }
                snapshot.save();
                snapshot.translate(&graphene::Point::new(x as f32, y as f32));
                if width < 0.0 {
                    snapshot.append_layout(&layout, &color);
                } else {
                    let path = gsk::PathBuilder::new();
                    path.add_layout(&layout);
                    stroke(snapshot, &path.to_path(), width, &color);
                }
                snapshot.restore();
                if wider.is_some() {
                    snapshot.pop();
                    snapshot.push_clip(&whole);
                }
            }
            CanvasShape::Part { .. } => {}
        }
    }
    snapshot.pop();
}

/// What is seen of a text at this place in a canvas of this size, if that is more than the
/// canvas. A letter may be larger than the room that it has in its line: a J begins before it.
/// A Label shows that, and so does the canvas, on each side where the text itself is inside.
fn around_letters(
    layout: &pango::Layout,
    [x, y]: [f64; 2],
    [width, height]: [f64; 2],
) -> Option<graphene::Rect> {
    let (ink, room) = layout.extents();
    let edges = |of: pango::Rectangle| {
        let [left, top, width, height] = [of.x(), of.y(), of.width(), of.height()]
            .map(|units| f64::from(units) / f64::from(pango::SCALE));
        let (right, bottom) = (left + width, top + height);
        [x + left, y + top, x + right, y + bottom]
    };
    let (ink, room) = (edges(ink), edges(room));
    // The smallest part that Pango counts is no reason to cut something off.
    let is_inside = |far: f64, end: f64| far <= end + 1.0 / f64::from(pango::SCALE);
    // One more pixel for the smooth edge.
    let before = |at: usize| match room[at] >= 0.0 && ink[at] < 0.0 {
        true => ink[at].floor() - 1.0,
        false => 0.0,
    };
    let after = |at: usize, end: f64| match is_inside(room[at], end) && ink[at] > end {
        true => ink[at].ceil() + 1.0,
        false => end,
    };
    let [left, top] = [before(0), before(1)];
    let [right, bottom] = [after(2, width), after(3, height)];
    let is_wider = left < 0.0 || top < 0.0 || right > width || bottom > height;
    is_wider.then(|| rect([left, top, right - left, bottom - top]))
}

/// A rectangle, whose corners may be so round that it is a circle.
fn rounded(
    snapshot: &gtk4::Snapshot,
    color: &gdk::RGBA,
    line: f64,
    [x, y, width, height]: [f64; 4],
    radius: f64,
) {
    if width < 0.0 || height < 0.0 || radius < 0.0 {
        return;
    }
    let radius = radius.min(width.min(height) / 2.0);
    if line < 0.0 {
        let frame = rect([x, y, width, height]);
        if radius > 0.0 {
            snapshot.push_rounded_clip(&gsk::RoundedRect::from_rect(frame, radius as f32));
            snapshot.append_color(color, &frame);
            snapshot.pop();
        } else {
            snapshot.append_color(color, &frame);
        }
    } else if line > 0.0 {
        // The line lies on the edge, and a border inside of it.
        let half = line / 2.0;
        let around = rect([x - half, y - half, width + line, height + line]);
        let radius = if radius > 0.0 { radius + half } else { 0.0 };
        let around = gsk::RoundedRect::from_rect(around, radius as f32);
        snapshot.append_border(&around, &[line as f32; 4], &[*color; 4]);
    }
}

fn lines(
    snapshot: &gtk4::Snapshot,
    color: &gdk::RGBA,
    line: f64,
    points: &[[f64; 2]],
    is_closed: bool,
) {
    let path = gsk::PathBuilder::new();
    for (at, [x, y]) in points.iter().enumerate() {
        match at {
            0 => path.move_to(*x as f32, *y as f32),
            _ => path.line_to(*x as f32, *y as f32),
        }
    }
    if is_closed && !points.is_empty() {
        path.close();
    }
    if line < 0.0 {
        snapshot.append_fill(&path.to_path(), gsk::FillRule::Winding, color);
    } else {
        stroke(snapshot, &path.to_path(), line, color);
    }
}

fn stroke(snapshot: &gtk4::Snapshot, path: &gsk::Path, line: f64, color: &gdk::RGBA) {
    if line > 0.0 {
        let stroke = gsk::Stroke::new(line as f32);
        stroke.set_line_join(gsk::LineJoin::Round);
        snapshot.append_stroke(path, &stroke, color);
    }
}

#[cfg(test)]
#[path = "gtk_tests.rs"]
mod tests;
