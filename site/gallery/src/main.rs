//! `nativane-gallery` shows the interface of one picture, if the environment (on
//! the web the page) names it, and else takes the pictures of a platform:
//!
//! ```text
//! nativane-gallery take <gtk|win32|appkit> <directory>   the pictures of this platform
//! nativane-gallery showcase <gtk|win32|appkit> <directory>   those of site/showcase
//! nativane-gallery catalogue                             the list, for web.cjs
//! nativane-gallery merge <directory>                     one gallery.json of all platforms
//! nativane-gallery update <new directory> <directory>    puts new pictures among the others
//! ```

#[cfg(not(target_arch = "wasm32"))]
mod take;

#[cfg(not(target_arch = "wasm32"))]
fn main() -> std::process::ExitCode {
    if let Ok(scene) = std::env::var("NATIVANE_GALLERY") {
        return show(scene);
    }
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    match take::run(&arguments) {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            std::process::ExitCode::FAILURE
        }
    }
}

#[cfg(target_arch = "wasm32")]
fn main() {
    let scene = js_sys::Reflect::get(&js_sys::global(), &"NATIVANE_GALLERY".into());
    if let Some(scene) = scene.ok().and_then(|scene| scene.as_string()) {
        show(scene);
    }
}

fn show(scene: String) -> std::process::ExitCode {
    let app = nativane::App::new("dev.nativane.Gallery");
    match app.run(move |ui| nativane_gallery::build(ui, &scene)) {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            std::process::ExitCode::FAILURE
        }
    }
}
