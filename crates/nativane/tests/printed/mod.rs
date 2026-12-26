//! What an application prints, seen from outside its process.

use std::panic::Location;
use std::process::Command;

const IS_CHILD: &str = "NATIVANE_TEST_IS_CHILD";

/// Whether this is the process that [`child`] makes.
pub fn is_child() -> bool {
    std::env::var_os(IS_CHILD).is_some()
}

/// Runs only the test `name` of the same file, in a process of its own.
pub fn child(name: &str) -> Command {
    let mut child = Command::new(std::env::current_exe().unwrap());
    child.args(["--exact", name, "--nocapture"]);
    child.env(IS_CHILD, "1");
    child
}

/// The errors that `body` prints, without their place, which is in the file of
/// the caller. The test `name` does nothing else but call this and look at them.
#[track_caller]
pub fn printed_by(name: &str, body: impl FnOnce()) -> Vec<String> {
    if is_child() {
        body();
        std::process::exit(0);
    }
    let output = child(name).output().unwrap();
    let printed = String::from_utf8(output.stderr).unwrap();
    assert!(output.status.success(), "{printed}");
    let place = format!("nativane: {}:", Location::caller().file());
    let without_place = |line: &str| {
        let rest = line
            .strip_prefix(&place)
            .unwrap_or_else(|| panic!("{line}"));
        // After the line and the column.
        rest.splitn(3, ':').last().unwrap().trim_start().to_owned()
    };
    printed.lines().map(without_place).collect()
}
