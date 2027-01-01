//! What the rules ask of an address, and the scripts for HTML of the application.

use std::hash::{BuildHasher, RandomState};

use super::Scripts;
use crate::library::Error;

/// HTML of the application has an address of its own, another one each time that it is
/// loaded. Nobody else can load such an address, so a page that has it is that HTML.
pub const HTML: &str = "nativane-html://";
/// The characters of a message in each direction, as JavaScript counts them.
pub const MESSAGE: usize = 10_000_000;

pub fn scheme(address: &str) -> String {
    let scheme = address.split_once(':').map_or("", |(scheme, _)| scheme);
    scheme.to_ascii_lowercase()
}

/// Whether it is an address of the web.
pub fn is_web(address: &str) -> bool {
    matches!(scheme(address).as_str(), "http" | "https")
}

/// Whether the engine has only taken `https` for `http`, without asking the server, as it does
/// for a host that wants that.
pub fn is_made_safe(http: &str, https: &str) -> bool {
    let rest = http.strip_prefix("http://");
    rest.is_some() && rest == https.strip_prefix("https://")
}

/// An address without the place in the page.
pub fn page_of(address: &str) -> &str {
    address.split_once('#').map_or(address, |(page, _)| page)
}

/// An address as a text for people, who do not want to see thousands of characters.
pub fn short(address: &str) -> String {
    match address.char_indices().nth(120) {
        Some((end, _)) => format!("{}…", &address[..end]),
        None => address.to_owned(),
    }
}

/// The host of an address with its port, or all of one that has none, without a place in it.
pub fn host(address: &str) -> &str {
    let end = |text: &str, ends: &[char]| text.find(ends).unwrap_or(text.len());
    let Some((_, rest)) = address.split_once("://") else {
        return &address[..end(address, &['?', '#'])];
    };
    let host = &rest[..end(rest, &['/', '?', '#'])];
    host.rsplit_once('@').map_or(host, |(_, host)| host)
}

/// Whether a page can go from one address to the other without another one being loaded.
pub fn is_same_origin(one: &str, other: &str) -> bool {
    scheme(one) == scheme(other) && host(one) == host(other)
}

/// A text of the application. The engine with GTK4 ends one at the first NUL.
pub fn whole(text: &str) -> Result<&str, Error> {
    match text.contains('\0') {
        false => Ok(text),
        true => Err(Error::Value("there is a NUL in the text".into())),
    }
}

/// An address that the application or an agent has given.
pub fn checked(address: &str) -> Result<&str, Error> {
    match is_web(whole(address)?) {
        true => Ok(address),
        false => Err(Error::Value(format!(
            "{:?} is no address of a page: it has to begin with http:// or https://",
            short(address)
        ))),
    }
}

/// An address for HTML that nobody can guess. The HTML itself can read it, and a frame in it
/// too (`location.ancestorOrigins`), so to know it gives no right to anything.
pub fn html_address() -> String {
    // Its keys are from the system for each thread, and others each time.
    let random = || RandomState::new().hash_one(HTML);
    format!("{HTML}{:016x}{:016x}/", random(), random())
}

/// The scripts for the HTML with this address, in which nothing has to be escaped for a
/// string of JavaScript.
pub fn scripts(html: &str) -> Scripts {
    let fill = |script: &str| {
        let script = script.replace("PAGE", &format!("\"{html}\""));
        script.replace("LONGEST", &MESSAGE.to_string())
    };
    Scripts {
        page: fill(include_str!("../page.js")),
        bridge: fill(include_str!("../bridge.js")),
    }
}

pub fn is_too_long(message: &str) -> bool {
    message.len() > MESSAGE && message.encode_utf16().count() > MESSAGE
}

/// The script that gives a text to the HTML with this address. In any other page the
/// function is not there, or has another address, so nobody gets it.
pub fn receive(html: &str, text: &str) -> String {
    let text = serde_json::Value::from(text);
    format!("globalThis.nativaneReceive?.(\"{html}\", {text})")
}
