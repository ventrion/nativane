//! Half a century of earthquakes: a table of about 90,000, and a map of those
//! that the filters leave, both renewed with every letter that is typed.

mod catalogue;
mod map;

use std::cmp::Ordering;

use catalogue::{QUAKES, Quake, counted};
use nativane::{
    Align, App, Child, ImageFit, MenuRole, Records, RunError, SortOrder, State, TextAlign, Ui,
};

const ANY_DEPTH: &str = "Any depth";
const SHALLOW: &str = "Shallow, to 70 km";
const MIDDLE: &str = "Middle, to 300 km";
const DEEP: &str = "Deep, below 300 km";
const ALL_YEARS: &str = "1973 to today";

#[derive(Clone, Copy, PartialEq)]
enum By {
    Time,
    Magnitude,
    Depth,
    Place,
}

#[derive(Clone, PartialEq)]
struct Filter {
    place: String,
    magnitude: f64,
    depth: String,
    years: String,
}

/// What the application knows, `Copy` for the handlers. An earthquake is its
/// place in the catalogue.
#[derive(Clone, Copy)]
struct Desk {
    ui: Ui,
    filter: State<Filter>,
    order: State<(By, SortOrder)>,
    shown: Records<usize>,
    chosen: State<Vec<String>>,
    map: State<Vec<u8>>,
}

fn main() -> Result<(), RunError> {
    App::new("dev.nativane.Tremor").run(build)
}

fn all() -> Filter {
    Filter {
        place: String::new(),
        magnitude: 5.0,
        depth: ANY_DEPTH.into(),
        years: ALL_YEARS.into(),
    }
}

fn build(ui: Ui) {
    let desk = Desk {
        ui,
        filter: ui.state(all()),
        order: ui.state((By::Time, SortOrder::Descending)),
        shown: ui.records(Vec::new(), usize::to_string),
        chosen: ui.state(Vec::new()),
        map: ui.state(Vec::new()),
    };
    desk.refresh();

    let role = |role| ui.menu_item().role(role);
    let file = ui
        .menu()
        .text("File")
        .child(
            ui.menu_item()
                .text("Copy Place")
                .shortcut("Ctrl+Shift+C")
                .on_click(move || desk.copy_place()),
        )
        .child(ui.separator())
        .child(role(MenuRole::Quit));
    let edit = ui
        .menu()
        .text("Edit")
        .children([MenuRole::Cut, MenuRole::Copy, MenuRole::Paste].map(role));
    let view = ui.menu().text("View").child(
        ui.menu_item()
            .text("Show All")
            .shortcut("Ctrl+0")
            .on_click(move || desk.show_all()),
    );
    ui.window()
        .id("main")
        .title("Tremor")
        .width(1120)
        .height(616)
        .child(file)
        .child(edit)
        .child(view)
        .child(
            ui.row()
                .padding(12)
                .gap(12)
                .align(Align::Stretch)
                .child(filters(desk))
                .child(
                    ui.column()
                        .grow(1)
                        .gap(12)
                        .align(Align::Stretch)
                        .child(
                            ui.image()
                                .id("map")
                                .accessible_label("Map of the earthquakes in the table")
                                .fit(ImageFit::Cover)
                                .data(desk.map)
                                .width(872)
                                .height(336),
                        )
                        .child(table(desk)),
                ),
        );
}

fn filters(desk: Desk) -> impl Child {
    let ui = desk.ui;
    let label = |text: &str| ui.label().text(text);
    let change = move |change: &dyn Fn(&mut Filter)| {
        desk.filter.update(change);
        desk.refresh();
    };
    let decades = ["2020s", "2010s", "2000s", "1990s", "1980s", "1970s"];
    let strongest = desk.shown.map(|shown| {
        let quakes = shown.iter().map(|index| &QUAKES[*index]);
        let strongest = quakes.max_by(|a, b| a.magnitude.total_cmp(&b.magnitude));
        strongest.map_or(String::new(), |quake| {
            // Some places have the year in their name.
            let year = quake.year().to_string();
            let when = if quake.place.contains(&year) {
                String::new()
            } else {
                format!(", {year}")
            };
            format!("Strongest: {:.1}, {}{when}", quake.magnitude, quake.place)
        })
    });
    ui.column()
        .width(212)
        .gap(8)
        .align(Align::Stretch)
        .child(label("Place"))
        .child(
            ui.text_input()
                .id("place")
                .accessible_label("Place")
                .placeholder("Japan")
                .value(desk.filter.map(|filter| filter.place.clone()))
                .on_change(move |text| change(&|filter| filter.place.clone_from(&text))),
        )
        .child(
            ui.label().text(
                desk.filter
                    .map(|filter| format!("Magnitude {:.1} and more", filter.magnitude)),
            ),
        )
        .child(
            ui.slider()
                .id("magnitude")
                .accessible_label("Magnitude")
                .minimum(5)
                .maximum(9)
                .step(0.1)
                .value(desk.filter.map(|filter| filter.magnitude))
                .on_change(move |least| change(&|filter| filter.magnitude = least)),
        )
        .child(label("Years"))
        .child(
            ui.select()
                .id("years")
                .accessible_label("Years")
                .options(
                    std::iter::once(ALL_YEARS)
                        .chain(decades)
                        .collect::<Vec<_>>(),
                )
                .value(desk.filter.map(|filter| filter.years.clone()))
                .on_change(move |years| change(&|filter| filter.years.clone_from(&years))),
        )
        .child(label("Depth"))
        .child(
            ui.radio_group()
                .id("depth")
                .accessible_label("Depth")
                .options([ANY_DEPTH, SHALLOW, MIDDLE, DEEP])
                .value(desk.filter.map(|filter| filter.depth.clone()))
                .on_change(move |depth| change(&|filter| filter.depth.clone_from(&depth))),
        )
        .child(
            ui.button()
                .id("all")
                .text("Show all")
                .enabled(desk.filter.map(|filter| *filter != all()))
                .on_click(move || desk.show_all()),
        )
        .child(ui.separator())
        .child(
            ui.label()
                .id("count")
                .text(desk.shown.map(|shown| match shown.len() {
                    1 => "1 earthquake".to_owned(),
                    count => format!("{} earthquakes", counted(count)),
                })),
        )
        .child(ui.label().id("strongest").text(strongest))
}

fn table(desk: Desk) -> impl Child {
    let ui = desk.ui;
    let column = |by: By, text: &str| {
        let column = ui.table_column().text(text);
        let arrow = desk.order.map(move |(sorted, order)| {
            if *sorted == by {
                *order
            } else {
                SortOrder::None
            }
        });
        column.sort(arrow).on_click(move || {
            desk.order.update(|(sorted, order)| {
                *order = match (*sorted == by, *order) {
                    (true, SortOrder::Descending) => SortOrder::Ascending,
                    _ => SortOrder::Descending,
                };
                *sorted = by;
            });
            desk.sort();
        })
    };
    ui.table()
        .id("quakes")
        .accessible_label("Earthquakes")
        .grow(1)
        .child(column(By::Time, "Time").id("by-time").width(160))
        .child(
            column(By::Magnitude, "Magnitude")
                .id("by-magnitude")
                .width(108)
                .text_align(TextAlign::End),
        )
        .child(
            column(By::Depth, "Depth")
                .id("by-depth")
                .width(92)
                .text_align(TextAlign::End),
        )
        .child(column(By::Place, "Place").id("by-place").grow(1))
        .records(desk.shown, |index| {
            let quake = &QUAKES[*index];
            [
                quake.written(),
                format!("{:.1}", quake.magnitude),
                format!("{} km", quake.depth),
                quake.place.clone(),
            ]
        })
        .selection(desk.chosen)
        .on_change(move |keys| {
            desk.chosen.set(keys);
            desk.draw();
        })
}

impl Desk {
    /// Fills the table and the map with what the filters leave.
    fn refresh(self) {
        let filter = self.filter.get();
        let place = filter.place.trim().to_lowercase();
        let depths = match filter.depth.as_str() {
            SHALLOW => 0..70,
            MIDDLE => 70..300,
            DEEP => 300..u32::MAX,
            _ => 0..u32::MAX,
        };
        let years = match filter.years.trim_end_matches('s').parse() {
            Ok(first) => first..first + 10,
            Err(_) => 0..u64::MAX,
        };
        let is_shown = |quake: &Quake| {
            // Half a step below, as the steps of the slider are not exact.
            quake.magnitude > filter.magnitude - 0.05
                && depths.contains(&quake.depth)
                && years.contains(&quake.year())
                && quake.found_by.contains(&place)
        };
        let mut shown: Vec<usize> = (0..QUAKES.len())
            .filter(|index| is_shown(&QUAKES[*index]))
            .collect();
        let (by, order) = self.order.get();
        shown.sort_by(|a, b| compare(by, order, *a, *b));
        self.shown.set(shown);
        self.draw();
    }

    fn sort(self) {
        let (by, order) = self.order.get();
        self.shown.sort_by(|a, b| compare(by, order, *a, *b));
    }

    fn draw(self) {
        let mut shown = self.shown.all();
        // The strong ones on top.
        shown.sort_unstable_by(|a, b| QUAKES[*a].magnitude.total_cmp(&QUAKES[*b].magnitude));
        let quakes = shown.iter().map(|index| &QUAKES[*index]);
        self.map.set(map::draw(quakes, self.chosen_quake()));
    }

    fn show_all(self) {
        self.filter.set(all());
        self.refresh();
    }

    fn chosen_quake(self) -> Option<&'static Quake> {
        let chosen = self.chosen.get();
        chosen
            .first()?
            .parse()
            .ok()
            .and_then(|index: usize| QUAKES.get(index))
    }

    fn copy_place(self) {
        if let Some(quake) = self.chosen_quake() {
            self.ui.copy_text(quake.place.as_str());
        }
    }
}

fn compare(by: By, order: SortOrder, a: usize, b: usize) -> Ordering {
    let (first, second) = (&QUAKES[a], &QUAKES[b]);
    let ordering = match by {
        By::Time => Ordering::Equal,
        By::Magnitude => first.magnitude.total_cmp(&second.magnitude),
        By::Depth => first.depth.cmp(&second.depth),
        By::Place => first.place.cmp(&second.place),
    };
    // The catalogue is in the order of time.
    let ordering = ordering.then(a.cmp(&b));
    if order == SortOrder::Descending {
        ordering.reverse()
    } else {
        ordering
    }
}
