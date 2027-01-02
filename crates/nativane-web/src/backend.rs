//! The mirror of the tree as DOM elements.

use std::cell::{Cell, OnceCell, RefCell};
use std::collections::HashMap;
use std::rc::{Rc, Weak};

use nativane_core::{
    Action, ActionError, Align, Around, Backend, BackendError, BackendInfo, Capability,
    CaptureError, CopyRequest, EnumValue, FilesShown, Image, ImageFileError, InputRequest,
    InputSink, InputStep, Insets, LayoutMode, MeasureRequest, NodeId, Observed, Op, PasteRequest,
    PropertyId, Rect, Scale, ScrollAxis, Size, TextStyle, Value, View, WidgetKind, grid,
    positions_to_show, progress_shown,
};
use wasm_bindgen::{JsCast, JsValue};
use web_sys::{
    CssStyleDeclaration, CssStyleSheet, Document, Element, EventInit, FocusOptions, HtmlElement,
    HtmlInputElement, HtmlOptionElement, HtmlSelectElement, KeyboardEvent, KeyboardEventInit,
    ShadowRoot, ShadowRootInit, ShadowRootMode,
};

use crate::clipboard::Clipboard;
use crate::dialog::{self, Dialogs, SizeObserver};
use crate::host::Hosts;
use crate::image::{Address, ImageView};
use crate::input::{Input, Listener, Range};
use crate::list::List;
use crate::message::{self, Message};
use crate::style::Place;
use crate::table::{Column, Table};
use crate::tabs::{self, Tabs};
use crate::text::{self, TextField};
use crate::{radio, schedule, style};

/// The name in [`BackendInfo`].
pub(crate) const NAME: &str = "web";

/// What an element without content needs in order to be a line high.
const ZERO_WIDTH_SPACE: char = '\u{200b}';

/// The style of the host, which the style sheets of the page can reach.
///
/// What the page's inherited properties, and those that `all` does not cover,
/// do to the application:
///
/// - Shielded, as they would change the look or the layout: fonts, `color`,
///   line height, spacing, everything about text (`text-*`, `white-space`,
///   `word-break`, `overflow-wrap`, `line-break`, `hyphens`, `tab-size`),
///   `writing-mode`, `cursor`, `caret-color`, `accent-color` and every other
///   inherited property, all by `all: initial`; `direction` and
///   `unicode-bidi`, which `all` leaves out, by name.
/// - Followed, as the page uses them to hide the application or to take it out
///   of use: `visibility` and `pointer-events`. `display: none`, `opacity`,
///   `content-visibility`, transforms and `zoom` of an ancestor, and the
///   `inert` attribute and `interactivity`, work on the whole subtree whatever
///   the host says.
/// - Followed: `color-scheme`, and the language (`lang`), which is no property.
/// - Custom properties, which `all` leaves out too, pass; no rule here reads one.
///
/// The `disabled` attribute of a `<fieldset>` around the application is no
/// property and does not reach into the shadow root.
const HOST_STYLE: &str = "all: initial !important; display: block !important; \
    width: 100% !important; direction: ltr !important; unicode-bidi: isolate !important; \
    visibility: inherit !important; pointer-events: inherit !important; \
    color-scheme: inherit !important; color: CanvasText !important; \
    font: 14px/20px system-ui, sans-serif !important;";

/// The part of the page that belongs to one application.
pub(crate) struct Page {
    pub(crate) document: Document,
    pub(crate) host: HtmlElement,
    pub(crate) shadow: ShadowRoot,
    /// Holds the texts that `aria-describedby` refers to.
    descriptions: Element,
    pub(crate) nodes: RefCell<HashMap<NodeId, Node>>,
    pub(crate) input: Rc<Input>,
    /// The files that Images show.
    pictures: FilesShown<Address>,
    pub hosts: Hosts,
    pub(crate) dialogs: Dialogs,
    /// The Tables that the batch under way has changed.
    unsettled: RefCell<Vec<Rc<Table>>>,
    /// The Lists that have got rows in it.
    unsettled_lists: RefCell<Vec<Rc<List>>>,
    /// The Window and its element.
    pub(crate) window: Rc<RefCell<Option<(NodeId, HtmlElement)>>>,
    /// Itself, for what comes after a call.
    pub(crate) own: OnceCell<Weak<Page>>,
    /// The node that had the focus when that was asked last, to find it again at once.
    pub(crate) last_focused: Cell<Option<NodeId>>,
    /// For the keys while nothing has the focus.
    page_keys: RefCell<Option<Listener>>,
    /// To tell the second click of a double click that began elsewhere.
    page_clicks: RefCell<Option<Listener>>,
    /// For the Dialogs of an application that the page hides.
    host_observer: RefCell<Option<SizeObserver>>,
    /// Whether the application is in the body, which makes the page its own.
    pub(crate) is_owned: bool,
    is_gone: Cell<bool>,
}

/// What the applications in the body have changed of the page, as the first of
/// them found it.
struct Owned {
    body: HtmlElement,
    margin: Vec<Declaration>,
    color_scheme: Option<(HtmlElement, Declaration)>,
    title: String,
    /// The titles the applications in the body have set, by their host
    /// elements, the one set last at the end.
    titles: Vec<(HtmlElement, String)>,
    /// How many applications in the body there are.
    applications: usize,
}

/// A property of an inline style, empty if the style does not set it.
struct Declaration {
    property: &'static str,
    value: String,
    priority: String,
}

thread_local! {
    /// Shared, as the applications in the body may go in any order.
    static OWNED: RefCell<Option<Owned>> = const { RefCell::new(None) };
}

pub(crate) struct Node {
    pub(crate) kind: WidgetKind,
    /// The element that stands for the node in the layout.
    pub(crate) element: HtmlElement,
    /// Where the elements of the children go: what the ScrollView scrolls, or what holds
    /// the pages of Tabs, else
    /// `element`.
    content: HtmlElement,
    /// How far a ScrollView was scrolled when it was shown last, see
    /// [`Page::keep_positions`].
    position: Cell<f64>,
    /// The same for a TextArea.
    place: Cell<[i32; 2]>,
    /// The one the user operates: the `button`, `input`, `textarea`, `select` or
    /// `progress` in `element` for a Button, TextInput, TextArea, Checkbox, Toggle,
    /// Slider, ProgressBar or Select, else `element`, which for a RadioGroup
    /// holds one `input` for each option. For Tabs the row with the tabs, and for a Tab
    /// its button in it.
    pub(crate) control: HtmlElement,
    /// The title in a Dialog.
    heading: Option<HtmlElement>,
    /// The Label that names it.
    named_by: Option<NodeId>,
    /// What else is in a Message.
    pub(crate) message: Option<Message>,
    /// The text next to the `input` of a Checkbox or a Toggle, or in the header
    /// of a TableColumn.
    text: Option<HtmlElement>,
    description: Option<Element>,
    parent: Option<NodeId>,
    pub(crate) children: Vec<NodeId>,
    /// The element around `element`, in the content of a Grid.
    cell: Option<HtmlElement>,
    /// Every property of the kind.
    properties: HashMap<PropertyId, Value>,
    composing: Rc<Cell<bool>>,
    /// Whether its style is to be written after the batch, see [`Page::write_styles`].
    is_unstyled: Cell<bool>,
    /// The value of a Select or a RadioGroup: what the application has set or the user has
    /// chosen, whichever came last. New options are searched for it, also
    /// before the core has heard of the choice.
    choice: Rc<RefCell<String>>,
    /// Of a Slider.
    range: Option<Rc<Cell<Range>>>,
    image: Option<ImageView>,
    pub(crate) table: Option<Rc<Table>>,
    tabs: Option<Rc<Tabs>>,
    list: Option<Rc<List>>,
    column: Option<Rc<Column>>,
    /// Removed from the control when the node is dropped.
    _listeners: Vec<Listener>,
    /// Of a Table, a List or Tabs.
    _size: Option<SizeObserver>,
}

impl Node {
    fn string(&self, property: PropertyId) -> &str {
        match self.properties.get(&property) {
            Some(Value::String(text)) => text,
            _ => "",
        }
    }

    pub(crate) fn is_on(&self, property: PropertyId) -> bool {
        self.properties.get(&property) != Some(&Value::Bool(false))
    }

    /// What takes the focus of the node: in a RadioGroup the option, and in Tabs the tab,
    /// that Tab goes to, if there is one.
    pub(crate) fn focus_target(&self) -> Option<HtmlElement> {
        match (self.kind, &self.tabs) {
            (WidgetKind::RadioGroup, _) => radio::target(&self.control).map(HtmlElement::from),
            (_, Some(tabs)) => tabs.target(),
            _ => Some(self.control.clone()),
        }
    }

    /// The element that scrolls, and the axis, if the node is a ScrollView.
    fn scroller(&self) -> Option<(HtmlElement, ScrollAxis)> {
        if self.kind != WidgetKind::ScrollView {
            return None;
        }
        let scroller = self.content.parent_element()?.dyn_into().ok()?;
        Some((scroller, style::axis(&self.properties)))
    }

    fn number(&self, property: PropertyId) -> f64 {
        match self.properties.get(&property) {
            Some(Value::F64(number)) => *number,
            _ => 0.0,
        }
    }

    fn scale(&self) -> Scale {
        Scale::new(
            self.number(PropertyId::Minimum),
            self.number(PropertyId::Maximum),
            self.number(PropertyId::Step),
        )
    }

    /// Has a Slider go by the number that the application has set.
    fn take_number(&self) {
        if let Some(range) = &self.range {
            let number = self.number(PropertyId::Number);
            range.set(Range {
                number,
                ..range.get()
            });
        }
    }

    /// Writes the numbers of a Slider or a ProgressBar into its element.
    fn show_numbers(&self) -> Result<(), BackendError> {
        if let (Some(range), Some(input)) =
            (&self.range, self.control.dyn_ref::<HtmlInputElement>())
        {
            // The number of the user, where that is newer than the property.
            let number = range.get().number;
            let scale = self.scale();
            range.set(Range { scale, number });
            range.get().write(input);
        }
        if self.kind == WidgetKind::ProgressBar {
            let maximum = self.number(PropertyId::Maximum);
            let shown = progress_shown(self.number(PropertyId::Number), maximum);
            // The browser takes no maximum below or at 0, for which the bar
            // is empty.
            let maximum = if maximum > 0.0 { maximum } else { 1.0 };
            set_attribute(&self.control, "max", &maximum.to_string())?;
            // Without a value it is indeterminate.
            let value =
                if self.properties.get(&PropertyId::Indeterminate) == Some(&Value::Bool(true)) {
                    String::new()
                } else {
                    (shown * maximum).to_string()
                };
            set_attribute(&self.control, "value", &value)?;
        }
        Ok(())
    }

    /// The element the user sees as the node, which its frame is that of. The
    /// label of a Checkbox or a Toggle shows with its `input`; the element
    /// around a Button, TextInput, TextArea or Select shows nothing.
    fn seen(&self) -> &HtmlElement {
        match self.kind {
            // A Slider fills the element around it, a ProgressBar does not.
            WidgetKind::Button
            | WidgetKind::TextInput
            | WidgetKind::TextArea
            | WidgetKind::Slider
            | WidgetKind::Select => &self.control,
            // Its size is that of the box of its child, without the title.
            WidgetKind::Dialog => &self.content,
            _ => &self.element,
        }
    }
}

pub(crate) fn failed(error: JsValue) -> BackendError {
    BackendError::new(format!("the browser refused: {error:?}"))
}

fn unknown(node: NodeId) -> BackendError {
    BackendError::new(format!("there is no control for node {node:?}"))
}

pub(crate) fn create_element(document: &Document, tag: &str) -> Result<HtmlElement, BackendError> {
    let element = document.create_element(tag).map_err(failed)?;
    element
        .dyn_into()
        .map_err(|_| BackendError::new(format!("\"{tag}\" is no HTML element")))
}

pub(crate) fn create_input(
    document: &Document,
    kind: &str,
) -> Result<HtmlInputElement, BackendError> {
    let input: HtmlInputElement = create_element(document, "input")?.unchecked_into();
    input.set_type(kind);
    // The browser must not fill in what an earlier visit of the page held.
    input.set_attribute("autocomplete", "off").map_err(failed)?;
    Ok(input)
}

/// The item of the layout for a control with a border and a padding, which it
/// fills. CSS shares space by the size of the content box, the core by the
/// whole size: an item without either makes them the same (section 5).
fn around(document: &Document, control: &HtmlElement) -> Result<HtmlElement, BackendError> {
    let element = create_element(document, "div")?;
    element.append_child(control).map_err(failed)?;
    Ok(element)
}

/// What scrolls a node.
enum Scroller<'a> {
    View(HtmlElement, ScrollAxis),
    List(&'a List),
}

impl Scroller<'_> {
    fn axis(&self) -> ScrollAxis {
        match self {
            Scroller::View(_, axis) => *axis,
            Scroller::List(_) => ScrollAxis::Vertical,
        }
    }

    fn position(&self) -> f64 {
        match self {
            Scroller::View(element, axis) => position(element, *axis),
            Scroller::List(list) => list.position(),
        }
    }

    fn set_position(&self, to: f64) {
        match self {
            Scroller::View(element, axis) => set_position(element, *axis, to),
            Scroller::List(list) => list.set_position(to),
        }
    }
}

fn position(scroller: &HtmlElement, axis: ScrollAxis) -> f64 {
    f64::from(match axis {
        ScrollAxis::Vertical => scroller.scroll_top(),
        ScrollAxis::Horizontal => scroller.scroll_left(),
    })
}

fn set_position(scroller: &HtmlElement, axis: ScrollAxis, position: f64) {
    let position = position.round() as i32;
    match axis {
        ScrollAxis::Vertical => scroller.set_scroll_top(position),
        ScrollAxis::Horizontal => scroller.set_scroll_left(position),
    }
}

/// Where the browser shows an element, in the viewport.
fn rect(element: &HtmlElement) -> Rect {
    let rect = element.get_bounding_client_rect();
    Rect {
        x: rect.x(),
        y: rect.y(),
        width: rect.width(),
        height: rect.height(),
    }
}

fn relative_to(own: Rect, other: Rect) -> Rect {
    Rect {
        x: own.x - other.x,
        y: own.y - other.y,
        ..own
    }
}

pub(crate) fn set_attribute(
    element: &Element,
    name: &str,
    value: &str,
) -> Result<(), BackendError> {
    if value.is_empty() {
        element.remove_attribute(name).map_err(failed)
    } else {
        element.set_attribute(name, value).map_err(failed)
    }
}

impl Page {
    pub fn new(element: Option<&Element>, sink: InputSink) -> Result<Rc<Page>, BackendError> {
        let document = web_sys::window()
            .and_then(|window| window.document())
            .ok_or_else(|| BackendError::new("there is no document"))?;
        let body = document.body();
        let element: Element = match (element, &body) {
            (Some(element), _) => element.clone(),
            (None, Some(body)) => body.clone().into(),
            (None, None) => return Err(BackendError::new("the document has no body")),
        };
        let owned_body = body.filter(|body| body.is_same_node(Some(&element)));
        let is_owned = owned_body.is_some();

        let host = create_element(&document, "nativane-app")?;
        // In the body the viewport is the size to fill; `%` would not reach it.
        let height = if is_owned { "100vh" } else { "100%" };
        host.style()
            .set_css_text(&format!("{HOST_STYLE} height: {height} !important;"));
        let shadow = host
            .attach_shadow(&ShadowRootInit::new(ShadowRootMode::Open))
            .map_err(failed)?;
        let sheet = CssStyleSheet::new().map_err(failed)?;
        sheet.replace_sync(style::STYLE_SHEET).map_err(failed)?;
        shadow.set_adopted_style_sheets(&js_sys::Array::of1(&sheet));
        let descriptions: Element = create_element(&document, "div")?.into();
        descriptions.set_attribute("hidden", "").map_err(failed)?;
        shadow.append_child(&descriptions).map_err(failed)?;
        element.append_child(&host).map_err(failed)?;

        owned_body.map(|body| own(&document, body)).transpose()?;
        let page = Page {
            document,
            hosts: Hosts::new(host.clone(), sink.clone()),
            host,
            shadow,
            descriptions,
            nodes: RefCell::default(),
            input: Input::new(sink),
            pictures: FilesShown::default(),
            dialogs: Dialogs::default(),
            unsettled: RefCell::default(),
            unsettled_lists: RefCell::default(),
            window: Rc::default(),
            own: OnceCell::new(),
            last_focused: Cell::default(),
            page_keys: RefCell::default(),
            page_clicks: RefCell::default(),
            host_observer: RefCell::default(),
            is_owned,
            is_gone: Cell::new(false),
        };
        *page.page_keys.borrow_mut() = page.listen_to_the_page();
        *page.page_clicks.borrow_mut() = page.input.watch_clicks(&page.document);
        let page = Rc::new(page);
        // Cannot fail, the page is new.
        let _ = page.own.set(Rc::downgrade(&page));
        *page.host_observer.borrow_mut() = Page::observe_host(&page);
        Ok(page)
    }

    /// Removes everything from the page. During a call of the core to the
    /// backend the controls go just after it.
    pub fn tear_down(page: &Rc<Page>) {
        let was_gone = page.is_gone.replace(true);
        page.host.remove();
        page.hosts.close();
        page.page_keys.borrow_mut().take();
        page.page_clicks.borrow_mut().take();
        page.host_observer.borrow_mut().take();
        if page.is_owned && !was_gone {
            disown(&page.document, &page.host);
        }
        match page.nodes.try_borrow_mut() {
            // Dropping the nodes removes their listeners.
            Ok(mut nodes) => nodes.clear(),
            Err(_) => {
                let page = Rc::clone(page);
                schedule::microtask(move || Page::tear_down(&page));
            }
        }
    }

    fn create(&self, id: NodeId, kind: WidgetKind) -> Result<Node, BackendError> {
        let document = &self.document;
        let composing = Rc::new(Cell::new(false));
        let choice = Rc::new(RefCell::default());
        let mut text = None;
        let mut content = None;
        let mut range = None;
        let mut image = None;
        let mut heading = None;
        let mut message = None;
        let mut table = None;
        let mut tabs = None;
        let mut list = None;
        let mut column = None;
        let (element, control, class, listeners) = match kind {
            WidgetKind::Window => {
                let element = create_element(document, "div")?;
                set_attribute(&element, "role", "region")?;
                let listeners = self.input.keys(id, false, &element);
                *self.window.borrow_mut() = Some((id, element.clone()));
                (element.clone(), element, "nv-window", listeners)
            }
            WidgetKind::Dialog => {
                let (dialog, title, child) = dialog::parts(document, id)?;
                let mut listeners = self.input.keys(id, true, &dialog);
                let modal = &self.dialogs.modal;
                listeners.extend(dialog::listeners(&self.input, id, &dialog, modal));
                heading = Some(title);
                content = Some(child);
                let element: HtmlElement = dialog.into();
                (element.clone(), element, "nv-dialog", listeners)
            }
            WidgetKind::List => {
                let (made, element, listeners) = List::new(document, id, &self.input)?;
                let view = made.view.clone();
                list = Some(made);
                (element, view, "nv-list", listeners)
            }
            WidgetKind::Message => {
                let (dialog, title, _) = dialog::parts(document, id)?;
                let mut listeners = self.input.keys(id, true, &dialog);
                let modal = &self.dialogs.modal;
                listeners.extend(dialog::listeners(&self.input, id, &dialog, modal));
                let element: HtmlElement = dialog.into();
                element.set_text_content(None);
                let (parts, own) = message::fill(document, &self.input, id, &element, &title)?;
                listeners.extend(own);
                parts.set_button(PropertyId::Reject, "");
                parts.set_button(PropertyId::Cancel, "");
                parts.set_button(PropertyId::Confirm, "OK");
                heading = Some(title);
                message = Some(parts);
                (element.clone(), element, "nv-dialog nv-message", listeners)
            }
            WidgetKind::Tabs => {
                let (made, element, listeners) = Tabs::new(document, id, &self.input)?;
                content = Some(made.pages.clone());
                let row = made.row.clone();
                tabs = Some(made);
                (element, row, "nv-tabs", listeners)
            }
            WidgetKind::Tab => {
                let (element, button) = tabs::page(document, id)?;
                (element, button, "nv-tab", Vec::new())
            }
            WidgetKind::Column | WidgetKind::Row | WidgetKind::Grid => {
                let element = create_element(document, "div")?;
                let class = match kind {
                    WidgetKind::Column => "nv-column",
                    WidgetKind::Grid => "nv-layout",
                    _ => "nv-row",
                };
                (element.clone(), element, class, Vec::new())
            }
            WidgetKind::ScrollView => {
                let element = create_element(document, "div")?;
                let scroller = create_element(document, "div")?;
                scroller.set_class_name("nv-scroller");
                element.append_child(&scroller).map_err(failed)?;
                let scrolled = create_element(document, "div")?;
                scrolled.set_class_name("nv-scrolled");
                scroller.append_child(&scrolled).map_err(failed)?;
                content = Some(scrolled);
                (element.clone(), element, "nv-vertical", Vec::new())
            }
            WidgetKind::Select => {
                let select: HtmlSelectElement =
                    create_element(document, "select")?.unchecked_into();
                // A browser restores the choice of a form control of its own.
                select
                    .set_attribute("autocomplete", "off")
                    .map_err(failed)?;
                let listeners = self.input.select(id, &select, &choice);
                let element = around(document, &select)?;
                (element, select.into(), "nv-select", listeners)
            }
            WidgetKind::RadioGroup => {
                let element = create_element(document, "div")?;
                set_attribute(&element, "role", "radiogroup")?;
                let listeners = self.input.radio_group(id, &element, &choice);
                (element.clone(), element, "nv-radio-group", listeners)
            }
            WidgetKind::NativeHost => {
                let element = create_element(document, "div")?;
                let slot = self.hosts.slot(document, id)?;
                element.append_child(&slot).map_err(failed)?;
                (element.clone(), element, "nv-native-host", Vec::new())
            }
            WidgetKind::Label => {
                let element = create_element(document, "label")?;
                element.set_text_content(Some(&ZERO_WIDTH_SPACE.to_string()));
                (element.clone(), element, "nv-label", Vec::new())
            }
            WidgetKind::Button => {
                let button = create_element(document, "button")?;
                // Never submits a form, also one the application is put in.
                set_attribute(&button, "type", "button")?;
                button.set_text_content(Some(&ZERO_WIDTH_SPACE.to_string()));
                let listeners = self.input.button(id, &button);
                let element = around(document, &button)?;
                (element, button, "nv-button", listeners)
            }
            WidgetKind::TextInput => {
                let input = create_input(document, "text")?;
                let listeners = self.input.text(id, &input, &composing);
                let element = around(document, &input)?;
                (element, input.into(), "nv-text-input", listeners)
            }
            WidgetKind::TextArea => {
                let (element, area) = text::area(document)?;
                let listeners = self.input.text_area(id, &area);
                (element, area.into(), "nv-text-area", listeners)
            }
            WidgetKind::Checkbox => {
                let element = create_element(document, "label")?;
                let input = create_input(document, "checkbox")?;
                let span = create_element(document, "span")?;
                span.set_hidden(true);
                element.append_child(&input).map_err(failed)?;
                element.append_child(&span).map_err(failed)?;
                let listeners = self.input.checkbox(id, &input);
                text = Some(span);
                (element, input.into(), "nv-checkbox", listeners)
            }
            WidgetKind::Toggle => {
                let element = create_element(document, "label")?;
                let span = create_element(document, "span")?;
                span.set_hidden(true);
                // A check box to the browser, which assistive technology is
                // told is a switch.
                let input = create_input(document, "checkbox")?;
                set_attribute(&input, "role", "switch")?;
                element.append_child(&span).map_err(failed)?;
                element.append_child(&input).map_err(failed)?;
                let listeners = self.input.checkbox(id, &input);
                text = Some(span);
                (element, input.into(), "nv-toggle", listeners)
            }
            WidgetKind::Slider => {
                let input = create_input(document, "range")?;
                // Which value is allowed is up to the core.
                set_attribute(&input, "step", "any")?;
                let scale = Scale::new(0.0, 100.0, 1.0);
                let shared = Rc::new(Cell::new(Range { scale, number: 0.0 }));
                let listeners = self.input.slider(id, &input, &shared);
                range = Some(shared);
                let element = around(document, &input)?;
                (element, input.into(), "nv-slider", listeners)
            }
            WidgetKind::ProgressBar => {
                let progress = create_element(document, "progress")?;
                let element = around(document, &progress)?;
                (element, progress, "nv-progress-bar", Vec::new())
            }
            WidgetKind::Image => {
                let element = create_element(document, "div")?;
                image = Some(ImageView::new(document, &element, self.input.sink())?);
                (element.clone(), element, "nv-image", Vec::new())
            }
            WidgetKind::Table => {
                let (made, element, listeners) = Table::new(document, id, &self.input)?;
                content = Some(made.headers.clone());
                let grid = made.grid.clone();
                self.touch(&made);
                table = Some(made);
                (element, grid, "nv-table", listeners)
            }
            WidgetKind::TableColumn => {
                let (made, listeners) = Column::new(document, id, &self.input)?;
                let element = made.element.clone();
                text = Some(made.text.clone());
                column = Some(made);
                (element.clone(), element, "nv-header", listeners)
            }
            // A page has no menu bar and no dialog that gives a path: `inline_style` shows
            // neither them nor what is in them.
            WidgetKind::Menu
            | WidgetKind::MenuItem
            | WidgetKind::OpenDialog
            | WidgetKind::SaveDialog => {
                let element = create_element(document, "div")?;
                (element.clone(), element, "nv-menu", Vec::new())
            }
            WidgetKind::Separator => {
                let element = create_element(document, "div")?;
                set_attribute(&element, "role", "separator")?;
                (element.clone(), element, "nv-separator", Vec::new())
            }
        };
        element.set_class_name(class);
        if kind == WidgetKind::Window {
            // Before the descriptions, so that it is the first in the page.
            self.shadow
                .insert_before(&element, Some(&self.descriptions))
                .map_err(failed)?;
        }
        let properties = kind.properties().iter();
        let node = Node {
            kind,
            content: content.unwrap_or_else(|| element.clone()),
            position: Cell::new(0.0),
            place: Cell::default(),
            element,
            control,
            range,
            image,
            text,
            heading,
            named_by: None,
            message,
            description: None,
            parent: None,
            children: Vec::new(),
            cell: None,
            properties: properties.map(|&p| (p, p.default_value())).collect(),
            composing,
            is_unstyled: Cell::new(true),
            choice,
            _listeners: listeners,
            _size: match (&list, &tabs) {
                (Some(list), _) => List::follow_size(list),
                (_, Some(tabs)) => Tabs::follow_size(tabs),
                _ => table.as_ref().and_then(Table::follow_size),
            },
            table,
            tabs,
            list,
            column,
        };
        node.take_number();
        node.show_numbers()?;
        Ok(node)
    }

    /// `focused` is the element that had the focus when the batch began.
    fn apply_op(
        &self,
        nodes: &mut HashMap<NodeId, Node>,
        op: &Op,
        focused: Option<&Element>,
    ) -> Result<(), BackendError> {
        match *op {
            Op::Create { node, kind } => {
                let created = self.create(node, kind)?;
                nodes.insert(node, created);
            }
            Op::Set {
                node,
                property,
                ref value,
            } => {
                let state = nodes.get_mut(&node).ok_or_else(|| unknown(node))?;
                state.properties.insert(property, value.clone());
                self.set(nodes, node, property, focused)?;
            }
            Op::Insert {
                parent,
                child,
                index,
            } => {
                let element = &nodes.get(&child).ok_or_else(|| unknown(child))?.element;
                let parent_node = nodes.get(&parent).ok_or_else(|| unknown(parent))?;
                let mut cell = None;
                if let Some(list) = &parent_node.list {
                    list.insert(child, element)?;
                } else {
                    let element = if parent_node.kind == WidgetKind::Grid {
                        let around = around(&self.document, element)?;
                        around.set_class_name("nv-box");
                        cell.insert(around)
                    } else {
                        element
                    };
                    let next = parent_node.children.get(index);
                    let next = next.and_then(|next| nodes.get(next));
                    let next = next.map(|next| next.cell.as_ref().unwrap_or(&next.element));
                    parent_node
                        .content
                        .insert_before(element, next.map(|next| next.as_ref()))
                        .map_err(failed)?;
                }
                if let (Some(tabs), Some(page)) = (&parent_node.tabs, nodes.get(&child)) {
                    tabs.insert(child, index, &page.element, &page.control)?;
                }
                if let Some(child) = nodes.get_mut(&child) {
                    child.cell = cell;
                }
                if let Some(parent_node) = nodes.get_mut(&parent) {
                    let index = index.min(parent_node.children.len());
                    parent_node.children.insert(index, child);
                }
                self.columns_changed(nodes, parent);
                self.move_to(nodes, child, Some(parent));
            }
            Op::Open { node, owner } => {
                let dialog = nodes.get(&node).ok_or_else(|| unknown(node))?;
                // Without `file_dialogs`, the core cancels it in this turn.
                if dialog.kind.is_file_dialog() {
                    return Ok(());
                }
                // Shown after the batch, see `follow_dialogs`.
                self.shadow
                    .insert_before(&dialog.element, Some(&self.descriptions))
                    .map_err(failed)?;
                let opened = dialog::Opened::new(node, owner);
                self.dialogs.opened.borrow_mut().push(opened);
            }
            Op::Remove { child, .. } => {
                self.unlink(nodes, child);
                self.move_to(nodes, child, None);
            }
            Op::Destroy { node } => {
                self.unlink(nodes, node);
                let state = nodes.remove(&node).ok_or_else(|| unknown(node))?;
                state.element.remove();
                for row in state.list.iter().flat_map(|list| list.rows()) {
                    end_compositions(nodes, row);
                }
                if let Some(description) = &state.description {
                    description.remove();
                }
            }
            // Only with core layout.
            Op::SetFrame { .. } | Op::SetMinSize { .. } => {}
            Op::SetRows { node, ref rows } => {
                let state = nodes.get(&node).ok_or_else(|| unknown(node))?;
                if let Some(table) = &state.table
                    && table.set_rows(rows.clone())
                {
                    self.touch(table);
                }
            }
            Op::SetListRows { node, ref rows } => {
                let state = nodes.get(&node).ok_or_else(|| unknown(node))?;
                if let Some(list) = &state.list {
                    for row in list.set_rows(rows, &state.children) {
                        end_compositions(nodes, row);
                    }
                    self.unsettled_lists.borrow_mut().push(Rc::clone(list));
                }
            }
            Op::ShowPage { node, page } => {
                let state = nodes.get(&node).ok_or_else(|| unknown(node))?;
                if let Some(tabs) = &state.tabs {
                    tabs.show(page);
                }
            }
            Op::SetNamedBy {
                node,
                label,
                gives_name,
            } => name_by(nodes, node, label, gives_name)?,
            // A browser has no menus.
            Op::SetContextMenu { .. } => {}
            Op::SetClickable { node, is_clickable } => {
                let state = nodes.get(&node).ok_or_else(|| unknown(node))?;
                if let Some(column) = &state.column {
                    column.set_clickable(is_clickable);
                }
            }
        }
        Ok(())
    }

    /// Has [`settle_tables`](Self::settle_tables) lay the Table out.
    fn touch(&self, table: &Rc<Table>) {
        let mut unsettled = self.unsettled.borrow_mut();
        if table.touch() || !unsettled.iter().any(|other| Rc::ptr_eq(other, table)) {
            unsettled.push(Rc::clone(table));
        }
    }

    /// Lays the Tables and Lists out that a batch has changed, after it: their columns may come
    /// later in it than their rows.
    fn settle_tables(&self) {
        for table in self.unsettled.take() {
            table.settle();
        }
        for list in self.unsettled_lists.take() {
            list.settle();
        }
    }

    /// Tells a Table which columns it has now.
    fn columns_changed(&self, nodes: &HashMap<NodeId, Node>, parent: NodeId) {
        let Some(node) = nodes.get(&parent) else {
            return;
        };
        let Some(table) = &node.table else {
            return;
        };
        let children = node.children.iter();
        let columns = children.filter_map(|child| nodes.get(child)?.column.clone());
        let columns: Vec<_> = columns.collect();
        for column in &columns {
            column.move_to(Some(table));
        }
        table.set_columns(columns);
        self.touch(table);
    }

    /// Takes a node out of its parent, if it has one. It still counts as in that until
    /// [`move_to`](Self::move_to) or its end.
    fn unlink(&self, nodes: &mut HashMap<NodeId, Node>, child: NodeId) {
        let Some(parent) = nodes.get(&child).and_then(|node| node.parent) else {
            return;
        };
        if let Some(parent) = nodes.get_mut(&parent) {
            parent.children.retain(|&sibling| sibling != child);
            if parent.kind == WidgetKind::Grid {
                parent.is_unstyled.set(true);
            }
            if let Some(tabs) = &parent.tabs {
                tabs.remove(child);
            }
        }
        // The element leaves its cell of a Grid, which goes.
        if let Some(cell) = nodes.get_mut(&child).and_then(|node| node.cell.take()) {
            cell.remove();
            if let Some(node) = nodes.get(&child) {
                node.element.remove();
            }
        }
        // A row of a List may come back in this batch, and is not to leave the document for
        // that. The List takes it out when it hears of its rows, after this.
        let is_row = nodes.get(&parent).is_some_and(|node| node.list.is_some());
        if let Some(node) = nodes.get(&child) {
            if !is_row {
                node.element.remove();
            }
            if let Some(column) = &node.column {
                column.move_to(None);
            }
            if let Some(table) = &node.table {
                table.end_drag();
            }
        }
        self.columns_changed(nodes, parent);
        if !is_row {
            end_compositions(nodes, child);
        }
    }

    /// Writes the styles that the ops of a batch have made another, each once.
    fn write_styles(&self) {
        let nodes = self.nodes.borrow();
        for node in nodes.values().filter(|node| node.is_unstyled.take()) {
            restyle(&nodes, node);
        }
    }

    fn move_to(&self, nodes: &mut HashMap<NodeId, Node>, child: NodeId, parent: Option<NodeId>) {
        let is_upright = parent
            .and_then(|parent| nodes.get(&parent))
            .is_some_and(|parent| parent.kind == WidgetKind::Row);
        if let Some(node) = nodes.get_mut(&child) {
            node.parent = parent;
            if node.kind == WidgetKind::Separator {
                // Flat is what a separator is without it. Fails only for a
                // name that is none.
                let _ = if is_upright {
                    node.element.set_attribute("aria-orientation", "vertical")
                } else {
                    node.element.remove_attribute("aria-orientation")
                };
            }
        }
        if let Some(node) = nodes.get(&child) {
            node.is_unstyled.set(true);
        }
        cells_changed(nodes, child);
        refresh_enabled(nodes, child);
    }

    /// Shows a property that has just changed.
    fn set(
        &self,
        nodes: &mut HashMap<NodeId, Node>,
        id: NodeId,
        property: PropertyId,
        focused: Option<&Element>,
    ) -> Result<(), BackendError> {
        let node = nodes.get(&id).ok_or_else(|| unknown(id))?;
        if let (Some(column), Some(value)) = (&node.column, node.properties.get(&property)) {
            column.set(property, value)?;
            if let Some(table) = column.table() {
                self.touch(&table);
            }
        }
        match property {
            PropertyId::Id => {
                set_attribute(&node.element, "data-nativane-id", node.string(property))?
            }
            PropertyId::Visible => {
                node.element.set_hidden(!node.is_on(property));
                if node.kind == WidgetKind::Tab {
                    node.control.set_hidden(!node.is_on(property));
                    row_changed(nodes, node);
                }
                cells_changed(nodes, id);
                if let Some(table) = &node.table {
                    table.end_drag();
                }
            }
            PropertyId::Enabled => refresh_enabled(nodes, id),
            PropertyId::AccessibleLabel => set_name(node)?,
            PropertyId::AccessibleDescription => self.set_description(nodes, id)?,
            PropertyId::Title => {
                if let Some(heading) = &node.heading {
                    let title = node.string(property);
                    heading.set_text_content(Some(title));
                    heading.set_hidden(title.is_empty());
                // Not after the application has given the page back.
                } else if self.is_owned && !self.is_gone.get() {
                    set_title(&self.document, &self.host, node.string(property));
                }
                set_name(node)?;
            }
            PropertyId::Axis => {
                node.is_unstyled.set(true);
                node.position.set(0.0);
                if let Some((scroller, _)) = node.scroller() {
                    scroller.set_scroll_top(0);
                    scroller.set_scroll_left(0);
                }
                for child in node.children.iter().filter_map(|child| nodes.get(child)) {
                    child.is_unstyled.set(true);
                }
            }
            // The column has taken its own.
            PropertyId::Text if node.column.is_some() => {}
            PropertyId::Text => {
                set_text(node);
                row_changed(nodes, node);
            }
            PropertyId::Value => {
                // Writing the content it has would move the caret and end a
                // composition.
                if let Some(field) = TextField::of(&node.control) {
                    let value = node.string(property);
                    let old = field.value();
                    if old != value {
                        // A node that moves is out of the document by now and
                        // gets its focus back after the batch.
                        let focused = self.is_focused(&node.control)
                            || focused.is_some_and(|f| f.is_same_node(Some(&node.control)));
                        field.rewrite(&old, value, focused)?;
                        // No event says that the composition is over.
                        node.composing.set(false);
                    }
                } else if node.kind.has_options() {
                    node.choice.replace(node.string(property).to_owned());
                    self.show_choice(node);
                }
            }
            PropertyId::Confirm | PropertyId::Reject | PropertyId::Cancel => {
                if let Some(message) = &node.message {
                    message.set_button(property, node.string(property));
                }
            }
            PropertyId::Style => {
                set_heading(node)?;
                set_name(node)?;
            }
            PropertyId::Placeholder => {
                set_attribute(&node.control, "placeholder", node.string(property))?;
            }
            PropertyId::Primary => {
                let is_primary = node.properties.get(&property) == Some(&Value::Bool(true));
                let class = if is_primary { "nv-primary" } else { "" };
                set_attribute(&node.control, "class", class)?;
            }
            PropertyId::Checked => {
                if let Some(input) = node.control.dyn_ref::<HtmlInputElement>() {
                    input.set_checked(node.properties.get(&property) == Some(&Value::Bool(true)));
                }
            }
            PropertyId::Data => {
                if let (Some(image), Some(Value::Bytes(file))) =
                    (&node.image, node.properties.get(&property))
                {
                    image.set_file(&self.pictures, file)?;
                }
            }
            PropertyId::Fit => {
                if let (Some(image), Some(&Value::Enum(EnumValue::ImageFit(fit)))) =
                    (&node.image, node.properties.get(&property))
                {
                    image.set_fit(fit)?;
                }
            }
            PropertyId::Options if node.kind == WidgetKind::RadioGroup => {
                self.set_radio_options(nodes, id)?;
            }
            PropertyId::Options => self.set_options(node)?,
            PropertyId::Number => {
                node.take_number();
                node.show_numbers()?;
            }
            PropertyId::Minimum
            | PropertyId::Maximum
            | PropertyId::Step
            | PropertyId::Indeterminate => node.show_numbers()?,
            // Ignored: the element the application is in decides its size.
            PropertyId::Width | PropertyId::Height if node.kind == WidgetKind::Window => {}
            PropertyId::Width
            | PropertyId::Height
            | PropertyId::MinWidth
            | PropertyId::MinHeight
            | PropertyId::MaxWidth
            | PropertyId::MaxHeight
            | PropertyId::Shrink
            | PropertyId::Gap
            | PropertyId::Padding
            | PropertyId::Justify
            | PropertyId::Columns
            | PropertyId::Wrap => node.is_unstyled.set(true),
            // They also say something about the cell of a child of a Grid.
            PropertyId::Grow | PropertyId::AlignSelf | PropertyId::ColumnSpan => {
                node.is_unstyled.set(true);
                cells_changed(nodes, id);
            }
            PropertyId::Multiple => {
                if let Some(table) = &node.table {
                    let is_multiple = node.properties.get(&property) == Some(&Value::Bool(true));
                    table.set_multiple(is_multiple)?;
                }
            }
            // The core sends the places of the selected rows, or the rows of a List, instead.
            // For the inspection alone, and never sent.
            PropertyId::HostedValue | PropertyId::KindName => {}
            PropertyId::Selection | PropertyId::RowHeight => {}
            // Of a TableColumn, which has taken it.
            PropertyId::TextAlign | PropertyId::Sort | PropertyId::Shortcut | PropertyId::Role => {}
            // The core finds the page, and says which node a Label names.
            PropertyId::Key | PropertyId::Names => {}
            // Of dialogs that a page does not have.
            PropertyId::Extensions | PropertyId::Folder | PropertyId::FileName => {}
            PropertyId::Align => {
                node.is_unstyled.set(true);
                // It says whether a ScrollView or a List fills it, and where a child
                // of a Grid lies in its cell.
                let children = node.children.iter().filter_map(|child| nodes.get(child));
                for child in children {
                    if matches!(child.kind, WidgetKind::ScrollView | WidgetKind::List)
                        || node.kind == WidgetKind::Grid
                    {
                        child.is_unstyled.set(true);
                    }
                }
            }
        }
        Ok(())
    }

    /// Writes the options of a Select anew and shows its value among them.
    fn set_options(&self, node: &Node) -> Result<(), BackendError> {
        let Some(Value::Strings(options)) = node.properties.get(&PropertyId::Options) else {
            return Ok(());
        };
        node.control.set_text_content(None);
        for text in options.iter() {
            let option: HtmlOptionElement =
                create_element(&self.document, "option")?.unchecked_into();
            // The label, as the text of an option loses its spaces.
            option.set_text_content(Some(text));
            option.set_label(text);
            option.set_value(text);
            node.control.append_child(&option).map_err(failed)?;
        }
        self.show_choice(node);
        Ok(())
    }

    /// Writes the options of a RadioGroup. The focus stays in it, on the chosen
    /// one.
    fn set_radio_options(
        &self,
        nodes: &HashMap<NodeId, Node>,
        id: NodeId,
    ) -> Result<(), BackendError> {
        let node = nodes.get(&id).ok_or_else(|| unknown(id))?;
        let Some(Value::Strings(options)) = node.properties.get(&PropertyId::Options) else {
            return Ok(());
        };
        let had_focus = self.has_focus_inside(&node.control);
        radio::write(&self.document, id, &node.control, options)?;
        self.show_choice(node);
        // The new ones are disabled if the group is.
        refresh_enabled(nodes, id);
        if had_focus && let Some(target) = radio::target(&node.control) {
            focus_quietly(&target).map_err(failed)?;
        }
        Ok(())
    }

    /// Chooses the option that a Select or a RadioGroup holds as its value, or
    /// none.
    fn show_choice(&self, node: &Node) {
        if let Some(select) = node.control.dyn_ref::<HtmlSelectElement>() {
            select.set_selected_index(index_of(select, &node.choice.borrow()));
        } else if node.kind == WidgetKind::RadioGroup {
            radio::show(&node.control, &node.choice.borrow());
            // The focus in the group is on the chosen option.
            if self.has_focus_inside(&node.control)
                && let Some(chosen) = radio::chosen(&node.control)
            {
                // A disabled one does not take it, which leaves it where it is.
                let _ = focus_quietly(&chosen);
            }
            let focused = self.shadow.active_element();
            radio::set_tab_stop(&node.control, focused.as_ref());
        }
    }

    /// Whether the focus is on something in an element.
    fn has_focus_inside(&self, element: &HtmlElement) -> bool {
        let active = self.shadow.active_element();
        active.is_some_and(|active| element.contains(Some(&active)))
    }

    fn set_description(
        &self,
        nodes: &mut HashMap<NodeId, Node>,
        id: NodeId,
    ) -> Result<(), BackendError> {
        let node = nodes.get_mut(&id).ok_or_else(|| unknown(id))?;
        let text = node.string(PropertyId::AccessibleDescription).to_owned();
        if text.is_empty() {
            if let Some(description) = node.description.take() {
                description.remove();
            }
            // A Message is described by its text as it is shown.
            let own = node.message.as_ref().map(|message| message.text.id());
            set_attribute(&node.control, "aria-describedby", &own.unwrap_or_default())?;
        } else {
            let description = match &node.description {
                Some(description) => description.clone(),
                None => {
                    let description: Element = create_element(&self.document, "span")?.into();
                    // Unique within the shadow root, which is its scope.
                    let name = format!("nv-description-{}", id.to_u64());
                    description.set_id(&name);
                    self.descriptions
                        .append_child(&description)
                        .map_err(failed)?;
                    set_attribute(&node.control, "aria-describedby", &name)?;
                    node.description.insert(description).clone()
                }
            };
            description.set_text_content(Some(&text));
        }
        set_name(node)
    }

    fn observed(&self, id: NodeId) -> Option<Observed> {
        let nodes = self.nodes.try_borrow().ok()?;
        let node = nodes.get(&id)?;
        let seen = node.seen();
        if !is_shown(seen) {
            return None;
        }
        let mut root = node;
        while let Some(parent) = root.parent {
            root = nodes.get(&parent)?;
        }
        let own = rect(seen);
        let parent = node.parent.and_then(|parent| nodes.get(&parent));
        // What a ScrollView scrolls begins where the ScrollView does without that.
        let frame = match parent.map(|parent| (parent, &parent.list)) {
            Some((_, Some(list))) => list.frame_of(id, own),
            // The headers move when it scrolls sideways. The pages come after the row of tabs.
            Some((parent, _)) if matches!(parent.kind, WidgetKind::Table | WidgetKind::Tabs) => {
                relative_to(own, rect(&parent.element))
            }
            Some((parent, _)) => relative_to(own, rect(&parent.content)),
            None => relative_to(own, own),
        };
        let window_frame = relative_to(own, rect(&root.content));
        // A text field, a Table and a List scroll what does not fit; nothing is clipped.
        // What sticks out of a page does so out of the Tab.
        let overflow = |scroll: i32, client: i32| {
            if matches!(
                node.kind,
                WidgetKind::TextInput
                    | WidgetKind::TextArea
                    | WidgetKind::Table
                    | WidgetKind::List
                    | WidgetKind::Tabs
            ) {
                0.0
            } else {
                f64::from((scroll - client).max(0))
            }
        };
        // The text of a Toggle is cut off before its switch, which the element
        // around both does not see. Nor does a `select` say that it cuts off an
        // option.
        let cut_off = match (&node.text, node.kind) {
            (Some(text), WidgetKind::Toggle | WidgetKind::TableColumn) => {
                overflow(text.scroll_width(), text.client_width())
            }
            (_, WidgetKind::Select) => (natural_width(&node.control) - own.width).max(0.0),
            _ => 0.0,
        };
        let content_size = Size {
            width: own.width + cut_off + overflow(seen.scroll_width(), seen.client_width()),
            height: own.height + overflow(seen.scroll_height(), seen.client_height()),
        };
        Some(Observed {
            frame,
            window_frame,
            content_size,
            // A Dialog has it itself while nothing in it can.
            focused: self.holds_focus(node)
                || node.kind == WidgetKind::NativeHost && self.hosts.is_focused(id),
        })
    }

    /// Scrolls the ScrollViews and Lists around a node until it is in view. Of what is in a
    /// row of a List only that part counts which the row shows: the user cannot scroll to
    /// the rest, and would only get to the next row.
    fn scroll_to(&self, id: NodeId) {
        let nodes = self.nodes.borrow();
        let Some(node) = nodes.get(&id) else {
            return;
        };
        let parent = |(_, node): &(NodeId, &Node)| {
            let parent = node.parent?;
            Some((parent, nodes.get(&parent)?))
        };
        let mut above = vec![(id, node)];
        above.extend(std::iter::successors(parent(&(id, node)), parent));
        // Only the views count. Each frame is relative to the content of the next one, and
        // that of the last one to anything.
        let mut frame = rect(node.seen());
        let mut frames = Vec::new();
        let mut views = Vec::new();
        for pair in above.windows(2) {
            let [(child, _), (_, view)] = pair else {
                continue;
            };
            let (scroller, content) = match (&view.list, view.scroller()) {
                (Some(list), _) => (Scroller::List(list), list.place_of(*child, frame)),
                (None, Some((element, axis))) => {
                    let content = relative_to(frame, rect(&view.content));
                    (Scroller::View(element, axis), content)
                }
                (None, None) => continue,
            };
            frames.push(content);
            views.push((scroller, insets(view)));
            frame = rect(&view.element);
        }
        frames.push(frame);
        let Some((first, rest)) = frames.split_first() else {
            return;
        };
        let around = views.iter().zip(rest).map(|((scroller, insets), frame)| {
            let view = View {
                axis: scroller.axis(),
                position: scroller.position(),
                insets: *insets,
            };
            // What the rows of a List are counted in; see `List::place_of`.
            let frame = match scroller {
                Scroller::List(list) => list.laid_out(*frame),
                Scroller::View(..) => *frame,
            };
            Around {
                frame,
                view: Some(view),
            }
        });
        let positions = positions_to_show(*first, around);
        for ((scroller, _), to) in views.iter().zip(positions) {
            // Not to the nearest pixel, if it is there already.
            if (to - scroller.position()).abs() >= 0.5 {
                scroller.set_position(to);
            }
        }
    }

    /// Has the browser let the user get to an element in rows that are out of view, before
    /// it is scrolled there or gets the focus.
    pub(crate) fn let_in(&self, element: &Element) {
        let nodes = self.nodes.borrow();
        for list in nodes.values().filter_map(|node| node.list.as_ref()) {
            list.let_in(element);
        }
    }

    /// A browser forgets the position of what leaves the document or is hidden. Call
    /// this before a batch that may do so, and
    /// [`restore_positions`](Self::restore_positions) after it.
    pub(crate) fn keep_positions(&self) {
        for node in self.nodes.borrow().values() {
            if let Some((scroller, axis)) = node.scroller()
                && has_box(&node.element)
            {
                node.position.set(position(&scroller, axis));
            }
            if node.kind == WidgetKind::TextArea && is_shown(&node.element) {
                node.place.set(text::position(&node.control));
            }
            if let Some(table) = &node.table {
                table.keep();
            }
            if let Some(list) = &node.list {
                list.keep();
            }
        }
    }

    pub(crate) fn restore_positions(&self) {
        let unsettled = self.unsettled_lists.borrow();
        for node in self.nodes.borrow().values() {
            if let Some((scroller, axis)) = node.scroller()
                && has_box(&node.element)
                && position(&scroller, axis) != node.position.get()
            {
                set_position(&scroller, axis, node.position.get());
            }
            if node.kind == WidgetKind::TextArea && is_shown(&node.element) {
                text::set_position(&node.control, node.place.get());
            }
            if let Some(table) = &node.table {
                table.restore();
            }
            // One that has got other rows is settled after this.
            if let Some(list) = &node.list
                && !unsettled.iter().any(|other| Rc::ptr_eq(other, list))
            {
                list.restore();
            }
        }
    }

    fn end_composition(&self, node: NodeId) {
        if let Some(node) = self.nodes.borrow().get(&node) {
            node.composing.set(false);
        }
    }

    /// Whether the control of a node has the focus: of a ScrollView also what scrolls in
    /// it, which a browser lets the keyboard reach, and of a RadioGroup one of its
    /// options. A Dialog has it itself while nothing in it can.
    pub(crate) fn holds_focus(&self, node: &Node) -> bool {
        let scroller = node.scroller();
        // The tab of a page is one of the Tabs.
        !matches!(node.kind, WidgetKind::Tab)
            && !node.kind.is_window()
            && (self.is_focused(&node.control)
                || scroller.is_some_and(|(element, _)| self.is_focused(&element))
                || matches!(node.kind, WidgetKind::RadioGroup | WidgetKind::Tabs)
                    && self.has_focus_inside(&node.control))
    }

    fn is_focused(&self, element: &HtmlElement) -> bool {
        let active = self.shadow.active_element();
        active.is_some_and(|active| active.is_same_node(Some(element)))
    }
}

/// Whether the browser lays the element out, also if it is not visible, as on a page of Tabs
/// that is not shown. Such an element keeps how far it is scrolled.
pub(crate) fn has_box(element: &HtmlElement) -> bool {
    element.is_connected() && element.get_client_rects().length() > 0
}

/// Whether the browser shows the element: it has a box, and neither it nor the
/// page around the application has made it invisible.
pub(crate) fn is_shown(element: &HtmlElement) -> bool {
    if !has_box(element) {
        return false;
    }
    let style = web_sys::window().and_then(|window| window.get_computed_style(element).ok()?);
    let visibility = style.and_then(|style| style.get_property_value("visibility").ok());
    visibility.is_none_or(|visibility| visibility == "visible")
}

/// Whether the page has taken the element out of use with `inert`, by the
/// attribute or by its style, on the element or anything it is in.
pub(crate) fn is_inert(element: &Element) -> bool {
    let Some(window) = web_sys::window() else {
        return false;
    };
    let mut next = Some(element.clone());
    while let Some(element) = next {
        let style = window.get_computed_style(&element).ok().flatten();
        let interactivity = style.and_then(|s| s.get_property_value("interactivity").ok());
        if element.has_attribute("inert") || interactivity.is_some_and(|i| i == "inert") {
            return true;
        }
        // A modal dialog escapes the inertness of what it is in.
        if element.matches("dialog:modal").unwrap_or(false) {
            return false;
        }
        next = element_around(&element);
    }
    false
}

/// What an element is in, in the tree as it is shown: through slots and shadow roots.
pub(crate) fn element_around(element: &Element) -> Option<Element> {
    element
        .assigned_slot()
        .map(Element::from)
        .or_else(|| element.parent_element())
        .or_else(|| {
            let root = element.parent_node()?.dyn_into::<ShadowRoot>().ok()?;
            Some(root.host())
        })
}

/// The element of the page that has the focus, also in the shadow roots that are open.
pub(crate) fn focused_element(document: &Document) -> Option<Element> {
    let mut active = document.active_element()?;
    while let Some(inner) = active.shadow_root().and_then(|root| root.active_element()) {
        active = inner;
    }
    Some(active)
}

/// Forgets the compositions in the subtree, which leaves the document: a browser
/// need not say that they are over, nor that the focus has gone.
fn end_compositions(nodes: &HashMap<NodeId, Node>, id: NodeId) {
    let mut waiting = vec![id];
    while let Some(node) = waiting.pop().and_then(|id| nodes.get(&id)) {
        node.composing.set(false);
        waiting.extend(&node.children);
    }
}

/// Takes over what an application in the body decides about the page.
fn own(document: &Document, body: HtmlElement) -> Result<(), BackendError> {
    OWNED.with_borrow_mut(|owned| {
        if let Some(owned) = owned {
            // The page may have got a new body in the meantime.
            if !owned.body.is_same_node(Some(&body)) {
                owned.margin = take_margin(&body)?;
                owned.body = body;
            }
            owned.applications += 1;
            return Ok(());
        }
        let margin = take_margin(&body)?;
        let root = document
            .document_element()
            .and_then(|root| root.dyn_into::<HtmlElement>().ok());
        let mut color_scheme = None;
        if let (Some(root), Some(window)) = (root, web_sys::window()) {
            let computed = window.get_computed_style(&body).map_err(failed)?;
            let current = computed
                .map(|style| style.get_property_value("color-scheme"))
                .transpose()
                .map_err(failed)?;
            // A page that says nothing would stay light for everybody.
            if current.is_some_and(|current| current.is_empty() || current == "normal") {
                let style = root.style();
                let before = declaration(&style, "color-scheme")?;
                style
                    .set_property("color-scheme", "light dark")
                    .map_err(failed)?;
                color_scheme = Some((root, before));
            }
        }
        *owned = Some(Owned {
            body,
            margin,
            color_scheme,
            title: document.title(),
            titles: Vec::new(),
            applications: 1,
        });
        Ok(())
    })
}

/// Sets the title of the document for the application of `host`.
fn set_title(document: &Document, host: &HtmlElement, title: &str) {
    OWNED.with_borrow_mut(|owned| {
        if let Some(owned) = owned {
            owned.titles.retain(|(of, _)| of != host);
            owned.titles.push((host.clone(), title.to_owned()));
        }
    });
    document.set_title(title);
}

/// Gives the page back once the last application in the body is gone. Until
/// then the title is the one set last among those left.
fn disown(document: &Document, host: &HtmlElement) {
    let last = OWNED.with_borrow_mut(|owned| {
        let remaining = owned.as_mut()?;
        remaining.applications -= 1;
        let titles = remaining.titles.len();
        remaining.titles.retain(|(of, _)| of != host);
        if remaining.applications > 0 {
            // A title the page has set itself stays, unless this application
            // had set one.
            if remaining.titles.len() < titles {
                let last = remaining.titles.last();
                document.set_title(last.map_or(&remaining.title, |(_, title)| title));
            }
            return None;
        }
        owned.take()
    });
    let Some(owned) = last else {
        return;
    };
    let style = owned.body.style();
    let _ = style.remove_property("margin");
    for margin in &owned.margin {
        restore(&style, margin);
    }
    if let Some((root, color_scheme)) = &owned.color_scheme {
        restore(&root.style(), color_scheme);
    }
    document.set_title(&owned.title);
}

/// Removes the margin of the body and returns what its style said about it.
fn take_margin(body: &HtmlElement) -> Result<Vec<Declaration>, BackendError> {
    let style = body.style();
    // The shorthand says nothing if only some sides are set, and the sides say
    // nothing if the shorthand has a variable. So a margin with `var()` in the
    // shorthand and a side set after it is only partly restored: that side.
    let shorthand = declaration(&style, "margin")?;
    let margin = if shorthand.value.is_empty() {
        ["margin-top", "margin-right", "margin-bottom", "margin-left"]
            .into_iter()
            .map(|side| declaration(&style, side))
            .collect::<Result<_, _>>()?
    } else {
        vec![shorthand]
    };
    style
        .set_property_with_priority("margin", "0", "important")
        .map_err(failed)?;
    Ok(margin)
}

fn declaration(
    style: &CssStyleDeclaration,
    property: &'static str,
) -> Result<Declaration, BackendError> {
    Ok(Declaration {
        property,
        value: style.get_property_value(property).map_err(failed)?,
        priority: style.get_property_priority(property),
    })
}

/// An empty value removes the property.
fn restore(style: &CssStyleDeclaration, declaration: &Declaration) {
    // Fails only for a style that is read-only.
    let _ = style.set_property_with_priority(
        declaration.property,
        &declaration.value,
        &declaration.priority,
    );
}

/// The room that a ScrollView or a List keeps for its bar, and Tabs for what is around
/// their pages.
fn insets(node: &Node) -> Insets {
    if let Some(tabs) = &node.tabs {
        return tabs.insets();
    }
    let list = node.list.as_ref();
    let list = list.map(|list| (list.view.clone(), ScrollAxis::Vertical));
    let Some((scroller, axis)) = list.or_else(|| node.scroller()) else {
        return Insets::default();
    };
    let insets = match axis {
        ScrollAxis::Vertical => {
            let bar = scroller.offset_width() - scroller.client_width();
            Insets::new(0.0, bar.into(), 0.0, 0.0)
        }
        ScrollAxis::Horizontal => {
            let bar = scroller.offset_height() - scroller.client_height();
            Insets::new(0.0, 0.0, bar.into(), 0.0)
        }
    };
    insets.unwrap_or_default()
}

/// Has the Grid that a node is in, if it is in one, place its children anew.
fn cells_changed(nodes: &HashMap<NodeId, Node>, child: NodeId) {
    let parent = nodes.get(&child).and_then(|node| node.parent);
    if let Some(parent) = parent.and_then(|parent| nodes.get(&parent))
        && parent.kind == WidgetKind::Grid
    {
        parent.is_unstyled.set(true);
    }
}

/// Has the Tabs around a Tab look where their tabs are now.
fn row_changed(nodes: &HashMap<NodeId, Node>, node: &Node) {
    let parent = node.parent.and_then(|parent| nodes.get(&parent));
    if let Some(tabs) = parent.and_then(|parent| parent.tabs.as_ref()) {
        tabs.unsettle();
    }
}

/// The `align` of a Grid.
fn align_of(grid: &Node) -> Align {
    match grid.properties.get(&PropertyId::Align) {
        Some(Value::Enum(EnumValue::Align(align))) => *align,
        _ => Align::Start,
    }
}

/// Writes the columns of a Grid and the style of each cell. Returns what the columns
/// add to its own style.
fn place_cells(nodes: &HashMap<NodeId, Node>, node: &Node) -> String {
    let children: Vec<_> = node
        .children
        .iter()
        .filter_map(|child| nodes.get(child))
        .collect();
    let grid = grid::place(
        node.number(PropertyId::Columns),
        children.iter().map(|child| grid::Child {
            is_visible: child.is_on(PropertyId::Visible),
            grow: child.number(PropertyId::Grow),
            column_span: child.number(PropertyId::ColumnSpan),
        }),
    );
    for (child, cell) in children.iter().zip(grid.cells) {
        if let Some(around) = &child.cell {
            let in_height = style::in_height(child.kind, &child.properties, align_of(node));
            around
                .style()
                .set_css_text(&style::cell_style(cell, in_height));
        }
    }
    style::columns_style(&grid.columns)
}

fn restyle(nodes: &HashMap<NodeId, Node>, node: &Node) {
    if node.kind == WidgetKind::Message {
        return;
    }
    // The size of a Dialog is that of the box of its child.
    if node.kind == WidgetKind::Dialog {
        let css = style::dialog_style(&node.properties);
        node.content.style().set_css_text(&css);
        if let Some(heading) = &node.heading {
            // A title wraps where a width is asked for, and widens else.
            let is_narrow = css.contains("width:") && !css.starts_with("width:auto");
            let css = if is_narrow {
                "width:0;min-width:100%"
            } else {
                ""
            };
            heading.style().set_css_text(css);
        }
        return;
    }
    let parent = node.parent.and_then(|parent| nodes.get(&parent));
    let stretches = parent.is_some_and(|parent| {
        parent.properties.get(&PropertyId::Align) == Some(&Align::Stretch.into())
    });
    let place = match parent {
        Some(parent) if parent.kind.is_window() || parent.kind == WidgetKind::Tab => Place::Window,
        Some(parent) if parent.kind == WidgetKind::ScrollView => {
            Place::ScrollView(style::axis(&parent.properties))
        }
        Some(parent) if parent.kind == WidgetKind::List => Place::List,
        Some(parent) if parent.kind == WidgetKind::Row => Place::Row { stretches },
        Some(parent) if parent.kind == WidgetKind::Grid => Place::Cell {
            align: align_of(parent),
        },
        _ => Place::Column { stretches },
    };
    // Its Table says how wide it is, and a page has the place that the Tabs have for all.
    if matches!(node.kind, WidgetKind::TableColumn | WidgetKind::Tab) {
        return;
    }
    if matches!(node.kind, WidgetKind::ScrollView | WidgetKind::List) {
        let class = style::view_class(node.kind, &node.properties, place);
        node.element.set_class_name(class);
    }
    let mut css = style::inline_style(node.kind, &node.properties, place);
    if node.kind == WidgetKind::Grid {
        css.push_str(&place_cells(nodes, node));
    }
    // Set through the object model, which a content security policy allows.
    node.element.style().set_css_text(&css);
}

/// Disables every control of the subtree that is disabled or in something that
/// is, and enables the others: HTML does not inherit this. The content of a
/// NativeHost, which may be anything, is made inert.
fn refresh_enabled(nodes: &HashMap<NodeId, Node>, id: NodeId) {
    let mut above = nodes.get(&id).and_then(|node| node.parent);
    let mut enabled = true;
    while let Some(node) = above.and_then(|above| nodes.get(&above)) {
        enabled &= node.is_on(PropertyId::Enabled);
        above = node.parent;
    }
    let mut waiting = vec![(id, enabled)];
    while let Some((id, above)) = waiting.pop() {
        let Some(node) = nodes.get(&id) else {
            continue;
        };
        let enabled = above && node.is_on(PropertyId::Enabled);
        if let Some(table) = &node.table {
            table.set_enabled(enabled);
        }
        if let Some(list) = &node.list {
            list.set_enabled(enabled);
        }
        if node.kind == WidgetKind::RadioGroup {
            for input in radio::inputs(&node.control) {
                input.set_disabled(!enabled);
            }
        }
        if node.kind == WidgetKind::Tab {
            // The arrows pass over it, but the focus stays on it if it is the one shown.
            let is_open = node.is_on(PropertyId::Enabled);
            let _ = if is_open {
                node.control.remove_attribute("aria-disabled")
            } else {
                node.control.set_attribute("aria-disabled", "true")
            };
        }
        let attribute = match node.kind {
            WidgetKind::Tab
            | WidgetKind::Button
            | WidgetKind::TextInput
            | WidgetKind::TextArea
            | WidgetKind::Checkbox
            | WidgetKind::Toggle
            | WidgetKind::Slider
            | WidgetKind::Select => Some("disabled"),
            WidgetKind::NativeHost => Some("inert"),
            _ => None,
        };
        // The tabs all go with the Tabs.
        let is_usable = enabled || above && node.kind == WidgetKind::Tab;
        if let Some(attribute) = attribute {
            // The browser takes the focus from a disabled input only when it
            // renders. Until then a composition would go on in it.
            if !enabled && matches!(node.kind, WidgetKind::TextInput | WidgetKind::TextArea) {
                // Does nothing without the focus.
                let _ = node.control.blur();
            }
            // Fails only for a value that is no boolean.
            let _ = if is_usable {
                node.control.remove_attribute(attribute)
            } else {
                node.control.set_attribute(attribute, "")
            };
        }
        waiting.extend(node.children.iter().map(|&child| (child, enabled)));
    }
}

/// The position of an option, or -1, which is that of none.
fn index_of(select: &HtmlSelectElement, text: &str) -> i32 {
    let options = select.options();
    let found = (0..options.length()).find(|&index| {
        let option = options.item(index);
        let option = option.and_then(|option| option.dyn_into::<HtmlOptionElement>().ok());
        option.is_some_and(|option| option.value() == text)
    });
    found
        .and_then(|index| i32::try_from(index).ok())
        .unwrap_or(-1)
}

/// Chooses an option as the user does, with the events of a browser. Nothing
/// happens if it is chosen already.
fn choose(control: &HtmlElement, text: &str) -> Result<(), JsValue> {
    let Some(select) = control.dyn_ref::<HtmlSelectElement>() else {
        return Ok(());
    };
    let index = index_of(select, text);
    if index < 0 || index == select.selected_index() {
        return Ok(());
    }
    select.set_selected_index(index);
    for kind in ["input", "change"] {
        let init = EventInit::new();
        init.set_bubbles(true);
        init.set_composed(kind == "input");
        let event = web_sys::Event::new_with_event_init_dict(kind, &init)?;
        select.dispatch_event(&event)?;
    }
    Ok(())
}

/// The width that shows all of a control, whatever it has been given.
fn natural_width(control: &HtmlElement) -> f64 {
    let before = control.get_attribute("style");
    let style = control.style();
    for (property, value) in [
        ("align-self", "flex-start"),
        ("width", "max-content"),
        ("min-width", "max-content"),
        ("max-width", "none"),
    ] {
        // Fails only for a declaration that cannot be written.
        let _ = style.set_property(property, value);
    }
    let width = control.get_bounding_client_rect().width();
    let _ = match before {
        Some(before) => control.set_attribute("style", &before),
        None => control.remove_attribute("style"),
    };
    width
}

fn set_text(node: &Node) {
    let text = node.string(PropertyId::Text);
    let mut shown = text.to_owned();
    match node.kind {
        WidgetKind::Label => {
            // A browser gives no height to an empty last line.
            if text.is_empty() || text.ends_with('\n') {
                shown.push(ZERO_WIDTH_SPACE);
            }
            node.element.set_text_content(Some(&shown));
        }
        WidgetKind::Button | WidgetKind::Tab => {
            if text.is_empty() {
                shown.push(ZERO_WIDTH_SPACE);
            }
            node.control.set_text_content(Some(&shown));
        }
        WidgetKind::Message => {
            if let Some(message) = &node.message {
                message.set_text(text);
            }
        }
        _ => {
            if let Some(span) = &node.text {
                span.set_text_content(Some(&shown));
                span.set_hidden(shown.is_empty());
            }
        }
    }
}

/// The level of a Label that is a heading.
fn heading_level(node: &Node) -> Option<u8> {
    match node.properties.get(&PropertyId::Style) {
        Some(Value::Enum(EnumValue::TextStyle(TextStyle::Title))) => Some(1),
        Some(Value::Enum(EnumValue::TextStyle(TextStyle::Heading))) => Some(2),
        _ => None,
    }
}

/// Gives a Label the look of an `h1` or `h2`. Its role comes with its name.
fn set_heading(node: &Node) -> Result<(), BackendError> {
    let level = heading_level(node);
    let classes = node.element.class_list();
    for (class, of) in [("nv-h1", 1), ("nv-h2", 2)] {
        classes
            .toggle_with_force(class, level == Some(of))
            .map_err(failed)?;
    }
    let level = level.map(|level| level.to_string()).unwrap_or_default();
    set_attribute(&node.element, "aria-level", &level)
}

/// Whether a click on a `label` for this control goes to it, as it does in a page. A Button
/// would be pressed, which nobody expects of a text beside it.
fn takes_clicks_of_label(kind: WidgetKind) -> bool {
    matches!(
        kind,
        WidgetKind::TextInput
            | WidgetKind::TextArea
            | WidgetKind::Checkbox
            | WidgetKind::Toggle
            | WidgetKind::Slider
            | WidgetKind::Select
    )
}

/// Has the element of a Label name a control, or takes that back. The text itself comes as
/// the `accessible_label`. It counts where the Label is in no document, as `aria-labelledby`
/// wins only with an element that is there. A Label that does not give the name still passes
/// its clicks on.
fn name_by(
    nodes: &mut HashMap<NodeId, Node>,
    id: NodeId,
    label: Option<NodeId>,
    gives_name: bool,
) -> Result<(), BackendError> {
    let node = nodes.get_mut(&id).ok_or_else(|| unknown(id))?;
    let old = std::mem::replace(&mut node.named_by, label);
    let (kind, control) = (node.kind, node.control.clone());
    let Some(label) = label else {
        let old = old.and_then(|old| nodes.get(&old));
        old.map_or(Ok(()), |old| set_attribute(&old.element, "for", ""))?;
        return set_attribute(&control, "aria-labelledby", "");
    };
    // Unique within the shadow root, which is their scope.
    let name = format!("nv-label-{}", label.to_u64());
    let label = nodes.get(&label).ok_or_else(|| unknown(label))?;
    label.element.set_id(&name);
    set_attribute(
        &control,
        "aria-labelledby",
        if gives_name { &name } else { "" },
    )?;
    if takes_clicks_of_label(kind) {
        let id = format!("nv-control-{}", id.to_u64());
        control.set_id(&id);
        set_attribute(&label.element, "for", &id)?;
    }
    Ok(())
}

/// The accessible name, and a role that may have one where the element has
/// none of its own.
fn set_name(node: &Node) -> Result<(), BackendError> {
    let label = node.string(PropertyId::AccessibleLabel);
    let name = match node.kind {
        WidgetKind::Window if label.is_empty() => node.string(PropertyId::Title),
        _ => label,
    };
    set_attribute(&node.control, "aria-label", name)?;
    // Without a name it is decoration, which screen readers pass over.
    if node.kind == WidgetKind::Image {
        let role = if name.is_empty() { "" } else { "img" };
        set_attribute(&node.control, "role", role)?;
    }
    // A Dialog is named by its title as it is shown.
    if let Some(heading) = &node.heading {
        let is_titled = name.is_empty() && !node.string(PropertyId::Title).is_empty();
        let title = if is_titled {
            heading.id()
        } else {
            String::new()
        };
        set_attribute(&node.control, "aria-labelledby", &title)?;
    }
    if matches!(
        node.kind,
        WidgetKind::Label
            | WidgetKind::Column
            | WidgetKind::Row
            | WidgetKind::Grid
            | WidgetKind::ScrollView
            | WidgetKind::NativeHost
    ) {
        let described = !node.string(PropertyId::AccessibleDescription).is_empty();
        let role = if heading_level(node).is_some() {
            "heading"
        } else if name.is_empty() && !described {
            ""
        } else {
            "group"
        };
        set_attribute(&node.element, "role", role)?;
    }
    Ok(())
}

pub(crate) struct WebBackend {
    page: Rc<Page>,
    id: u32,
    clipboard: Clipboard,
}

impl WebBackend {
    pub fn new(page: Rc<Page>, id: u32) -> WebBackend {
        WebBackend {
            page,
            id,
            clipboard: Clipboard::default(),
        }
    }
}

/// Gives an element the focus without scrolling to it, for what the program
/// itself moves.
pub(crate) fn focus_quietly(element: &HtmlElement) -> Result<(), JsValue> {
    let options = FocusOptions::new();
    options.set_prevent_scroll(true);
    element.focus_with_options(&options)
}

impl Backend for WebBackend {
    fn info(&self) -> BackendInfo {
        BackendInfo {
            name: NAME,
            capabilities: &[Capability::NativeHost],
            layout: LayoutMode::Platform,
        }
    }

    fn turn_requester(&self) -> Box<dyn Fn() + Send + Sync> {
        // Holds only the number: the sink stays in the thread's table.
        let id = self.id;
        Box::new(move || crate::request_turn(id))
    }

    fn apply(&mut self, ops: &[Op]) -> Result<(), BackendError> {
        let page = &self.page;
        if page.is_gone.get() {
            return Ok(());
        }
        page.input.holding(|| {
            let focused = page.shadow.active_element();
            // Of the RadioGroup that the focus is in, whose option with it may
            // be another after these ops.
            let group = focused.as_ref().and_then(|focused| {
                let nodes = page.nodes.borrow();
                let mut groups = nodes
                    .values()
                    .filter(|node| node.kind == WidgetKind::RadioGroup);
                let group = groups.find(|node| node.control.contains(Some(focused)));
                group.map(|node| node.control.clone())
            });
            // The Tabs whose row of tabs it is in, which may show another page then.
            let row = focused.as_ref().and_then(|focused| {
                let nodes = page.nodes.borrow();
                let mut tabs = nodes.values().filter_map(|node| node.tabs.as_ref());
                tabs.find(|tabs| tabs.row.contains(Some(focused))).cloned()
            });
            let may_hide = ops.iter().any(|op| {
                matches!(
                    op,
                    Op::Remove { .. }
                        | Op::Insert { .. }
                        | Op::SetListRows { .. }
                        | Op::Set {
                            property: PropertyId::Visible,
                            ..
                        }
                )
            });
            if may_hide {
                page.keep_positions();
            }
            let result = {
                let mut nodes = page.nodes.borrow_mut();
                let focused = focused.as_ref();
                ops.iter()
                    .try_for_each(|op| page.apply_op(&mut nodes, op, focused))
            };
            page.write_styles();
            if may_hide {
                page.restore_positions();
            }
            page.settle_tables();
            let nodes = page.nodes.borrow();
            let tabs = nodes.values().filter_map(|node| node.tabs.as_ref());
            tabs.for_each(|tabs| tabs.settle());
            drop(nodes);
            // A node that moves leaves the document for a moment, and loses
            // the focus with it. That scrolls nothing.
            let focused = focused.and_then(|e| e.dyn_into::<HtmlElement>().ok());
            // A RadioGroup has it on the chosen option, which may be a new one.
            let focused = match (group, &row) {
                (Some(group), _) => radio::chosen(&group)
                    .map(HtmlElement::from)
                    .filter(|chosen| chosen.is_connected())
                    .or_else(|| focused.filter(|old| old.is_connected()))
                    .or_else(|| radio::target(&group).map(HtmlElement::from)),
                // The Tabs keep it as long as they can take it, at the tab of their page.
                (None, Some(tabs)) => tabs.target(),
                (None, None) => focused,
            };
            // Not from where a RadioGroup with other options or the Tabs around have moved it.
            let is_free = match page.shadow.active_element() {
                Some(active) => row.as_ref().is_some_and(|t| t.row.contains(Some(&active))),
                None => true,
            };
            if let Some(focused) = focused
                && focused.is_connected()
                && is_free
                // A Table and a List have it, which are no control that the browser disables.
                // So has the tab of a page that is disabled, which the Tabs may well show.
                && (row.is_some() || !focused.has_attribute("aria-disabled"))
            {
                // Or it has moved with its page, which is no longer shown.
                let nodes = page.nodes.borrow();
                let mut tabs = nodes.values().filter_map(|node| node.tabs.clone());
                let is_taken = tabs.any(|tabs| tabs.take_focus_of(&focused));
                drop(nodes);
                if !is_taken {
                    let _ = focus_quietly(&focused);
                }
            }
            page.follow_dialogs();
            // The browser takes the focus from what is hidden or inert, but not
            // from an iframe, which would go on getting what the user types.
            if let Some((focused, slot)) = page.hosts.focused()
                && slot.is_none_or(|slot| !is_shown(&slot) || is_inert(&slot))
            {
                let _ = focused.blur();
            }
            result
        })
    }

    fn copy_text(&mut self, request: CopyRequest) {
        self.clipboard.copy(request);
    }

    fn paste_text(&mut self, request: PasteRequest) {
        self.clipboard.paste(request);
    }

    fn measure(&mut self, _: NodeId, _: MeasureRequest) -> Size {
        // The browser lays out.
        Size::default()
    }

    fn insets(&self, node: NodeId) -> Insets {
        let nodes = self.page.nodes.borrow();
        nodes.get(&node).map(insets).unwrap_or_default()
    }

    fn observe(&self, node: NodeId) -> Option<Observed> {
        self.page.observed(node)
    }

    fn focused(&self, root: NodeId) -> Option<NodeId> {
        self.page.focused_in(root)
    }

    fn has_focus(&self, node: NodeId) -> bool {
        let nodes = self.page.nodes.borrow();
        nodes.get(&node).is_some_and(|state| {
            self.page.holds_focus(state)
                || state.kind == WidgetKind::NativeHost && self.page.hosts.is_focused(node)
        })
    }

    fn decode_error(&self, node: NodeId) -> Option<ImageFileError> {
        let nodes = self.page.nodes.borrow();
        let image = nodes.get(&node).and_then(|node| node.image.as_ref());
        // A browser does not say why it cannot show a picture.
        let is_broken = image.is_some_and(ImageView::is_broken);
        is_broken.then_some(ImageFileError::Content)
    }

    // The browser lays out before it answers `observe`, but decodes a picture when
    // it likes to. There is one window, so it is about all Images, also those that
    // are hidden: the browser decodes them too. Each calls `drawn` when it is done.
    fn is_current(&self, _: NodeId) -> bool {
        let nodes = self.page.nodes.borrow();
        let mut images = nodes.values().filter_map(|node| node.image.as_ref());
        !images.any(ImageView::is_decoding)
    }

    fn request_drawing(&mut self, _: NodeId) {}

    fn content_type(&self, node: NodeId) -> Option<String> {
        self.page.hosts.content(node).map(|c| c.local_name())
    }

    /// What a script makes, a page can tell from a user: nothing gets the focus or a text by
    /// it, and a drag cannot hold the pointer.
    fn input(&mut self, node: NodeId, request: InputRequest) {
        let nodes = self.page.nodes.borrow();
        let corner = nodes.get(&node).map(|host| rect(&host.element));
        let what = match (request.steps().first(), corner) {
            (Some(InputStep::Move { x, y }), Some(corner)) => {
                let (x, y) = (corner.x + x, corner.y + y);
                let (x, y) = ((x * 100.0).round() / 100.0, (y * 100.0).round() / 100.0);
                format!(
                    "Use the mouse of what drives the page: this place is at {x},{y} in the page, \
                     in Playwright `page.mouse.click({x}, {y})`. If it is not in view there, \
                     scroll to it and ask again, as it is elsewhere then"
                )
            }
            _ => "Use the keyboard of what drives the page, in Playwright \
                  `page.keyboard.press(\"ArrowRight\")`, after the action \"focus\""
                .into(),
        };
        let reason = format!("a page cannot make the input of a user. {what}");
        request.answer(Err(ActionError::NotPossible(reason)));
    }

    fn perform(&mut self, node: NodeId, action: &Action) -> Result<(), ActionError> {
        let page = &self.page;
        // Not borrowed while the element acts: listeners of the page run.
        let (kind, control, composing, range, table, list, tabs) = {
            let nodes = page.nodes.borrow();
            let state = nodes.get(&node).ok_or(ActionError::StaleNode(node))?;
            let range = state.range.clone();
            (
                state.kind,
                state.control.clone(),
                state.composing.get(),
                range,
                state.table.clone(),
                state.list.clone(),
                state.tabs.clone(),
            )
        };
        if matches!(action, Action::ScrollTo) {
            page.let_in(&control);
        }
        // The user cannot operate what is inert either.
        if !is_shown(&control) || is_inert(&control) {
            return Err(ActionError::Hidden);
        }
        let refused = |error: JsValue| ActionError::Failed(failed(error).to_string());
        let input = control.dyn_ref::<HtmlInputElement>();
        match (action, kind, input) {
            (&Action::Answer(answer), WidgetKind::Message, _) => {
                let button = {
                    let nodes = page.nodes.borrow();
                    let message = nodes.get(&node).and_then(|node| node.message.as_ref());
                    message.and_then(|message| message.button(answer).cloned())
                };
                match button.filter(is_shown) {
                    Some(button) => button.click(),
                    None => {
                        let reason = format!("the button {} is not shown", answer.name());
                        return Err(ActionError::Failed(reason));
                    }
                }
            }
            (Action::Click, WidgetKind::Button, _)
            | (Action::Click | Action::Toggle, WidgetKind::Checkbox | WidgetKind::Toggle, _) => {
                control.click()
            }
            // The core has refused one that does not react.
            (Action::Click, WidgetKind::TableColumn, _) => control.click(),
            // The core has refused one that is not there or is disabled.
            (Action::ShowPage(page), WidgetKind::Tabs, _) => {
                tabs.iter().for_each(|tabs| tabs.choose(*page));
            }
            (Action::Focus, WidgetKind::Tabs, _) => {
                let Some(target) = tabs.and_then(|tabs| tabs.target()) else {
                    return Err(ActionError::Failed("the Tabs have no page".into()));
                };
                target.focus().map_err(refused)?;
                if !page.is_focused(&target) {
                    return Err(ActionError::Failed("it did not take the focus".to_owned()));
                }
            }
            (Action::SelectRows(rows), WidgetKind::Table, _) => {
                table.iter().for_each(|table| table.choose(rows.to_vec()));
            }
            (Action::ScrollToRow(row), WidgetKind::Table, _) => {
                table.iter().for_each(|table| table.scroll_to(*row));
            }
            (Action::ScrollToRow(row), WidgetKind::List, _) => {
                list.iter().for_each(|list| list.scroll_to(*row));
            }
            (Action::SetValue(value), WidgetKind::TextInput | WidgetKind::TextArea, _) => {
                PropertyId::Value
                    .check(value)
                    .map_err(|error| ActionError::Failed(error.to_string()))?;
                if let (Value::String(text), Some(field)) = (value, TextField::of(&control)) {
                    field.set_value(text);
                    // No event says that a composition is over.
                    page.end_composition(node);
                }
                let init = EventInit::new();
                init.set_bubbles(true);
                init.set_composed(true);
                let event = web_sys::Event::new_with_event_init_dict("input", &init);
                control
                    .dispatch_event(&event.map_err(refused)?)
                    .map_err(refused)?;
            }
            // The core has refused what is none of the options.
            (Action::SetValue(Value::String(text)), WidgetKind::Select, _) => {
                choose(&control, text).map_err(refused)?;
            }
            // A click on the real button, which does nothing to the chosen one.
            (Action::SetValue(Value::String(text)), WidgetKind::RadioGroup, _) => {
                let inputs = radio::inputs(&control);
                let input = inputs.into_iter().find(|input| input.value() == *text);
                input.iter().for_each(|input| input.click());
            }
            (Action::SetValue(value), WidgetKind::Slider, Some(input)) => {
                let failed = |reason: String| ActionError::Failed(reason);
                PropertyId::Number
                    .check(value)
                    .map_err(|error| failed(error.to_string()))?;
                if let (Value::F64(number), Some(range)) = (value, &range) {
                    let chosen = range.get().scale.chosen(*number);
                    let chosen = chosen.map_err(|error| failed(error.to_string()))?;
                    page.input.set_number(node, input, range, chosen);
                }
            }
            (Action::Submit, WidgetKind::TextInput | WidgetKind::Table, _) => {
                if composing {
                    let reason = "an input method is composing in it".to_owned();
                    return Err(ActionError::Failed(reason));
                }
                let init = KeyboardEventInit::new();
                init.set_key("Enter");
                init.set_bubbles(true);
                init.set_cancelable(true);
                init.set_composed(true);
                let event = KeyboardEvent::new_with_keyboard_event_init_dict("keydown", &init);
                control
                    .dispatch_event(&event.map_err(refused)?.into())
                    .map_err(refused)?;
            }
            (
                Action::Focus,
                WidgetKind::Button
                | WidgetKind::TextInput
                | WidgetKind::TextArea
                | WidgetKind::Checkbox
                | WidgetKind::Toggle
                | WidgetKind::Slider
                | WidgetKind::Select
                | WidgetKind::Table
                | WidgetKind::List,
                _,
            ) => {
                control.focus().map_err(refused)?;
                if !page.is_focused(&control) {
                    return Err(ActionError::Failed("it did not take the focus".to_owned()));
                }
            }
            (Action::Focus, WidgetKind::RadioGroup, _) => {
                let Some(target) = radio::target(&control) else {
                    return Err(ActionError::Failed("the RadioGroup has no options".into()));
                };
                target.focus().map_err(refused)?;
                if !page.is_focused(&target) {
                    return Err(ActionError::Failed("it did not take the focus".to_owned()));
                }
            }
            (Action::Focus, WidgetKind::NativeHost, _) => page.hosts.give_focus(node)?,
            (Action::ScrollTo, ..) => page.scroll_to(node),
            // No element stands for a close button.
            (Action::Close, _, _) if kind.is_window() => page.input.close_requested(node),
            _ => return Err(ActionError::Unsupported),
        }
        Ok(())
    }

    fn capture(&mut self, _: NodeId) -> Result<Image, CaptureError> {
        Err(CaptureError::Unsupported)
    }
}
