//! GTK4 on an X server of its own, without a window manager. Everything comes
//! from the screen: the backend's own picture has one pixel for a point, and
//! with `GDK_SCALE=2` the screen has two.

use std::process::Command;
use std::time::{Duration, Instant};

use x11rb::connection::Connection;
use x11rb::protocol::xproto::{
    AtomEnum, BUTTON_PRESS_EVENT, BUTTON_RELEASE_EVENT, ChangeWindowAttributesAux,
    ConfigureWindowAux, ConnectionExt, CreateGCAux, ImageFormat, InputFocus, KEY_PRESS_EVENT,
    KEY_RELEASE_EVENT, MOTION_NOTIFY_EVENT, MapState, Pixmap, PropMode, Rectangle, Window,
};
use x11rb::protocol::xtest::ConnectionExt as _;
use x11rb::rust_connection::RustConnection;
use x11rb::wrapper::ConnectionExt as _;

use super::image::{Picture, Rect};
use super::{Key, Platform, Result};

pub struct Gtk {
    server: RustConnection,
    root: Window,
    size: (u16, u16),
    /// Of the root window, black and white, one pixel each.
    backgrounds: [Pixmap; 2],
}

impl Gtk {
    pub fn new() -> Result<Gtk> {
        let (server, number) = x11rb::connect(None)?;
        let screen = &server.setup().roots[number];
        let (root, size) = (
            screen.root,
            (screen.width_in_pixels, screen.height_in_pixels),
        );
        let (depth, pixels) = (screen.root_depth, [screen.black_pixel, screen.white_pixel]);
        let mut backgrounds = [0; 2];
        for (background, pixel) in backgrounds.iter_mut().zip(pixels) {
            *background = server.generate_id()?;
            server.create_pixmap(depth, *background, root, 1, 1)?;
            let colour = server.generate_id()?;
            server.create_gc(colour, root, &CreateGCAux::new().foreground(pixel))?;
            let all = Rectangle {
                x: 0,
                y: 0,
                width: 1,
                height: 1,
            };
            server.poly_fill_rectangle(*background, colour, &[all])?;
            server.free_gc(colour)?;
        }
        Ok(Gtk {
            server,
            root,
            size,
            backgrounds,
        })
    }

    /// The screen with a black or a white background behind the windows.
    fn in_front_of(&self, colour: usize) -> Result<Picture> {
        let background = self.backgrounds[colour];
        // Where the compositor looks for the background, as for a wallpaper.
        let name = self.server.intern_atom(false, b"_XROOTPMAP_ID")?;
        let name = name.reply()?.atom;
        self.server.change_property32(
            PropMode::REPLACE,
            self.root,
            name,
            AtomEnum::PIXMAP,
            &[background],
        )?;
        let shown = ChangeWindowAttributesAux::new().background_pixmap(background);
        self.server.change_window_attributes(self.root, &shown)?;
        self.server.clear_area(false, self.root, 0, 0, 0, 0)?;
        self.server.flush()?;
        // The compositor paints the whole screen at once, and no window reaches
        // its right lower corner.
        let wanted = if colour == 0 { 0 } else { 255 };
        let end = Instant::now() + Duration::from_secs(10);
        loop {
            let picture = self.read()?;
            if picture.rgba[picture.rgba.len() - 4..][..3] == [wanted; 3] {
                return Ok(picture);
            }
            if Instant::now() > end {
                return Err("the screen does not show its new background".into());
            }
            std::thread::yield_now();
        }
    }

    fn read(&self) -> Result<Picture> {
        let (width, height) = self.size;
        let image = self
            .server
            .get_image(ImageFormat::Z_PIXMAP, self.root, 0, 0, width, height, !0)?
            .reply()?;
        let mut rgba = image.data;
        for pixel in rgba.as_chunks_mut::<4>().0 {
            pixel.swap(0, 2);
            pixel[3] = 255;
        }
        Ok(Picture {
            width: width.into(),
            height: height.into(),
            rgba,
        })
    }

    /// The visible windows of the X server, with their places: there is only
    /// one application at a time.
    fn found(&self) -> Result<Vec<(Window, Rect)>> {
        let mut found = Vec::new();
        for window in self.server.query_tree(self.root)?.reply()?.children {
            let attributes = self.server.get_window_attributes(window)?.reply();
            let geometry = self.server.get_geometry(window)?.reply();
            let (Ok(attributes), Ok(geometry)) = (attributes, geometry) else {
                continue;
            };
            if attributes.map_state == MapState::VIEWABLE
                && geometry.width > 1
                && geometry.height > 1
            {
                let [left, right, top, bottom] = self.shadow(window)?;
                let rect = Rect {
                    x: i64::from(geometry.x) + left,
                    y: i64::from(geometry.y) + top,
                    w: i64::from(geometry.width) - left - right,
                    h: i64::from(geometry.height) - top - bottom,
                };
                found.push((window, rect));
            }
        }
        Ok(found)
    }

    /// How far the window reaches beyond what is seen of it, for its shadow:
    /// left, right, top and bottom.
    fn shadow(&self, window: Window) -> Result<[i64; 4]> {
        let name = b"_GTK_FRAME_EXTENTS";
        let atom = self.server.intern_atom(false, name)?.reply()?.atom;
        let property = self
            .server
            .get_property(false, window, atom, AtomEnum::CARDINAL, 0, 4)?
            .reply()?;
        let mut widths = [0; 4];
        if let Some(values) = property.value32() {
            for (width, value) in widths.iter_mut().zip(values) {
                *width = value.into();
            }
        }
        Ok(widths)
    }

    fn fake(&self, event: u8, detail: u8, x: i64, y: i64) -> Result<()> {
        self.server
            .xtest_fake_input(event, detail, 0, self.root, x as i16, y as i16, 0)?;
        self.server.flush()?;
        Ok(())
    }
}

impl Gtk {
    fn pointer(&mut self, x: i64, y: i64) -> Result<()> {
        self.fake(MOTION_NOTIFY_EVENT, 0, x, y)
    }
}

impl Platform for Gtk {
    fn scheme(&mut self, scheme: &str, command: &mut Command) -> Result<()> {
        let theme = if scheme == "dark" {
            "Adwaita:dark"
        } else {
            "Adwaita"
        };
        // Without a window manager GTK draws no title bar unless it is told to.
        command
            .env("GTK_THEME", theme)
            .env("GDK_SCALE", "2")
            .env("GTK_CSD", "1")
            .env("GSETTINGS_BACKEND", "keyfile");
        Ok(())
    }

    fn windows(&mut self, _: u32) -> Result<Vec<Rect>> {
        Ok(self.found()?.into_iter().map(|found| found.1).collect())
    }

    /// What `GDK_SCALE` says.
    fn screen_scale(&mut self) -> Result<Option<f64>> {
        Ok(Some(2.0))
    }

    /// The screen twice, in front of black and of white: what differs is the
    /// background, so black text and black windows stay.
    fn glance(&mut self, _: u32, area: Rect) -> Result<Picture> {
        let image = self
            .server
            .get_image(
                ImageFormat::Z_PIXMAP,
                self.root,
                area.x as i16,
                area.y as i16,
                area.w as u16,
                area.h as u16,
                !0,
            )?
            .reply()?;
        let mut rgba = image.data;
        for pixel in rgba.as_chunks_mut::<4>().0 {
            pixel.swap(0, 2);
            pixel[3] = 255;
        }
        Ok(Picture {
            width: area.w,
            height: area.h,
            rgba,
        })
    }

    fn screen(&mut self, _: u32) -> Result<Picture> {
        let white = self.in_front_of(1)?;
        let black = self.in_front_of(0)?;
        Ok(Picture::against(black, &white))
    }

    /// Without a window manager nothing places a dialog over its window or
    /// gives a window the keyboard.
    fn arrange(&mut self, _: u32) -> Result<()> {
        // The pointer is in no picture.
        self.pointer(i64::from(self.size.0) - 1, i64::from(self.size.1) - 1)?;
        let mut found = self.found()?;
        found.sort_by_key(|(_, rect)| -(rect.w * rect.h));
        let Some(&(main, under)) = found.first() else {
            return Ok(());
        };
        let mut top = main;
        for &(window, rect) in &found[1..] {
            let to = ConfigureWindowAux::new()
                .x((under.x + (under.w - rect.w) / 2).max(0) as i32)
                .y((under.y + (under.h - rect.h) / 2).max(0) as i32);
            self.server.configure_window(window, &to)?;
            top = window;
        }
        self.server
            .set_input_focus(InputFocus::PARENT, top, x11rb::CURRENT_TIME)?;
        self.server.flush()?;
        Ok(())
    }

    fn key(&mut self, _: u32, key: Key) -> Result<()> {
        // The codes of the default keymap of Xvfb.
        let code = match key {
            Key::Menu => 76,
            Key::List => 65,
        };
        self.fake(KEY_PRESS_EVENT, code, 0, 0)?;
        self.fake(KEY_RELEASE_EVENT, code, 0, 0)
    }

    fn context_click(&mut self, x: i64, y: i64) -> Result<()> {
        self.pointer(x, y)?;
        self.fake(BUTTON_PRESS_EVENT, 3, x, y)?;
        self.fake(BUTTON_RELEASE_EVENT, 3, x, y)
    }
}
