//! A Window in a widget of another application (architecture, section 6, "The other
//! direction"): the content area of the Window is in a [`Shell`], which the application
//! puts into its own window.
//!
//! The backend holds the content and not the shell, so the shell ends with the window
//! around it. Then the Window closes. When the Window goes first, the shell stays, empty.

use std::cell::{Cell, OnceCell, RefCell};
use std::rc::{Rc, Weak};

use gtk4::prelude::*;
use gtk4::subclass::prelude::*;
use gtk4::{gdk, glib};
use nativane_core::{Application, NodeId, RootSizes, UsageError, WidgetKind};

use crate::backend::{Shared, ceil, leave_to_loop};
use crate::container::Container;
use crate::controls;

/// How many answers about the size are looked at after a turn. GTK keeps fewer.
const ANSWERS: usize = 8;

/// A Window that is embedded.
pub(crate) struct Embedded {
    shell: glib::WeakRef<Shell>,
    content: Container,
    /// What GTK was told about the size since it was last asked to ask again, each with
    /// the width of the question.
    answers: Vec<(Option<i32>, RootSizes)>,
    /// The font at its place, which the measurements are for.
    font: Option<String>,
}

mod imp {
    use super::*;

    /// What is listened to in the window around.
    struct Around {
        window: glib::WeakRef<gtk4::Window>,
        follower: glib::SignalHandlerId,
        /// For Tab while nothing in the window has the focus.
        keys: gtk4::EventControllerKey,
    }

    #[derive(Default)]
    pub struct Shell {
        pub(super) node: OnceCell<(Weak<Shared>, NodeId)>,
        /// The window around it, whose focus is followed. It holds this widget, so a
        /// reference would keep both for ever.
        window: RefCell<Option<Around>>,
        /// The clock of that window, by which it is known what is drawn.
        clock: RefCell<Option<(gdk::FrameClock, Vec<glib::SignalHandlerId>)>>,
        is_map_noted: Cell<bool>,
        /// Itself, until it has a parent, if nobody else may hold it before.
        kept: RefCell<Option<super::Shell>>,
        was_kept: Cell<bool>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Shell {
        const NAME: &'static str = "NativaneEmbeddedWindow";
        type Type = super::Shell;
        type ParentType = gtk4::Widget;

        fn class_init(class: &mut Self::Class) {
            class.set_layout_manager_type::<gtk4::BinLayout>();
            class.set_accessible_role(gtk4::AccessibleRole::Group);
        }
    }

    impl ObjectImpl for Shell {
        fn constructed(&self) {
            self.parent_constructed();
            self.obj().connect_scale_factor_notify(|shell| {
                shell.imp().later(|shared, _| shared.fonts_changed());
            });
        }

        /// Nobody has it any more.
        fn dispose(&self) {
            while let Some(child) = self.obj().first_child() {
                child.unparent();
            }
            self.later(|shared, node| {
                let is_embedded = shared.embedded.borrow().contains_key(&node);
                if is_embedded {
                    shared.sink.close(node);
                }
            });
        }
    }

    impl WidgetImpl for Shell {
        /// The content decides, and says when the focus leaves it.
        fn focus(&self, direction: gtk4::DirectionType) -> bool {
            let content = self.obj().first_child();
            content.is_some_and(|content| content.child_focus(direction))
        }

        fn grab_focus(&self) -> bool {
            self.obj().child_focus(gtk4::DirectionType::TabForward)
        }

        fn root(&self) {
            self.parent_root();
            let window = self.obj().root().and_downcast::<gtk4::Window>();
            if let Some((window, (shared, node))) = window.zip(self.node.get()) {
                let node = *node;
                let weak = shared.clone();
                let follower = window.connect_focus_widget_notify(move |window| {
                    if let Some(shared) = weak.upgrade() {
                        if gtk4::prelude::GtkWindowExt::focus(window).is_some() {
                            shared.sink.focus_gained(node);
                        }
                        shared.show_focus(window);
                    }
                });
                let weak = shared.clone();
                let keys = gtk4::EventControllerKey::new();
                keys.set_propagation_phase(gtk4::PropagationPhase::Capture);
                keys.connect_key_pressed(move |keys, key, _, modifiers| {
                    let window = keys.widget().and_downcast::<gtk4::Window>();
                    let is_taken = weak.upgrade().zip(window).is_some_and(|(shared, window)| {
                        shared.tab_pressed(node, &window, key, modifiers)
                    });
                    match is_taken {
                        true => glib::Propagation::Stop,
                        false => glib::Propagation::Proceed,
                    }
                });
                window.add_controller(keys.clone());
                self.window.replace(Some(Around {
                    window: window.downgrade(),
                    follower,
                    keys,
                }));
            }
            // The rules of style sheets go by what is around a control.
            self.later(|shared, node| {
                shared.lay_dialogs_over(node);
                shared.fonts_changed();
            });
        }

        fn unroot(&self) {
            if let Some(around) = self.window.take()
                && let Some(window) = around.window.upgrade()
            {
                window.disconnect(around.follower);
                window.remove_controller(&around.keys);
            }
            self.parent_unroot();
        }

        fn realize(&self) {
            self.parent_realize();
            if let Some((shared, node)) = self.node.get()
                && let Some(shared) = shared.upgrade()
            {
                self.clock.replace(shared.follow(*node, &*self.obj()));
            }
        }

        fn unrealize(&self) {
            // The clock is that of the window, which may stay.
            if let Some((clock, followers)) = self.clock.take() {
                followers.into_iter().for_each(|id| clock.disconnect(id));
            }
            self.parent_unrealize();
        }

        fn map(&self) {
            self.parent_map();
            self.mapped();
        }

        fn unmap(&self) {
            self.parent_unmap();
            self.mapped();
        }
    }

    impl Shell {
        /// Once, as from then on it is held like any other widget.
        pub(super) fn keep_until_placed(&self) {
            let shell = self.obj();
            if self.was_kept.replace(true) || shell.parent().is_some() {
                return;
            }
            self.kept.replace(Some(shell.clone()));
            shell.connect_parent_notify(|shell| {
                if shell.parent().is_some() {
                    shell.imp().let_go();
                }
            });
        }

        pub(super) fn let_go(&self) {
            // Not borrowed any more, as it may end with this.
            let kept = self.kept.take();
            drop(kept);
        }

        /// GTK does not bear changes of widgets in these functions.
        fn later(&self, work: impl FnOnce(&Shared, NodeId) + 'static) {
            if let Some((shared, node)) = self.node.get()
                && let Some(shared) = shared.upgrade()
            {
                let node = *node;
                shared.later(move |shared| work(shared, node));
            }
        }

        /// The Dialogs over the Window come and go with it.
        fn mapped(&self) {
            if self.is_map_noted.replace(true) {
                return;
            }
            let shell = self.obj().downgrade();
            self.later(move |shared, node| {
                if let Some(shell) = shell.upgrade() {
                    shell.imp().is_map_noted.set(false);
                }
                shared.outdate(node);
                shared.busy(|| shared.follow_dialogs());
            });
        }
    }
}

glib::wrapper! {
    /// The widget that the application around gets. It has the content area of the Window
    /// in it for as long as that exists.
    pub struct Shell(ObjectSubclass<imp::Shell>)
        @extends gtk4::Widget,
        @implements gtk4::Accessible, gtk4::Buildable, gtk4::ConstraintTarget;
}

/// See [`widget`](crate::widget).
pub(crate) fn widget(app: &Application, window: NodeId) -> Result<gtk4::Widget, UsageError> {
    let shared = Shared::of(app)?;
    if app.kind(window)? != WidgetKind::Window {
        return Err(UsageError::NotEmbeddable("it is no Window"));
    }
    if let Some(embedded) = shared.embedded.borrow().get(&window) {
        let shell = embedded.shell.upgrade().map(|shell| shell.upcast());
        return shell.ok_or(UsageError::NotEmbeddable("nobody has kept its widget"));
    }
    if shared.kind(window).is_some() {
        let reason = "it is in a window of its own already";
        return Err(UsageError::NotEmbeddable(reason));
    }
    let shell: Shell = glib::Object::new();
    // Cannot fail, the shell is new.
    let _ = shell.imp().node.set((Rc::downgrade(&shared), window));
    let content = controls::create_embedded(&Rc::downgrade(&shared), window);
    content.set_parent(&shell);
    // What does not fit is cut off here and does not lie over a neighbour.
    shell.set_overflow(gtk4::Overflow::Hidden);
    let embedded = Embedded {
        shell: shell.downgrade(),
        content,
        answers: Vec::new(),
        font: None,
    };
    shared.embedded.borrow_mut().insert(window, embedded);
    Ok(shell.upcast())
}

/// See [`widget_to_place`](crate::widget_to_place).
pub(crate) fn widget_to_place(
    app: &Application,
    window: NodeId,
) -> Result<gtk4::Widget, UsageError> {
    let widget = widget(app, window)?;
    if let Some(shell) = widget.downcast_ref::<Shell>() {
        shell.imp().keep_until_placed();
    }
    Ok(widget)
}

impl Embedded {
    /// Takes the content out of the shell. GTK does not bear that inside some of its
    /// signals, and the application may end in one, so the loop does it.
    pub(crate) fn end(self) {
        leave_to_loop(move || {
            controls::take_focus_from(self.content.upcast_ref());
            if self.content.parent().is_some() {
                self.content.unparent();
            }
            if let Some(shell) = self.shell.upgrade() {
                shell.imp().let_go();
            }
        });
    }
}

impl Shared {
    /// The content area of an embedded Window.
    pub fn embedded_content(&self, window: NodeId) -> Option<Container> {
        let embedded = self.embedded.borrow();
        embedded
            .get(&window)
            .map(|embedded| embedded.content.clone())
    }

    /// What GTK is told about the size of an embedded Window: the least and the natural
    /// one, the height for a width.
    pub fn embedded_request(
        &self,
        window: NodeId,
        orientation: gtk4::Orientation,
        for_size: i32,
    ) -> (i32, i32) {
        self.follow_font(window);
        let is_width = orientation == gtk4::Orientation::Horizontal;
        let width = (!is_width && for_size >= 0).then_some(for_size);
        let known = {
            let embedded = self.embedded.borrow();
            let answers = embedded.get(&window).map(|embedded| &embedded.answers);
            let known = answers.and_then(|all| all.iter().find(|(at, _)| *at == width));
            known.map(|(_, sizes)| *sizes)
        };
        let sizes = known.or_else(|| {
            let sizes = self.sink.measure_root(window, width.map(f64::from));
            if let Some(sizes) = sizes {
                if let Some(embedded) = self.embedded.borrow_mut().get_mut(&window) {
                    embedded.answers.truncate(ANSWERS - 1);
                    embedded.answers.insert(0, (width, sizes));
                }
            } else {
                // GTK would keep the answer.
                self.later(move |shared| shared.ask_again(window));
            }
            sizes
        });
        let sizes = sizes.unwrap_or_default();
        match is_width {
            true => (ceil(sizes.min.width), ceil(sizes.natural.width)),
            false => (ceil(sizes.min.height), ceil(sizes.natural.height)),
        }
    }

    /// Has everything measured again if the font is another one than before. GTK asks for
    /// the size then, as for every change of a style that may change it.
    fn follow_font(&self, window: NodeId) {
        let Some(content) = self.embedded_content(window) else {
            return;
        };
        let font = content.pango_context().font_description();
        let font = font.map(|font| font.to_string());
        let before = {
            let mut embedded = self.embedded.borrow_mut();
            let entry = embedded.get_mut(&window);
            entry.and_then(|entry| std::mem::replace(&mut entry.font, font.clone()))
        };
        if before.is_some() && before != font {
            self.later(Shared::fonts_changed);
        }
    }

    /// Has GTK ask for the size of an embedded Window again.
    pub fn ask_again(&self, window: NodeId) {
        let content = {
            let mut embedded = self.embedded.borrow_mut();
            embedded.get_mut(&window).map(|embedded| {
                embedded.answers.clear();
                embedded.content.clone()
            })
        };
        if let Some(content) = content {
            content.queue_resize();
        }
    }

    /// After a turn: has GTK ask again where an answer would be another one now.
    pub fn follow_embedded_sizes(&self) {
        let answers: Vec<_> = {
            let embedded = self.embedded.borrow();
            let answers = embedded
                .iter()
                .map(|(window, e)| (*window, e.answers.clone()));
            answers.collect()
        };
        for (window, answers) in answers {
            let is_other = |(width, sizes): &(Option<i32>, RootSizes)| {
                let now = self.sink.measure_root(window, width.map(f64::from));
                now.is_none_or(|now| now != *sizes)
            };
            if answers.iter().any(is_other) {
                self.ask_again(window);
            }
        }
    }

    /// Embedded Windows that were destroyed before a turn has created them. The core
    /// never mentions those.
    pub fn drop_unused_embedded(&self) {
        let unused: Vec<Embedded> = {
            let nodes = self.nodes.borrow();
            let mut embedded = self.embedded.borrow_mut();
            let unused = embedded.extract_if(|window, _| !nodes.contains_key(window));
            unused.map(|(_, embedded)| embedded).collect()
        };
        unused.into_iter().for_each(Embedded::end);
    }
}
