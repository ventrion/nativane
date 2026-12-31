//! Makes the bindings of an extension of Nativane from its description. Section 11 of the
//! architecture document has the format of the description.

use std::error::Error;
use std::fs;
use std::path::Path;
use std::process::ExitCode;

use nativane_bindgen::extension::Extension;
use nativane_bindgen::update_generated;

const USAGE: &str = "\
usage: nativane-bindgen [--check] <description> <directory>

Writes the C header, the bindings for Rust, C++, Python and Go and the page for coding agents
of the extension that the file <description> describes into <directory>. With --check it
writes nothing, and only says which of them are out of date.";

fn main() -> ExitCode {
    let mut check = false;
    let mut paths = Vec::new();
    for argument in std::env::args_os().skip(1) {
        match argument.to_str() {
            Some("--check") => check = true,
            Some("--help" | "-h") => {
                println!("{USAGE}");
                return ExitCode::SUCCESS;
            }
            Some(option) if option.starts_with('-') => return usage(),
            _ => paths.push(argument),
        }
    }
    let [description, directory] = &paths[..] else {
        return usage();
    };
    match run(Path::new(description), Path::new(directory), check) {
        Ok(stale) => {
            for path in &stale {
                match check {
                    true => eprintln!("out of date: {path}"),
                    false => println!("wrote {path}"),
                }
            }
            match check && !stale.is_empty() {
                true => ExitCode::FAILURE,
                false => ExitCode::SUCCESS,
            }
        }
        Err(error) => {
            eprintln!("error: {}: {error}", description.to_string_lossy());
            ExitCode::FAILURE
        }
    }
}

fn usage() -> ExitCode {
    eprintln!("{USAGE}");
    ExitCode::from(2)
}

fn run(description: &Path, directory: &Path, check: bool) -> Result<Vec<String>, Box<dyn Error>> {
    let extension = Extension::parse(&fs::read_to_string(description)?)?;
    Ok(update_generated(directory, extension.files()?, check)?)
}
