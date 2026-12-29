//! The panels of AppKit for files, `NSOpenPanel` and `NSSavePanel`.
//!
//! What they show is drawn by a process of macOS, so there is nothing in them that the
//! backend could look at or operate. They ask their delegate about files and names.

use std::path::Path;

use block2::RcBlock;
use nativane_core::Files;
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, NSObject, NSObjectProtocol, ProtocolObject};
use objc2::{
    ClassType, DefinedClass, MainThreadMarker, MainThreadOnly, Message, define_class, msg_send,
};
use objc2_app_kit::{
    NSModalResponse, NSModalResponseAbort, NSModalResponseOK, NSOpenPanel, NSOpenSavePanelDelegate,
    NSSavePanel, NSWindow, NSWorkspace,
};
use objc2_foundation::{NSString, NSURL, NSURLBookmarkResolutionOptions};

use super::classes::guard;

/// What a panel is to be like.
#[derive(Clone, Debug, Default)]
pub(crate) struct Wish {
    pub is_save: bool,
    pub title: String,
    pub extensions: Vec<String>,
    pub file_name: String,
    pub is_multiple: bool,
    pub is_for_folders: bool,
}

define_class!(
    /// Answers what a panel asks about files, with the extensions that it holds.
    // SAFETY: `NSObject` has no requirements for these methods, and there is no `Drop`.
    #[unsafe(super = NSObject)]
    #[thread_kind = MainThreadOnly]
    #[ivars = Vec<String>]
    pub(crate) struct PanelDelegate;

    // SAFETY: the protocol has no requirements.
    unsafe impl NSObjectProtocol for PanelDelegate {}

    // SAFETY: the methods have the types of the protocol.
    unsafe impl NSOpenSavePanelDelegate for PanelDelegate {
        /// Whether something can be chosen, or opened if it is a folder. Only an NSOpenPanel
        /// asks. A type of macOS in place of this would offer more: `txt` stands for all plain
        /// texts there.
        #[unsafe(method(panel:shouldEnableURL:))]
        fn is_offered(&self, _panel: &AnyObject, url: &NSURL) -> bool {
            guard(|| {
                // An alias or a link counts as what it leads to, which the panel gives for it.
                let url = target(url);
                let path = url.path().map(|path| path.to_string()).unwrap_or_default();
                // A folder that the Finder shows as one file, such as an application, is one.
                let is_folder = || {
                    let all = NSWorkspace::sharedWorkspace();
                    Path::new(&path).is_dir()
                        && !all.isFilePackageAtPath(&NSString::from_str(&path))
                };
                self.is_known(&path) || is_folder()
            })
        }

        /// The name that the user has confirmed, as it is to be. macOS asks after this whether
        /// to replace a file. With a type in place of this, it would make `jpeg` of `jpg`.
        #[unsafe(method_id(panel:userEnteredFilename:confirmed:))]
        fn name(
            &self,
            _panel: &AnyObject,
            name: &NSString,
            is_confirmed: bool,
        ) -> Option<Retained<NSString>> {
            let full = guard(|| {
                let name = name.to_string();
                let first = self.ivars().first().filter(|_| is_confirmed);
                let first = first.filter(|_| extension(&name).is_none())?;
                Some(format!("{}.{first}", name.trim_end_matches('.')))
            });
            Some(full.map_or_else(|| name.retain(), |full| NSString::from_str(&full)))
        }
    }
);

impl PanelDelegate {
    fn new(main: MainThreadMarker, extensions: Vec<String>) -> Retained<PanelDelegate> {
        let this = PanelDelegate::alloc(main).set_ivars(extensions);
        // SAFETY: the initializer of `NSObject`, which cannot fail.
        unsafe { msg_send![super(this), init] }
    }

    fn is_known(&self, path: &str) -> bool {
        let is_same = |found: &str| {
            let mut all = self.ivars().iter();
            all.any(|known| known.to_lowercase() == found.to_lowercase())
        };
        extension(path).is_some_and(is_same)
    }
}

// The bindings of objc2-app-kit take these two as never nil, and panic.

/// `+[NSOpenPanel openPanel]`.
fn open_panel(_main: MainThreadMarker) -> Option<Retained<NSOpenPanel>> {
    // SAFETY: the method takes nothing and returns a panel or nil, on the main thread, of
    // which there is the marker.
    unsafe { msg_send![NSOpenPanel::class(), openPanel] }
}

/// `+[NSSavePanel savePanel]`.
fn save_panel(_main: MainThreadMarker) -> Option<Retained<NSSavePanel>> {
    // SAFETY: as above.
    unsafe { msg_send![NSSavePanel::class(), savePanel] }
}

/// What a symbolic link or an alias of the Finder leads to, as far as that shows without
/// asking the user or mounting anything. Else the URL itself.
fn target(url: &NSURL) -> Retained<NSURL> {
    let resolved = url.URLByResolvingSymlinksInPath();
    let url = resolved.unwrap_or_else(|| url.retain());
    let options =
        NSURLBookmarkResolutionOptions::WithoutUI | NSURLBookmarkResolutionOptions::WithoutMounting;
    // It gives the URL back that is no alias.
    let found = NSURL::URLByResolvingAliasFileAtURL_options_error(&url, options);
    found.unwrap_or(url)
}

fn extension(path: &str) -> Option<&str> {
    let extension = Path::new(path).extension()?.to_str()?;
    (!extension.is_empty()).then_some(extension)
}

/// A panel, on the screen or not.
#[derive(Clone)]
pub(crate) struct Panel {
    native: Retained<NSSavePanel>,
    /// The same, if it is one. It may say otherwise itself when it is asked.
    open: Option<Retained<NSOpenPanel>>,
    /// The panel does not hold it.
    _delegate: Option<Retained<PanelDelegate>>,
}

impl Panel {
    /// `None` if AppKit does not give one, which it has done on a Mac with a locked screen.
    pub fn new(main: MainThreadMarker, wish: &Wish) -> Option<Panel> {
        let open = if wish.is_save {
            None
        } else {
            Some(open_panel(main)?)
        };
        if let Some(open) = &open {
            open.setAllowsMultipleSelection(wish.is_multiple);
            open.setCanChooseFiles(!wish.is_for_folders);
            open.setCanChooseDirectories(wish.is_for_folders);
            open.setCanCreateDirectories(wish.is_for_folders);
        }
        let native = match &open {
            Some(open) => Retained::into_super(open.clone()),
            None => save_panel(main)?,
        };
        if !wish.title.is_empty() {
            // A sheet has no title bar.
            native.setMessage(Some(&NSString::from_str(&wish.title)));
        }
        if !wish.file_name.is_empty() {
            native.setNameFieldStringValue(&NSString::from_str(&wish.file_name));
        }
        let is_limited = !wish.extensions.is_empty() && !wish.is_for_folders;
        let delegate = is_limited.then(|| PanelDelegate::new(main, wish.extensions.clone()));
        if let Some(delegate) = &delegate {
            // SAFETY: it is of the protocol, and the panel does not outlive it: they go
            // together, and the panel only knows it weakly.
            unsafe { native.setDelegate(Some(ProtocolObject::from_ref(&**delegate))) };
        }
        Some(Panel {
            native,
            open,
            _delegate: delegate,
        })
    }

    pub fn window(&self) -> Retained<NSWindow> {
        self.native.clone().into_super().into_super()
    }

    /// Shows it as a sheet of a window. `ended` is called once it has gone, however that is.
    pub fn begin(&self, over: &NSWindow, ended: impl Fn(NSModalResponse) + 'static) {
        let ended = RcBlock::new(move |response| guard(|| ended(response)));
        let panel = &self.native;
        panel.beginSheetModalForWindow_completionHandler(over, &ended);
    }

    /// What the user has chosen, by the response with which it has ended.
    pub fn answer(&self, response: NSModalResponse) -> Files {
        if response == NSModalResponseAbort {
            return Files::Failed("macOS has not shown it".into());
        }
        if response != NSModalResponseOK {
            return Files::Cancelled;
        }
        let urls = match &self.open {
            Some(open) => open.URLs().to_vec(),
            None => self.native.URL().into_iter().collect(),
        };
        chosen(&urls)
    }
}

/// The paths, or the names of those that have none.
fn chosen(urls: &[Retained<NSURL>]) -> Files {
    let mut paths = Vec::new();
    let mut nameless = Vec::new();
    for url in urls {
        match url.path().filter(|_| url.isFileURL()) {
            Some(path) => paths.push(path.to_string()),
            None => nameless.extend(url.absoluteString().map(|name| name.to_string())),
        }
    }
    if nameless.is_empty() {
        Files::Chosen(paths)
    } else {
        Files::WithoutPath(nameless)
    }
}
