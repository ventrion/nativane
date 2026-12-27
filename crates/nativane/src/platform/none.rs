//! A target or a choice of features without a backend.

use nativane_core::Application;

use crate::RunError;

#[cfg(any(
    target_os = "linux",
    target_os = "macos",
    target_arch = "wasm32",
    windows
))]
compile_error!(
    "nativane has no backend: keep its default features, \
     or enable the feature `headless` for an application without a screen"
);
#[cfg(not(any(
    target_os = "linux",
    target_os = "macos",
    target_arch = "wasm32",
    windows
)))]
compile_error!(
    "nativane has no backend for this target yet: build for Linux (GTK4), \
     macOS (AppKit), Windows (Win32) or wasm32-unknown-unknown (web), or enable the feature `headless` for an \
     application without a screen"
);

/// Keeps the message above the only one.
pub(crate) fn run(
    _: &str,
    _: impl FnOnce(&Application) -> Result<(), RunError> + 'static,
) -> Result<(), RunError> {
    Ok(())
}
