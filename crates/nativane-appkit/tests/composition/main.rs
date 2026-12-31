//! Types with the input methods of macOS for Chinese, Japanese and Korean: what is
//! composed is told once it is a text, and ends when the application writes another one.
//!
//! An input method is there for whatever has the keyboard, and the keys go to the
//! application in front. So this is a program of its own, and does something only where
//! nobody is disturbed: if `CI` is set. It leaves the input method that was on before.
#![allow(clippy::expect_used, clippy::unwrap_used, unsafe_code)]

#[cfg(not(target_os = "macos"))]
fn main() {}

#[cfg(target_os = "macos")]
fn main() {
    if std::env::var("CI").is_ok_and(|value| !value.is_empty()) {
        composing::main();
    } else {
        println!("not without CI: this takes the keyboard");
    }
}

#[cfg(target_os = "macos")]
mod composing {
    use std::cell::RefCell;
    use std::ffi::c_void;
    use std::ptr::NonNull;
    use std::rc::Rc;
    use std::time::{Duration, Instant};

    use block2::RcBlock;
    use nativane_appkit::objc2_app_kit::{NSTextField, NSTextInputClient, NSTextView, NSView};
    use nativane_appkit::{AppKit, application, run_until};
    use nativane_core::{Application, Event, EventKind, NodeId, PropertyId, Value, WidgetKind};
    use objc2::rc::Retained;
    use objc2::runtime::AnyObject;
    use objc2_foundation::{NSArray, NSRange, NSRunLoop, NSRunLoopCommonModes, NSString, NSTimer};

    #[link(name = "Carbon", kind = "framework")]
    unsafe extern "C" {
        static kTISPropertyInputSourceID: &'static NSString;
        fn TISCreateInputSourceList(properties: *const c_void, all: u8) -> *mut NSArray<AnyObject>;
        fn TISGetInputSourceProperty(source: &AnyObject, key: &NSString) -> *const NSString;
        fn TISEnableInputSource(source: &AnyObject) -> i32;
        fn TISSelectInputSource(source: &AnyObject) -> i32;
        fn TISCopyCurrentKeyboardInputSource() -> *mut AnyObject;
        fn CGEventCreateKeyboardEvent(
            source: *const c_void,
            key: u16,
            is_down: bool,
        ) -> *mut AnyObject;
        fn CGEventPost(place: u32, event: &AnyObject);
        fn CGEventSetFlags(event: &AnyObject, flags: u64);
    }

    const PINYIN: &str = "com.apple.inputmethod.SCIM.ITABC";
    const JAPANESE: &str = "com.apple.inputmethod.Kotoeri.RomajiTyping.Japanese";
    const KOREAN: &str = "com.apple.inputmethod.Korean.2SetKorean";

    fn id(source: &AnyObject) -> String {
        // SAFETY: the name of a source is a string that the source holds.
        let id = unsafe { TISGetInputSourceProperty(source, kTISPropertyInputSourceID).as_ref() };
        id.map(ToString::to_string).unwrap_or_default()
    }

    fn current() -> Retained<AnyObject> {
        // SAFETY: gives a new object.
        unsafe { Retained::from_raw(TISCopyCurrentKeyboardInputSource()) }.expect("an input source")
    }

    /// Puts back the input method that was on before.
    struct Before(Retained<AnyObject>);

    impl Drop for Before {
        fn drop(&mut self) {
            // SAFETY: a source that the system has given.
            unsafe { TISSelectInputSource(&self.0) };
        }
    }

    /// An application in front with a text input that has the focus.
    struct Desk {
        app: Application,
        appkit: AppKit,
        window: NodeId,
        input: NodeId,
        told: Rc<RefCell<Vec<String>>>,
        /// Wakes the loop for the conditions that are waited for.
        _timer: Retained<NSTimer>,
    }

    impl Desk {
        fn new() -> Desk {
            let (app, appkit) = application().unwrap();
            let window = app.create(WidgetKind::Window).unwrap();
            let input = app.create(WidgetKind::TextInput).unwrap();
            app.append(window, input).unwrap();
            let told: Rc<RefCell<Vec<String>>> = Rc::default();
            for (kind, own) in [
                (EventKind::Change, Rc::clone(&told)),
                (EventKind::Submit, Rc::clone(&told)),
            ] {
                let note = move |event: &Event| {
                    own.borrow_mut().push(match &event.value {
                        Some(Value::String(text)) => text.clone(),
                        _ => "Return".into(),
                    });
                };
                app.set_handler(input, kind, note).unwrap();
            }
            app.focus(input).unwrap();
            let nothing = RcBlock::new(|_: NonNull<NSTimer>| ());
            // SAFETY: the block does nothing, and the name is a constant of the system.
            let timer = unsafe {
                let timer = NSTimer::timerWithTimeInterval_repeats_block(0.01, true, &nothing);
                NSRunLoop::mainRunLoop().addTimer_forMode(&timer, NSRunLoopCommonModes);
                timer
            };
            let desk = Desk {
                app,
                appkit,
                window,
                input,
                told,
                _timer: timer,
            };
            let native = desk.settle_and(|desk| desk.appkit.window(desk.window).unwrap());
            assert!(desk.wait(|| native.isKeyWindow()), "it is not in front");
            desk
        }

        fn settle_and<T>(&self, then: impl FnOnce(&Desk) -> T) -> T {
            assert!(self.wait(|| !self.app.is_turn_requested()));
            then(self)
        }

        /// Runs the loop until this is so, but not for long.
        fn wait(&self, mut is_done: impl FnMut() -> bool) -> bool {
            let deadline = Instant::now() + Duration::from_secs(10);
            self.wait_until(deadline, &mut is_done)
        }

        fn wait_until(&self, deadline: Instant, is_done: &mut dyn FnMut() -> bool) -> bool {
            let mut is_met = false;
            run_until(&self.app, &self.appkit, || {
                is_met = is_done();
                is_met || Instant::now() > deadline
            })
            .unwrap();
            is_met
        }

        fn editor(&self) -> Retained<NSTextView> {
            let field = self.appkit.view(self.input).unwrap();
            let field = field.downcast::<NSTextField>().unwrap();
            field.currentEditor().unwrap().downcast().unwrap()
        }

        /// What the text input shows, with what is composed in brackets.
        fn shown(&self) -> String {
            let editor = self.editor();
            let mut text: Vec<u16> = editor.string().to_string().encode_utf16().collect();
            if NSTextInputClient::hasMarkedText(&*editor) {
                let marked = NSTextInputClient::markedRange(&*editor);
                text.insert(marked.location + marked.length, u16::from(b']'));
                text.insert(marked.location, u16::from(b'['));
            }
            String::from_utf16(&text).unwrap()
        }

        fn press(key: u16) {
            for is_down in [true, false] {
                Self::send(key, is_down, 0);
            }
        }

        /// As a hand does it. Else macOS takes Command for held with all keys that follow.
        fn press_with_command(key: u16) {
            const COMMAND: u16 = 55;
            // `kCGEventFlagMaskCommand`.
            const HELD: u64 = 1 << 20;
            Self::send(COMMAND, true, HELD);
            Self::send(key, true, HELD);
            Self::send(key, false, HELD);
            Self::send(COMMAND, false, 0);
        }

        fn send(key: u16, is_down: bool, held: u64) {
            // SAFETY: gives a new event, and puts it where those of the keyboard are.
            unsafe {
                let event = CGEventCreateKeyboardEvent(std::ptr::null(), key, is_down);
                let event = Retained::from_raw(event).unwrap();
                CGEventSetFlags(&event, held);
                CGEventPost(0, &event);
            }
        }

        /// Presses a key and waits for what it shows.
        #[track_caller]
        fn type_until(&self, key: u16, expected: &str) {
            Self::press(key);
            let is_met = self.wait(|| self.shown() == expected);
            assert!(is_met, "{:?} instead of {expected:?}", self.shown());
        }

        #[track_caller]
        fn expect_told(&self, expected: &[&str]) {
            self.wait(|| self.told.borrow().len() >= expected.len());
            self.settle_and(|_| ());
            assert_eq!(self.told.take(), expected);
        }

        fn write(&self, text: &str) {
            self.app.set(self.input, PropertyId::Value, text).unwrap();
            self.settle_and(|_| ());
        }

        /// Switches an input method on, and waits until it has taken over: it says that
        /// it is there before it does.
        #[track_caller]
        fn switch(&self, wanted: &str, key: u16, is_there: impl Fn(&str) -> bool) {
            // SAFETY: gives a new list.
            let all = unsafe {
                Retained::from_raw(TISCreateInputSourceList(std::ptr::null(), 1)).unwrap()
            };
            let find = |name: &str| {
                let mut all = all.iter();
                all.find(|source| id(source) == name)
            };
            let own = find(wanted).unwrap_or_else(|| panic!("there is no {wanted}"));
            let around = wanted.rsplit_once('.').and_then(|(around, _)| find(around));
            // SAFETY: sources that the system has given.
            unsafe {
                around.map(|around| TISEnableInputSource(&around));
                assert_eq!(TISEnableInputSource(&own), 0);
                assert_eq!(TISSelectInputSource(&own), 0);
            }
            assert!(self.wait(|| id(&current()) == wanted), "{wanted} is not on");
            // What is in the text input from before would pass for what the key shows,
            // and the key would be under way while the text input is emptied.
            self.clear();
            // Until then the key is a plain letter.
            let deadline = Instant::now() + Duration::from_secs(30);
            let mut tries = Vec::new();
            while Instant::now() < deadline {
                Self::press(key);
                // Each key shows something, so wait for that before the next one.
                let soon = Instant::now() + Duration::from_secs(5);
                self.wait_until(soon, &mut || !self.shown().is_empty());
                let shown = self.shown();
                if is_there(&shown) {
                    self.clear();
                    return;
                }
                tries.push(shown);
                self.clear();
            }
            panic!(
                "{wanted} composes nothing: the keys showed {tries:?}; {}",
                self.state()
            );
        }

        /// What tells why an input method does not get the keys.
        fn state(&self) -> String {
            let editor = self.editor();
            let context = NSView::inputContext(&editor);
            let selected = context.and_then(|context| context.selectedKeyboardInputSource());
            let window = self.appkit.window(self.window).unwrap();
            format!(
                "the source that is on is {}, that of the text input {:?}, \
                 the window has the keyboard: {}",
                id(&current()),
                selected.map(|source| source.to_string()),
                window.isKeyWindow()
            )
        }

        /// Gives up what is composed, and empties the text input.
        fn clear(&self) {
            let window = self.appkit.window(self.window).unwrap();
            window.makeFirstResponder(None);
            self.settle_and(|_| ());
            self.write("");
            self.app.focus(self.input).unwrap();
            self.settle_and(|_| ());
            assert_eq!(self.shown(), "");
            self.told.take();
        }
    }

    pub fn main() {
        // SAFETY: there is no other thread yet.
        unsafe { std::env::remove_var("NATIVANE_BACKGROUND") };
        let _before = Before(current());
        let desk = Desk::new();
        chinese(&desk);
        println!("chinese: ok");
        japanese(&desk);
        println!("japanese: ok");
        korean(&desk);
        println!("korean: ok");
        menu(&desk);
        println!("menu: ok");
        let mut desk = desk;
        dialog(&mut desk);
        println!("dialog: ok");
    }

    /// While an input method composes, Return and Escape are its own, not those of the
    /// Dialog around the text.
    fn dialog(desk: &mut Desk) {
        let [n, enter, escape] = [45, 36, 53];
        let window = desk.window;
        desk.window = desk.app.create(WidgetKind::Dialog).unwrap();
        desk.input = desk.app.create(WidgetKind::TextInput).unwrap();
        desk.app.append(desk.window, desk.input).unwrap();
        for (node, kind) in [
            (desk.input, EventKind::Change),
            (desk.input, EventKind::Submit),
            (desk.window, EventKind::Closed),
        ] {
            let own = Rc::clone(&desk.told);
            let note = move |event: &Event| {
                own.borrow_mut().push(match (&event.value, event.kind) {
                    (Some(Value::String(text)), _) => text.clone(),
                    (_, EventKind::Closed) => "closed".into(),
                    _ => "Return".into(),
                });
            };
            desk.app.set_handler(node, kind, note).unwrap();
        }
        desk.app.open(desk.window, window).unwrap();
        desk.app.focus(desk.input).unwrap();
        let native = desk.settle_and(|desk| desk.appkit.window(desk.window).unwrap());
        assert!(desk.wait(|| native.isKeyWindow()), "it is not in front");
        desk.told.take();
        desk.switch(PINYIN, n, |shown| shown == "[n]");
        desk.type_until(n, "[n]");
        desk.type_until(escape, "");
        desk.expect_told(&[]);
        desk.type_until(n, "[n]");
        desk.type_until(enter, "n");
        desk.expect_told(&["n"]);
        // Without it they are the Dialog's.
        Desk::press(enter);
        desk.expect_told(&["Return"]);
        Desk::press(escape);
        desk.expect_told(&["closed"]);
    }

    /// The keys that are pressed while an input method composes are its own.
    fn menu(desk: &Desk) {
        let [n, i, s, enter] = [45, 34, 1, 36];
        let save = desk.app.create(WidgetKind::MenuItem).unwrap();
        desk.app.set(save, PropertyId::Shortcut, "Ctrl+S").unwrap();
        let told = Rc::clone(&desk.told);
        let note = move |_: &Event| told.borrow_mut().push("saved".into());
        desk.app.set_handler(save, EventKind::Click, note).unwrap();
        let file = desk.app.create(WidgetKind::Menu).unwrap();
        desk.app.set(file, PropertyId::Text, "File").unwrap();
        desk.app.append(file, save).unwrap();
        desk.app.append(desk.window, file).unwrap();
        desk.clear();
        desk.switch(PINYIN, n, |shown| shown == "[n]");
        desk.type_until(n, "[n]");
        Desk::press_with_command(s);
        desk.type_until(i, "[ni]");
        desk.expect_told(&[]);
        desk.type_until(enter, "ni");
        desk.expect_told(&["ni"]);
        // Without a composition they are the application's.
        Desk::press_with_command(s);
        desk.expect_told(&["saved"]);
        desk.app.destroy(file).unwrap();
        desk.settle_and(|_| ());
        desk.clear();
    }

    fn chinese(desk: &Desk) {
        let [n, i, h, a, o, space, enter] = [45, 34, 4, 0, 31, 49, 36];
        desk.switch(PINYIN, n, |shown| shown == "[n]");
        desk.type_until(n, "[n]");
        desk.type_until(i, "[ni]");
        desk.expect_told(&[]);
        // The text that it has already leaves it alone, and another one ends it.
        desk.write("");
        desk.type_until(h, "[ni h]");
        desk.write("<>");
        assert_eq!(desk.shown(), "<>");
        desk.type_until(n, "<>[n]");
        desk.type_until(i, "<>[ni]");
        desk.type_until(h, "<>[ni h]");
        desk.type_until(a, "<>[ni ha]");
        desk.type_until(o, "<>[ni hao]");
        desk.expect_told(&[]);
        desk.type_until(space, "<>你好");
        desk.expect_told(&["<>你好"]);
        // Return takes the letters as they are, and is no `submit`.
        desk.type_until(n, "<>你好[n]");
        desk.type_until(enter, "<>你好n");
        desk.expect_told(&["<>你好n"]);
        Desk::press(enter);
        desk.expect_told(&["Return"]);
    }

    fn japanese(desk: &Desk) {
        let [n, i, h, a, enter] = [45, 34, 4, 0, 36];
        desk.switch(JAPANESE, h, |shown| shown.starts_with('['));
        desk.type_until(n, "[n]");
        desk.type_until(i, "[に]");
        desk.write("ab");
        assert_eq!(desk.shown(), "ab");
        desk.type_until(n, "ab[n]");
        desk.type_until(i, "ab[に]");
        desk.type_until(h, "ab[にh]");
        desk.type_until(a, "ab[には]");
        desk.expect_told(&[]);
        desk.type_until(enter, "abには");
        desk.expect_told(&["abには"]);
        Desk::press(enter);
        desk.expect_told(&["Return"]);
    }

    /// It marks nothing: each key is a text, and replaces the character before.
    fn korean(desk: &Desk) {
        let [d, k, s, u] = [2, 40, 1, 32];
        desk.switch(KOREAN, d, |shown| shown == "ㅇ");
        desk.type_until(d, "ㅇ");
        desk.type_until(k, "아");
        desk.type_until(s, "안");
        desk.type_until(s, "안ㄴ");
        desk.type_until(u, "안녀");
        desk.type_until(d, "안녕");
        let told = desk.told.take();
        assert_eq!(told.last().map(String::as_str), Some("안녕"), "{told:?}");
        // What the application writes behind the caret leaves the syllable alone.
        desk.clear();
        desk.write("!");
        desk.editor().setSelectedRange(NSRange::new(0, 0));
        desk.type_until(d, "ㅇ!");
        desk.write("ㅇ?");
        desk.type_until(k, "아?");
        // One that is gone does not come back.
        desk.clear();
        desk.type_until(d, "ㅇ");
        desk.write("x");
        desk.type_until(k, "xㅏ");
    }
}
