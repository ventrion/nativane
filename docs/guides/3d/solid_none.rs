//! The crystal without a screen: nothing.

#[derive(Clone)]
pub struct Solid;

impl Solid {
    pub fn new(_: &str, _: impl Fn(f64) + 'static) -> Solid {
        Solid
    }

    pub fn put_into(&self, _: nativane::NativeHost) {}

    pub fn show(&self, _: f64) {}

    pub fn paint(&self, _: [f32; 3]) {}

    pub fn turn(&self, _: bool) {}
}
