//! Whether WebKitGTK can make the sandbox of its processes. Where it cannot, it ends the
//! program at its first view, so this is found out before, and no view is made there. It
//! reads how the program runs and changes nothing: the sandbox is never switched off.
//!
//! WebKit makes the sandbox with `bwrap`, which needs namespaces that a system may refuse to
//! a program, as Ubuntu 24.04 does without an AppArmor profile. So `bwrap` is run once, as
//! WebKit would (`BubblewrapLauncher.cpp`, `Sandbox.cpp` and `ProcessLauncherGLib.cpp` of
//! WebKit). The engine is let try, and perhaps end the program, whenever it is not certain:
//! a view that is refused where it would have worked is worse.

use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::{Once, OnceLock};

/// What the application gets as its error.
pub const REFUSED: &str = "The sandbox of the web engine is not allowed for this program on \
    this system, so no page is shown. On Ubuntu 24.04 give your program an AppArmor profile \
    with `userns`, as in https://nativane.dev/docs/browser/#what-it-needs.";

/// Where `bwrap` is on the systems whose WebKitGTK has it compiled in. Not looked for in
/// `PATH`, which may name another one.
const BWRAP: &str = "/usr/bin/bwrap";

/// How the program runs.
#[derive(Clone, Copy, Default)]
struct Around {
    /// WebKit asks Flatpak for its sandbox.
    is_flatpak: bool,
    /// WebKit uses no `bwrap` in a Snap.
    is_snap: bool,
    /// A container of Podman, where WebKit tries `bwrap` itself and goes on without a
    /// sandbox if that fails.
    is_container: bool,
    /// Somebody has told WebKit to have no sandbox, which is not the business of this
    /// library.
    is_without: bool,
}

/// How a run of `bwrap` has ended.
struct Tried {
    has_worked: bool,
    said: String,
}

/// Whether a view of the engine can be made. Found out once for each process, and then told
/// to the user of the system too, as an application need not listen for errors.
pub fn is_allowed() -> bool {
    static IS_ALLOWED: OnceLock<bool> = OnceLock::new();
    static TOLD: Once = Once::new();
    let is_allowed = *IS_ALLOWED.get_or_init(|| decide(around(), run_bwrap));
    if !is_allowed {
        TOLD.call_once(|| {
            use std::io::Write;
            // Nothing is lost that could be saved if nobody can read this.
            let _ = writeln!(std::io::stderr(), "nativane-browser: {REFUSED}");
        });
    }
    is_allowed
}

fn around() -> Around {
    let is_set = |name| std::env::var_os(name).is_some();
    Around {
        is_flatpak: Path::new("/.flatpak-info").exists(),
        is_snap: ["SNAP", "SNAP_NAME", "SNAP_REVISION"]
            .into_iter()
            .all(is_set),
        is_container: Path::new("/run/.containerenv").exists(),
        is_without: std::env::var_os("WEBKIT_DISABLE_SANDBOX_THIS_IS_DANGEROUS")
            .is_some_and(|value| value != "0"),
    }
}

/// Runs `true` in namespaces like those of a process of a page, or `None` if there is no
/// `bwrap` to run.
fn run_bwrap() -> Option<Tried> {
    let arguments = [
        "--die-with-parent",
        "--unshare-uts",
        "--unshare-pid",
        "--ro-bind",
        "/",
        "/",
        "true",
    ];
    let output = Command::new(BWRAP)
        .args(arguments)
        // What it says is read.
        .env("LC_ALL", "C")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .output()
        .ok()?;
    Some(Tried {
        has_worked: output.status.success(),
        said: String::from_utf8_lossy(&output.stderr).into_owned(),
    })
}

/// Whether the engine may try. `run` is not called where WebKit does without `bwrap`.
fn decide(around: Around, run: impl FnOnce() -> Option<Tried>) -> bool {
    if around.is_flatpak || around.is_snap || around.is_container || around.is_without {
        return true;
    }
    run().is_none_or(|tried| tried.has_worked || !is_refusal(&tried.said))
}

/// Whether `bwrap` says that it may not have its namespaces. It can fail for other reasons,
/// which may not meet WebKit.
fn is_refusal(said: &str) -> bool {
    const REFUSALS: [&str; 7] = [
        "setting up uid map: Permission denied",
        "setting up uid map: Operation not permitted",
        "No permissions to create new namespace",
        "No permissions to creating new namespace",
        "the kernel does not support user namespaces",
        "Creating new namespace failed: Permission denied",
        "max_*_namespaces exceeded (ENOSPC)",
    ];
    said.lines()
        .filter_map(|line| line.strip_prefix("bwrap: "))
        .any(|line| REFUSALS.iter().any(|refusal| line.contains(refusal)))
}

#[cfg(test)]
mod tests {
    use super::*;

    const UBUNTU: &str = "bwrap: setting up uid map: Permission denied\n";

    fn failed(said: &str) -> Option<Tried> {
        Some(Tried {
            has_worked: false,
            said: said.into(),
        })
    }

    #[test]
    fn a_refusal_of_namespaces_keeps_the_engine_away() {
        for said in [
            UBUNTU,
            "bwrap: setting up uid map: Operation not permitted",
            "bwrap: No permissions to create new namespace, likely because the kernel does not \
             allow non-privileged user namespaces.",
            "bwrap: No permissions to creating new namespace, likely because the kernel does \
             not allow non-privileged user namespaces.",
            "bwrap: Creating new namespace failed, likely because the kernel does not support \
             user namespaces.  bwrap must be installed setuid on such systems.",
            "bwrap: Creating new namespace failed: Permission denied",
            "bwrap: Creating new namespace failed: nesting depth or \
             /proc/sys/user/max_*_namespaces exceeded (ENOSPC)",
        ] {
            assert!(!decide(Around::default(), || failed(said)), "{said}");
        }
    }

    #[test]
    fn what_is_not_certain_lets_the_engine_try() {
        let works = Tried {
            has_worked: true,
            said: String::new(),
        };
        assert!(decide(Around::default(), || Some(works)));
        assert!(decide(Around::default(), || None));
        for said in [
            "",
            "bwrap: execvp true: No such file or directory",
            "bwrap: Can't mount proc on /newroot/proc: Operation not permitted",
            "bwrap: Creating new namespace failed: Resource temporarily unavailable",
            "setting up uid map: Permission denied",
        ] {
            assert!(decide(Around::default(), || failed(said)), "{said}");
        }
    }

    #[test]
    fn where_webkit_does_without_bwrap_nothing_is_run() {
        let off = Around::default();
        for around in [
            Around {
                is_flatpak: true,
                ..off
            },
            Around {
                is_snap: true,
                ..off
            },
            Around {
                is_container: true,
                ..off
            },
            Around {
                is_without: true,
                ..off
            },
        ] {
            assert!(decide(around, || unreachable!("bwrap was run")));
        }
    }
}
