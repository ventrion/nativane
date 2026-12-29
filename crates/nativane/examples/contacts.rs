//! An address book: a table of people and pages about the chosen one. It asks
//! before changes are lost, and reads and writes files of its own. A browser
//! has no menus, so buttons do the same, and it tells no paths, so no files.

use nativane::{
    Align, AlignSelf, App, Child, MenuRole, Records, RunError, Signal, SortOrder, State,
    TableColumn, TextInput, Ui, Window,
};

/// An application cannot ask Nativane whether the user can choose files.
const HAS_FILES: bool = !cfg!(target_arch = "wasm32");

/// Drawn by `portraits/make.py`.
const PORTRAITS: [&[u8]; 3] = [
    include_bytes!("portraits/blue.png"),
    include_bytes!("portraits/green.png"),
    include_bytes!("portraits/plum.png"),
];

#[derive(Clone, Default, PartialEq)]
struct Person {
    key: String,
    name: String,
    city: String,
    country: String,
    reach_by: String,
    is_favorite: bool,
    notes: String,
    /// Which of the portraits.
    portrait: usize,
    phones: Vec<Phone>,
}

#[derive(Clone, PartialEq)]
struct Phone {
    key: String,
    number: String,
}

/// What to go on with once nothing can be lost.
#[derive(Clone, Copy)]
enum Then {
    Stay,
    Close,
    Open,
}

/// What the application knows, `Copy` for the handlers.
#[derive(Clone, Copy)]
struct Book {
    ui: Ui,
    window: Window,
    people: Records<Person>,
    /// The numbers of the chosen person, for the List.
    phones: Records<Phone>,
    /// The key of the chosen person, if any.
    chosen: State<Vec<String>>,
    file: State<String>,
    is_changed: State<bool>,
    keys: State<u32>,
}

fn main() -> Result<(), RunError> {
    App::new("dev.nativane.Contacts").run(build)
}

fn build(ui: Ui) {
    let book = Book {
        ui,
        window: ui.window().id("main").width(720).height(420),
        people: ui.records(Vec::new(), |person: &Person| person.key.clone()),
        phones: ui.records(Vec::new(), |phone: &Phone| phone.key.clone()),
        chosen: ui.state(Vec::new()),
        file: ui.state(String::new()),
        is_changed: ui.state(false),
        keys: ui.state(0),
    };
    for (name, city, country) in [
        ("Ada Lovelace", "London", "United Kingdom"),
        ("Grace Hopper", "New York", "United States"),
        ("Konrad Zuse", "Berlin", "Germany"),
    ] {
        book.people.put(book.person(name, city, country));
    }

    // There is no signal of one record, so this copies all at each change.
    let all = book.people.map(<[Person]>::to_vec);
    let person = all.combine(&book.chosen, |all, chosen| {
        let found = all
            .iter()
            .find(|person| chosen.first() == Some(&person.key));
        found.cloned().unwrap_or_default()
    });
    let is_chosen = person.map(|person| !person.key.is_empty());

    let page = ui.state(String::from("Details"));
    let name = ui.text_input().id("name").accessible_label("Name");
    let table = people_table(book, name);

    let add = move || {
        let person = book.person("", "", "");
        let key = person.key.clone();
        book.people.put(person);
        book.choose(vec![key.clone()]);
        book.is_changed.set(true);
        table.scroll_to(&key);
        page.set("Details".into());
        name.focus();
    };
    let delete = move || {
        for key in book.chosen.get() {
            book.people.remove(&key);
            book.is_changed.set(true);
        }
        book.choose(Vec::new());
    };
    let address = person.map(|person| [&*person.name, &person.city, &person.country].join("\n"));
    let copy = move || book.ui.copy_text(address.get());
    let open = move || book.leave(Then::Open);
    let save = move || book.save(Then::Stay);

    let item = ui.menu_item().id("context-delete").text("Delete");
    item.on_click(delete);
    table.context_menu(ui.menu().child(item));
    let title = book.file.combine(&book.is_changed, |file, is_changed| {
        let name = file
            .rsplit(['/', '\\'])
            .next()
            .filter(|name| !name.is_empty());
        let mark = if *is_changed { " (changed)" } else { "" };
        format!("{}{mark}", name.unwrap_or("Address book"))
    });

    let item = |id, text, keys| ui.menu_item().id(id).text(text).shortcut(keys);
    let file_menu = ui
        .menu()
        .text("File")
        .child(item("menu-new", "New Person", "Ctrl+N").on_click(add))
        .child(item("menu-open", "Open…", "Ctrl+O").on_click(open))
        .child(item("menu-save", "Save", "Ctrl+S").on_click(save))
        .child(ui.separator())
        .child(ui.menu_item().role(MenuRole::Quit));
    let roles = [MenuRole::Cut, MenuRole::Copy, MenuRole::Paste];
    let edit_menu = ui
        .menu()
        .text("Edit")
        .children(roles.map(|role| ui.menu_item().role(role)))
        .child(ui.separator())
        .child(
            item("menu-delete", "Delete Person", "Delete")
                .enabled(&is_chosen)
                .on_click(delete),
        );

    let pages = ui
        .tabs()
        .id("pages")
        .grow(1)
        .enabled(&is_chosen)
        .value(page)
        .on_change(move |shown| page.set(shown))
        .child(ui.tab().text("Details").child(details(book, &person, name)))
        .child(ui.tab().text("Phones").child(phone_numbers(book)))
        .child(ui.tab().text("Notes").child(notes(book, &person)));

    let button = |id, text| ui.button().id(id).text(text);
    let count = book.people.map(|all| format!("{} people", all.len()));
    let buttons = ui
        .row()
        .gap(8)
        .align(Align::Center)
        .child(button("add", "New").on_click(add))
        .child(
            button("delete", "Delete")
                .enabled(&is_chosen)
                .on_click(delete),
        )
        .child(
            button("copy", "Copy address")
                .enabled(&is_chosen)
                .on_click(copy),
        )
        .child(ui.label().id("count").grow(1).text(&count))
        .child(button("open", "Open…").visible(HAS_FILES).on_click(open))
        .child(button("save", "Save").visible(HAS_FILES).on_click(save));

    book.window
        .title(title)
        // "Quit" in the menu asks this too.
        .on_close_requested(move || book.leave(Then::Close))
        .child(file_menu)
        .child(edit_menu)
        .child(
            ui.column()
                .padding(12)
                .gap(12)
                .align(Align::Stretch)
                .child(
                    ui.row()
                        .gap(12)
                        .grow(1)
                        .align(Align::Stretch)
                        .child(table)
                        .child(pages),
                )
                .child(buttons),
        );
}

fn people_table(book: Book, name: TextInput) -> nativane::Table {
    let ui = book.ui;
    let by_name = ui.table_column().id("by-name").text("Name").grow(1);
    let by_city = ui.table_column().id("by-city").text("City").width(100);
    // The application sorts, and says where the arrow is.
    let sort = move |column: TableColumn, other: TableColumn, by: fn(&Person) -> &str| {
        column.on_click(move || {
            book.people
                .sort_by(|a, b| by(a).to_lowercase().cmp(&by(b).to_lowercase()));
            column.sort(SortOrder::Ascending);
            other.sort(SortOrder::None);
        });
    };
    sort(by_name, by_city, |person| &person.name);
    sort(by_city, by_name, |person| &person.city);

    ui.table()
        .id("people")
        .accessible_label("People")
        .width(300)
        .child(by_name)
        .child(by_city)
        .records(book.people, |person| {
            let mark = if person.is_favorite { "★ " } else { "" };
            [format!("{mark}{}", person.name), person.city.clone()]
        })
        .selection(book.chosen)
        .on_change(move |keys| book.choose(keys))
        // Enter, or a double click.
        .on_submit(move || {
            name.focus();
        })
}

/// The first page: a form in two columns.
fn details(book: Book, person: &Signal<Person>, name: TextInput) -> impl Child {
    let ui = book.ui;
    name.grow(1)
        .value(person.map(|person| person.name.clone()))
        .on_change(move |text| book.edit(|person| person.name = text));
    let city = ui
        .text_input()
        .id("city")
        .accessible_label("City")
        .value(person.map(|person| person.city.clone()))
        .on_change(move |text| book.edit(|person| person.city = text));
    let country = ui
        .select()
        .id("country")
        .accessible_label("Country")
        .options(["Germany", "United Kingdom", "United States"])
        .value(person.map(|person| person.country.clone()))
        .on_change(move |chosen| book.edit(|person| person.country = chosen));
    let reach_by = ui
        .radio_group()
        .id("reach-by")
        .accessible_label("Reach by")
        .options(["Email", "Phone", "Post"])
        .value(person.map(|person| person.reach_by.clone()))
        .on_change(move |chosen| book.edit(|person| person.reach_by = chosen));
    let favorite = ui
        .toggle()
        .id("favorite")
        .text("Favorite")
        .checked(person.map(|person| person.is_favorite))
        .on_change(move |is_on| book.edit(|person| person.is_favorite = is_on));
    let picture = ui
        .image()
        .id("picture")
        .accessible_label(person.map(|person| format!("Picture of {}", person.name)))
        .data(person.map(|person| PORTRAITS[person.portrait % PORTRAITS.len()]))
        .width(48);
    let label = |text| ui.label().text(text);
    ui.grid()
        .columns(2)
        .padding(12)
        .gap(8)
        .align(Align::Center)
        .child(label("Name"))
        .child(name)
        .child(label("City"))
        .child(city.grow(1))
        .child(label("Country"))
        .child(country)
        .child(label("Reach by"))
        .child(reach_by)
        .child(picture)
        .child(favorite)
}

/// The second page: a row for each number.
fn phone_numbers(book: Book) -> impl Child {
    let ui = book.ui;
    let list = ui.list().id("phones").accessible_label("Phone numbers");
    list.grow(1).records(book.phones, move |phone| {
        let key = phone.get().key;
        let removed = key.clone();
        let number = ui
            .text_input()
            .id(format!("number-{key}"))
            .accessible_label("Phone number")
            .grow(1)
            .value(phone.map(|phone| phone.number.clone()))
            .on_change(move |text| {
                book.edit(|person| {
                    if let Some(phone) = person.phones.iter_mut().find(|p| p.key == key) {
                        phone.number = text;
                    }
                });
            });
        let remove = ui
            .button()
            .id(format!("remove-{removed}"))
            .text("Remove")
            .on_click(move || book.edit(|person| person.phones.retain(|p| p.key != removed)));
        ui.row().gap(8).child(number).child(remove)
    });
    let add = ui
        .button()
        .id("add-number")
        .text("Add a number")
        .align_self(AlignSelf::Start)
        .on_click(move || {
            let (key, number) = (book.new_key(), String::new());
            list.scroll_to(&key);
            book.edit(|person| person.phones.push(Phone { key, number }));
        });
    ui.column()
        .padding(12)
        .gap(8)
        .align(Align::Stretch)
        .child(list)
        .child(add)
}

/// The third page.
fn notes(book: Book, person: &Signal<Person>) -> impl Child {
    let ui = book.ui;
    let notes = ui
        .text_area()
        .id("notes")
        .accessible_label("Notes")
        .grow(1)
        .value(person.map(|person| person.notes.clone()))
        .on_change(move |text| book.edit(|person| person.notes = text));
    let page = ui.column().padding(12).align(Align::Stretch);
    page.child(notes)
}

impl Book {
    fn new_key(self) -> String {
        self.keys.update(|keys| *keys += 1);
        self.keys.get().to_string()
    }

    fn person(self, name: &str, city: &str, country: &str) -> Person {
        let key = self.new_key();
        Person {
            portrait: key.parse().unwrap_or_default(),
            key,
            name: name.into(),
            city: city.into(),
            country: country.into(),
            reach_by: "Email".into(),
            ..Person::default()
        }
    }

    fn choose(self, keys: Vec<String>) {
        self.chosen.set(keys);
        self.show_phones();
    }

    /// The records of the List follow nothing by themselves.
    fn show_phones(self) {
        let chosen = self.chosen.get();
        let person = chosen.first().and_then(|key| self.people.get(key));
        self.phones
            .set(person.map(|person| person.phones).unwrap_or_default());
    }

    /// Changes the chosen person.
    fn edit(self, change: impl FnOnce(&mut Person)) {
        let chosen = self.chosen.get();
        if chosen
            .first()
            .is_some_and(|key| self.people.update(key, change))
        {
            self.is_changed.set(true);
            self.show_phones();
        }
    }

    /// Asks what to do with changes, if there are any, and goes on.
    fn leave(self, then: Then) {
        if !self.is_changed.get() {
            return self.go_on(then);
        }
        self.ui
            .message()
            .id("unsaved")
            .title("Save the changes?")
            .text("They are lost otherwise.")
            .confirm("Save")
            .on_confirm(move || self.save(then))
            .reject("Don't save")
            .on_reject(move || self.go_on(then))
            .cancel("Cancel")
            .open(self.window);
    }

    fn go_on(self, then: Then) {
        match then {
            Then::Stay => {}
            Then::Close => {
                self.window.close();
            }
            // Where there are no files, this cancels at once.
            Then::Open => {
                self.ui
                    .open_dialog()
                    .id("open-dialog")
                    .extensions(["book"])
                    .on_confirm(move |paths| paths.iter().for_each(|path| self.read(path)))
                    .open(self.window);
            }
        }
    }

    fn save(self, then: Then) {
        let file = self.file.get();
        if file.is_empty() {
            self.ui
                .save_dialog()
                .id("save-dialog")
                .file_name("contacts.book")
                .extensions(["book"])
                .on_confirm(move |path| self.write(path, then))
                .open(self.window);
        } else {
            self.write(file, then);
        }
    }

    fn write(self, path: String, then: Then) {
        // Records cannot be read all at once: a signal of them, made for one look.
        match std::fs::write(&path, self.people.map(to_text).get()) {
            Ok(()) => {
                self.file.set(path);
                self.is_changed.set(false);
                self.go_on(then);
            }
            Err(error) => self.tell("Cannot save", &error.to_string()),
        }
    }

    fn read(self, path: &str) {
        match std::fs::read_to_string(path) {
            Ok(text) => {
                self.choose(Vec::new());
                self.people.set(from_text(self, &text));
                self.file.set(path.into());
                self.is_changed.set(false);
            }
            Err(error) => self.tell("Cannot open the file", &error.to_string()),
        }
    }

    fn tell(self, title: &str, text: &str) {
        let message = self.ui.message().id("error").title(title).text(text);
        message.open(self.window);
    }
}

/// The file has the control characters that are made for it, which nobody
/// types: one between two people, and one between two values of a person.
const PEOPLE: char = '\u{1e}';
const VALUES: char = '\u{1f}';

fn to_text(people: &[Person]) -> String {
    let person = |person: &Person| {
        let favorite = if person.is_favorite { "yes" } else { "" };
        let portrait = person.portrait.to_string();
        let mut values = vec![
            person.name.as_str(),
            &person.city,
            &person.country,
            &person.reach_by,
            favorite,
            &person.notes,
            &portrait,
        ];
        values.extend(person.phones.iter().map(|phone| phone.number.as_str()));
        values.join(&VALUES.to_string())
    };
    let people: Vec<String> = people.iter().map(person).collect();
    people.join(&PEOPLE.to_string())
}

fn from_text(book: Book, text: &str) -> Vec<Person> {
    let records = text.split(PEOPLE).filter(|record| !record.is_empty());
    let person = |record: &str| {
        let mut values = record.split(VALUES).map(String::from);
        let mut next = || values.next().unwrap_or_default();
        let mut person = book.person(&next(), &next(), &next());
        person.reach_by = next();
        person.is_favorite = next() == "yes";
        person.notes = next();
        person.portrait = next().parse().unwrap_or_default();
        person.phones = values
            .map(|number| Phone {
                key: book.new_key(),
                number,
            })
            .collect();
        person
    };
    records.map(person).collect()
}
