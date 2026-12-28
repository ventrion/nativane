//! Development tasks, run as `cargo xtask <task>`.

mod gen_files;

use std::path::Path;
use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let check = match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        ["gen"] => false,
        ["gen", "--check"] => true,
        ["finished"] => return finished(&root),
        _ => {
            eprintln!("usage: cargo xtask gen [--check] | finished");
            return ExitCode::from(2);
        }
    };
    match gen_files::run(&root, check) {
        Ok(stale) if check && !stale.is_empty() => {
            for path in stale {
                eprintln!("out of date: {path}");
            }
            eprintln!("run `cargo xtask gen`");
            ExitCode::FAILURE
        }
        Ok(written) => {
            for path in written {
                println!("wrote {path}");
            }
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("error: {error}");
            ExitCode::FAILURE
        }
    }
}

/// Fails as long as a backend lacks a kind, which `unfinished` in the API spec
/// allows while a milestone is built.
fn finished(root: &Path) -> ExitCode {
    let spec = match gen_files::spec(root) {
        Ok(spec) => spec,
        Err(error) => {
            eprintln!("error: {error}");
            return ExitCode::FAILURE;
        }
    };
    let mut result = ExitCode::SUCCESS;
    let without = &spec.without_context_menus;
    if !without.is_empty() {
        eprintln!("{} opens no context menus yet", without.join(", "));
        result = ExitCode::FAILURE;
    }
    for kind in spec.kinds.iter().filter(|kind| !kind.unfinished.is_empty()) {
        eprintln!("{} has no {} yet", kind.unfinished.join(", "), kind.name);
        result = ExitCode::FAILURE;
    }
    result
}
