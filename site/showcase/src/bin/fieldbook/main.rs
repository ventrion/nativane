//! A field guide: the birds of the north with their plates, and a diary of
//! those that were seen. A browser has no menus and no files, so what matters
//! has a button too.

mod data;
mod plates;
mod sighting;

use std::cmp::Ordering;
use std::collections::BTreeSet;

use data::{BIRDS, Bird, Sighting};
use nativane::{
    Align, App, Child, ImageFit, MenuRole, Records, RunError, Signal, SortOrder, State,
    TableColumn, TextAlign, Ui, Window,
};

const ALL: &str = "All birds";
const SEEN: &str = "Seen this year";
const WISHES: &str = "Wish list";
const YEAR: &str = "2026";

/// What the first table lists.
#[derive(Clone, PartialEq)]
struct Shelf {
    name: String,
    count: usize,
}

/// A line of the second table.
#[derive(Clone, PartialEq)]
struct Entry {
    key: &'static str,
    name: &'static str,
    scientific: &'static str,
    times: usize,
    last: String,
}

#[derive(Clone, Copy, PartialEq)]
enum By {
    Name,
    Scientific,
    Times,
    Last,
}

/// What the application knows, `Copy` for the handlers.
#[derive(Clone, Copy)]
struct Book {
    ui: Ui,
    window: Window,
    shelves: Records<Shelf>,
    shelf: State<Vec<String>>,
    search: State<String>,
    entries: Records<Entry>,
    order: State<(By, SortOrder)>,
    /// The key of the chosen bird, if any.
    chosen: State<Vec<String>>,
    sightings: Records<Sighting>,
    /// Those of the chosen bird.
    diary: Records<Sighting>,
    wishes: State<BTreeSet<String>>,
}

fn main() -> Result<(), RunError> {
    App::new("dev.nativane.Fieldbook").run(build)
}

fn build(ui: Ui) {
    let book = Book {
        ui,
        window: ui.window().id("main").title("Fieldbook"),
        shelves: ui.records(Vec::new(), |shelf: &Shelf| shelf.name.clone()),
        shelf: ui.state(vec![ALL.into()]),
        search: ui.state(String::new()),
        entries: ui.records(Vec::new(), |entry: &Entry| entry.key.into()),
        order: ui.state((By::Name, SortOrder::Ascending)),
        chosen: ui.state(vec!["26".into()]),
        sightings: ui.records(data::sightings(), |sighting: &Sighting| {
            sighting.key.clone()
        }),
        diary: ui.records(Vec::new(), |sighting: &Sighting| sighting.key.clone()),
        wishes: ui.state(["24", "11", "19"].map(String::from).into()),
    };
    book.refresh();

    let bird = book.chosen.map(|chosen| {
        chosen
            .first()
            .and_then(|key| data::bird(key))
            .unwrap_or(&BIRDS[0])
    });
    menus(book);
    book.window.width(1120).height(616).child(
        ui.column()
            .padding(12)
            .gap(12)
            .align(Align::Stretch)
            .child(tools(book))
            .child(
                ui.row()
                    .gap(12)
                    .grow(1)
                    .align(Align::Stretch)
                    .child(shelves(book))
                    .child(birds(book))
                    .child(page(book, &bird)),
            ),
    );
}

fn tools(book: Book) -> impl Child {
    let ui = book.ui;
    let count = book.entries.map(|entries| match entries.len() {
        1 => "1 species".to_owned(),
        count => format!("{count} species"),
    });
    ui.row()
        .gap(8)
        .align(Align::Center)
        .child(
            ui.button()
                .id("add")
                .text("New sighting…")
                .on_click(move || book.add_sighting()),
        )
        .child(ui.label().id("count").grow(1).text(count))
        .child(ui.label().text("Search"))
        .child(
            ui.text_input()
                .id("search")
                .accessible_label("Search")
                .placeholder("Name or family")
                .width(376)
                .value(book.search)
                .on_change(move |text| {
                    book.search.set(text);
                    book.refresh();
                }),
        )
}

fn shelves(book: Book) -> impl Child {
    let ui = book.ui;
    ui.table()
        .id("shelves")
        .accessible_label("Library")
        .width(184)
        .child(ui.table_column().text("Library").grow(1))
        .child(
            ui.table_column()
                .text("")
                .width(44)
                .text_align(TextAlign::End),
        )
        .records(book.shelves, |shelf| {
            [shelf.name.clone(), shelf.count.to_string()]
        })
        .selection(book.shelf)
        .on_change(move |keys| {
            book.shelf.set(keys);
            book.refresh();
        })
}

fn birds(book: Book) -> impl Child {
    let ui = book.ui;
    let column = |by: By, text: &str| {
        let column = ui.table_column().text(text);
        let arrow = book.order.map(move |(sorted, order)| {
            if *sorted == by {
                *order
            } else {
                SortOrder::None
            }
        });
        column.sort(arrow).on_click(move || {
            book.order.update(|(sorted, order)| {
                *order = match (*sorted == by, *order) {
                    (true, SortOrder::Ascending) => SortOrder::Descending,
                    _ => SortOrder::Ascending,
                };
                *sorted = by;
            });
            book.refresh();
        })
    };
    let end = |column: TableColumn, width: i32| column.width(width).text_align(TextAlign::End);
    let table = ui
        .table()
        .id("birds")
        .accessible_label("Birds")
        .grow(1)
        .child(column(By::Name, "Name").id("by-name").grow(1))
        .child(
            column(By::Scientific, "Scientific name")
                .id("by-scientific")
                .width(178),
        )
        .child(end(column(By::Times, "Seen"), 60).id("by-times"))
        .child(end(column(By::Last, "Last"), 104).id("by-last"))
        .records(book.entries, |entry| {
            let times = match entry.times {
                0 => String::new(),
                times => times.to_string(),
            };
            [
                entry.name.to_owned(),
                entry.scientific.to_owned(),
                times,
                data::written(&entry.last).unwrap_or_default(),
            ]
        })
        .selection(book.chosen)
        .on_change(move |keys| book.choose(keys))
        .on_submit(move || book.add_sighting());
    table.context_menu(
        ui.menu()
            .child(
                ui.menu_item()
                    .text("New sighting…")
                    .on_click(move || book.add_sighting()),
            )
            .child(
                ui.menu_item()
                    .text("Wish list")
                    .checked(book.is_wished())
                    .on_click(move || book.wish()),
            )
            .child(ui.separator())
            .child(
                ui.menu_item()
                    .text("Copy scientific name")
                    .on_click(move || book.copy_name()),
            ),
    )
}

/// The chosen bird.
fn page(book: Book, bird: &Signal<&'static Bird>) -> impl Child {
    let ui = book.ui;
    let label = |text| ui.label().text(text);
    let value = |id, field: fn(&Bird) -> String| {
        ui.label()
            .id(id)
            .grow(1)
            .text(bird.map(move |bird| field(bird)))
    };
    let details = ui
        .column()
        .padding(12)
        .gap(12)
        .align(Align::Stretch)
        .child(
            ui.label()
                .id("about")
                .wrap(true)
                .text(bird.map(|bird| bird.about.to_owned())),
        )
        .child(ui.separator())
        .child(
            ui.grid()
                .columns(2)
                .gap(8)
                .child(label("Family"))
                .child(value("family", |bird| bird.family.into()))
                .child(label("Length"))
                .child(value("length", |bird| format!("{} cm", bird.length)))
                .child(label("Wingspan"))
                .child(value("wingspan", |bird| format!("{} cm", bird.wingspan)))
                .child(label("Lives in"))
                .child(value("habitat", |bird| bird.habitat.into()).wrap(true)),
        );

    let note = ui.state(String::new());
    let noted = ui.state(Vec::new());
    let diary = ui
        .column()
        .padding(12)
        .gap(8)
        .align(Align::Stretch)
        .child(
            ui.table()
                .id("diary")
                .accessible_label("Sightings")
                .grow(1)
                .child(ui.table_column().text("Date").width(104))
                .child(ui.table_column().text("Place").grow(1))
                .child(
                    ui.table_column()
                        .text("Birds")
                        .width(60)
                        .text_align(TextAlign::End),
                )
                .records(book.diary, |sighting| {
                    [
                        data::written(&sighting.date).unwrap_or_default(),
                        sighting.place.clone(),
                        sighting.count.to_string(),
                    ]
                })
                .selection(noted)
                .on_change(move |keys: Vec<String>| {
                    let sighting = keys.first().and_then(|key| book.diary.get(key));
                    note.set(sighting.map(|sighting| sighting.note).unwrap_or_default());
                    noted.set(keys);
                }),
        )
        .child(ui.label().id("note").wrap(true).height(40).text(note));

    let times = book
        .diary
        .map(|diary| format!("Sightings ({})", diary.len()));
    let title = bird.map(|bird| bird.name.to_owned());
    ui.column()
        .width(376)
        .gap(12)
        .align(Align::Stretch)
        .child(
            ui.image()
                .id("plate")
                .accessible_label(bird.map(|bird| format!("Plate of the {}", bird.name)))
                .fit(ImageFit::Cover)
                .data(bird.map(|bird| plates::plate(bird.key)))
                .height(240),
        )
        .child(
            ui.row()
                .gap(8)
                .align(Align::Center)
                .child(ui.label().id("title").grow(1).text(title))
                .child(
                    ui.toggle()
                        .id("wish")
                        .text("Wish list")
                        .checked(book.is_wished())
                        .on_change(move |_| book.wish()),
                ),
        )
        .child(
            ui.tabs()
                .id("pages")
                .grow(1)
                .child(ui.tab().text("The bird").key("bird").child(details))
                .child(ui.tab().text(times).key("diary").child(diary)),
        )
}

fn menus(book: Book) {
    let ui = book.ui;
    let role = |role| ui.menu_item().role(role);
    let file = ui
        .menu()
        .text("File")
        .child(
            ui.menu_item()
                .id("menu-add")
                .text("New Sighting…")
                .shortcut("Ctrl+N")
                .on_click(move || book.add_sighting()),
        )
        .child(
            ui.menu_item()
                .id("menu-export")
                .text("Export Sightings…")
                .shortcut("Ctrl+E")
                .on_click(move || book.export()),
        )
        .child(ui.separator())
        .child(role(MenuRole::Quit));
    let edit = ui
        .menu()
        .text("Edit")
        .children([MenuRole::Undo, MenuRole::Redo].map(role))
        .child(ui.separator())
        .children(
            [
                MenuRole::Cut,
                MenuRole::Copy,
                MenuRole::Paste,
                MenuRole::SelectAll,
            ]
            .map(role),
        );
    let bird = ui
        .menu()
        .text("Bird")
        .child(
            ui.menu_item()
                .id("menu-wish")
                .text("On My Wish List")
                .shortcut("Ctrl+D")
                .checked(book.is_wished())
                .on_click(move || book.wish()),
        )
        .child(
            ui.menu_item()
                .text("Copy Scientific Name")
                .shortcut("Ctrl+Shift+C")
                .on_click(move || book.copy_name()),
        );
    book.window.child(file).child(edit).child(bird);
}

impl Book {
    /// Fills the tables from what is chosen, searched and seen.
    fn refresh(self) {
        let sightings = self.sightings.all();
        let wishes = self.wishes.get();
        let is_on = |bird: &Bird, shelf: &str| match shelf {
            ALL => true,
            SEEN => sightings
                .iter()
                .any(|seen| seen.bird == bird.key && seen.date.starts_with(YEAR)),
            WISHES => wishes.contains(bird.key),
            family => bird.family == family,
        };
        let shelves = [ALL, SEEN, WISHES].into_iter().chain(data::families());
        self.shelves.set(shelves.map(|name| Shelf {
            name: name.into(),
            count: BIRDS.iter().filter(|bird| is_on(bird, name)).count(),
        }));

        let shelf = self
            .shelf
            .get()
            .first()
            .cloned()
            .unwrap_or_else(|| ALL.to_owned());
        let search = self.search.get().to_lowercase();
        let is_found = |bird: &Bird| {
            [bird.name, bird.scientific, bird.family]
                .iter()
                .any(|text| text.to_lowercase().contains(&search))
        };
        let mut entries: Vec<Entry> = BIRDS
            .iter()
            .filter(|bird| is_on(bird, &shelf) && is_found(bird))
            .map(|bird| {
                let seen = || sightings.iter().filter(|seen| seen.bird == bird.key);
                Entry {
                    key: bird.key,
                    name: bird.name,
                    scientific: bird.scientific,
                    times: seen().count(),
                    last: seen()
                        .map(|seen| seen.date.clone())
                        .max()
                        .unwrap_or_default(),
                }
            })
            .collect();
        let (by, order) = self.order.get();
        entries.sort_by(|a, b| {
            let ordering = match by {
                By::Name => Ordering::Equal,
                By::Scientific => a.scientific.cmp(b.scientific),
                By::Times => a.times.cmp(&b.times),
                By::Last => a.last.cmp(&b.last),
            };
            let ordering = ordering.then_with(|| a.name.cmp(b.name));
            if order == SortOrder::Descending {
                ordering.reverse()
            } else {
                ordering
            }
        });
        self.entries.set(entries);
        self.choose(self.chosen.get());
    }

    fn choose(self, keys: Vec<String>) {
        let mut diary = self.sightings.all();
        diary.retain(|sighting| keys.contains(&sighting.bird));
        diary.sort_by(|a, b| b.date.cmp(&a.date));
        self.diary.set(diary);
        self.chosen.set(keys);
    }

    fn chosen_bird(self) -> Option<&'static Bird> {
        self.chosen.get().first().and_then(|key| data::bird(key))
    }

    fn is_wished(self) -> Signal<bool> {
        self.wishes.combine(&self.chosen, |wishes, chosen| {
            chosen.first().is_some_and(|key| wishes.contains(key))
        })
    }

    fn wish(self) {
        let Some(bird) = self.chosen_bird() else {
            return;
        };
        self.wishes.update(|wishes| {
            if !wishes.remove(bird.key) {
                wishes.insert(bird.key.into());
            }
        });
        self.refresh();
    }

    fn copy_name(self) {
        if let Some(bird) = self.chosen_bird() {
            self.ui.copy_text(bird.scientific);
        }
    }

    fn add_sighting(self) {
        let bird = self.chosen_bird().unwrap_or(&BIRDS[0]);
        sighting::ask(self.ui, self.window, bird, move |mut sighting| {
            sighting.key = format!("s{}", self.sightings.all().len());
            let key = sighting.bird.clone();
            self.sightings.put(sighting);
            self.chosen.set(vec![key]);
            self.refresh();
        });
    }

    fn export(self) {
        self.ui
            .save_dialog()
            .id("export")
            .title("Export the sightings")
            .file_name("sightings.csv")
            .extensions(["csv"])
            .on_confirm(move |path| {
                if let Err(error) = std::fs::write(path, sighting::to_csv(&self.sightings.all())) {
                    self.ui
                        .message()
                        .title("The sightings were not exported")
                        .text(error.to_string())
                        .open(self.window);
                }
            })
            .open(self.window);
    }
}
