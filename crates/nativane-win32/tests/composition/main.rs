//! Input methods that compose, those of Windows itself: rule 5 of the architecture
//! document. Pinyin shows what it composes beside the text, Korean in it.
//!
//! Every Windows with a desktop has them, but one that was made smaller may not.
//! Then these tests pass at once, except in CI.
//!
//! This is a program of its own, as an input method is there for all that has the
//! focus.
#![cfg(windows)]
#![allow(clippy::expect_used, clippy::unwrap_used, unsafe_code)]

#[path = "../common/mod.rs"]
mod common;
use common::{support, user};

use std::cell::RefCell;
use std::time::{Duration, Instant};

use nativane_core::{Action, Align, EventKind, NodeId, PropertyId, Value, WidgetKind};
use nativane_win32::windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use nativane_win32::windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance};
use nativane_win32::windows::Win32::UI::Input::Ime::{
    GCS_COMPSTR, IME_CMODE_NATIVE, ImmGetCompositionStringW, ImmGetContext, ImmGetConversionStatus,
    ImmGetOpenStatus, ImmReleaseContext, ImmSetConversionStatus, ImmSetOpenStatus,
};
use nativane_win32::windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyboardLayout, VIRTUAL_KEY, VK_CONTROL, VK_ESCAPE, VK_G, VK_I, VK_K, VK_N, VK_R, VK_RETURN,
    VK_S, VK_SPACE,
};
use nativane_win32::windows::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass};
use nativane_win32::windows::Win32::UI::TextServices::{
    CLSID_TF_InputProcessorProfiles, GUID_TFCAT_TIP_KEYBOARD, ITfInputProcessorProfileMgr,
    TF_INPUTPROCESSORPROFILE, TF_IPPMF_DONTCARECURRENTINPUTLANGUAGE, TF_IPPMF_ENABLEPROFILE,
    TF_IPPMF_FORSESSION,
};
use nativane_win32::windows::Win32::UI::WindowsAndMessaging as wm;

use common::list::scene;
use support::{Ui, content, desktop, handled, select, selection};
use user::{bring_to_front, press};

const PINYIN: u16 = 0x804;
const KOREAN: u16 = 0x412;

thread_local! {
    /// What an input method has told the control, for a test that fails.
    static LOG: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
    /// The texts that [`rewrite`] was told of.
    static EVENTS: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
}

unsafe extern "system" fn note(
    control: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _: usize,
    _: usize,
) -> LRESULT {
    // SAFETY: with what this function was called with.
    let answer = unsafe { DefSubclassProc(control, message, wparam, lparam) };
    let name = match message {
        wm::WM_IME_STARTCOMPOSITION => "start",
        wm::WM_IME_COMPOSITION => "composition",
        wm::WM_IME_ENDCOMPOSITION => "end",
        wm::WM_KEYDOWN => "key",
        wm::WM_CHAR => "letter",
        wm::WM_SETTEXT => "text",
        wm::WM_KILLFOCUS => "focus",
        _ => return answer,
    };
    let (text, place) = (content(control), selection(control));
    let line = format!("{name} {:x} {:x}: {text:?} {place:?}", wparam.0, lparam.0);
    LOG.with_borrow_mut(|log| log.push(line));
    answer
}

/// # Safety
///
/// The profile is one that the interface has returned.
unsafe fn activate(
    manager: &ITfInputProcessorProfileMgr,
    profile: &TF_INPUTPROCESSORPROFILE,
) -> nativane_win32::windows::core::Result<()> {
    let flags =
        TF_IPPMF_FORSESSION | TF_IPPMF_ENABLEPROFILE | TF_IPPMF_DONTCARECURRENTINPUTLANGUAGE;
    // SAFETY: by the contract of this function.
    unsafe {
        manager.ActivateProfile(
            profile.dwProfileType,
            profile.langid,
            &profile.clsid,
            &profile.guidProfile,
            profile.hkl,
            flags,
        )
    }
}

/// A TextInput that has the focus of the window in front, and an input method.
struct Typist<'a> {
    ui: &'a Ui,
    input: NodeId,
    manager: ITfInputProcessorProfileMgr,
    language: u16,
    /// What was active before.
    before: TF_INPUTPROCESSORPROFILE,
    /// The input method.
    method: TF_INPUTPROCESSORPROFILE,
}

impl Typist<'_> {
    /// `None` if this Windows does not have the input method.
    fn new<'a>(ui: &'a Ui, input: NodeId, language: u16) -> Option<Typist<'a>> {
        // SAFETY: the class is that of the interface.
        let manager: ITfInputProcessorProfileMgr = unsafe {
            CoCreateInstance(&CLSID_TF_InputProcessorProfiles, None, CLSCTX_INPROC_SERVER)
        }
        .unwrap();
        let mut before = TF_INPUTPROCESSORPROFILE::default();
        // SAFETY: a call of an interface that is there, with a place for the answer.
        unsafe { manager.GetActiveProfile(&GUID_TFCAT_TIP_KEYBOARD, &mut before) }.unwrap();
        let mut typist = Typist {
            ui,
            input,
            manager,
            language,
            before,
            method: TF_INPUTPROCESSORPROFILE::default(),
        };
        let method = typist.find(language);
        let Some(method) = method else {
            assert!(
                std::env::var_os("CI").is_none(),
                "no input method for {language:x}"
            );
            return None;
        };
        // SAFETY: the procedure is a function of this module.
        unsafe { SetWindowSubclass(ui.handle(input), Some(note), 77, 0) }.unwrap();
        LOG.take();
        typist.method = method;
        typist.activate(&method);
        // Some begin with the letters of the keyboard.
        typist.wait("the letters of the language", || {
            let control = ui.handle(input);
            // SAFETY: the numbers are there for the call to write into, and the
            // context is given back once.
            unsafe {
                let (mut mode, mut sentence) = Default::default();
                let context = ImmGetContext(control);
                let _ = ImmGetConversionStatus(context, Some(&mut mode), Some(&mut sentence));
                let is_open = ImmGetOpenStatus(context).as_bool();
                let is_native = is_open && mode.contains(IME_CMODE_NATIVE);
                if !is_native {
                    let _ = ImmSetOpenStatus(context, true);
                    let _ = ImmSetConversionStatus(context, mode | IME_CMODE_NATIVE, sentence);
                }
                let _ = ImmReleaseContext(control, context);
                LOG.with_borrow_mut(|log| log.push(format!("open {is_open}, mode {mode:?}")));
                is_native
            }
        });
        typist.warm_up();
        Some(typist)
    }

    /// The input method for one of the two languages, as Windows has others for them.
    fn find(&self, language: u16) -> Option<TF_INPUTPROCESSORPROFILE> {
        const PINYIN_ID: u128 = 0x81d4e9c9_1d3b_41bc_9e6c_4b40bf79e35e;
        const KOREAN_ID: u128 = 0xa028ae76_01b1_46c2_99c4_acd9858ae02f;
        // SAFETY: calls of an interface that is there, with a place for one.
        unsafe {
            let all = self.manager.EnumProfiles(0).ok()?;
            loop {
                let (mut one, mut count) = ([TF_INPUTPROCESSORPROFILE::default()], 0);
                let is_there = all.Next(&mut one, &mut count).is_ok() && count == 1;
                let [one] = is_there.then_some(one)?;
                let is_known = [PINYIN_ID, KOREAN_ID].contains(&one.clsid.to_u128());
                if one.langid == language && is_known {
                    return Some(one);
                }
            }
        }
    }

    fn activate(&self, profile: &TF_INPUTPROCESSORPROFILE) {
        // Windows takes its time for this, and now and then forgets it.
        let mut last: Option<Instant> = None;
        self.wait("the input method", || {
            // SAFETY: takes the number of a thread, or 0 for this one.
            let layout = unsafe { GetKeyboardLayout(0) }.0 as usize as u16;
            if layout == profile.langid {
                return true;
            }
            if last.is_none_or(|last| last.elapsed() > Duration::from_millis(500)) {
                last = Some(Instant::now());
                LOG.with_borrow_mut(|log| log.push(format!("layout {layout:x}")));
                // SAFETY: a call of an interface that is there.
                unsafe { activate(&self.manager, profile) }.unwrap();
            }
            false
        });
    }

    /// Types until the input method composes, which it does a while after it says so,
    /// and has everything as before.
    fn warm_up(&self) {
        let ui = self.ui;
        let before = ui.value(self.input, PropertyId::Value);
        let text = content(self.control());
        let mut switched = Instant::now();
        loop {
            LOG.take();
            // The first time after the start of Windows it may not be loaded yet when Windows
            // says that it is there. It lets all letters through then, until somebody switches
            // to it once more.
            if switched.elapsed() > Duration::from_secs(1) {
                switched = Instant::now();
                // SAFETY: a call of an interface that is there.
                unsafe { activate(&self.manager, &self.method) }.unwrap();
            }
            press(&[], VK_G);
            let has =
                |what: &str| LOG.with_borrow(|log| log.iter().any(|line| line.starts_with(what)));
            self.wait("a letter", || {
                has("composition") || content(self.control()) != text
            });
            let is_ready = has("composition");
            if is_ready {
                // As the user ends it. If a program does, some go on with what they
                // had. The space comes last if it is typed at all.
                press(&[], VK_SPACE);
                let last = if self.language == KOREAN {
                    "letter 20 "
                } else {
                    "letter "
                };
                self.wait("the end", || has(last));
            }
            ui.settle();
            // After a long wait some have typed the letter twice, and it was not taken back.
            let typed = (
                ui.value(self.input, PropertyId::Value),
                content(self.control()),
            );
            ui.set(self.input, PropertyId::Value, before.clone());
            ui.settle();
            let events = ui.take_events();
            assert_eq!(
                content(self.control()),
                text,
                "value and text before: {typed:?}, {events:?}, {:#?}",
                LOG.take()
            );
            if is_ready {
                return;
            }
        }
    }

    /// Presses a key and waits for what comes of it.
    #[track_caller]
    fn press(&self, key: VIRTUAL_KEY, what: &str, is_done: impl FnMut() -> bool) {
        press(&[], key);
        self.wait(what, is_done);
        self.ui.settle();
    }

    #[track_caller]
    fn wait(&self, what: &str, mut is_done: impl FnMut() -> bool) {
        // An input method that is loaded for the first time holds up the loop, for seconds on a
        // slow machine, and what it makes of the key comes after that. So only the time counts
        // in which the loop runs.
        let (mut waited, mut last) = (Duration::ZERO, Instant::now());
        self.ui.wait_for(what, || {
            waited += last.elapsed().min(Duration::from_millis(100));
            last = Instant::now();
            let is_late = waited.as_secs() >= 10;
            assert!(!is_late, "never: {what}, {}\n{:#?}", desktop(), LOG.take());
            is_done()
        });
    }

    fn control(&self) -> HWND {
        self.ui.handle(self.input)
    }

    /// What is composed just now.
    fn composed(&self) -> String {
        let mut text = [0_u16; 50];
        // SAFETY: the slice is there for the call to write into, which is told how
        // large it is. The context is given back once.
        let length = unsafe {
            let context = ImmGetContext(self.control());
            let (place, size) = (text.as_mut_ptr().cast(), size_of_val(&text) as u32);
            let length = ImmGetCompositionStringW(context, GCS_COMPSTR, Some(place), size);
            let _ = ImmReleaseContext(self.control(), context);
            length
        };
        String::from_utf16_lossy(&text[..usize::try_from(length).unwrap_or(0) / 2])
    }
}

impl Drop for Typist<'_> {
    /// The other tests have the keyboard that they know.
    fn drop(&mut self) {
        if std::thread::panicking() {
            // SAFETY: a call of an interface that is there.
            let _ = unsafe { activate(&self.manager, &self.before) };
        } else {
            self.activate(&self.before);
        }
    }
}

fn form(ui: &Ui, value: &str) -> (NodeId, NodeId, NodeId) {
    form_with(ui, WidgetKind::TextInput, value)
}

fn form_with(ui: &Ui, kind: WidgetKind, value: &str) -> (NodeId, NodeId, NodeId) {
    let label = ui.text(WidgetKind::Label, "above");
    let input = ui.node(kind, &[(PropertyId::Value, value.into())]);
    let (window, _) = ui.window(&[label, input]);
    ui.settle();
    bring_to_front(ui, window);
    handled(ui.app.focus(input));
    ui.settle();
    (window, label, input)
}

fn change(node: NodeId, value: &str) -> (NodeId, EventKind, Option<Value>) {
    (node, EventKind::Change, Some(value.into()))
}

#[test]
fn a_composition_beside_the_text_goes_on_whatever_changes() {
    let ui = Ui::new();
    let (window, label, input) = form(&ui, "x");
    ui.listen(input, EventKind::Change);
    ui.listen(input, EventKind::Submit);
    let Some(typist) = Typist::new(&ui, input, PINYIN) else {
        return;
    };
    typist.press(VK_N, "the composition", || !typist.composed().is_empty());
    // Everything around it changes, and its value back to what it was.
    ui.set(label, PropertyId::Text, "a line that is\nhigher");
    ui.set(input, PropertyId::Placeholder, "hint");
    ui.set(input, PropertyId::AccessibleLabel, "Word");
    ui.length(window, PropertyId::Width, 500.0);
    ui.set(input, PropertyId::Value, "y");
    ui.set(input, PropertyId::Value, "x");
    handled(ui.app.focus(input));
    ui.settle();
    typist.press(VK_I, "the second letter", || typist.composed().len() > 1);
    let composed = typist.composed().replace(['\'', ' '], "");
    assert_eq!(composed, "ni", "{:#?}", LOG.take());
    assert_eq!(content(typist.control()), "x");
    // Enter would belong to the input method.
    assert!(ui.app.perform(input, &Action::Submit).is_err());
    assert_eq!(ui.take_events(), []);
    typist.press(VK_SPACE, "the word", || {
        content(typist.control()).chars().count() == 2
    });
    assert_eq!(ui.take_events(), [change(input, "x你")]);

    // Another text of the application goes in, and the word behind it.
    typist.press(VK_N, "a second one", || !typist.composed().is_empty());
    ui.set(input, PropertyId::Value, "written");
    ui.settle();
    assert_eq!(content(typist.control()), "written");
    typist.press(VK_I, "the second letter", || typist.composed().len() > 1);
    typist.press(VK_SPACE, "the word", || {
        content(typist.control()).chars().count() == 8
    });
    assert_eq!(ui.take_events(), [change(input, "written你")]);
    assert!(ui.app.perform(input, &Action::Submit).is_ok());
}

/// Has the application give a TextInput what this makes of each text of the user.
fn rewrite(ui: &Ui, input: NodeId, how: fn(&str) -> String) {
    let app = ui.app.downgrade();
    let handler = move |event: &nativane_core::Event| {
        let Some(Value::String(typed)) = &event.value else {
            return;
        };
        EVENTS.with_borrow_mut(|events| events.push(typed.clone()));
        let app = app.upgrade().unwrap();
        app.set(event.node, PropertyId::Value, how(typed)).unwrap();
    };
    handled(ui.app.set_handler(input, EventKind::Change, handler));
}

#[test]
fn a_syllable_in_the_text_is_composed_while_the_application_confirms_it() {
    let ui = Ui::new();
    let (.., input) = form(&ui, "x");
    rewrite(&ui, input, str::to_owned);
    let Some(typist) = Typist::new(&ui, input, KOREAN) else {
        return;
    };
    EVENTS.take();
    let is = |text: &'static str| {
        let control = typist.control();
        move || content(control) == text
    };
    typist.press(VK_G, "the first letter", is("xㅎ"));
    typist.press(VK_K, "the second", is("x하"));
    typist.press(VK_S, "the third", is("x한"));
    assert_eq!(ui.value(input, PropertyId::Value), "x한".into());
    typist.press(VK_R, "the next syllable", is("x한ㄱ"));
    typist.press(VK_K, "its second letter", is("x한가"));
    assert_eq!(ui.value(input, PropertyId::Value), "x한가".into());
    // Windows takes a finished syllable out of the text for a moment. Nobody sees it.
    let expected = ["xㅎ", "x하", "x한", "x한ㄱ", "x한가"];
    assert_eq!(EVENTS.take(), expected, "{:#?}", LOG.take());
    // It has the focus no more, and the input method puts in what it has.
    ui.set(input, PropertyId::Enabled, false);
    ui.settle();
    typist.wait("the end", || typist.composed().is_empty());
    ui.settle();
    assert_eq!(content(typist.control()), "x한가");
    assert_eq!(ui.value(input, PropertyId::Value), "x한가".into());
}

/// If the application writes another text, a letter that was composed in it is
/// there once.
#[test]
fn a_syllable_in_a_text_that_is_rewritten_is_not_doubled() {
    let ui = Ui::new();
    let (.., input) = form(&ui, "x");
    rewrite(&ui, input, str::to_uppercase);
    let Some(typist) = Typist::new(&ui, input, KOREAN) else {
        return;
    };
    let is = |text: &'static str| {
        let control = typist.control();
        move || content(control) == text
    };
    typist.press(VK_G, "the first letter", is("Xㅎ"));
    typist.press(VK_K, "the second", is("Xㅎㅏ"));
    assert_eq!(ui.value(input, PropertyId::Value), "Xㅎㅏ".into());
    assert_eq!(selection(typist.control()), (3, 3));
}

#[test]
fn an_input_method_writes_into_a_text_with_several_lines() {
    let ui = Ui::new();
    let (_, label, area) = form_with(&ui, WidgetKind::TextArea, "x\n");
    let control = ui.handle(area);
    select(control, 3, 3);
    ui.listen(area, EventKind::Change);
    if let Some(typist) = Typist::new(&ui, area, PINYIN) {
        typist.press(VK_N, "the composition", || !typist.composed().is_empty());
        ui.set(label, PropertyId::Text, "another");
        ui.length(area, PropertyId::Height, 150.0);
        ui.set(area, PropertyId::Value, "x\r\n");
        ui.settle();
        assert!(!typist.composed().is_empty(), "{:#?}", LOG.take());
        // The input method takes Enter, and the letters are in the text.
        typist.press(VK_RETURN, "the letters", || typist.composed().is_empty());
        assert_eq!(ui.events(1), [change(area, "x\nn")]);
        assert_eq!(content(control), "x\r\nn");
    }
    ui.set(area, PropertyId::Value, "x\n");
    rewrite(&ui, area, str::to_uppercase);
    ui.settle();
    select(control, 3, 3);
    let Some(typist) = Typist::new(&ui, area, KOREAN) else {
        return;
    };
    let is = |text: &'static str| move || content(control) == text;
    typist.press(VK_G, "the first letter", is("X\r\nㅎ"));
    typist.press(VK_K, "the second", is("X\r\nㅎㅏ"));
    assert_eq!(ui.value(area, PropertyId::Value), "X\nㅎㅏ".into());
    assert_eq!(selection(control), (5, 5));
    // Another `wrap` is another control, which has the letter that was composed.
    typist.press(VK_G, "a third", is("X\r\nㅎㅏㅎ"));
    ui.set(area, PropertyId::Wrap, false);
    ui.settle();
    assert_eq!(content(ui.handle(area)), "X\r\nㅎㅏㅎ");
    assert_eq!(ui.value(area, PropertyId::Value), "X\nㅎㅏㅎ".into());
}

/// The letter that is composed goes out of the text before the new one comes in, and the
/// caret is as far from the start as it was with it.
#[test]
fn a_syllable_within_lines_that_are_rewritten_keeps_its_place() {
    let ui = Ui::new();
    let (.., area) = form_with(&ui, WidgetKind::TextArea, "ab\ncd");
    let control = ui.handle(area);
    rewrite(&ui, area, str::to_uppercase);
    let Some(typist) = Typist::new(&ui, area, KOREAN) else {
        return;
    };
    let is = |text: &'static str| move || content(control) == text;
    // Within a line, and at the end of one that is not the last.
    for (place, first, second) in [
        (1, "AㅎB\r\nCD", "AㅎㅏB\r\nCD"),
        (2, "ABㅎ\r\nCD", "ABㅎㅏ\r\nCD"),
    ] {
        ui.set(area, PropertyId::Value, "ab\ncd");
        ui.settle();
        select(control, place, place);
        typist.press(VK_G, "the first letter", is(first));
        let (next, last) = (place + 1, place + 2);
        assert_eq!(selection(control), (next, next), "{:#?}", LOG.take());
        typist.press(VK_K, "the second", is(second));
        assert_eq!(selection(control), (last, last), "{:#?}", LOG.take());
        let held = second.replace("\r\n", "\n");
        assert_eq!(ui.value(area, PropertyId::Value), held.into());
    }
}

/// Another `wrap` is another control, which has what was composed beside the text of the
/// one before.
#[test]
fn another_wrap_ends_a_composition_beside_the_text() {
    let ui = Ui::new();
    let (.., area) = form_with(&ui, WidgetKind::TextArea, "ab\nc");
    ui.listen(area, EventKind::Change);
    let Some(typist) = Typist::new(&ui, area, PINYIN) else {
        return;
    };
    select(typist.control(), 1, 1);
    typist.press(VK_N, "the composition", || !typist.composed().is_empty());
    ui.set(area, PropertyId::Wrap, false);
    ui.settle();
    let Some(Value::String(told)) = ui.events(1).pop().and_then(|(.., value)| value) else {
        panic!("no text: {:#?}", LOG.take());
    };
    let composed = told
        .strip_prefix('a')
        .and_then(|rest| rest.strip_suffix("b\nc"));
    assert_eq!(
        composed.map(|text| text.chars().count()),
        Some(1),
        "{told:?}"
    );
    assert_eq!(content(typist.control()).replace("\r\n", "\n"), told);
    assert_eq!(ui.value(area, PropertyId::Value), told.as_str().into());
    assert_eq!(selection(typist.control()), (2, 2));
    assert!(ui.is_focused(area));
    ui.settle();
    assert_eq!(ui.take_events(), []);
}

/// While an input method composes, Enter and Escape are its own, not those of the
/// Dialog around the text.
#[test]
fn a_composition_keeps_enter_and_escape_in_a_dialog() {
    let ui = Ui::new();
    let (window, _) = ui.window(&[]);
    let input = ui.node(WidgetKind::TextInput, &[]);
    let ok = ui.text(WidgetKind::Button, "ok");
    ui.set(ok, PropertyId::Primary, true);
    let dialog = ui.app.create(WidgetKind::Dialog).unwrap();
    let column = ui.app.create(WidgetKind::Column).unwrap();
    ui.app.append(column, input).unwrap();
    ui.app.append(column, ok).unwrap();
    ui.app.append(dialog, column).unwrap();
    ui.app.open(dialog, window).unwrap();
    ui.listen(input, EventKind::Submit);
    ui.listen(ok, EventKind::Click);
    ui.listen(dialog, EventKind::Closed);
    ui.settle();
    bring_to_front(&ui, dialog);
    handled(ui.app.focus(input));
    ui.settle();
    let Some(typist) = Typist::new(&ui, input, PINYIN) else {
        return;
    };
    typist.press(VK_N, "the composition", || !typist.composed().is_empty());
    typist.press(VK_ESCAPE, "it is given up", || typist.composed().is_empty());
    assert_eq!(ui.take_events(), []);
    typist.press(VK_N, "a second one", || !typist.composed().is_empty());
    // It takes the letters as they are. The composition is gone before they are in the
    // text: they come in messages that the loop may not have handled when it asks.
    typist.press(VK_RETURN, "the letters", || {
        content(typist.control()) == "n"
    });
    assert_eq!(typist.composed(), "");
    assert_eq!(ui.take_events(), []);
    // Without it they are the Dialog's.
    press(&[], VK_RETURN);
    assert_eq!(ui.events(1), [(input, EventKind::Submit, None)]);
    press(&[], VK_ESCAPE);
    assert_eq!(ui.events(1), [(dialog, EventKind::Closed, None)]);
}

/// The keys that are pressed while an input method composes are its own.
#[test]
fn a_composition_keeps_its_keys_from_a_menu() {
    let ui = Ui::new();
    let (window, _, input) = form(&ui, "");
    let menu = ui.text(WidgetKind::Menu, "File");
    let item = |keys: &str| {
        let item = ui.text(WidgetKind::MenuItem, keys);
        ui.set(item, PropertyId::Shortcut, keys);
        ui.listen(item, EventKind::Click);
        ui.app.append(menu, item).unwrap();
        item
    };
    let save = item("Ctrl+S");
    ui.app.append(window, menu).unwrap();
    ui.settle();
    let Some(typist) = Typist::new(&ui, input, PINYIN) else {
        return;
    };
    typist.press(VK_N, "the composition", || !typist.composed().is_empty());
    press(&[VK_CONTROL], VK_S);
    typist.press(VK_I, "the second letter", || typist.composed().len() > 1);
    typist.press(VK_SPACE, "the word", || {
        !content(typist.control()).is_empty()
    });
    assert_eq!(ui.take_events(), []);
    // Without a composition they are the application's.
    press(&[VK_CONTROL], VK_S);
    assert_eq!(ui.events(1), [(save, EventKind::Click, None)]);
}

/// A field stays where Windows shows what is composed as its ScrollView moves it, and
/// gets the word that was begun when it leaves the view.
#[test]
fn a_composition_goes_on_while_scrolling_and_ends_in_another_view() {
    let ui = Ui::new();
    let input = ui.node(WidgetKind::TextInput, &[(PropertyId::Value, "x".into())]);
    let below = ui.app.create(WidgetKind::Row).unwrap();
    ui.length(below, PropertyId::Height, 500.0);
    let content = ui.app.create(WidgetKind::Column).unwrap();
    handled(ui.app.append(content, input));
    handled(ui.app.append(content, below));
    let view = ui.app.create(WidgetKind::ScrollView).unwrap();
    ui.length(view, PropertyId::Height, 100.0);
    handled(ui.app.append(view, content));
    let (window, column) = ui.window(&[view]);
    ui.settle();
    bring_to_front(&ui, window);
    handled(ui.app.focus(input));
    ui.settle();
    let Some(typist) = Typist::new(&ui, input, PINYIN) else {
        return;
    };
    typist.press(VK_N, "the composition", || !typist.composed().is_empty());
    let line_down = wm::SB_LINEDOWN.0 as usize;
    support::send(ui.handle(view), wm::WM_VSCROLL, line_down, 0);
    ui.settle();
    assert!(ui.observe(input).window_frame.y < 0.0);
    typist.press(VK_I, "the second letter", || typist.composed().len() > 1);
    assert_eq!(content_of(&typist), "x");
    handled(ui.app.insert(column, input, 0));
    ui.settle();
    typist.wait("the end", || typist.composed().is_empty());
    ui.settle();
    assert!(ui.is_focused(input));
    let written = content_of(&typist);
    assert_eq!(ui.value(input, PropertyId::Value), written.into());
}

#[test]
fn a_composition_in_a_row_moves_with_it_and_ends_with_it() {
    let ui = Ui::new();
    let scene = scene(&ui, 1_000, 40.0, WidgetKind::TextInput, Align::Center);
    bring_to_front(&ui, scene.window);
    let field = scene.row(3).other;
    handled(ui.app.focus(field));
    ui.settle();
    let Some(typist) = Typist::new(&ui, field, PINYIN) else {
        return;
    };
    ui.listen(field, EventKind::Change);
    typist.press(VK_N, "the composition", || !typist.composed().is_empty());
    // The row moves up by one, and then far out of view.
    scene.records.first.set(1);
    ui.app.reset_records(scene.list, 999).unwrap();
    ui.settle();
    scene.scroll_to(&ui, 700);
    typist.press(VK_I, "the second letter", || typist.composed().len() > 1);
    let composed = typist.composed().replace(['\'', ' '], "");
    assert_eq!(composed, "ni", "{:#?}", LOG.take());
    assert_eq!(ui.take_events(), []);
    // Its record goes, and nothing comes of what was composed or is typed next.
    let control = typist.control();
    scene.records.first.set(500);
    ui.app.reset_records(scene.list, 500).unwrap();
    ui.settle();
    assert!(ui.app.kind(field).is_err());
    // SAFETY: takes a handle, valid or not.
    assert!(!unsafe { wm::IsWindow(Some(control)) }.as_bool());
    press(&[], VK_SPACE);
    ui.settle();
    assert_eq!(ui.take_events(), []);
}

fn content_of(typist: &Typist) -> String {
    content(typist.control())
}
