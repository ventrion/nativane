//! The list of the pictures. A new one is an entry here and a scene in
//! `scenes.rs`.

use nativane_bindgen::Spec;

/// The platforms of the website, by the names of the backends.
pub const PLATFORMS: [&str; 4] = ["gtk", "win32", "appkit", "web"];

/// Both looks of each platform.
pub const SCHEMES: [&str; 2] = ["light", "dark"];

/// What the pictures are of when they are not of one kind.
pub const APPLICATION: &str = "Application";

/// What a picture shows.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Take {
    /// The node `shot` with its margin of the window's background.
    Area,
    /// All windows of the application, with their frames and open menus.
    Screen,
    /// An example of the crate `nativane` or `nativane-canvas`, whole.
    Example,
}

/// What the user does before the picture.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Open {
    /// Nothing.
    Nothing,
    /// The node `target` gets the focus.
    Focus,
    /// The list of the Select `target` is opened.
    List,
    /// The first menu of the menu bar is opened.
    MenuBar,
    /// The context menu of the node `target` is opened.
    ContextMenu,
    /// The ScrollView around the node `line-12` scrolls to it.
    Scroll,
}

/// One picture on every platform that can have it.
#[derive(Clone, Copy, Debug)]
pub struct Shot {
    /// The kind of the spec, or [`APPLICATION`].
    pub kind: &'static str,
    /// What tells this picture from others of the same kind.
    pub state: &'static str,
    /// What is to be seen, for those who do not see it.
    pub alt: &'static str,
    /// What is in the picture.
    pub take: Take,
    /// What is done before it.
    pub open: Open,
}

impl Shot {
    /// The name of the scene and of the files.
    pub fn id(&self) -> String {
        format!("{}-{}", self.kind, self.state)
    }
}

const fn shot(kind: &'static str, state: &'static str, alt: &'static str) -> Shot {
    Shot {
        kind,
        state,
        alt,
        take: Take::Area,
        open: Open::Nothing,
    }
}

const fn screen(kind: &'static str, state: &'static str, alt: &'static str) -> Shot {
    Shot {
        take: Take::Screen,
        ..shot(kind, state, alt)
    }
}

const fn example(name: &'static str, alt: &'static str) -> Shot {
    Shot {
        take: Take::Example,
        ..shot(APPLICATION, name, alt)
    }
}

const fn open(shot: Shot, open: Open) -> Shot {
    Shot { open, ..shot }
}

/// All pictures.
pub const SHOTS: &[Shot] = &[
    screen(
        "Window",
        "frame",
        "A window with the title Reading list and three lines of text.",
    ),
    screen(
        "Dialog",
        "open",
        "A small dialog titled New folder, with a name field and two buttons, over its window.",
    ),
    screen(
        "Message",
        "question",
        "A message asking whether to delete the file, with the answers Delete and Cancel, over its window.",
    ),
    screen(
        "OpenDialog",
        "open",
        "The platform's dialog for choosing a file to open.",
    ),
    screen(
        "SaveDialog",
        "open",
        "The platform's dialog for saving a file named report.txt.",
    ),
    shot("Column", "gap", "Three buttons one below the other."),
    shot("Row", "gap", "Three buttons side by side."),
    shot(
        "Grid",
        "form",
        "A form in two columns: labels on the left, fields on the right.",
    ),
    open(
        shot(
            "ScrollView",
            "scrolled",
            "A list of numbered lines in a view that shows a part of it, scrolled down.",
        ),
        Open::Scroll,
    ),
    shot(
        "Tabs",
        "second",
        "Tabs named General, Display and About, with the page Display shown.",
    ),
    shot(
        "Tab",
        "page",
        "The page of one tab, holding two check boxes.",
    ),
    shot("Label", "plain", "A line of text."),
    shot(
        "Label",
        "wrapped",
        "A longer text that wraps onto several lines.",
    ),
    shot("Label", "heading", "A heading over a line of text."),
    shot("Label", "title", "A title over a line of text."),
    shot("Button", "normal", "A button labelled Save."),
    shot(
        "Button",
        "primary",
        "A primary button labelled Send, in the accent colour.",
    ),
    shot("Button", "disabled", "A disabled button labelled Delete."),
    shot("TextInput", "text", "A text field that holds Ada Lovelace."),
    shot(
        "TextInput",
        "placeholder",
        "An empty text field with the hint Search people.",
    ),
    open(
        shot(
            "TextInput",
            "focused",
            "A text field that has the keyboard focus.",
        ),
        Open::Focus,
    ),
    shot(
        "TextArea",
        "text",
        "A text field with several lines of notes.",
    ),
    shot(
        "Checkbox",
        "unchecked",
        "An unchecked box labelled Send a copy.",
    ),
    shot("Checkbox", "checked", "A checked box labelled Send a copy."),
    shot("Checkbox", "disabled", "A checked box that is disabled."),
    shot("Toggle", "off", "A switch labelled Notifications, off."),
    shot("Toggle", "on", "A switch labelled Notifications, on."),
    shot("Slider", "normal", "A slider at two fifths of its way."),
    shot("Slider", "disabled", "A disabled slider."),
    shot(
        "ProgressBar",
        "part",
        "A progress bar that is three fifths full.",
    ),
    shot(
        "ProgressBar",
        "indeterminate",
        "A progress bar for work whose end is not known.",
    ),
    shot("Image", "picture", "A drawn portrait in blue."),
    shot("Select", "closed", "A selection field that shows Germany."),
    open(
        screen(
            "Select",
            "open",
            "An open list with the options Germany, United Kingdom and United States.",
        ),
        Open::List,
    ),
    shot(
        "RadioGroup",
        "chosen",
        "Three radio buttons, Email, Phone and Post, with Phone chosen.",
    ),
    shot("RadioGroup", "disabled", "Three disabled radio buttons."),
    shot(
        "Table",
        "selection",
        "A table of people with name and city, sorted by name, with one row selected.",
    ),
    shot(
        "TableColumn",
        "sorted",
        "The headers of a table, with an arrow at the column by which it is sorted.",
    ),
    shot(
        "List",
        "rows",
        "A list of rows, each with a name and a button.",
    ),
    shot("Separator", "between", "A line between two texts."),
    open(
        screen(
            "Menu",
            "bar",
            "A window with a menu bar, its File menu open.",
        ),
        Open::MenuBar,
    ),
    open(
        screen("Menu", "context", "A context menu open over a text."),
        Open::ContextMenu,
    ),
    open(
        screen(
            "MenuItem",
            "states",
            "An open menu with a checked item, shortcuts and a disabled item.",
        ),
        Open::MenuBar,
    ),
    shot(
        "NativeHost",
        "widget",
        "A widget of the platform inside the window, below its caption.",
    ),
    example(
        "contacts",
        "The address book: a table of people beside a form about the chosen one.",
    ),
    example(
        "tasks",
        "A list of tasks with a field for a new one, one task done.",
    ),
    example("counter", "A counter with the buttons Reset and Increment."),
    example(
        "chart",
        "A chart of four bars, of which the one for March is chosen, above its number and a button.",
    ),
    example(
        "embedded",
        "The preferences of a program: its own list at the left, and beside it the page Appearance with a field, a check box and a button.",
    ),
];

/// Why `platform` has no picture of this, if it has none. What the spec says is
/// unfinished comes from the spec.
pub fn missing(spec: &Spec, shot: &Shot, platform: &str) -> Option<String> {
    let kind = spec.kinds.iter().find(|kind| kind.name == shot.kind);
    if kind.is_some_and(|kind| kind.unfinished.iter().any(|name| name == platform)) {
        return Some(format!("{} is not finished on this platform", shot.kind));
    }
    if shot.open == Open::ContextMenu
        && spec
            .without_context_menus
            .iter()
            .any(|name| name == platform)
    {
        return Some("context menus are not finished on this platform".into());
    }
    if platform != "web" {
        return None;
    }
    let reason = match (shot.kind, shot.state) {
        ("Menu" | "MenuItem", _) => "not available in a browser",
        ("OpenDialog" | "SaveDialog", _) => "not available in a browser",
        ("Window", _) => "on the web a window is an element of the page and has no frame",
        ("Select", "open") => {
            "the browser draws the list of a <select> outside the page, where nothing takes it"
        }
        (APPLICATION, "embedded") => "a page has no program around it that could take one in",
        _ => return None,
    };
    Some(reason.into())
}

/// The spec of this revision.
pub fn spec() -> Result<Spec, nativane_bindgen::SpecError> {
    Spec::parse(include_str!("../../../spec/nativane.toml"))
}
