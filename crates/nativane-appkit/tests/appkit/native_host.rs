//! Views of the application in a NativeHost: section 6 of the architecture document.

use std::cell::{Cell, RefCell};
use std::ops::ControlFlow;
use std::rc::Rc;

use nativane_appkit::objc2_app_kit::{
    NSAccessibility, NSButton, NSColor, NSDatePicker, NSEventModifierFlags, NSEventType,
    NSPopUpButton, NSRectFill, NSScrollView, NSStackView, NSTextField, NSView,
};
use nativane_appkit::{attach, detach};
use nativane_core::{
    Action, ActionError, Application, Moment, NodeId, PropertyId, UsageError, WidgetKind,
};
use objc2::encode::{Encode, Encoding};
use objc2::rc::{Allocated, Retained, Weak};
use objc2::runtime::{AnyClass, AnyObject};
use objc2::{DefinedClass, MainThreadOnly, define_class, msg_send};
use objc2_foundation::{
    NSArray, NSEdgeInsets, NSObjectProtocol, NSPoint, NSRect, NSSize, NSString,
};

use crate::support::{BACK_TAB, TAB, Ui, counter, handled, main_thread};

crate::tests![
    a_view_has_its_natural_size_and_follows_the_layout,
    the_layout_follows_a_view_that_wants_another_size,
    a_view_that_always_wants_another_size_does_not_stop_the_turns,
    a_view_with_constraints_fills_its_host,
    a_text_in_a_host_gets_the_height_for_its_width,
    what_cannot_be_hosted_is_refused_and_changes_nothing,
    a_view_is_in_no_other_once_its_host_has_let_it_go,
    the_host_has_the_only_reference_of_the_backend,
    the_application_may_take_the_view_away,
    a_host_that_is_moved_hidden_or_disabled_keeps_its_view,
    mouse_and_keyboard_do_not_reach_a_disabled_host,
    the_focus_goes_to_the_first_that_takes_it,
    tab_enters_and_leaves_the_view_in_both_directions,
    tab_goes_on_in_a_view_after_the_window_has_changed,
    an_order_of_tab_that_the_application_has_set_holds,
    an_order_of_tab_that_is_set_in_a_shown_view_holds,
    tab_goes_through_a_view_that_scrolls,
    a_view_with_a_shadow_has_the_height_of_what_is_seen_at_any_width,
    a_host_destroyed_before_its_first_turn_lets_its_view_go,
    a_view_that_always_wants_another_size_is_drawn_when_somebody_asks,
    code_that_runs_as_a_view_moves_may_use_the_application,
    a_control_in_a_host_may_destroy_it,
    what_a_view_draws_beyond_its_frame_is_seen,
    a_picture_shows_what_the_graphics_card_draws,
    a_picture_shows_a_page,
    a_host_with_a_name_is_a_group,
    all_in_a_host_is_drawn_anew_when_it_is_disabled,
];

const NONE: NSEventModifierFlags = NSEventModifierFlags::empty();

fn host(ui: &Ui) -> NodeId {
    ui.app.create(WidgetKind::NativeHost).unwrap()
}

fn rect(width: f64, height: f64) -> NSRect {
    NSRect::new(NSPoint::ZERO, NSSize::new(width, height))
}

/// A view that knows nothing of its size but the one that it is made with.
fn plain(width: f64, height: f64) -> Retained<NSView> {
    NSView::initWithFrame(NSView::alloc(main_thread()), rect(width, height))
}

fn field(text: &str) -> Retained<NSTextField> {
    NSTextField::textFieldWithString(&NSString::from_str(text), main_thread())
}

pub fn parent(view: &NSView) -> Option<Retained<NSView>> {
    // SAFETY: the returned pointer holds the view.
    unsafe { view.superview() }
}

/// A view with two text fields in it that takes no focus itself.
pub fn two_fields() -> (Retained<NSView>, [Retained<NSTextField>; 2]) {
    let around = plain(120.0, 60.0);
    let fields = [("one", 0.0), ("two", 30.0)].map(|(text, y)| {
        let field = field(text);
        field.setFrame(NSRect::new(NSPoint::new(0.0, y), NSSize::new(100.0, 24.0)));
        around.addSubview(&field);
        field
    });
    (around, fields)
}

fn is_edited(field: &NSTextField) -> bool {
    field.currentEditor().is_some()
}

fn size(ui: &Ui, node: NodeId) -> (f64, f64) {
    let frame = ui.observe(node).frame;
    (frame.width, frame.height)
}

fn own_size(view: &NSView) -> (f64, f64) {
    (view.frame().size.width, view.frame().size.height)
}

/// What the application does in a view of its own.
#[derive(Default)]
struct Own {
    /// `intrinsicContentSize`.
    size: Cell<Option<NSSize>>,
    /// Called when the view comes into a window or leaves one, when it gets a size, and
    /// when it is hidden or shown.
    told: RefCell<Option<Rc<dyn Fn()>>>,
    /// Drawn far beyond its frame.
    is_loud: Cell<bool>,
    /// How much of its frame is not seen, at each side, as the shadow of a button.
    shadow: Cell<f64>,
}

define_class!(
    // SAFETY: `NSView` has no requirements for these methods, and there is no `Drop`.
    #[unsafe(super = NSView)]
    #[thread_kind = MainThreadOnly]
    #[ivars = Own]
    struct OwnView;

    impl OwnView {
        #[unsafe(method(intrinsicContentSize))]
        fn intrinsic_content_size(&self) -> NSSize {
            let size = self.ivars().size.get();
            size.unwrap_or_else(|| NSSize::new(-1.0, -1.0))
        }

        #[unsafe(method(alignmentRectInsets))]
        fn alignment_rect_insets(&self) -> NSEdgeInsets {
            let side = self.ivars().shadow.get();
            NSEdgeInsets { top: side, left: side, bottom: side, right: side }
        }

        #[unsafe(method(viewDidMoveToWindow))]
        fn view_did_move_to_window(&self) {
            self.tell();
        }

        #[unsafe(method(viewDidMoveToSuperview))]
        fn view_did_move_to_superview(&self) {
            self.tell();
        }

        #[unsafe(method(viewDidHide))]
        fn view_did_hide(&self) {
            self.tell();
        }

        #[unsafe(method(setFrameSize:))]
        fn set_frame_size(&self, size: NSSize) {
            // SAFETY: with what this method was called with.
            let () = unsafe { msg_send![super(self), setFrameSize: size] };
            self.tell();
        }

        #[unsafe(method(drawRect:))]
        fn draw_rect(&self, _: NSRect) {
            if self.ivars().is_loud.get() {
                NSColor::redColor().setFill();
                let mut area = self.bounds();
                area.size.width += 5.0;
                NSRectFill(area);
            }
        }
    }
);

impl OwnView {
    fn new(size: Option<(f64, f64)>) -> Retained<OwnView> {
        let this = OwnView::alloc(main_thread()).set_ivars(Own::default());
        // SAFETY: the initializer of `NSView`.
        let this: Retained<OwnView> =
            unsafe { msg_send![super(this), initWithFrame: rect(10.0, 10.0)] };
        this.wants(size);
        this
    }

    fn wants(&self, size: Option<(f64, f64)>) {
        let size = size.map(|(width, height)| NSSize::new(width, height));
        self.ivars().size.set(size);
        self.invalidateIntrinsicContentSize();
    }

    fn tell(&self) {
        let told = self.ivars().told.borrow().clone();
        if let Some(told) = told {
            told();
        }
    }

    fn on_change(&self, told: impl Fn() + 'static) {
        *self.ivars().told.borrow_mut() = Some(Rc::new(told));
    }
}

fn a_view_has_its_natural_size_and_follows_the_layout() {
    let ui = Ui::new();
    let [natural, sized, known, picker, empty] = [(); 5].map(|()| host(&ui));
    ui.length(sized, PropertyId::Width, 200.0);
    let own = plain(120.0, 40.0);
    // Before the turn that makes the view of the host.
    attach(&ui.app, natural, &own).unwrap();
    attach(&ui.app, sized, &plain(90.0, 30.0)).unwrap();
    attach(&ui.app, known, &OwnView::new(Some((70.0, 20.0)))).unwrap();
    let date = NSDatePicker::new(main_thread());
    let wanted = date.intrinsicContentSize();
    attach(&ui.app, picker, &date).unwrap();
    ui.window(&[natural, sized, known, picker, empty]);
    ui.settle();
    assert_eq!(size(&ui, natural), (120.0, 40.0));
    assert_eq!(size(&ui, sized), (200.0, 30.0));
    assert_eq!(size(&ui, known), (70.0, 20.0));
    let expected = (wanted.width.ceil(), wanted.height.ceil());
    assert_eq!(size(&ui, picker), expected);
    assert!(expected.0 > 50.0 && expected.1 > 15.0, "{expected:?}");
    assert_eq!(size(&ui, empty), (0.0, 0.0));
    assert_eq!(own_size(&own), (120.0, 40.0));
    assert_eq!(parent(&own), Some(ui.view(natural)));
    let class = |node| ui.app.content_type(node).unwrap();
    assert_eq!(class(natural).as_deref(), Some("NSView"));
    assert_eq!(class(picker).as_deref(), Some("NSDatePicker"));
    assert_eq!(class(empty), None);

    ui.length(natural, PropertyId::Width, 100.0);
    ui.length(natural, PropertyId::Height, 50.0);
    ui.settle();
    assert_eq!(own_size(&own), (100.0, 50.0));
}

fn the_layout_follows_a_view_that_wants_another_size() {
    let ui = Ui::new();
    let [first, second] = [host(&ui), host(&ui)];
    let own = OwnView::new(Some((70.0, 20.0)));
    attach(&ui.app, first, &own).unwrap();
    let stack = NSStackView::new(main_thread());
    let label = NSTextField::labelWithString(&NSString::from_str("Short"), main_thread());
    stack.addArrangedSubview(&label);
    attach(&ui.app, second, &stack).unwrap();
    ui.window(&[first, second]);
    ui.settle();
    assert_eq!(size(&ui, first), (70.0, 20.0));
    let before = size(&ui, second);
    // Nobody tells the application.
    own.wants(Some((150.0, 60.0)));
    label.setStringValue(&NSString::from_str("Much longer than before"));
    ui.wait_for("the layout", || size(&ui, first) == (150.0, 60.0));
    ui.settle();
    assert_eq!(own_size(&own), (150.0, 60.0));
    assert!(size(&ui, second).0 > before.0 + 50.0);
    // With a width of the node, it decides only on the height.
    ui.length(first, PropertyId::Width, 100.0);
    ui.settle();
    own.wants(Some((30.0, 35.0)));
    ui.wait_for("the layout", || size(&ui, first) == (100.0, 35.0));
}

fn a_view_that_always_wants_another_size_does_not_stop_the_turns() {
    let ui = Ui::new();
    let host = host(&ui);
    let own = OwnView::new(Some((100.0, 40.0)));
    let count = Rc::new(Cell::new(0));
    let (counted, weak) = (Rc::clone(&count), Weak::new(&*own));
    own.on_change(move || {
        counted.set(counted.get() + 1);
        if let Some(own) = weak.load() {
            own.wants(Some((100.0 + f64::from(counted.get() % 50), 40.0)));
        }
    });
    attach(&ui.app, host, &own).unwrap();
    ui.window(&[host]);
    ui.wait_for("many sizes", || count.get() > 20);
    own.removeFromSuperview();
    ui.settle();
    assert_eq!(ui.observe(host).frame.width, 0.0);
}

/// Without the mask AppKit gives a view the size that its constraints say.
fn a_view_with_constraints_fills_its_host() {
    let ui = Ui::new();
    let [free, limited] = [host(&ui), host(&ui)];
    for host in [free, limited] {
        ui.length(host, PropertyId::Width, 200.0);
        ui.length(host, PropertyId::Height, 60.0);
    }
    let views = [free, limited].map(|host| {
        let own = NSStackView::new(main_thread());
        own.setTranslatesAutoresizingMaskIntoConstraints(false);
        own.addArrangedSubview(&field("inside"));
        attach(&ui.app, host, &own).unwrap();
        own
    });
    let limit = views[1].widthAnchor().constraintEqualToConstant(90.0);
    limit.setActive(true);
    let (window, _) = ui.window(&[free, limited]);
    ui.settle();
    let native = ui.native(window);
    let seen = || {
        native.layoutIfNeeded();
        views.each_ref().map(|view| own_size(view))
    };
    assert_eq!(seen(), [(200.0, 60.0), (90.0, 60.0)]);
    assert_eq!(views[1].frame().origin, NSPoint::ZERO);
    ui.length(free, PropertyId::Width, 150.0);
    ui.settle();
    assert_eq!(seen()[0], (150.0, 60.0));
    let own = detach(&ui.app, free).unwrap().unwrap();
    assert!(!own.translatesAutoresizingMaskIntoConstraints());
}

fn a_text_in_a_host_gets_the_height_for_its_width() {
    let ui = Ui::new();
    let host = host(&ui);
    let text = "A long text that needs more than one line at such a width";
    let label = NSTextField::wrappingLabelWithString(&NSString::from_str(text), main_thread());
    label.setTranslatesAutoresizingMaskIntoConstraints(false);
    let around = plain(0.0, 0.0);
    around.addSubview(&label);
    let views = [
        label
            .leadingAnchor()
            .constraintEqualToAnchor(&around.leadingAnchor()),
        label
            .trailingAnchor()
            .constraintEqualToAnchor(&around.trailingAnchor()),
    ];
    views.iter().for_each(|one| one.setActive(true));
    let views = [
        label
            .topAnchor()
            .constraintEqualToAnchor(&around.topAnchor()),
        label
            .bottomAnchor()
            .constraintEqualToAnchor(&around.bottomAnchor()),
    ];
    views.iter().for_each(|one| one.setActive(true));
    attach(&ui.app, host, &around).unwrap();
    ui.window(&[host]);
    let mut heights = Vec::new();
    for width in [400.0, 100.0] {
        ui.length(host, PropertyId::Width, width);
        ui.settle();
        heights.push(size(&ui, host).1);
    }
    assert!(heights[1] > 2.5 * heights[0], "{heights:?}");
}

fn what_cannot_be_hosted_is_refused_and_changes_nothing() {
    let ui = Ui::new();
    let [first, second] = [host(&ui), host(&ui)];
    let label = ui.text(WidgetKind::Label, "A control");
    let (window, _) = ui.window(&[first, second, label]);
    let own = plain(10.0, 10.0);
    attach(&ui.app, first, &own).unwrap();
    attach(&ui.app, first, &own).unwrap();
    ui.settle();
    let reason = |view: &NSView| match attach(&ui.app, second, view) {
        Err(UsageError::InvalidContent(reason)) => reason,
        other => panic!("{other:?}"),
    };
    let has_parent = "it has a parent already";
    assert_eq!(reason(&own), has_parent);
    for node in [label, second] {
        assert_eq!(reason(&ui.view(node)), "it is the control of a node");
    }
    let inner = plain(5.0, 5.0);
    own.addSubview(&inner);
    assert_eq!(reason(&inner), has_parent);
    // The host itself is in these.
    let content = ui.native(window).contentView().unwrap();
    assert_eq!(reason(&content), has_parent);
    assert_eq!(reason(&parent(&content).unwrap()), has_parent);
    // One that waits for its host.
    let (waiting, waits) = (host(&ui), plain(5.0, 5.0));
    attach(&ui.app, waiting, &waits).unwrap();
    assert_eq!(reason(&waits), has_parent);
    assert!(matches!(
        attach(&ui.app, label, &plain(1.0, 1.0)),
        Err(UsageError::NotAHost(WidgetKind::Label))
    ));
    assert_eq!(detach(&ui.app, second), Ok(None));
    assert_eq!(parent(&own), Some(ui.view(first)));
}

/// Whatever happens to the host.
fn a_view_is_in_no_other_once_its_host_has_let_it_go() {
    let ui = Ui::new();
    let hosts = [(); 5].map(|()| host(&ui));
    let [replaced, detached, destroyed, last, never] = hosts;
    let views = hosts.map(|host| {
        let own = plain(20.0, 20.0);
        attach(&ui.app, host, &own).unwrap();
        own
    });
    // One whose control is never made, and that goes before a turn.
    handled(ui.app.destroy(never));
    let (window, _) = ui.window(&[replaced, detached, destroyed, last]);
    ui.settle();
    for (host, own) in hosts.into_iter().zip(&views).take(4) {
        assert_eq!(parent(own), Some(ui.view(host)));
    }
    let is_free = |own: &NSView| parent(own).is_none();
    attach(&ui.app, replaced, &plain(30.0, 30.0)).unwrap();
    assert!(is_free(&views[0]));
    assert_eq!(detach(&ui.app, detached), Ok(Some(views[1].clone())));
    assert!(is_free(&views[1]));
    // Into another host at once, also one that was destroyed with its node.
    attach(&ui.app, detached, &views[0]).unwrap();
    attach(&ui.app, replaced, &views[4]).unwrap();
    handled(ui.app.destroy(destroyed));
    ui.settle();
    assert!(is_free(&views[2]));
    assert_eq!(ui.observe(detached).frame.width, 20.0);
    handled(ui.app.close(window));
    ui.settle();
    assert!(is_free(&views[3]) && is_free(&views[4]));

    let kept = host(&ui);
    attach(&ui.app, kept, &views[3]).unwrap();
    ui.window(&[kept]);
    ui.settle();
    assert!(!is_free(&views[3]));
    drop(ui);
    assert!(is_free(&views[3]));
}

fn the_host_has_the_only_reference_of_the_backend() {
    let ui = Ui::new();
    let hosts = [host(&ui), host(&ui)];
    ui.window(&hosts);
    let watched = hosts.map(|host| {
        objc2::rc::autoreleasepool(|_| {
            let own = OwnView::new(Some((20.0, 20.0)));
            own.addSubview(&field("inside"));
            attach(&ui.app, host, &own).unwrap();
            Weak::from_retained(&own)
        })
    });
    ui.settle();
    assert!(watched.iter().all(|own| own.load().is_some()));
    objc2::rc::autoreleasepool(|_| drop(detach(&ui.app, hosts[0])));
    handled(ui.app.destroy(hosts[1]));
    ui.wait_for("both are gone", || {
        watched.iter().all(|own| own.load().is_none())
    });
}

fn the_application_may_take_the_view_away() {
    let ui = Ui::new();
    let [taken, other] = [host(&ui), host(&ui)];
    let own = field("Mine");
    own.setFrame(rect(40.0, 20.0));
    attach(&ui.app, taken, &own).unwrap();
    let after = ui.node(WidgetKind::TextInput, &[]);
    ui.window(&[taken, other, after]);
    handled(ui.app.focus(taken));
    ui.settle();
    assert!(ui.is_focused(taken));
    own.removeFromSuperview();
    // Nobody inherits the focus.
    assert!(!ui.is_focused(taken) && !ui.is_focused(after));
    ui.wait_for("the layout", || ui.observe(taken).frame.width == 0.0);
    assert_eq!(ui.app.content_type(taken), Ok(None));
    assert_eq!(detach(&ui.app, taken), Ok(None));
    attach(&ui.app, other, &own).unwrap();
    ui.settle();
    assert_eq!(parent(&own), Some(ui.view(other)));
}

fn a_host_that_is_moved_hidden_or_disabled_keeps_its_view() {
    let ui = Ui::new();
    let host = host(&ui);
    let own = field("Kept");
    attach(&ui.app, host, &own).unwrap();
    ui.length(host, PropertyId::Width, 60.0);
    let other = ui.text(WidgetKind::Label, "Another window");
    let (second, elsewhere) = ui.window(&[other]);
    let (window, column) = ui.window(&[host]);
    ui.settle();
    let is_seen = || own.window().is_some() && !own.isHiddenOrHasHiddenAncestor();
    let nobody = || !ui.is_focused(host) && !is_edited(&own);
    for property in [PropertyId::Visible, PropertyId::Enabled] {
        handled(ui.app.focus(host));
        ui.settle();
        assert!(ui.is_focused(host) && is_edited(&own));
        ui.set(host, property, false);
        ui.settle();
        assert_eq!(is_seen(), property == PropertyId::Enabled);
        assert!(nobody());
        ui.set(host, property, true);
        ui.settle();
        assert!(is_seen() && nobody());
    }
    let row = ui.app.create(WidgetKind::Row).unwrap();
    handled(ui.app.focus(host));
    handled(ui.app.append(column, row));
    ui.settle();
    handled(ui.app.append(row, host));
    ui.settle();
    assert!(ui.is_focused(host) && is_edited(&own));
    handled(ui.app.detach(host));
    ui.settle();
    assert!(nobody() && !is_seen());
    assert_eq!(parent(&own), Some(ui.view(host)));
    handled(ui.app.append(elsewhere, host));
    ui.settle();
    assert!(is_seen());
    assert_eq!(own.window(), Some(ui.native(second)));
    assert_ne!(own.window(), Some(ui.native(window)));

    // It goes with the focus, which nobody inherits.
    handled(ui.app.focus(host));
    ui.settle();
    assert!(ui.is_focused(host));
    detach(&ui.app, host).unwrap();
    ui.settle();
    assert!(nobody());
}

fn mouse_and_keyboard_do_not_reach_a_disabled_host() {
    let ui = Ui::new();
    let host = host(&ui);
    let own = field("Click me");
    attach(&ui.app, host, &own).unwrap();
    ui.length(host, PropertyId::Width, 60.0);
    let row = ui.app.create(WidgetKind::Row).unwrap();
    handled(ui.app.append(row, host));
    let input = ui.node(WidgetKind::TextInput, &[]);
    let (window, _) = ui.window(&[row, input]);
    ui.settle();
    ui.wait_for_mouse(window);
    let click = || {
        ui.mouse(window, NSEventType::LeftMouseDown, ui.middle(host));
        ui.mouse(window, NSEventType::LeftMouseUp, ui.middle(host));
    };
    handled(ui.app.focus(input));
    ui.settle();
    click();
    ui.wait_for("the click", || is_edited(&own));
    // With what is around it.
    ui.set(row, PropertyId::Enabled, false);
    handled(ui.app.focus(input));
    ui.settle();
    click();
    ui.wait_for_mouse(window);
    assert!(!is_edited(&own) && ui.is_focused(input));
    ui.press(window, NONE, TAB);
    assert!(!is_edited(&own));
}

fn the_focus_goes_to_the_first_that_takes_it() {
    let ui = Ui::new();
    let [direct, inside, none, empty, scrolled] = [(); 5].map(|()| host(&ui));
    for host in [direct, empty, scrolled] {
        ui.length(host, PropertyId::Width, 60.0);
        ui.length(host, PropertyId::Height, 22.0);
    }
    let own = field("own");
    let (around, fields) = two_fields();
    let hidden = field("hidden");
    hidden.setHidden(true);
    around.setSubviews(&NSArray::from_slice(&[
        &*hidden as &NSView,
        &*NSTextField::labelWithString(&NSString::from_str("no"), main_thread()),
        &*fields[0],
        &*fields[1],
    ]));
    attach(&ui.app, direct, &own).unwrap();
    attach(&ui.app, inside, &around).unwrap();
    attach(&ui.app, none, &plain(20.0, 20.0)).unwrap();
    let scroll = NSScrollView::new(main_thread());
    let document = field("in a scroll view");
    document.setFrame(rect(60.0, 22.0));
    scroll.setDocumentView(Some(&document));
    attach(&ui.app, scrolled, &scroll).unwrap();
    // Before there is a control.
    handled(ui.app.focus(direct));
    ui.window(&[direct, inside, none, empty, scrolled]);
    ui.settle();
    assert!(is_edited(&own) && ui.is_focused(direct));
    ui.app.perform(inside, &Action::Focus).unwrap();
    assert!(is_edited(&fields[0]) && ui.is_focused(inside));
    // It stays where it is in there.
    fields[1]
        .window()
        .unwrap()
        .makeFirstResponder(Some(&fields[1]));
    ui.app.perform(inside, &Action::Focus).unwrap();
    assert!(is_edited(&fields[1]));
    for host in [none, empty] {
        let refused = ui.app.perform(host, &Action::Focus);
        assert!(matches!(refused, Err(ActionError::Failed(_))));
        // For the application it is no error.
        handled(ui.app.focus(host));
        ui.settle();
    }
    assert!(is_edited(&fields[1]));
    ui.app.perform(scrolled, &Action::Focus).unwrap();
    assert!(ui.is_focused(scrolled));
}

fn tab_enters_and_leaves_the_view_in_both_directions() {
    let ui = Ui::new();
    let [first, passed, empty, inside] = [(); 4].map(|()| host(&ui));
    let own = field("own");
    let (around, fields) = two_fields();
    attach(&ui.app, first, &own).unwrap();
    attach(&ui.app, passed, &plain(20.0, 20.0)).unwrap();
    attach(&ui.app, inside, &around).unwrap();
    let [before, after] = [(); 2].map(|()| ui.node(WidgetKind::TextInput, &[]));
    let (window, _) = ui.window(&[before, first, passed, empty, inside, after]);
    handled(ui.app.focus(before));
    ui.settle();
    let at = || {
        let nodes = [before, after].map(|node| ui.is_focused(node));
        let views = [&own, &fields[0], &fields[1]].map(|field| is_edited(field));
        [nodes[0], views[0], views[1], views[2], nodes[1]]
    };
    let only = |place: usize| std::array::from_fn(|index| index == place);
    assert_eq!(at(), only(0));
    for step in 1..=5 {
        ui.press(window, NONE, TAB);
        assert_eq!(at(), only(step % 5), "step {step}");
    }
    for step in (0..5).rev() {
        ui.press(window, NSEventModifierFlags::Shift, BACK_TAB);
        assert_eq!(at(), only(step), "step {step} back");
    }
    // What the view gets later is in the order, too.
    let new = field("new");
    around.addSubview(&new);
    handled(ui.app.focus(inside));
    ui.settle();
    ui.press(window, NONE, TAB);
    assert!(is_edited(&fields[1]));
    ui.press(window, NONE, TAB);
    assert!(is_edited(&new));
    ui.press(window, NONE, TAB);
    assert!(ui.is_focused(after));
    // Not into one that is disabled.
    ui.set(inside, PropertyId::Enabled, false);
    handled(ui.app.focus(first));
    ui.settle();
    ui.press(window, NONE, TAB);
    assert!(ui.is_focused(after));
    ui.press(window, NSEventModifierFlags::Shift, BACK_TAB);
    assert!(is_edited(&own));
}

/// While the user edits a field, AppKit has views of its own in it.
fn tab_goes_on_in_a_view_after_the_window_has_changed() {
    let ui = Ui::new();
    let inside = host(&ui);
    let (around, fields) = two_fields();
    attach(&ui.app, inside, &around).unwrap();
    let after = ui.node(WidgetKind::TextInput, &[]);
    let (window, column) = ui.window(&[inside, after]);
    ui.settle();
    ui.native(window).makeFirstResponder(Some(&fields[0]));
    let label = ui.text(WidgetKind::Label, "New");
    handled(ui.app.append(column, label));
    ui.settle();
    assert!(is_edited(&fields[0]));
    ui.press(window, NONE, TAB);
    assert!(is_edited(&fields[1]));
    ui.press(window, NONE, TAB);
    assert!(ui.is_focused(after));
    ui.press(window, NONE, TAB);
    assert!(is_edited(&fields[0]));
}

fn an_order_of_tab_that_the_application_has_set_holds() {
    let ui = Ui::new();
    let inside = host(&ui);
    let around = plain(120.0, 90.0);
    let [a, b, c] = ["a", "b", "c"].map(|text| {
        let field = field(text);
        around.addSubview(&field);
        field
    });
    let next = |view: &NSView| {
        // SAFETY: the views live.
        unsafe { view.nextKeyView() }
    };
    let chain = |from: &NSView, to: &NSView| {
        // SAFETY: both live as long as the test.
        unsafe { from.setNextKeyView(Some(to)) };
    };
    chain(&c, &a);
    chain(&a, &b);
    chain(&b, &c);
    attach(&ui.app, inside, &around).unwrap();
    let after = ui.node(WidgetKind::TextInput, &[]);
    let (window, _) = ui.window(&[inside, after]);
    ui.settle();
    ui.native(window).makeFirstResponder(Some(&a));
    let mut seen = Vec::new();
    for _ in 0..4 {
        ui.press(window, NONE, TAB);
        let at = [&a, &b, &c].iter().position(|field| is_edited(field));
        seen.push(at);
    }
    // From the last one Tab goes on to the next node, and then comes back.
    assert_eq!(seen, [Some(1), Some(2), None, Some(0)]);
    detach(&ui.app, inside).unwrap();
    for (from, to) in [(&c, &a), (&a, &b), (&b, &c)] {
        assert!(next(from).is_some_and(|next| next.isEqual(Some(to))));
    }
}

fn an_order_of_tab_that_is_set_in_a_shown_view_holds() {
    let ui = Ui::new();
    let inside = host(&ui);
    let around = plain(120.0, 90.0);
    let [a, b, c] = ["a", "b", "c"].map(|text| {
        let field = field(text);
        around.addSubview(&field);
        field
    });
    let next = |view: &NSView| {
        // SAFETY: the views live.
        unsafe { view.nextKeyView() }
    };
    let chain = |from: &NSView, to: &NSView| {
        // SAFETY: both live as long as the test.
        unsafe { from.setNextKeyView(Some(to)) };
    };
    let before = next(&b);
    attach(&ui.app, inside, &around).unwrap();
    let after = ui.node(WidgetKind::TextInput, &[]);
    let (window, _) = ui.window(&[inside, after]);
    ui.settle();
    chain(&a, &c);
    chain(&c, &b);
    ui.native(window).makeFirstResponder(Some(&a));
    for expected in [Some(2), Some(1), None, Some(0), Some(2)] {
        ui.press(window, NONE, TAB);
        let at = [&a, &b, &c].iter().position(|field| is_edited(field));
        assert_eq!(at, expected);
    }
    detach(&ui.app, inside).unwrap();
    for (from, to) in [(&a, &c), (&c, &b)] {
        assert!(next(from).is_some_and(|next| next.isEqual(Some(to))));
    }
    // What only the backend had put there is gone.
    assert_eq!(next(&b).is_some(), before.is_some());
}

/// `NSScrollView` links itself to its views, which is not an order of the
/// application, and must not be taken for the whole of it.
fn tab_goes_through_a_view_that_scrolls() {
    let ui = Ui::new();
    let inside = host(&ui);
    let around = plain(120.0, 120.0);
    let place = |view: &NSView, y: f64| {
        view.setFrame(NSRect::new(NSPoint::new(0.0, y), NSSize::new(100.0, 24.0)));
        around.addSubview(view);
    };
    let [first, scrolled, second] = ["one", "scrolled", "two"].map(field);
    scrolled.setFrame(rect(100.0, 24.0));
    let scroll = NSScrollView::new(main_thread());
    scroll.setDocumentView(Some(&scrolled));
    place(&first, 0.0);
    place(&scroll, 30.0);
    place(&second, 60.0);
    attach(&ui.app, inside, &around).unwrap();
    let [before, after] = [(); 2].map(|()| ui.node(WidgetKind::TextInput, &[]));
    let (window, _) = ui.window(&[before, inside, after]);
    handled(ui.app.focus(inside));
    ui.settle();
    assert!(is_edited(&first));
    // As AppKit links a view that scrolls, and as an application does: to what is in
    // it, which Shift and Tab have to get out of again.
    let fields = [&first, &scrolled, &second];
    let at = || {
        fields
            .map(|field| is_edited(field))
            .iter()
            .position(|is| *is)
    };
    let clip = scroll.contentView();
    let views: [&NSView; 5] = [&first, &scroll, &clip, &scrolled, &second];
    // How these lead to each other, for a failure: the versions of macOS differ.
    let links = || {
        let name = |view: Option<Retained<NSView>>| {
            let view = view.map(|view| Retained::as_ptr(&view));
            let at = views
                .iter()
                .position(|other| Some(std::ptr::from_ref(*other)) == view);
            at.map_or_else(|| format!("{view:?}"), |at| at.to_string())
        };
        views.map(|view| {
            // SAFETY: the views live.
            let (next, previous) = unsafe { (view.nextKeyView(), view.previousKeyView()) };
            let takes = view.canBecomeKeyView();
            format!("{takes} next {} previous {}", name(next), name(previous))
        })
    };
    for expected in [Some(1), Some(2), None] {
        ui.press(window, NONE, TAB);
        assert_eq!(at(), expected, "{:?}", links());
    }
    assert!(ui.is_focused(after));
    for expected in [Some(2), Some(1), Some(0), None] {
        ui.press(window, NSEventModifierFlags::Shift, BACK_TAB);
        assert_eq!(at(), expected, "{:?}", links());
    }
    assert!(ui.is_focused(before));
}

/// The frame of a button of macOS up to 15 is larger than what is seen of it, which
/// is what the frame of the node is about.
fn a_view_with_a_shadow_has_the_height_of_what_is_seen_at_any_width() {
    let ui = Ui::new();
    let [own, button, popup, natural_button, natural_popup] = [(); 5].map(|()| host(&ui));
    let view = OwnView::new(Some((70.0, 20.0)));
    view.ivars().shadow.set(5.0);
    view.invalidateIntrinsicContentSize();
    attach(&ui.app, own, &view).unwrap();
    let new_button = || {
        // SAFETY: a button without an action.
        unsafe {
            NSButton::buttonWithTitle_target_action(
                &NSString::from_str("Go"),
                None,
                None,
                main_thread(),
            )
        }
    };
    let new_popup = || {
        let popup = NSPopUpButton::new(main_thread());
        popup.addItemWithTitle(&NSString::from_str("One"));
        popup
    };
    attach(&ui.app, button, &new_button()).unwrap();
    attach(&ui.app, natural_button, &new_button()).unwrap();
    attach(&ui.app, popup, &new_popup()).unwrap();
    attach(&ui.app, natural_popup, &new_popup()).unwrap();
    for wide in [own, button, popup] {
        ui.length(wide, PropertyId::Width, 200.0);
    }
    ui.window(&[own, button, popup, natural_button, natural_popup]);
    ui.settle();
    assert_eq!(size(&ui, own), (200.0, 20.0));
    assert_eq!(size(&ui, button).1, size(&ui, natural_button).1);
    assert_eq!(size(&ui, popup).1, size(&ui, natural_popup).1);
}

fn a_host_destroyed_before_its_first_turn_lets_its_view_go() {
    let ui = Ui::new();
    let gone = host(&ui);
    let watched = objc2::rc::autoreleasepool(|_| {
        let own = plain(20.0, 20.0);
        attach(&ui.app, gone, &own).unwrap();
        Weak::from_retained(&own)
    });
    handled(ui.app.destroy(gone));
    ui.window(&[]);
    ui.wait_for("the view is gone", || watched.load().is_none());
}

/// The inspection waits until a window is drawn. Content that asks for another size
/// whenever it gets one must not keep it from that.
fn a_view_that_always_wants_another_size_is_drawn_when_somebody_asks() {
    let ui = Ui::new();
    let host = host(&ui);
    let own = OwnView::new(Some((300.0, 40.0)));
    let count = Rc::new(Cell::new(0));
    let (counted, weak) = (Rc::clone(&count), Weak::new(&*own));
    own.on_change(move || {
        counted.set(counted.get() + 1);
        if let Some(own) = weak.load() {
            own.wants(Some((300.0, 40.0 + f64::from(counted.get() % 2))));
        }
    });
    attach(&ui.app, host, &own).unwrap();
    let (window, _) = ui.window(&[host]);
    ui.wait_for("many sizes", || count.get() > 5);
    // As the inspection does.
    let drawn_at: Rc<Cell<Option<u32>>> = Rc::default();
    let (tell, counted) = (Rc::clone(&drawn_at), Rc::clone(&count));
    ui.app.request_drawing(window).unwrap();
    let since = count.get();
    ui.app.watch(move |app, moment| {
        if app.is_current(window) != Ok(false) {
            tell.set(Some(counted.get()));
            return ControlFlow::Break(());
        }
        if moment == Moment::Turn {
            app.request_drawing(window).unwrap();
        }
        ControlFlow::Continue(())
    });
    ui.wait_for("it is drawn", || drawn_at.get().is_some());
    // By one more picture, not once the content happens to be calm.
    let taken = drawn_at.get().unwrap() - since;
    assert!(taken <= 3, "{taken}");
}

/// AppKit tells a view at once that it goes to another window, gets a size or is
/// hidden, in the middle of what the backend does.
fn code_that_runs_as_a_view_moves_may_use_the_application() {
    let ui = Ui::new();
    let [first, second] = [host(&ui), host(&ui)];
    let label = ui.text(WidgetKind::Label, "0");
    let own = OwnView::new(Some((20.0, 20.0)));
    let (count, add) = counter();
    let (app, appkit) = (ui.app.downgrade(), ui.appkit.clone());
    own.on_change(move || {
        add();
        appkit.view(first);
        let app: Option<Application> = app.upgrade();
        if let Some(app) = app {
            // It may be refused in the middle of a turn, but must not panic.
            let _ = app.content_type(first);
            let _ = app.observe(first);
            let _ = app.set(label, PropertyId::Text, "moved");
            let _ = attach(&app, second, &plain(5.0, 5.0));
        }
    });
    attach(&ui.app, first, &own).unwrap();
    let (window, column) = ui.window(&[first, second, label]);
    ui.settle();
    ui.length(first, PropertyId::Width, 50.0);
    ui.settle();
    ui.set(first, PropertyId::Visible, false);
    ui.settle();
    ui.set(first, PropertyId::Visible, true);
    handled(ui.app.detach(first));
    ui.settle();
    handled(ui.app.append(column, first));
    ui.settle();
    assert_eq!(own_size(&own), (50.0, 20.0));
    handled(ui.app.close(window));
    ui.settle();
    assert!(count.get() > 5 && parent(&own).is_none());
}

/// AppKit is in the middle of a method of the button then.
fn a_control_in_a_host_may_destroy_it() {
    let ui = Ui::new();
    let host = host(&ui);
    // AppKit may hold the button until the pool is emptied.
    let gone = objc2::rc::autoreleasepool(|_| {
        let own = OwnView::new(Some((80.0, 30.0)));
        // SAFETY: without an action.
        let button = unsafe {
            let title = NSString::from_str("Destroy");
            NSButton::buttonWithTitle_target_action(&title, None, None, main_thread())
        };
        button.setFrame(rect(80.0, 30.0));
        own.addSubview(&button);
        attach(&ui.app, host, &own).unwrap();
        Weak::from_retained(&button)
    });
    let (window, _) = ui.window(&[host]);
    ui.settle();
    ui.wait_for_mouse(window);
    // With the focus, which it has by itself where Tab goes to all controls.
    handled(ui.app.focus(host));
    ui.settle();
    let place = ui.middle(host);
    ui.mouse(window, NSEventType::LeftMouseDown, place);
    let mut step = 0;
    ui.wait_for("the end", || {
        if step == 0 && crate::support::is_tracking() {
            step = 1;
            handled(ui.app.destroy(host));
        } else if step == 1 && ui.appkit.view(host).is_none() {
            step = 2;
            ui.mouse(window, NSEventType::LeftMouseUp, place);
        }
        step == 2 && !crate::support::is_tracking()
    });
    ui.settle();
    // AppKit may hold it for as long as there is the window.
    println!("held by the window: {}", gone.load().is_some());
    handled(ui.app.close(window));
    ui.wait_for("it is gone", || gone.load().is_none());
}

/// Such as the ring around a text field with the focus.
fn what_a_view_draws_beyond_its_frame_is_seen() {
    let ui = Ui::new();
    let host = host(&ui);
    let own = OwnView::new(Some((20.0, 20.0)));
    own.ivars().is_loud.set(true);
    attach(&ui.app, host, &own).unwrap();
    let (window, _) = ui.window(&[host]);
    ui.length(window, PropertyId::Width, 200.0);
    ui.settle();
    let is_red = |place: usize| {
        let [red, green, _] = ui.picture(window)[10][place];
        red > 200 && green < 100
    };
    assert!(is_red(10) && is_red(22) && !is_red(40));
    own.setClipsToBounds(true);
    assert!(is_red(10) && !is_red(22));
}

#[link(name = "QuartzCore", kind = "framework")]
unsafe extern "C" {}

#[link(name = "Metal", kind = "framework")]
unsafe extern "C" {
    fn MTLCreateSystemDefaultDevice() -> *mut AnyObject;
}

#[link(name = "WebKit", kind = "framework")]
unsafe extern "C" {}

/// `MTLClearColor`.
#[repr(C)]
struct Color([f64; 4]);

// SAFETY: that is how Metal declares it.
unsafe impl Encode for Color {
    const ENCODING: Encoding = Encoding::Struct("?", &[f64::ENCODING; 4]);
}

/// Fills a layer of Metal with green.
fn draw_green(device: &AnyObject, layer: &AnyObject) {
    type Object = Option<Retained<AnyObject>>;
    // SAFETY: the methods of Metal, with what they expect.
    unsafe {
        let queue: Object = msg_send![device, newCommandQueue];
        let buffer: Object = msg_send![&*queue.unwrap(), commandBuffer];
        let buffer = buffer.unwrap();
        let drawable: Object = msg_send![layer, nextDrawable];
        let drawable = drawable.unwrap();
        let texture: Object = msg_send![&*drawable, texture];
        let class = AnyClass::get(c"MTLRenderPassDescriptor").unwrap();
        let pass: Object = msg_send![class, renderPassDescriptor];
        let pass = pass.unwrap();
        let colors: Object = msg_send![&*pass, colorAttachments];
        let color: Object = msg_send![&*colors.unwrap(), objectAtIndexedSubscript: 0_usize];
        let color = color.unwrap();
        let () = msg_send![&*color, setTexture: &*texture.unwrap()];
        // Clear it first, and keep the result.
        let () = msg_send![&*color, setLoadAction: 2_usize];
        let () = msg_send![&*color, setStoreAction: 1_usize];
        let () = msg_send![&*color, setClearColor: Color([0.0, 1.0, 0.0, 1.0])];
        let encoder: Object = msg_send![&*buffer, renderCommandEncoderWithDescriptor: &*pass];
        let () = msg_send![&*encoder.unwrap(), endEncoding];
        let () = msg_send![&*buffer, presentDrawable: &*drawable];
        let () = msg_send![&*buffer, commit];
    }
}

/// Waits until the middle of a node is green, in the pictures of it and of its window,
/// and what is around it is not.
#[track_caller]
fn wait_for_green(ui: &Ui, window: NodeId, host: NodeId) {
    let is_green = |[red, green, blue]: [u8; 3]| green > 150 && red < 120 && blue < 120;
    ui.wait_for("the green", || is_green(ui.picture(host)[20][20]));
    let all = ui.picture(window);
    let place = ui.observe(host).window_frame;
    let (x, y) = (place.x as usize, place.y as usize);
    assert!(is_green(all[y + 5][x + 5]) && !is_green(all[y - 5][x + 5]));
    let last = (x + place.width as usize, y + place.height as usize);
    assert!(is_green(all[last.1 - 3][last.0 - 3]) && !is_green(all[last.1 - 3][last.0 + 5]));
}

/// Without the permission to record the screen, for which macOS would ask.
fn a_picture_shows_what_the_graphics_card_draws() {
    // SAFETY: gives a new object, or none.
    let device = unsafe { Retained::from_raw(MTLCreateSystemDefaultDevice()) };
    let device = device.expect("Metal");
    let ui = Ui::new();
    let host = host(&ui);
    let own = plain(80.0, 60.0);
    // SAFETY: the methods of Metal and of `NSView`, with what they expect.
    let layer: Retained<AnyObject> = unsafe {
        let layer: Retained<AnyObject> = msg_send![AnyClass::get(c"CAMetalLayer").unwrap(), layer];
        let () = msg_send![&*layer, setDevice: &*device];
        let () = msg_send![&*layer, setDrawableSize: NSSize::new(80.0, 60.0)];
        let () = msg_send![&*own, setLayer: &*layer];
        layer
    };
    own.setWantsLayer(true);
    attach(&ui.app, host, &own).unwrap();
    let (window, column) = ui.window(&[host]);
    let space = nativane_core::Insets::new(20.0, 20.0, 20.0, 20.0).unwrap();
    ui.set(column, PropertyId::Padding, space);
    ui.settle();
    draw_green(&device, &layer);
    wait_for_green(&ui, window, host);
}

/// WebKit draws in a process of its own.
fn a_picture_shows_a_page() {
    let ui = Ui::new();
    let host = host(&ui);
    ui.length(host, PropertyId::Width, 100.0);
    ui.length(host, PropertyId::Height, 80.0);
    let class = AnyClass::get(c"WKWebView").unwrap();
    // SAFETY: the methods of WebKit, with what they expect.
    let page: Retained<NSView> = unsafe {
        let page: Allocated<NSView> = msg_send![class, alloc];
        let page: Retained<NSView> = msg_send![page, initWithFrame: rect(100.0, 80.0)];
        let text = NSString::from_str("<body style='background: rgb(0, 200, 0)'>");
        let nowhere: Option<&AnyObject> = None;
        let _: Option<Retained<AnyObject>> =
            msg_send![&*page, loadHTMLString: &*text, baseURL: nowhere];
        page
    };
    attach(&ui.app, host, &page).unwrap();
    let (window, column) = ui.window(&[host]);
    let space = nativane_core::Insets::new(20.0, 20.0, 20.0, 20.0).unwrap();
    ui.set(column, PropertyId::Padding, space);
    ui.settle();
    assert_eq!(ui.app.content_type(host), Ok(Some("WKWebView".into())));
    wait_for_green(&ui, window, host);
    ui.app.perform(host, &Action::Focus).unwrap();
    assert!(ui.is_focused(host));
}

fn a_host_with_a_name_is_a_group() {
    let ui = Ui::new();
    let host = host(&ui);
    attach(&ui.app, host, &field("inside")).unwrap();
    ui.window(&[host]);
    ui.settle();
    let view = ui.view(host);
    assert!(!view.isAccessibilityElement());
    ui.set(host, PropertyId::AccessibleLabel, "Dots");
    ui.set(host, PropertyId::AccessibleDescription, "Click to add one");
    ui.settle();
    assert!(view.isAccessibilityElement());
    let text = |text: Option<Retained<NSString>>| text.map(|text| text.to_string());
    assert_eq!(text(view.accessibilityLabel()).as_deref(), Some("Dots"));
    let help = text(view.accessibilityHelp());
    assert_eq!(help.as_deref(), Some("Click to add one"));
    let inside = view.accessibilityChildren().map_or(0, |all| all.count());
    assert_eq!(inside, 1);
}

define_class!(
    /// Counts how often a picture of it is asked for.
    // SAFETY: `NSView` has no requirements for this method, which calls it.
    #[unsafe(super = NSView)]
    #[thread_kind = MainThreadOnly]
    #[ivars = Cell<usize>]
    struct Counted;

    impl Counted {
        #[unsafe(method(setNeedsDisplay:))]
        fn set_needs_display(&self, is_wanted: bool) {
            self.ivars().set(self.ivars().get() + usize::from(is_wanted));
            // SAFETY: with what this method was called with.
            unsafe { msg_send![super(self), setNeedsDisplay: is_wanted] }
        }
    }
);

fn all_in_a_host_is_drawn_anew_when_it_is_disabled() {
    let ui = Ui::new();
    let host = host(&ui);
    let counted = Counted::alloc(main_thread()).set_ivars(Cell::new(0));
    // SAFETY: the initializer of `NSView`.
    let counted: Retained<Counted> =
        unsafe { msg_send![super(counted), initWithFrame: rect(10.0, 10.0)] };
    // Not in the host itself, but in a view in it.
    let stack = NSStackView::new(main_thread());
    stack.addArrangedSubview(&counted);
    attach(&ui.app, host, &stack).unwrap();
    ui.length(host, PropertyId::Width, 60.0);
    ui.length(host, PropertyId::Height, 30.0);
    let (_window, _) = ui.window(&[host]);
    ui.settle();
    for is_enabled in [false, true] {
        let before = counted.ivars().get();
        ui.set(host, PropertyId::Enabled, is_enabled);
        ui.settle();
        // At least once: AppKit has views drawn anew for reasons of its own too, and it
        // depends on the version and the load of the Mac whether it does so right now.
        assert!(counted.ivars().get() > before, "{is_enabled}");
    }
}
