//! A page of an application that exists already: the window, its list and its loop are those
//! of any program of AppKit, and the page "Appearance" comes from Nativane.

use std::cell::OnceCell;

use nativane::appkit::EmbeddedWindow;
use nativane::appkit::objc2::rc::Retained;
use nativane::appkit::objc2::runtime::{NSObject, NSObjectProtocol, ProtocolObject};
use nativane::appkit::objc2::{
    DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send,
};
use nativane::appkit::objc2_app_kit::{
    NSApplication, NSApplicationActivationPolicy, NSApplicationDelegate, NSBackingStoreType,
    NSControlTextEditingDelegate, NSLayoutConstraintOrientation, NSScrollView, NSTableColumn,
    NSTableView, NSTableViewDataSource, NSTableViewDelegate, NSTextField, NSView, NSWindow,
    NSWindowStyleMask,
};
use nativane::appkit::objc2_foundation::{
    NSIndexSet, NSInteger, NSNotification, NSPoint, NSRect, NSSize, NSString,
};
use nativane::{App, RunError, Running};

use crate::page::appearance;

const PAGES: [&str; 2] = ["General", "Appearance"];

pub fn main() -> Result<(), Box<dyn std::error::Error>> {
    let main = MainThreadMarker::new().ok_or("not on the main thread")?;
    let app = NSApplication::sharedApplication(main);
    // The tests of the examples leave the screen to whoever works at the Mac.
    let is_in_background = std::env::var_os("NATIVANE_BACKGROUND").is_some();
    app.setActivationPolicy(match is_in_background {
        true => NSApplicationActivationPolicy::Accessory,
        false => NSApplicationActivationPolicy::Regular,
    });
    let preferences = Preferences::new(main);
    app.setDelegate(Some(ProtocolObject::from_ref(&*preferences)));
    let window = create_window(main);
    let list = create_list(main, &preferences);
    let general = NSTextField::labelWithString(&NSString::from_str("A page of AppKit"), main);
    // A label would rather have the window as low as itself.
    general.setContentHuggingPriority_forOrientation(1.0, NSLayoutConstraintOrientation::Vertical);
    if let Some(content) = window.contentView() {
        content.addSubview(&list);
        content.addSubview(&general);
        arrange(&content, &list, &general);
        // Ends with the process.
        let (appearance, _running) = add_appearance(&content, &list)?;
        let pages = [general.into_super().into_super(), appearance];
        let _ = preferences.ivars().set(pages);
    }
    if let Some(list) = list.documentView().and_then(|list| list.downcast().ok()) {
        let list: Retained<NSTableView> = list;
        list.reloadData();
        list.selectRowIndexes_byExtendingSelection(&NSIndexSet::indexSetWithIndex(1), false);
    }
    window.center();
    if is_in_background {
        window.orderBack(None);
    } else {
        window.makeKeyAndOrderFront(None);
        app.activate();
    }
    app.run();
    Ok(())
}

// snippet: embedded-appkit
/// Adds the page that Nativane shows, to the right of the list.
fn add_appearance(
    content: &NSView,
    list: &NSView,
) -> Result<(Retained<NSView>, Running), RunError> {
    let mut page = None;
    let running = App::new("dev.nativane.Embedded").start(|ui| {
        // There is one on the main thread, and the start has checked that.
        if let Some(view) = appearance(ui).widget() {
            content.addSubview(&view);
            arrange(content, list, &view);
            page = Some(view);
        }
    })?;
    // The function above has run.
    let page = page.unwrap_or_else(|| content.into());
    Ok((page, running))
}

/// Gives a page the room beside the list. The window gets no smaller than the page needs.
fn arrange(content: &NSView, list: &NSView, page: &NSView) {
    page.setTranslatesAutoresizingMaskIntoConstraints(false);
    for side in [
        page.leadingAnchor()
            .constraintEqualToAnchor(&list.trailingAnchor()),
        page.trailingAnchor()
            .constraintEqualToAnchor(&content.trailingAnchor()),
        page.topAnchor()
            .constraintEqualToAnchor(&content.topAnchor()),
        page.bottomAnchor()
            .constraintEqualToAnchor(&content.bottomAnchor()),
    ] {
        side.setActive(true);
    }
}
// end: embedded-appkit

fn create_window(main: MainThreadMarker) -> Retained<NSWindow> {
    let area = NSRect::new(NSPoint::ZERO, NSSize::new(560.0, 320.0));
    let style = NSWindowStyleMask::Titled
        | NSWindowStyleMask::Closable
        | NSWindowStyleMask::Miniaturizable
        | NSWindowStyleMask::Resizable;
    // SAFETY: the window is not released when it closes, which the next call sees to.
    let window = unsafe {
        NSWindow::initWithContentRect_styleMask_backing_defer(
            NSWindow::alloc(main),
            area,
            style,
            NSBackingStoreType::Buffered,
            true,
        )
    };
    // SAFETY: as above.
    unsafe { window.setReleasedWhenClosed(false) };
    window.setTitle(&NSString::from_str("Preferences"));
    window
}

/// The list at the left edge, 160 wide and as high as the window.
fn create_list(main: MainThreadMarker, preferences: &Preferences) -> Retained<NSScrollView> {
    let table = NSTableView::new(main);
    let column =
        NSTableColumn::initWithIdentifier(NSTableColumn::alloc(main), &NSString::from_str("page"));
    column.setWidth(150.0);
    table.addTableColumn(&column);
    table.setHeaderView(None);
    // SAFETY: the table does not hold them, and `main` has the object until the end.
    unsafe {
        table.setDataSource(Some(ProtocolObject::from_ref(preferences)));
        table.setDelegate(Some(ProtocolObject::from_ref(preferences)));
    }
    let area = NSRect::new(NSPoint::ZERO, NSSize::new(160.0, 320.0));
    let list = NSScrollView::initWithFrame(NSScrollView::alloc(main), area);
    list.setAutoresizingMask(
        nativane::appkit::objc2_app_kit::NSAutoresizingMaskOptions::ViewHeightSizable,
    );
    list.setDocumentView(Some(&table));
    list
}

define_class!(
    /// Knows the pages, and shows the one that is chosen in the list.
    // SAFETY: `NSObject` has no requirements, and there is no `Drop`.
    #[unsafe(super = NSObject)]
    #[thread_kind = MainThreadOnly]
    #[ivars = OnceCell<[Retained<NSView>; 2]>]
    struct Preferences;

    // SAFETY: the protocols have no requirements, and the methods have their signatures.
    unsafe impl NSObjectProtocol for Preferences {}

    unsafe impl NSApplicationDelegate for Preferences {
        #[unsafe(method(applicationShouldTerminateAfterLastWindowClosed:))]
        fn ends_with_window(&self, _: &NSApplication) -> bool {
            true
        }
    }

    unsafe impl NSControlTextEditingDelegate for Preferences {}

    unsafe impl NSTableViewDataSource for Preferences {
        #[unsafe(method(numberOfRowsInTableView:))]
        fn count(&self, _: &NSTableView) -> NSInteger {
            PAGES.len() as NSInteger
        }
    }

    unsafe impl NSTableViewDelegate for Preferences {
        #[unsafe(method_id(tableView:viewForTableColumn:row:))]
        fn row(
            &self,
            _: &NSTableView,
            _: Option<&NSTableColumn>,
            row: NSInteger,
        ) -> Option<Retained<NSView>> {
            let name = usize::try_from(row).ok().and_then(|row| PAGES.get(row));
            name.map(|name| {
                let name = NSString::from_str(name);
                let label = NSTextField::labelWithString(&name, self.mtm());
                label.into_super().into_super()
            })
        }

        #[unsafe(method(tableViewSelectionDidChange:))]
        fn chosen(&self, notification: &NSNotification) {
            let table = notification.object();
            let table = table.and_then(|table| table.downcast::<NSTableView>().ok());
            let row = table.map_or(-1, |table| table.selectedRow());
            let pages = self.ivars().get().into_iter().flatten();
            for (number, page) in pages.enumerate() {
                page.setHidden(number as NSInteger != row);
            }
        }
    }
);

impl Preferences {
    fn new(main: MainThreadMarker) -> Retained<Preferences> {
        let this = Preferences::alloc(main).set_ivars(OnceCell::new());
        // SAFETY: the initializer of `NSObject`.
        unsafe { msg_send![super(this), init] }
    }
}
