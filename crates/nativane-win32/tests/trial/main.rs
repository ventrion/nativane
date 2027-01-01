//! A trial: how a screen reader sees a group of controls that are windows, by the way
//! that the group is made. It prints what a client in another process finds.
#![cfg(windows)]
#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::undocumented_unsafe_blocks,
    clippy::print_stdout,
    unsafe_code,
    non_upper_case_globals
)]

#[path = "../common/mod.rs"]
mod common;
use common::{support, user};

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::process::Command;
use std::sync::{Arc, Mutex};
use std::time::Instant;

use nativane_core::{NodeId, PropertyId, WidgetKind};
use nativane_win32::windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use nativane_win32::windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, IDispatch,
    SAFEARRAY,
};
use nativane_win32::windows::Win32::System::Ole::{SafeArrayCreateVector, SafeArrayPutElement};
use nativane_win32::windows::Win32::System::Variant::{VARIANT, VT_DISPATCH, VT_I4, VT_UNKNOWN};
use nativane_win32::windows::Win32::UI::Accessibility::*;
use nativane_win32::windows::Win32::UI::Input::KeyboardAndMouse::{GetFocus, SetFocus};
use nativane_win32::windows::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass};
use nativane_win32::windows::Win32::UI::WindowsAndMessaging as wm;
use nativane_win32::windows::core::{
    BOOL, Error, GUID, HSTRING, IUnknown, Interface, PCWSTR, Result, w,
};
use nativane_win32::{attach, control};
use windows_core::implement;

use crate::support::{Ui, handled};
use crate::user::bring_to_front;

// ------------------------------------------------------------- the provider -----

#[derive(Clone, Copy, PartialEq)]
enum Item {
    Window(isize),
    Group(usize),
}

struct Group {
    name: &'static str,
    parent: Option<usize>,
    items: Vec<Item>,
    frame: RECT,
}

#[derive(Default)]
struct Tree {
    window: isize,
    items: Vec<Item>,
    groups: Vec<Group>,
    /// Whether the windows are named with `GetEmbeddedFragmentRoots`, or else overridden.
    embeds: bool,
}

type Shared = Arc<Mutex<Tree>>;

impl Tree {
    fn of(&self, group: Option<usize>) -> &[Item] {
        group.map_or(&self.items, |group| &self.groups[group].items)
    }

    fn parent(&self, item: Item) -> Option<Option<usize>> {
        let all = std::iter::once(None).chain((0..self.groups.len()).map(Some));
        all.into_iter()
            .find(|group| self.of(*group).contains(&item))
    }
}

fn none<T>() -> Result<T> {
    Err(Error::empty())
}

fn hwnd(number: isize) -> HWND {
    HWND(number as *mut _)
}

#[implement(
    IRawElementProviderSimple,
    IRawElementProviderFragment,
    IRawElementProviderFragmentRoot,
    IRawElementProviderHwndOverride
)]
struct Root(Shared);

#[implement(IRawElementProviderSimple, IRawElementProviderFragment)]
struct Place(Shared, Item);

fn fragment(tree: &Shared, item: Option<Item>) -> Result<IRawElementProviderFragment> {
    item.map_or_else(none, |item| Ok(Place(tree.clone(), item).into()))
}

const OPTIONS: ProviderOptions =
    ProviderOptions(ProviderOptions_ServerSideProvider.0 | ProviderOptions_UseComThreading.0);

fn step(items: &[Item], to: NavigateDirection) -> Option<Item> {
    match to {
        NavigateDirection_FirstChild => items.first().copied(),
        NavigateDirection_LastChild => items.last().copied(),
        _ => None,
    }
}

/// With `embeds`, only the groups are fragments.
fn shown(tree: &Tree, group: Option<usize>) -> Vec<Item> {
    let items = tree.of(group).iter().copied();
    items
        .filter(|item| !tree.embeds || matches!(item, Item::Group(_)))
        .collect()
}

impl IRawElementProviderSimple_Impl for Root_Impl {
    fn ProviderOptions(&self) -> Result<ProviderOptions> {
        Ok(OPTIONS)
    }
    fn GetPatternProvider(&self, _: UIA_PATTERN_ID) -> Result<IUnknown> {
        none()
    }
    fn GetPropertyValue(&self, _: UIA_PROPERTY_ID) -> Result<VARIANT> {
        Ok(VARIANT::default())
    }
    fn HostRawElementProvider(&self) -> Result<IRawElementProviderSimple> {
        unsafe { UiaHostProviderFromHwnd(hwnd(self.0.lock().unwrap().window)) }
    }
}

impl IRawElementProviderFragment_Impl for Root_Impl {
    fn Navigate(&self, to: NavigateDirection) -> Result<IRawElementProviderFragment> {
        let item = step(&shown(&self.0.lock().unwrap(), None), to);
        fragment(&self.0, item)
    }
    fn GetRuntimeId(&self) -> Result<*mut SAFEARRAY> {
        Ok(std::ptr::null_mut())
    }
    fn BoundingRectangle(&self) -> Result<UiaRect> {
        Ok(UiaRect::default())
    }
    fn GetEmbeddedFragmentRoots(&self) -> Result<*mut SAFEARRAY> {
        Ok(std::ptr::null_mut())
    }
    fn SetFocus(&self) -> Result<()> {
        Ok(())
    }
    fn FragmentRoot(&self) -> Result<IRawElementProviderFragmentRoot> {
        Ok(Root(self.0.clone()).into())
    }
}

impl IRawElementProviderFragmentRoot_Impl for Root_Impl {
    fn ElementProviderFromPoint(&self, _: f64, _: f64) -> Result<IRawElementProviderFragment> {
        none()
    }
    fn GetFocus(&self) -> Result<IRawElementProviderFragment> {
        none()
    }
}

impl IRawElementProviderHwndOverride_Impl for Root_Impl {
    fn GetOverrideProviderForHwnd(&self, window: HWND) -> Result<IRawElementProviderSimple> {
        let item = Item::Window(window.0 as isize);
        let tree = self.0.lock().unwrap();
        if tree.embeds || tree.parent(item).is_none() {
            return none();
        }
        Ok(Place(self.0.clone(), item).into())
    }
}

impl IRawElementProviderSimple_Impl for Place_Impl {
    fn ProviderOptions(&self) -> Result<ProviderOptions> {
        Ok(match self.1 {
            Item::Window(_) => OPTIONS | ProviderOptions_OverrideProvider,
            Item::Group(_) => OPTIONS,
        })
    }
    fn GetPatternProvider(&self, _: UIA_PATTERN_ID) -> Result<IUnknown> {
        none()
    }
    fn GetPropertyValue(&self, property: UIA_PROPERTY_ID) -> Result<VARIANT> {
        let Item::Group(group) = self.1 else {
            return Ok(VARIANT::default());
        };
        Ok(match property {
            UIA_ControlTypePropertyId => VARIANT::from(UIA_GroupControlTypeId.0),
            UIA_NamePropertyId => VARIANT::from(self.0.lock().unwrap().groups[group].name),
            UIA_IsControlElementPropertyId | UIA_IsContentElementPropertyId => VARIANT::from(true),
            _ => VARIANT::default(),
        })
    }
    fn HostRawElementProvider(&self) -> Result<IRawElementProviderSimple> {
        match self.1 {
            Item::Window(window) => unsafe { UiaHostProviderFromHwnd(hwnd(window)) },
            Item::Group(_) => none(),
        }
    }
}

impl IRawElementProviderFragment_Impl for Place_Impl {
    fn Navigate(&self, to: NavigateDirection) -> Result<IRawElementProviderFragment> {
        let tree = self.0.lock().unwrap();
        let Some(parent) = tree.parent(self.1) else {
            return none();
        };
        let beside = shown(&tree, parent);
        let at = beside.iter().position(|item| *item == self.1);
        let item = match (to, self.1) {
            (NavigateDirection_Parent, _) => match parent {
                Some(parent) => Some(Item::Group(parent)),
                None => return Ok(Root(self.0.clone()).into()),
            },
            (NavigateDirection_NextSibling, _) => at.and_then(|at| beside.get(at + 1)).copied(),
            (NavigateDirection_PreviousSibling, _) => {
                at.and_then(|at| beside.get(at.checked_sub(1)?)).copied()
            }
            (_, Item::Group(group)) => step(&shown(&tree, Some(group)), to),
            _ => None,
        };
        drop(tree);
        fragment(&self.0, item)
    }
    fn GetRuntimeId(&self) -> Result<*mut SAFEARRAY> {
        let Item::Group(group) = self.1 else {
            return Ok(std::ptr::null_mut());
        };
        let id = [UiaAppendRuntimeId as i32, group as i32 + 1];
        unsafe {
            let list = SafeArrayCreateVector(VT_I4, 0, 2);
            for (at, number) in (0_i32..).zip(&id) {
                SafeArrayPutElement(list, &at, (&raw const *number).cast())?;
            }
            Ok(list)
        }
    }
    fn BoundingRectangle(&self) -> Result<UiaRect> {
        let Item::Group(group) = self.1 else {
            return Ok(UiaRect::default());
        };
        let frame = self.0.lock().unwrap().groups[group].frame;
        Ok(UiaRect {
            left: f64::from(frame.left),
            top: f64::from(frame.top),
            width: f64::from(frame.right - frame.left),
            height: f64::from(frame.bottom - frame.top),
        })
    }
    fn GetEmbeddedFragmentRoots(&self) -> Result<*mut SAFEARRAY> {
        let Item::Group(group) = self.1 else {
            return Ok(std::ptr::null_mut());
        };
        let tree = self.0.lock().unwrap();
        if !tree.embeds {
            return Ok(std::ptr::null_mut());
        }
        let windows: Vec<isize> = tree.groups[group]
            .items
            .iter()
            .filter_map(|item| match item {
                Item::Window(window) => Some(*window),
                Item::Group(_) => None,
            })
            .collect();
        unsafe {
            let list = SafeArrayCreateVector(VT_UNKNOWN, 0, windows.len() as u32);
            for (at, window) in (0_i32..).zip(windows) {
                let provider: IUnknown = UiaHostProviderFromHwnd(hwnd(window))?.cast()?;
                SafeArrayPutElement(list, &at, provider.as_raw().cast_const())?;
            }
            Ok(list)
        }
    }
    fn SetFocus(&self) -> Result<()> {
        Ok(())
    }
    fn FragmentRoot(&self) -> Result<IRawElementProviderFragmentRoot> {
        Ok(Root(self.0.clone()).into())
    }
}

/// Tells MSAA another parent of a window, as server annotation.
#[implement(IAccPropServer)]
struct Parent(isize);

impl IAccPropServer_Impl for Parent_Impl {
    fn GetPropValue(
        &self,
        _: *const u8,
        _: u32,
        _: &GUID,
        value: *mut VARIANT,
        has: *mut BOOL,
    ) -> Result<()> {
        unsafe {
            let group = object(hwnd(self.0), wm::OBJID_CLIENT)?;
            let group: IDispatch = group.cast()?;
            value.write(VARIANT::from(group));
            has.write(true.into());
        }
        Ok(())
    }
}

thread_local! {
    static TREES: RefCell<BTreeMap<isize, Shared>> = const { RefCell::new(BTreeMap::new()) };
    static ASKED: RefCell<BTreeMap<(String, i32), usize>> = const { RefCell::new(BTreeMap::new()) };
    static COUNTS: Cell<bool> = const { Cell::new(false) };
}

fn class(window: HWND) -> String {
    let mut name = [0; 80];
    let length = unsafe { wm::GetClassNameW(window, &mut name) } as usize;
    String::from_utf16_lossy(&name[..length])
}

unsafe extern "system" fn procedure(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _: usize,
    _: usize,
) -> LRESULT {
    if message == wm::WM_GETOBJECT {
        if COUNTS.get() {
            let key = (class(window), lparam.0 as i32);
            ASKED.with_borrow_mut(|asked| *asked.entry(key).or_default() += 1);
        }
        let tree = TREES.with_borrow(|trees| trees.get(&(window.0 as isize)).cloned());
        if let Some(tree) = tree
            && lparam.0 as i32 == UiaRootObjectId
        {
            let root: IRawElementProviderSimple = Root(tree).into();
            return unsafe { UiaReturnRawElementProvider(window, wparam, lparam, &root) };
        }
    }
    unsafe { DefSubclassProc(window, message, wparam, lparam) }
}

fn watch(window: HWND) {
    unsafe { SetWindowSubclass(window, Some(procedure), 77, 0) }.unwrap();
}

// --------------------------------------------------------------- the client -----

const CLIENT: &str = "NATIVANE_TRIAL";

fn object(window: HWND, what: wm::OBJECT_IDENTIFIER) -> Result<IAccessible> {
    let mut found = std::ptr::null_mut();
    unsafe {
        AccessibleObjectFromWindow(window, what.0 as u32, &IAccessible::IID, &mut found)?;
        Ok(IAccessible::from_raw(found))
    }
}

fn plain_text(text: &[u16]) -> String {
    String::from_utf16_lossy(text)
}

fn said(object: &IAccessible, child: i32) -> String {
    unsafe {
        let child = VARIANT::from(child);
        let name = object.get_accName(&child).map(|name| plain_text(&name));
        let role = object.get_accRole(&child).map(|role| i32::try_from(&role));
        let mut of = HWND::default();
        let _ = WindowFromAccessibleObject(object, Some(&mut of));
        let role = role.ok().and_then(|role| role.ok()).unwrap_or(-1);
        let state = object
            .get_accState(&child)
            .map(|state| i32::try_from(&state));
        let state = state.ok().and_then(|state| state.ok()).unwrap_or(-1);
        format!(
            "role {role} {:?} of {}",
            name.unwrap_or_default(),
            class(of)
        )
    }
}

/// Everything below an object of MSAA, without what is around a window.
fn msaa(object: &IAccessible, depth: usize) {
    unsafe {
        let count = object.accChildCount().unwrap_or(0);
        if count <= 0 || depth > 9 {
            return;
        }
        let mut children = vec![VARIANT::default(); count as usize];
        let mut got = 0;
        if AccessibleChildren(object, 0, &mut children, &mut got).is_err() {
            println!("{:1$}AccessibleChildren failed", "", depth * 2);
            return;
        }
        for child in &children[..got as usize] {
            let indent = depth * 2;
            if child.vt() == VT_DISPATCH {
                let Ok(child) = IDispatch::try_from(child) else {
                    continue;
                };
                let Ok(child) = child.cast::<IAccessible>() else {
                    continue;
                };
                // The window around the content of each, whose other parts are bars and menus.
                let role = child.get_accRole(&VARIANT::from(0)).ok();
                let role = role.and_then(|role| i32::try_from(&role).ok());
                if role == Some(ROLE_SYSTEM_WINDOW as i32) {
                    let mut of = HWND::default();
                    let _ = WindowFromAccessibleObject(&child, Some(&mut of));
                    if !wm::IsWindowVisible(of).as_bool() {
                        continue;
                    }
                    if let Ok(client) = crate::object(of, wm::OBJID_CLIENT) {
                        println!("{:indent$}[window] {}", "", said(&client, 0));
                        msaa(&client, depth + 1);
                    }
                } else {
                    println!("{:indent$}{}", "", said(&child, 0));
                    msaa(&child, depth + 1);
                }
            } else {
                let number = i32::try_from(child).unwrap_or(-1);
                println!("{:indent$}#{number} {}", "", said(object, number));
            }
        }
    }
}

fn msaa_parents(window: HWND) {
    let mut at = object(window, wm::OBJID_CLIENT).ok();
    for depth in 0..12 {
        let Some(now) = at else { return };
        println!("{:1$}{2}", "", depth * 2, said(&now, 0));
        at = unsafe { now.accParent() }
            .ok()
            .and_then(|parent| parent.cast::<IAccessible>().ok());
    }
}

fn line(element: &IUIAutomationElement) -> String {
    unsafe {
        let kind = element.CurrentControlType().map_or(0, |kind| kind.0);
        let name = element.CurrentName().map(|name| plain_text(&name));
        let class = element.CurrentClassName().map(|name| plain_text(&name));
        let window = element.CurrentNativeWindowHandle().unwrap_or_default();
        let place = element.CurrentBoundingRectangle().unwrap_or_default();
        format!(
            "{} {:?} {} hwnd={} {},{} {}x{} enabled={} provider={}",
            match kind {
                50000 => "Button".into(),
                50002 => "CheckBox".into(),
                50004 => "Edit".into(),
                50015 => "Slider".into(),
                50020 => "Text".into(),
                50026 => "Group".into(),
                50032 => "Window".into(),
                50033 => "Pane".into(),
                other => format!("{other}"),
            },
            name.unwrap_or_default(),
            class.unwrap_or_default(),
            !window.is_invalid(),
            place.left,
            place.top,
            place.right - place.left,
            place.bottom - place.top,
            element.CurrentIsEnabled().is_ok_and(BOOL::as_bool),
            element
                .CurrentProviderDescription()
                .map_or(0, |text| plain_text(&text).matches("Provider").count()),
        )
    }
}

fn walk(
    automation: &IUIAutomation,
    walker: &IUIAutomationTreeWalker,
    element: &IUIAutomationElement,
    depth: usize,
) {
    unsafe {
        println!("{:1$}{2}", "", depth * 2, line(element));
        if depth > 9 {
            return;
        }
        let mut before: Option<IUIAutomationElement> = None;
        let mut next = walker.GetFirstChildElement(element).ok();
        let mut count = 0;
        while let Some(child) = next {
            count += 1;
            if count > 40 {
                println!("TOO MANY");
                return;
            }
            let same = |a: &IUIAutomationElement, b: &IUIAutomationElement| {
                automation.CompareElements(a, b).is_ok_and(BOOL::as_bool)
            };
            match walker.GetParentElement(&child) {
                Ok(parent) if same(&parent, element) => {}
                Ok(parent) => println!("{:1$}! parent is {2}", "", depth * 2, line(&parent)),
                Err(error) => println!("{:1$}! no parent: {error}", "", depth * 2),
            }
            if let Some(before) = &before {
                let back = walker.GetPreviousSiblingElement(&child);
                if !back.is_ok_and(|back| same(&back, before)) {
                    println!("{:1$}! the way back is another", "", depth * 2);
                }
            }
            walk(automation, walker, &child, depth + 1);
            next = walker.GetNextSiblingElement(&child).ok();
            before = Some(child);
        }
    }
}

/// Is run in a process of its own, and does nothing else.
#[test]
fn client() {
    let Ok(what) = std::env::var(CLIENT) else {
        return;
    };
    let windows: Vec<(String, HWND)> = what
        .split(',')
        .map(|one| one.split_once('=').unwrap())
        .map(|(name, window)| (name.to_owned(), hwnd(window.parse().unwrap())))
        .collect();
    unsafe {
        let _ = nativane_win32::windows::Win32::UI::HiDpi::SetProcessDpiAwarenessContext(
            nativane_win32::windows::Win32::UI::HiDpi::DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
        );
        CoInitializeEx(None, COINIT_MULTITHREADED).unwrap();
        let automation: IUIAutomation =
            CoCreateInstance(&CUIAutomation8, None, CLSCTX_INPROC_SERVER).unwrap();
        let control = automation.ControlViewWalker().unwrap();
        for (name, window) in &windows {
            println!(
                "has a provider of its own: {name} {}",
                UiaHasServerSideProvider(*window).as_bool()
            );
        }
        for (name, window) in windows.iter().filter(|(name, _)| name.starts_with("top")) {
            let started = Instant::now();
            let element = automation.ElementFromHandle(*window).unwrap();
            println!("--- UI Automation, {name}");
            walk(&automation, &control, &element, 0);
            println!("--- MSAA, {name} ({:?})", started.elapsed());
            let client = object(*window, wm::OBJID_CLIENT).unwrap();
            println!("{}", said(&client, 0));
            msaa(&client, 1);
        }
        for (name, window) in windows.iter().filter(|(name, _)| !name.starts_with("top")) {
            println!("--- from {name}");
            msaa_parents(*window);
            let element = automation.ElementFromHandle(*window).unwrap();
            let mut at = Some(element.clone());
            let mut way = Vec::new();
            while let Some(now) = at {
                way.push(plain_text(&now.CurrentName().unwrap_or_default()));
                at = control.GetParentElement(&now).ok();
            }
            println!("  UI Automation: {way:?}");
            let place = element.CurrentBoundingRectangle().unwrap();
            let middle = POINT {
                x: i32::midpoint(place.left, place.right),
                y: i32::midpoint(place.top, place.bottom),
            };
            let there = automation.ElementFromPoint(middle).map(|one| line(&one));
            println!("  at its middle: {there:?}");
        }
        let focus = automation.GetFocusedElement();
        println!("--- the focus: {:?}", focus.map(|one| line(&one)));
    }
}

// ---------------------------------------------------------------- the scene -----

struct Scene {
    window: NodeId,
    field: NodeId,
    find: NodeId,
    nested: NodeId,
    volume: NodeId,
    before: NodeId,
    view: NodeId,
    deep: NodeId,
    host: NodeId,
    after: NodeId,
    drawn: HWND,
}

fn scene(ui: &Ui) -> Scene {
    let text = |kind, text| ui.text(kind, text);
    let before = text(WidgetKind::Button, "Before");
    let after = text(WidgetKind::Button, "After");
    let field = ui.node(
        WidgetKind::TextInput,
        &[(PropertyId::AccessibleLabel, "Street".into())],
    );
    let find = text(WidgetKind::Button, "Find");
    let nested = text(WidgetKind::Checkbox, "Nested");
    let volume = ui.node(
        WidgetKind::Slider,
        &[(PropertyId::AccessibleLabel, "Volume".into())],
    );
    let deep = text(WidgetKind::Button, "Deep");
    let view = ui.node(
        WidgetKind::ScrollView,
        &[(PropertyId::AccessibleLabel, "View".into())],
    );
    ui.app.append(view, deep).unwrap();
    ui.length(view, PropertyId::Height, 60.0);
    let host = ui.app.create(WidgetKind::NativeHost).unwrap();
    let (window, _) = ui.window(&[before, field, find, nested, volume, view, host, after]);
    ui.set(window, PropertyId::Title, "Trial");
    let drawn = control("Static", "", wm::WINDOW_STYLE::default(), 80.0, 30.0).unwrap();
    handled(attach(&ui.app, host, drawn));
    ui.settle();
    Scene {
        window,
        field,
        find,
        nested,
        volume,
        before,
        view,
        deep,
        host,
        after,
        drawn,
    }
}

fn outer(window: HWND) -> RECT {
    crate::support::outer(window)
}

fn around_all(windows: &[HWND]) -> RECT {
    let all = windows.iter().map(|window| outer(*window));
    all.reduce(|a, b| RECT {
        left: a.left.min(b.left),
        top: a.top.min(b.top),
        right: a.right.max(b.right),
        bottom: a.bottom.max(b.bottom),
    })
    .unwrap()
}

fn ask(ui: &Ui, scene: &Scene, more: &[(&str, HWND)]) {
    let named = [
        ("field", scene.field),
        ("find", scene.find),
        ("nested", scene.nested),
        ("volume", scene.volume),
        ("deep", scene.deep),
        ("host", scene.host),
    ];
    let mut all: Vec<(&str, HWND)> = vec![("top", ui.handle(scene.window))];
    all.extend(more);
    all.extend(named.map(|(name, node)| (name, ui.handle(node))));
    let all: Vec<String> = all
        .iter()
        .map(|(name, window)| format!("{name}={}", window.0 as isize))
        .collect();
    let mut client = Command::new(std::env::current_exe().unwrap())
        .args(["client", "--exact", "--nocapture", "--test-threads=1"])
        .env(CLIENT, all.join(","))
        .spawn()
        .unwrap();
    ui.wait_for("the client", || client.try_wait().unwrap().is_some());
}

/// The groups of the scene for a provider. That in the ScrollView is the provider's of
/// that window.
fn provide(ui: &Ui, scene: &Scene, embeds: bool) {
    let handle = |node| ui.handle(node);
    let item = |node| Item::Window(handle(node).0 as isize);
    let of =
        |nodes: &[NodeId]| around_all(&nodes.iter().map(|node| handle(*node)).collect::<Vec<_>>());
    let top = Tree {
        window: handle(scene.window).0 as isize,
        items: vec![
            item(scene.before),
            Item::Group(0),
            item(scene.view),
            Item::Group(2),
            item(scene.after),
        ],
        groups: vec![
            Group {
                name: "Address",
                parent: None,
                items: vec![item(scene.field), item(scene.find), Item::Group(1)],
                frame: of(&[scene.field, scene.volume]),
            },
            Group {
                name: "Inner",
                parent: Some(0),
                items: vec![item(scene.nested), item(scene.volume)],
                frame: of(&[scene.nested, scene.volume]),
            },
            Group {
                name: "Hosts",
                parent: None,
                items: vec![item(scene.host)],
                frame: of(&[scene.host]),
            },
        ],
        embeds,
    };
    let parents = top.groups.iter().map(|group| group.parent).count();
    assert_eq!(parents, 3);
    let inside = Tree {
        window: handle(scene.view).0 as isize,
        items: vec![Item::Group(0)],
        groups: vec![Group {
            name: "In view",
            parent: None,
            items: vec![item(scene.deep)],
            frame: of(&[scene.deep]),
        }],
        embeds,
    };
    // Like a canvas: what is drawn in a window of the application.
    let drawn = Tree {
        window: scene.drawn.0 as isize,
        items: vec![Item::Group(0)],
        groups: vec![Group {
            name: "A part that is drawn",
            parent: None,
            items: Vec::new(),
            frame: outer(scene.drawn),
        }],
        embeds: false,
    };
    TREES.with_borrow_mut(|trees| {
        for tree in [top, inside, drawn] {
            watch(hwnd(tree.window));
            trees.insert(tree.window, Arc::new(Mutex::new(tree)));
        }
    });
}

fn services() -> IAccPropServices {
    unsafe { CoCreateInstance(&CAccPropServices, None, CLSCTX_INPROC_SERVER) }.unwrap()
}

/// A window for a group, in another one.
fn group_window(services: &IAccPropServices, name: &str, inside: HWND, frame: RECT) -> HWND {
    let class = w!("NativaneTrialGroup");
    thread_local!(static IS_KNOWN: Cell<bool> = const { Cell::new(false) });
    unsafe extern "system" fn plain(w: HWND, m: u32, a: WPARAM, b: LPARAM) -> LRESULT {
        unsafe { wm::DefWindowProcW(w, m, a, b) }
    }
    unsafe {
        if !IS_KNOWN.replace(true) {
            let class = wm::WNDCLASSW {
                lpfnWndProc: Some(plain),
                lpszClassName: class,
                ..Default::default()
            };
            // Another test may have done it.
            let _ = wm::RegisterClassW(&class);
        }
        let mut corner = [POINT {
            x: frame.left,
            y: frame.top,
        }];
        nativane_win32::windows::Win32::Graphics::Gdi::MapWindowPoints(
            None,
            Some(inside),
            &mut corner,
        );
        let window = wm::CreateWindowExW(
            wm::WS_EX_CONTROLPARENT,
            class,
            PCWSTR::null(),
            wm::WS_CHILD | wm::WS_VISIBLE | wm::WS_CLIPCHILDREN,
            corner[0].x,
            corner[0].y,
            frame.right - frame.left,
            frame.bottom - frame.top,
            Some(inside),
            None,
            None,
            None,
        )
        .unwrap();
        annotate(services, window, name);
        window
    }
}

fn annotate(services: &IAccPropServices, window: HWND, name: &str) {
    let object = wm::OBJID_CLIENT.0 as u32;
    unsafe {
        let role = VARIANT::from(ROLE_SYSTEM_GROUPING as i32);
        services
            .SetHwndProp(window, object, 0, PROPID_ACC_ROLE, &role)
            .unwrap();
        let name = HSTRING::from(name);
        services
            .SetHwndPropStr(window, object, 0, PROPID_ACC_NAME, &name)
            .unwrap();
    }
}

fn into(windows: &[HWND], group: HWND) {
    unsafe {
        let places: Vec<RECT> = windows.iter().map(|window| outer(*window)).collect();
        // The one that comes last is above, and so the first for a client.
        for (window, place) in windows.iter().zip(places).rev() {
            let mut corner = [POINT {
                x: place.left,
                y: place.top,
            }];
            nativane_win32::windows::Win32::Graphics::Gdi::MapWindowPoints(
                None,
                Some(group),
                &mut corner,
            );
            wm::SetParent(*window, Some(group)).unwrap();
            let flags = wm::SWP_NOSIZE | wm::SWP_NOACTIVATE;
            wm::SetWindowPos(
                *window,
                Some(wm::HWND_TOP),
                corner[0].x,
                corner[0].y,
                0,
                0,
                flags,
            )
            .unwrap();
        }
    }
}

fn put_behind(window: HWND, before: HWND) {
    let flags = wm::SWP_NOSIZE | wm::SWP_NOMOVE | wm::SWP_NOACTIVATE;
    unsafe { wm::SetWindowPos(window, Some(before), 0, 0, 0, 0, flags) }.unwrap();
}

fn start() -> (Ui, Scene) {
    let ui = Ui::new();
    let scene = scene(&ui);
    bring_to_front(&ui, scene.window);
    unsafe { SetFocus(Some(ui.handle(scene.field))) }.unwrap();
    ui.settle();
    (ui, scene)
}

// ------------------------------------------------------------------ the ways -----

#[test]
fn way_0_as_it_is() {
    let (ui, scene) = start();
    let all = [
        scene.window,
        scene.before,
        scene.field,
        scene.find,
        scene.nested,
        scene.view,
    ];
    all.iter().for_each(|node| watch(ui.handle(*node)));
    COUNTS.set(true);
    // What Windows itself asks, without any client of ours.
    let started = Instant::now();
    ui.wait_for("a while", || started.elapsed().as_secs() >= 4);
    unsafe { SetFocus(Some(ui.handle(scene.find))) }.unwrap();
    unsafe { SetFocus(Some(ui.handle(scene.field))) }.unwrap();
    ui.wait_for("a while", || started.elapsed().as_secs() >= 8);
    println!(
        "asked without a client: {:?}",
        ASKED.with_borrow(Clone::clone)
    );
    COUNTS.set(false);
    ask(&ui, &scene, &[]);
}

#[test]
fn way_1_a_provider_that_overrides() {
    let (ui, scene) = start();
    provide(&ui, &scene, false);
    ask(&ui, &scene, &[]);
}

#[test]
fn way_2_a_provider_that_embeds() {
    let (ui, scene) = start();
    provide(&ui, &scene, true);
    ask(&ui, &scene, &[]);
}

#[test]
fn way_3_a_window_for_a_group() {
    let (ui, scene) = start();
    let services = services();
    let handle = |node| ui.handle(node);
    let top = handle(scene.window);
    let had = unsafe { GetFocus() };
    let first = [scene.field, scene.find, scene.nested, scene.volume].map(handle);
    let address = group_window(&services, "Address", top, around_all(&first));
    let inner = group_window(&services, "Inner", address, around_all(&first[2..]));
    into(&first[2..], inner);
    into(&first[..2], address);
    println!("the focus stays: {}", unsafe { GetFocus() } == had);
    put_behind(address, handle(scene.before));
    let hosts = group_window(&services, "Hosts", top, outer(handle(scene.host)));
    into(&[handle(scene.host)], hosts);
    put_behind(hosts, handle(scene.view));
    let inside = handle(scene.view);
    let in_view = group_window(&services, "In view", inside, outer(handle(scene.deep)));
    into(&[handle(scene.deep)], in_view);
    // Three ways to say that a group is disabled.
    unsafe {
        let object = wm::OBJID_CLIENT.0 as u32;
        let state = VARIANT::from(STATE_SYSTEM_UNAVAILABLE as i32);
        services
            .SetHwndProp(inner, object, 0, PROPID_ACC_STATE, &state)
            .unwrap();
        let no = [VARIANT::from(false), VARIANT::from(0)];
        for no in no {
            let done = services.SetHwndProp(hosts, object, 0, IsEnabled_Property_GUID, &no);
            println!("IsEnabled by annotation: {done:?}");
        }
        let _ = nativane_win32::windows::Win32::UI::Input::KeyboardAndMouse::EnableWindow(
            in_view, false,
        );
    }
    let _ = unsafe { SetFocus(Some(had)) };
    ask(&ui, &scene, &[("address", address)]);
}

#[test]
fn way_4_a_box_beside() {
    let (ui, scene) = start();
    let first = [scene.field, scene.volume].map(|node| ui.handle(node));
    let place = around_all(&first);
    let size = (place.right - place.left, place.bottom - place.top);
    let style = wm::WS_CHILD | wm::WS_VISIBLE | wm::WINDOW_STYLE(wm::BS_GROUPBOX as u32);
    let group = unsafe {
        let top = ui.handle(scene.window);
        let (x, y) = (place.left - outer(top).left, place.top - outer(top).top);
        let (class, text) = (w!("Button"), w!("Address"));
        let none = wm::WINDOW_EX_STYLE(0);
        wm::CreateWindowExW(
            none,
            class,
            text,
            style,
            x,
            y,
            size.0,
            size.1,
            Some(top),
            None,
            None,
            None,
        )
    }
    .unwrap();
    put_behind(group, ui.handle(scene.before));
    // And another parent for one of them, by annotation.
    let services = services();
    let other = group_window(&services, "Annotated", ui.handle(scene.window), place);
    let find = ui.handle(scene.find);
    let server: IAccPropServer = Parent(other.0 as isize).into();
    unsafe {
        for what in [wm::OBJID_CLIENT, wm::OBJID_WINDOW] {
            let properties = [PROPID_ACC_PARENT];
            let done =
                services.SetHwndPropServer(find, what.0 as u32, 0, &properties, &server, ANNO_THIS);
            println!("another parent by annotation: {done:?}");
        }
    }
    ask(&ui, &scene, &[]);
}

#[test]
fn way_5_what_windows_cost() {
    let ui = Ui::new();
    let button = ui.text(WidgetKind::Button, "A");
    let (window, _) = ui.window(&[button]);
    ui.settle();
    let (services, top) = (services(), ui.handle(window));
    let frame = outer(ui.handle(button));
    for _ in 0..3 {
        let started = Instant::now();
        let all: Vec<_> = (0..500)
            .map(|_| group_window(&services, "A", top, frame))
            .collect();
        println!("a window with a name: {:?}", started.elapsed() / 500);
        let started = Instant::now();
        all.iter().for_each(|one| annotate(&services, *one, "B"));
        println!("the name alone: {:?}", started.elapsed() / 500);
        let started = Instant::now();
        let button = ui.handle(button);
        all.iter().for_each(|one| into(&[button], *one));
        println!("a move into it: {:?}", started.elapsed() / 500);
        into(&[button], top);
        let started = Instant::now();
        for one in &all {
            unsafe { wm::DestroyWindow(*one) }.unwrap();
        }
        println!("its end: {:?}", started.elapsed() / 500);
    }
}
