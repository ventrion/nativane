//! The platform widgets of the skill for coding agents (`skills/nativane`), as
//! `cargo xtask gen` copies them into its reference for Rust. GTK runs on the
//! main thread only, so this is a program of its own. Those for the browser and
//! for Windows are not run by `scripts/check.sh`, only compiled, and that for macOS
//! only on a Mac.

#[cfg(all(target_os = "linux", feature = "gtk"))]
fn main() -> Result<(), nativane::RunError> {
    use nativane::{App, Child, Ui};

    fn volume(ui: Ui) -> impl Child {
        // snippet: NativeHost
        use nativane::gtk::HostContent;
        // The GTK of this module, so that both sides have the same version.
        use nativane::gtk::gtk4::prelude::*;
        use nativane::gtk::gtk4::{Orientation, Scale};

        let volume = ui.state(50.0);
        let scale = Scale::with_range(Orientation::Horizontal, 0.0, 100.0, 1.0);
        // What happens in the widget comes into the interface through a state.
        scale.connect_value_changed(move |scale| volume.set(scale.value()));
        // A widget asks for little space, so say what it gets.
        let host = ui
            .native_host()
            .id("volume")
            .accessible_label("Volume")
            .width(200)
            .content(&scale)
            // And the state into the widget.
            .follow(volume, move |volume| scale.set_value(*volume));
        // end: NativeHost
        let label = ui
            .label()
            .text(volume.map(|volume| format!("{volume:.0} %")));
        ui.column().child(host).child(label)
    }

    App::new("dev.nativane.Widget")
        .on_error(|error| panic!("{error}"))
        .run(|ui| {
            ui.window().child(volume(ui));
            ui.quit();
        })
}

#[cfg(all(target_arch = "wasm32", feature = "web"))]
fn main() -> Result<(), nativane::RunError> {
    use nativane::{App, NativeHost, Ui};

    fn progress(ui: Ui) -> Option<NativeHost> {
        // snippet: web
        use nativane::web::HostContent;
        use nativane::web::web_sys;

        let document = web_sys::window()?.document()?;
        let progress = document.create_element("progress").ok()?;
        progress.set_attribute("value", "0.3").ok()?;
        let host = ui
            .native_host()
            .accessible_label("Progress")
            .content(&progress);
        // end: web
        Some(host)
    }

    App::new("dev.nativane.Widget").run(|ui| {
        let window = ui.window();
        if let Some(host) = progress(ui) {
            window.child(host);
        }
    })
}

#[cfg(all(windows, feature = "win32"))]
fn main() -> Result<(), nativane::RunError> {
    use nativane::{App, NativeHost, Ui};

    fn calendar(ui: Ui) -> Result<NativeHost, Box<dyn std::error::Error + Send + Sync>> {
        // snippet: win32
        use nativane::win32::windows::Win32::UI::WindowsAndMessaging::WS_TABSTOP;
        use nativane::win32::{HostContent, control};

        // The class of the control, its text, its styles, and its natural size.
        let calendar = control("SysMonthCal32", "", WS_TABSTOP, 230.0, 165.0)?;
        let host = ui
            .native_host()
            .accessible_label("Calendar")
            .content(calendar);
        // end: win32
        Ok(host)
    }

    App::new("dev.nativane.Widget")
        .on_error(|error| panic!("{error}"))
        .run(|ui| {
            ui.window().child(calendar(ui)?);
            ui.quit();
            Ok(())
        })
}

#[cfg(all(target_os = "macos", feature = "appkit"))]
fn main() -> Result<(), nativane::RunError> {
    use nativane::{App, NativeHost, Ui};

    fn date(ui: Ui) -> Result<NativeHost, Box<dyn std::error::Error + Send + Sync>> {
        // snippet: appkit
        use nativane::appkit::HostContent;
        use nativane::appkit::objc2::MainThreadMarker;
        use nativane::appkit::objc2_app_kit::NSDatePicker;

        // The interface is built on the main thread, the only one with views.
        let main = MainThreadMarker::new().ok_or("not on the main thread")?;
        let picker = NSDatePicker::new(main);
        let host = ui.native_host().accessible_label("Date").content(&picker);
        // end: appkit
        Ok(host)
    }

    App::new("dev.nativane.Widget")
        .on_error(|error| panic!("{error}"))
        .run(|ui| {
            ui.window().child(date(ui)?);
            ui.quit();
            Ok(())
        })
}

/// There is no platform with widgets in this build.
#[cfg(not(any(
    all(target_os = "linux", feature = "gtk"),
    all(target_arch = "wasm32", feature = "web"),
    all(windows, feature = "win32"),
    all(target_os = "macos", feature = "appkit")
)))]
fn main() {}
