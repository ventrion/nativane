//! A form without a screen, to try the inspection with. Start it with
//! `NATIVANE_INSPECT=1`; it ends when its window is closed. It prints the path of
//! its socket, or `off`.

use std::error::Error;

use nativane_core::{EventKind, Insets, Length, PropertyId, WidgetKind};

fn main() -> Result<(), Box<dyn Error>> {
    let (app, headless) = nativane_headless::application()?;
    let add = |kind, id: &str| -> Result<_, nativane_core::UsageError> {
        let node = app.create(kind)?;
        app.set(node, PropertyId::Id, id)?;
        Ok(node)
    };
    let window = add(WidgetKind::Window, "main")?;
    app.set(window, PropertyId::Title, "Sign up")?;
    let form = add(WidgetKind::Column, "")?;
    app.set(form, PropertyId::Padding, Insets::uniform(8.0)?)?;
    app.set(form, PropertyId::Gap, 8.0)?;
    app.append(window, form)?;
    let name = add(WidgetKind::TextInput, "name")?;
    app.set(name, PropertyId::Placeholder, "Your name")?;
    let terms = add(WidgetKind::Checkbox, "terms")?;
    app.set(terms, PropertyId::Text, "I accept the terms")?;
    let submit = add(WidgetKind::Button, "submit")?;
    app.set(submit, PropertyId::Text, "Submit application")?;
    app.set(submit, PropertyId::Width, Length::px(120.0)?)?;
    app.set(submit, PropertyId::Enabled, false)?;
    let status = add(WidgetKind::Label, "status")?;
    for node in [name, terms, submit, status] {
        app.append(form, node)?;
    }

    let ui = app.clone();
    app.set_handler(terms, EventKind::Change, move |event| {
        let accepted = event.value.clone().unwrap_or(false.into());
        report(ui.set(submit, PropertyId::Enabled, accepted));
    })?;
    let ui = app.clone();
    app.set_handler(submit, EventKind::Click, move |_| {
        let name = ui.property(name, PropertyId::Value);
        report(name.and_then(|name| ui.set(status, PropertyId::Text, name)));
    })?;

    // There is no transport for other systems yet.
    #[cfg(unix)]
    let server = nativane_inspect::start(&app)?;
    #[cfg(unix)]
    let path = server.as_ref().map(|server| server.path());
    #[cfg(not(unix))]
    let path: Option<std::path::PathBuf> = None;
    match path {
        Some(path) => println!("{}", path.display()),
        None => println!("off"),
    }
    headless.run_until_finished()?;
    Ok(())
}

fn report(result: Result<(), nativane_core::UsageError>) {
    if let Err(error) = result {
        eprintln!("{error}");
    }
}
