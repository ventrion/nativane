//! The rating without a screen: nothing.

#[derive(Clone)]
pub struct Stars;

impl Stars {
    pub fn new(_: &str, _: impl Fn(u32) + 'static) -> Stars {
        Stars
    }

    pub fn put_into(&self, _: nativane::NativeHost) {}

    pub fn show(&self, _: u32) {}

    pub fn enable(&self, _: bool) {}
}
