//! A page of an application that exists already: the window, its header bar and the list
//! are GTK's own, and the page "Appearance" comes from Nativane.

use nativane::gtk::EmbeddedWindow;
use nativane::gtk::gtk4::prelude::*;
use nativane::gtk::gtk4::{
    self, HeaderBar, Label, Orientation, Separator, Stack, StackSidebar, glib,
};
use nativane::{Align, App, RunError, Running, Ui, Window};

pub fn main() -> glib::ExitCode {
    let program = gtk4::Application::builder()
        .application_id("dev.nativane.Embedded")
        .flags(gtk4::gio::ApplicationFlags::NON_UNIQUE)
        .build();
    program.connect_activate(|program| {
        let pages = Stack::new();
        pages.set_hexpand(true);
        let about = Label::new(Some("A page of GTK"));
        pages.add_titled(&about, Some("general"), "General");
        let sidebar = StackSidebar::new();
        sidebar.set_stack(&pages);

        let row = gtk4::Box::new(Orientation::Horizontal, 0);
        row.append(&sidebar);
        row.append(&Separator::new(Orientation::Vertical));
        row.append(&pages);
        let window = gtk4::ApplicationWindow::builder()
            .application(program)
            .title("Preferences")
            .default_width(560)
            .default_height(320)
            .child(&row)
            .build();
        window.set_titlebar(Some(&HeaderBar::new()));

        match add_appearance(&pages) {
            // The page ends with the window.
            Ok(_running) => pages.set_visible_child_name("appearance"),
            Err(error) => eprintln!("{error}"),
        }
        window.present();
    });
    program.run()
}

// snippet: embedded
/// Adds the page that Nativane shows.
fn add_appearance(pages: &Stack) -> Result<Running, RunError> {
    App::new("dev.nativane.Embedded").start(|ui| {
        let page = appearance(ui);
        pages.add_titled(&page.widget(), Some("appearance"), "Appearance");
    })
}
// end: embedded

fn appearance(ui: Ui) -> Window {
    let name = ui.state(String::from("Default"));
    let saved = ui.state(String::from("Not saved yet"));
    let window = ui.window().id("main").title("Appearance");
    window.child(
        ui.column()
            .padding(16)
            .gap(12)
            .align(Align::Stretch)
            .child(ui.label().text("Name of the profile"))
            .child(
                ui.text_input()
                    .id("name")
                    .accessible_label("Name of the profile")
                    .value(name)
                    .on_change(move |text| name.set(text)),
            )
            .child(ui.checkbox().id("compact").text("Compact lists"))
            .child(
                ui.row()
                    .gap(8)
                    .align(Align::Center)
                    .child(
                        ui.button()
                            .id("save")
                            .text("Save")
                            .primary(true)
                            .on_click(move || saved.set(format!("Saved as {}", name.get()))),
                    )
                    .child(ui.label().id("saved").text(saved)),
            ),
    )
}
