//! The application under test. It shows the scenario that it is told, with the
//! backend of the target: by its only argument, or in a browser by the address
//! of the page, `?scenario=<name>`. Without a screen a second argument breaks
//! the backend, see `tests/conformance.rs`.

use nativane::App;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    // A browser tells nobody why a program has panicked.
    #[cfg(target_arch = "wasm32")]
    std::panic::set_hook(Box::new(|info| {
        web_sys::console::error_1(&info.to_string().into());
    }));
    let name = name().ok_or("the application needs the name of a scenario")?;
    let scenario = nativane_conformance::scenario(&name);
    let scenario = scenario.ok_or_else(|| format!("there is no scenario {name:?}"))?;
    #[cfg(feature = "headless")]
    if let Some(broken) = std::env::args().nth(2) {
        nativane_headless::fault::break_next(fault(&broken)?);
    }
    App::new("dev.nativane.Conformance").run(scenario.build)?;
    Ok(())
}

/// `Label.text` for a backend that ignores this property of this kind, and
/// `none` for one that differs from it in nothing else.
#[cfg(feature = "headless")]
fn fault(name: &str) -> Result<nativane_headless::fault::Fault, String> {
    use nativane::untyped::WidgetKind;

    let mut pairs = WidgetKind::ALL
        .iter()
        .flat_map(|kind| kind.properties().iter().map(move |p| (*kind, *p)));
    let pair = pairs.find(|(kind, p)| name == format!("{}.{}", kind.name(), p.name()));
    match pair {
        None if name != "none" => Err(format!("there is no property {name:?}")),
        pair => Ok(pair),
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn name() -> Option<String> {
    std::env::args().nth(1)
}

#[cfg(target_arch = "wasm32")]
fn name() -> Option<String> {
    let address = web_sys::window()?.location().search().ok()?;
    let parameters = web_sys::UrlSearchParams::new_with_str(&address).ok()?;
    parameters.get("scenario")
}
