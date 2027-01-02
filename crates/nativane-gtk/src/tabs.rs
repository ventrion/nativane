//! The control of Tabs: a GtkNotebook inside a widget of our own, which cuts it off
//! where the frame is smaller than GTK lets a notebook be.
//!
//! The page of the notebook is what the core has said or what the user has chosen,
//! whichever came last. GTK goes to another one by itself when a page is taken out or
//! hidden, which is taken back. A page that is disabled GTK would show like any other,
//! so what the user does to the tabs is carried out here: a click, the arrows, Home and
//! End, and Ctrl with Page Up and Page Down pass over it. This also keeps the focus on
//! the tabs, from where GTK moves it into the page that comes.

use gtk4::prelude::*;
use gtk4::subclass::prelude::*;
use gtk4::{accessible, glib, graphene};
use nativane_core::Insets;

use crate::controls::{describe_one, keep_left_to_right, left_to_right};
use crate::ours::Ours;

mod imp {
    use std::cell::{Cell, OnceCell, RefCell};

    use gtk4::glib;
    use gtk4::prelude::*;
    use gtk4::subclass::prelude::*;

    #[derive(Default)]
    pub struct Tabs {
        pub notebook: gtk4::Notebook,
        /// The page that is to be shown.
        pub page: RefCell<Option<gtk4::Widget>>,
        /// What screen readers call the tab of each page, and what else they say of it.
        pub names: RefCell<Vec<(gtk4::Widget, [String; 2])>>,
        /// Set while the control is written, so that nothing is heard of it.
        pub is_writing: Cell<bool>,
        pub report: OnceCell<Box<dyn Fn()>>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Tabs {
        const NAME: &'static str = "NativaneTabs";
        type Type = super::Tabs;
        type ParentType = gtk4::Widget;
    }

    impl ObjectImpl for Tabs {
        fn dispose(&self) {
            // GTK goes from page to page while it takes them all out.
            self.is_writing.set(true);
            self.notebook.unparent();
        }
    }

    impl WidgetImpl for Tabs {
        fn measure(&self, orientation: gtk4::Orientation, for_size: i32) -> (i32, i32, i32, i32) {
            let (min, natural, ..) = self.notebook.measure(orientation, for_size.max(-1));
            // The core has asked for the size already, see `Tabs::row_width`.
            (0, natural.max(min), -1, -1)
        }

        fn size_allocate(&self, width: i32, height: i32, _: i32) {
            let (min_width, ..) = self.notebook.measure(gtk4::Orientation::Horizontal, -1);
            let width = width.max(min_width);
            let (min_height, ..) = self.notebook.measure(gtk4::Orientation::Vertical, width);
            let place = gtk4::Allocation::new(0, 0, width, height.max(min_height));
            self.notebook.size_allocate(&place, -1);
        }

        fn focus(&self, direction: gtk4::DirectionType) -> bool {
            use gtk4::DirectionType::{Left, Right};
            if !self.obj().has_pages() {
                return false;
            }
            let is_on_tabs = self.notebook.is_focus();
            match direction {
                Left | Right if is_on_tabs => {
                    self.obj().step(direction == Right);
                    true
                }
                _ => self.notebook.child_focus(direction),
            }
        }
    }
}

glib::wrapper! {
    pub struct Tabs(ObjectSubclass<imp::Tabs>)
        @extends gtk4::Widget,
        @implements gtk4::Accessible, gtk4::Buildable, gtk4::ConstraintTarget;
}

/// What a notebook has around its tabs and its pages.
struct Edges {
    /// Above, below and at each side of the row of tabs with the page.
    frame: [f64; 2],
    /// Beside the tabs in their row, with the frame.
    beside_tabs: i32,
}

impl Edges {
    fn measure() -> Edges {
        const PAGE: i32 = 1000;
        thread_local! {
            static MODEL: Ours<(gtk4::Notebook, gtk4::Box)> = {
                let notebook = gtk4::Notebook::new();
                let page = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
                notebook.append_page(&page, Some(&gtk4::Label::new(Some("x"))));
                Ours::new((notebook, page))
            };
        }
        MODEL.with(|model| {
            let (notebook, page) = &**model;
            let size = |widget: &gtk4::Widget, orientation| widget.measure(orientation, -1).0;
            let (across, along) = (gtk4::Orientation::Horizontal, gtk4::Orientation::Vertical);
            let whole = notebook.upcast_ref();
            let tab = tab_of(notebook, page.upcast_ref());
            page.set_size_request(-1, -1);
            let tab = tab.map_or(0, |tab| size(&tab, across));
            let beside_tabs = size(whole, across) - tab;
            let row = notebook.first_child().map_or(0, |row| size(&row, along));
            let vertical = size(whole, along) - row;
            page.set_size_request(PAGE, -1);
            let horizontal = size(whole, across) - PAGE;
            Edges {
                frame: [vertical, horizontal].map(|both| f64::from(both.max(0)) / 2.0),
                beside_tabs,
            }
        })
    }
}

/// The widget that GTK has made around the label of a page.
fn tab_of(notebook: &gtk4::Notebook, page: &gtk4::Widget) -> Option<gtk4::Widget> {
    notebook.tab_label(page)?.parent()
}

impl Tabs {
    /// `report` is called when the user has chosen a page.
    pub(crate) fn new(report: impl Fn() + 'static) -> Tabs {
        let tabs: Tabs = glib::Object::new();
        // Cannot fail, the control is new.
        let _ = tabs.imp().report.set(Box::new(report));
        tabs.set_overflow(gtk4::Overflow::Hidden);
        let notebook = tabs.notebook();
        notebook.set_scrollable(true);
        notebook.set_parent(&tabs);
        let weak = tabs.downgrade();
        notebook.connect_switch_page(move |notebook, page, _| {
            if let Some(tabs) = weak.upgrade()
                && !tabs.goes_to(page)
            {
                notebook.stop_signal_emission_by_name("switch-page");
            }
        });
        // Ctrl with Page Up and Page Down, from the page too.
        let weak = tabs.downgrade();
        notebook.connect_change_current_page(move |notebook, by| {
            notebook.stop_signal_emission_by_name("change-current-page");
            weak.upgrade().inspect(|tabs| tabs.step(by > 0));
            true
        });
        // Home and End.
        let weak = tabs.downgrade();
        notebook.connect_focus_tab(move |notebook, end| {
            let Some(tabs) = weak.upgrade().filter(|_| notebook.is_focus()) else {
                return false;
            };
            notebook.stop_signal_emission_by_name("focus-tab");
            let mut open = tabs.pages().into_iter().filter(is_open);
            let page = match end {
                gtk4::NotebookTab::Last => open.next_back(),
                _ => open.next(),
            };
            page.inspect(|page| tabs.choose(page));
            true
        });
        let click = gtk4::GestureClick::new();
        click.set_propagation_phase(gtk4::PropagationPhase::Capture);
        let weak = tabs.downgrade();
        click.connect_pressed(move |click, _, x, y| {
            if weak.upgrade().is_some_and(|tabs| tabs.pressed(x, y)) {
                click.set_state(gtk4::EventSequenceState::Claimed);
            }
        });
        tabs.add_controller(click);
        tabs
    }

    /// What takes the focus while it is on the tabs.
    pub(crate) fn notebook(&self) -> &gtk4::Notebook {
        &self.imp().notebook
    }

    fn row(&self) -> Option<gtk4::Widget> {
        self.notebook().first_child()
    }

    fn pages(&self) -> Vec<gtk4::Widget> {
        let notebook = self.notebook();
        let pages = 0..notebook.n_pages();
        pages.filter_map(|n| notebook.nth_page(Some(n))).collect()
    }

    /// The page that is shown.
    pub(crate) fn page(&self) -> Option<gtk4::Widget> {
        self.imp().page.borrow().clone()
    }

    pub(crate) fn insert(&self, page: &gtk4::Widget, index: usize) {
        let label = gtk4::Label::new(None);
        self.change(|| {
            let index = u32::try_from(index).ok();
            self.notebook().insert_page(page, Some(&label), index);
        });
        self.row().inspect(keep_left_to_right);
    }

    pub(crate) fn remove(&self, page: &gtk4::Widget) {
        self.imp()
            .names
            .borrow_mut()
            .retain(|(named, _)| named != page);
        self.change(|| {
            let notebook = self.notebook();
            notebook.remove_page(notebook.page_num(page));
        });
    }

    /// Runs what may have GTK show another page, and goes back to the right one.
    pub(crate) fn change(&self, work: impl FnOnce()) {
        let is_writing = self.imp().is_writing.replace(true);
        work();
        self.go_back();
        self.imp().is_writing.set(is_writing);
        // GTK has numbered the tabs, and named them by that.
        self.name_tabs();
    }

    fn go_back(&self) {
        let notebook = self.notebook();
        let place = self.page().and_then(|page| notebook.page_num(&page));
        if place.is_some() {
            notebook.set_current_page(place);
        }
    }

    /// Shows a page without a report.
    pub(crate) fn show(&self, page: Option<gtk4::Widget>) {
        if self.page() != page {
            self.leave_page();
        }
        let is_empty = page.is_none();
        self.imp().page.replace(page);
        self.change(|| {});
        if is_empty && self.notebook().is_focus() {
            let window = self.root().and_downcast::<gtk4::Window>();
            window.inspect(|w| gtk4::prelude::GtkWindowExt::set_focus(w, None::<&gtk4::Widget>));
        }
    }

    /// The focus of the page that goes is that of the tabs. Before GTK hands it on.
    fn leave_page(&self) {
        let window = self.root().and_downcast::<gtk4::Window>();
        let focus = window.and_then(|window| gtk4::prelude::GtkWindowExt::focus(&window));
        let page = self.page();
        if focus.is_some_and(|focus| page.is_some_and(|page| focus.is_ancestor(&page))) {
            self.notebook().grab_focus();
        }
    }

    /// GTK is about to show a page. Returns whether it may.
    fn goes_to(&self, page: &gtk4::Widget) -> bool {
        let imp = self.imp();
        if imp.is_writing.get() || self.page().as_ref() == Some(page) {
            return true;
        }
        if !is_open(page) {
            return false;
        }
        self.leave_page();
        imp.page.replace(Some(page.clone()));
        if let Some(report) = imp.report.get() {
            report();
        }
        true
    }

    /// Chooses a page as a click on its tab does.
    pub(crate) fn choose(&self, page: &gtk4::Widget) {
        let notebook = self.notebook();
        notebook.set_current_page(notebook.page_num(page));
    }

    /// Chooses the next page that is enabled, from the last one the first, like GTK.
    fn step(&self, is_forward: bool) {
        let mut pages = self.pages();
        if !is_forward {
            pages.reverse();
        }
        let shown = self.page();
        let place = pages.iter().position(|page| shown.as_ref() == Some(page));
        pages.rotate_left(place.map_or(0, |place| place + 1));
        if let Some(page) = pages.iter().find(|page| is_open(page)) {
            self.choose(page);
        }
    }

    /// The user presses the button of the mouse here. Returns whether that was on a tab,
    /// or on a button to scroll the tabs that would stop at a page that is disabled.
    fn pressed(&self, x: f64, y: f64) -> bool {
        let point = graphene::Point::new(x as f32, y as f32);
        let is_here = |widget: &gtk4::Widget| {
            let bounds = widget.compute_bounds(self);
            widget.is_mapped() && bounds.is_some_and(|bounds| bounds.contains_point(&point))
        };
        let notebook = self.notebook();
        let pages = self.pages();
        let is_tab = |page: &&gtk4::Widget| {
            let tab = tab_of(notebook, page);
            page.get_visible() && tab.is_some_and(|tab| is_here(&tab))
        };
        if let Some(page) = pages.iter().find(is_tab) {
            if is_open(page) {
                notebook.grab_focus();
                self.choose(page);
            }
            return true;
        }
        let row = self.row().and_then(|row| row.first_child());
        let mut in_row = std::iter::successors(
            row.and_then(|row| row.first_child()),
            WidgetExt::next_sibling,
        );
        let Some(button) = in_row.find(|child| child.is::<gtk4::Button>() && is_here(child)) else {
            return false;
        };
        let is_forward = button.has_css_class("up");
        let shown = self.page();
        let place = pages.iter().position(|page| shown.as_ref() == Some(page));
        let (before, after) = pages.split_at(place.unwrap_or(0));
        let mut there: Vec<_> = match is_forward {
            true => after.iter().skip(1).collect(),
            false => before.iter().rev().collect(),
        };
        there.retain(|page| page.get_visible());
        let is_stopped = there.first().is_some_and(|page| !is_open(page));
        if is_stopped {
            notebook.grab_focus();
            there
                .into_iter()
                .find(|page| is_open(page))
                .inspect(|page| self.choose(page));
        }
        is_stopped
    }

    /// Writes the text of a tab, and what assistive technology is told of it.
    pub(crate) fn dress(&self, page: &gtk4::Widget, text: &str, label: &str, description: &str) {
        let Some(shown) = self.notebook().tab_label(page) else {
            return;
        };
        if let Some(shown) = shown.downcast_ref::<gtk4::Label>() {
            shown.set_text(&left_to_right(text.to_owned()));
        }
        if let Some(tab) = shown.parent() {
            tab.set_sensitive(page.get_sensitive());
        }
        let name = if label.is_empty() { text } else { label };
        let mut names = self.imp().names.borrow_mut();
        names.retain(|(named, _)| named != page);
        names.push((page.clone(), [name.to_owned(), description.to_owned()]));
        drop(names);
        self.name_tabs();
    }

    fn name_tabs(&self) {
        let notebook = self.notebook();
        let names = self.imp().names.borrow();
        let visible = self.pages().into_iter().filter(WidgetExt::get_visible);
        let visible: Vec<_> = visible.collect();
        let count = i32::try_from(visible.len()).unwrap_or(i32::MAX);
        for (place, page) in (1..).zip(&visible) {
            let Some(tab) = tab_of(notebook, page) else {
                continue;
            };
            if let Some((_, [name, description])) = names.iter().find(|(named, _)| named == page) {
                describe_one(&tab, name, description);
                // By which GTK names the tab.
                notebook.tab_label(page).inspect(|label| {
                    label.update_property(&[accessible::Property::Label(name)]);
                });
            }
            tab.update_relation(&[
                accessible::Relation::PosInSet(place),
                accessible::Relation::SetSize(count),
            ]);
        }
    }

    /// The list of the tabs, and what has the focus on them: both have the name.
    pub(crate) fn told(&self) -> Vec<gtk4::Widget> {
        let list = self.row().and_then(|row| row.first_child());
        let notebook = self.notebook().clone().upcast();
        std::iter::once(notebook).chain(list).collect()
    }

    /// Whether there is a page, and with it a tab for the focus.
    pub(crate) fn has_pages(&self) -> bool {
        self.pages().iter().any(WidgetExt::get_visible)
    }

    /// The row of tabs and the frame around the pages.
    pub(crate) fn insets(&self) -> Insets {
        let [vertical, horizontal] = Edges::measure().frame;
        let row = self.row().map_or(0, |row| {
            let (_, natural, ..) = row.measure(gtk4::Orientation::Vertical, -1);
            natural
        });
        let top = vertical + f64::from(row);
        Insets::new(top, horizontal, vertical, horizontal).unwrap_or_default()
    }

    /// How wide all tabs are side by side. GTK itself is content with the widest one and
    /// the buttons that scroll them.
    pub(crate) fn row_width(&self) -> i32 {
        let shown = self.pages().into_iter().filter(WidgetExt::get_visible);
        let tabs = shown.filter_map(|page| tab_of(self.notebook(), &page));
        let widths = tabs.map(|tab| tab.measure(gtk4::Orientation::Horizontal, -1).0);
        widths.sum::<i32>() + Edges::measure().beside_tabs
    }

    /// Where the row of tabs is.
    pub(crate) fn row_bounds(&self) -> Option<graphene::Rect> {
        self.row()?.compute_bounds(self)
    }
}

/// Whether the user may choose a page.
fn is_open(page: &gtk4::Widget) -> bool {
    page.get_visible() && page.get_sensitive()
}

/// The Tabs on the screen that have a widget on one of their pages, but do not show that
/// one. `None` if anything else hides it.
pub(crate) fn hiding(widget: &gtk4::Widget) -> Option<Tabs> {
    let above = std::iter::successors(Some(widget.clone()), WidgetExt::parent);
    let hidden: Vec<_> = above.take_while(|widget| !widget.is_mapped()).collect();
    let page = hidden.last()?;
    // The page is in a stack in the notebook.
    let tabs = std::iter::successors(page.parent(), WidgetExt::parent).nth(2);
    let tabs = tabs.and_downcast::<Tabs>()?;
    let is_page = tabs.pages().contains(page);
    (is_page && hidden.iter().all(WidgetExt::get_visible)).then_some(tabs)
}
