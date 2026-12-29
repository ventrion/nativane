//! An Image shows the picture of a file. Its size follows from the file, before and
//! after another one replaces it, and a file that is no picture is an issue.

use nativane::untyped::PropertyId;
use nativane::{AlignSelf, Bytes, ImageFit, Ui};
use nativane_inspect::protocol::{ActionKind, Refusal};

use crate::{Driver, Log, Scenario};

/// 40 by 20 pixels: red, green, blue and nothing, one in each quarter.
const PNG: &[u8] = include_bytes!("../../pictures/quarters.png");
/// 60 by 3 pixels, so low even where it gets wide.
pub const BAR: &[u8] = include_bytes!("../../pictures/bar.png");
/// 32 by 16 pixels: red, green, blue and white.
const JPEG: &[u8] = include_bytes!("../../pictures/quarters.jpg");

/// The same with 16 bits a channel.
const DEEP: &[u8] = include_bytes!("../../pictures/deep.png");
/// The JPEG in the colours of a printer.
const CMYK: &[u8] = include_bytes!("../../pictures/cmyk.jpg");
/// The JPEG on its side, with damaged EXIF data and fill bytes before its markers.
const EDITED: &[u8] = include_bytes!("../../pictures/edited.jpg");

pub const IMAGE: Scenario = Scenario {
    name: "image",
    needs: &[],
    build,
    check,
};

fn build(ui: Ui) {
    let log = Log::new(ui);
    let file = ui.state(Bytes::from(PNG));
    let fit = ui.state(ImageFit::Contain);
    let button = |id: &'static str, bytes: &'static [u8]| {
        ui.button().id(id).text(id).on_click(move || {
            log.event(id, "click");
            file.set(Bytes::from(bytes));
        })
    };
    ui.window().id("main").width(400).child(
        ui.column()
            .child(
                ui.image()
                    .id("natural")
                    .accessible_label("Quarters")
                    .data(file),
            )
            .child(ui.image().id("wide").data(file).width(80).fit(fit))
            .child(
                ui.image()
                    .id("high")
                    .data(file)
                    .height(50)
                    .fit(ImageFit::Fill),
            )
            .child(ui.image().id("both").data(file).width(30).height(30))
            .child(ui.image().id("limited").data(file).max_width(20))
            .child(
                ui.column().width(120).child(
                    ui.image()
                        .id("across")
                        .data(PNG)
                        .align_self(AlignSelf::Stretch),
                ),
            )
            .child(
                // They share the width, and are as high as that makes them.
                ui.row()
                    .id("row")
                    .width(300)
                    .child(ui.image().id("one").data(PNG).width(0).grow(1))
                    .child(ui.image().id("two").data(PNG).width(0).grow(2)),
            )
            .child(ui.image().id("none"))
            .child(
                // Unusual, and shown on every platform.
                ui.row()
                    .child(ui.image().id("deep").data(DEEP))
                    .child(ui.image().id("cmyk").data(CMYK))
                    .child(ui.image().id("edited").data(EDITED)),
            )
            .child(
                ui.row()
                    .child(button("jpeg", JPEG))
                    .child(button("junk", b"no picture"))
                    .child(button("nothing", b""))
                    .child(button("png", PNG))
                    .child(ui.button().id("cover").text("cover").on_click(move || {
                        log.event("cover", "click");
                        fit.set(ImageFit::Cover);
                    })),
            )
            .child(log.label()),
    );
}

fn expect_size(ui: &mut Driver, id: &'static str, width: f64, height: f64) {
    ui.expect_layout(|at| {
        at.equal(&format!("width of {id}"), at.width(id), width);
        at.equal(&format!("height of {id}"), at.height(id), height);
    });
}

fn expect_sizes(ui: &mut Driver, width: f64, height: f64) {
    let ratio = height / width;
    expect_size(ui, "natural", width, height);
    expect_size(ui, "wide", 80.0, 80.0 * ratio);
    expect_size(ui, "high", width, 50.0);
    expect_size(ui, "both", 30.0, 30.0);
    expect_size(ui, "limited", 20.0, 20.0 * ratio);
}

fn check(ui: &mut Driver) {
    expect_sizes(ui, 40.0, 20.0);
    expect_size(ui, "one", 100.0, 50.0);
    expect_size(ui, "two", 200.0, 100.0);
    expect_size(ui, "none", 0.0, 0.0);
    expect_size(ui, "across", 120.0, 60.0);
    expect_size(ui, "deep", 40.0, 20.0);
    expect_size(ui, "cmyk", 32.0, 16.0);
    expect_size(ui, "edited", 16.0, 32.0);
    ui.expect("high", PropertyId::Fit, ImageFit::Fill);
    // One without a file or a name is no issue.
    ui.expect_issues(&[]);
    ui.expect_refused("natural", ActionKind::Focus, Refusal::Unsupported);

    ui.click("jpeg", &["jpeg.click"]);
    ui.expect("natural", PropertyId::Data, Bytes::from(JPEG));
    expect_sizes(ui, 32.0, 16.0);
    ui.click("cover", &["cover.click"]);
    ui.expect("wide", PropertyId::Fit, ImageFit::Cover);
    expect_size(ui, "wide", 80.0, 40.0);
    ui.expect_issues(&[]);

    // It takes the size that the application gives it, and else none.
    ui.click("junk", &["junk.click"]);
    expect_size(ui, "natural", 0.0, 0.0);
    expect_size(ui, "wide", 80.0, 0.0);
    expect_size(ui, "high", 0.0, 50.0);
    expect_size(ui, "both", 30.0, 30.0);
    let broken =
        ["natural", "wide", "high", "both", "limited"].map(|id| format!("{id}: broken_image"));
    ui.expect_issues(&broken.each_ref().map(String::as_str));

    ui.click("nothing", &["nothing.click"]);
    expect_size(ui, "natural", 0.0, 0.0);
    ui.expect_issues(&[]);
    ui.click("png", &["png.click"]);
    expect_sizes(ui, 40.0, 20.0);
    ui.expect_issues(&[]);
}
