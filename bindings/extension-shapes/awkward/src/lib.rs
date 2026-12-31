//! The awkward description of an extension in `extension.toml`: what is generated from it for
//! Rust has to compile.

mod generated;
pub use generated::*;

#[allow(missing_docs)]
pub mod platform;

/// What uses the functions that an application does not see.
#[cfg(feature = "nativane")]
#[allow(missing_docs)]
pub mod by_hand {
    use super::*;

    #[track_caller]
    pub fn inner_picture(ui: nativane::Ui) -> InnerPicture {
        let picture = generated::inner_picture(ui);
        let mut drawing = InnerPictureDrawing::default();
        let (width, is_cut_off) = picture.size_of_text("a");
        drawing
            .numbers(
                &[[width, 1.0]],
                "a",
                Platform::Flag,
                is_cut_off,
                [0.0; 4],
                [0.0; 2],
                [0.0; 2],
            )
            .text("b")
            .nothing_at_all();
        let again = drawing.clone();
        let asked = picture.draw(&drawing).ask_for_more();
        asked.on_drawing_wanted(move || {
            asked.draw(&again);
        })
    }

    #[track_caller]
    pub fn fill(seen: HalfSeen) {
        let mut drawing = HalfSeenDrawing::default();
        drawing.text(if seen.size_of_text("a").1 { "a" } else { "b" });
        seen.draw(&drawing);
    }
}
