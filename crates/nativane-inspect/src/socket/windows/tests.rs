//! What only Windows has: access lists, processes of one user with different
//! rights, junctions, and directories that cannot be renamed while they are open.
//!
//! Many tests here need an administrator, such as the user of the job `windows`,
//! and pass at once without one. They start others of this file, which stand for a
//! normal process of the same user, and which do nothing in an ordinary run.
#![allow(clippy::unwrap_used)]

use std::fs;
use std::io::ErrorKind;
use std::os::windows::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant, SystemTime};

use socket2::SockAddr;
use windows_sys::Win32::Security::{CONTAINER_INHERIT_ACE, INHERITED_ACE, OBJECT_INHERIT_ACE};
use windows_sys::Win32::Storage::FileSystem::{
    DELETE, FILE_WRITE_ATTRIBUTES, FILE_WRITE_DATA, READ_CONTROL, WRITE_DAC, WRITE_OWNER,
};
use windows_sys::Win32::System::SystemServices::SYSTEM_MANDATORY_LABEL_NO_WRITE_UP;

use super::calls::{self, Access, Label};
use super::{HIGH, Place, TRUSTED, UnixListener, UnixStream, open_itself, rights};
use crate::socket::client::{self, ClientError};
use crate::socket::directory::{Directory, DirectoryError, Rights};
use crate::socket::server::{Server, StartError};

const PATIENCE: Duration = Duration::from_secs(60);

/// What nobody else may be allowed. With the first, all else can be changed.
const CONTROL: [u32; 5] = [
    WRITE_DAC | WRITE_OWNER,
    WRITE_DAC,
    WRITE_OWNER,
    DELETE,
    FILE_WRITE_DATA,
];

/// Runs a program that comes with Windows.
fn run(program: &str, arguments: &[&str]) -> Output {
    Command::new(program).args(arguments).output().unwrap()
}

fn icacls(path: &Path, arguments: &[&str]) {
    let output = run("icacls", &[&[path.to_str().unwrap()], arguments].concat());
    assert!(output.status.success(), "{output:?}");
}

fn junction(link: &Path, target: &Path) {
    let [link, target] = [link, target].map(|path| path.to_str().unwrap());
    let output = run("cmd", &["/C", "mklink", "/J", link, target]);
    assert!(output.status.success(), "{output:?}");
}

/// An application that is served in this directory.
fn serve(path: &Path) -> Server {
    let (app, _headless) = nativane_headless::application().unwrap();
    Server::open(&app, path).unwrap()
}

fn open(path: &Path) -> Directory {
    Directory::open(path).unwrap().unwrap()
}

/// The directory for applications with the rights of the tests.
fn own(path: &Path) -> PathBuf {
    Directory::own(path).unwrap().place.path().into()
}

fn access(path: &Path) -> Access {
    calls::access(&open_itself(path, READ_CONTROL).unwrap()).unwrap()
}

fn is_elevated() -> bool {
    rights().unwrap() == Rights::Elevated
}

/// A process of the same user with fewer rights.
struct Lower {
    says: PathBuf,
    deadline: Instant,
}

/// Starts this program with these arguments at an integrity level: `M` for
/// "medium", which the user's programs normally have, or `L` for "low". What it
/// needs is put into `directory`. The process gets the variable [`PLACE`] if
/// `is_part` of a test.
fn start(level: &str, directory: &Path, arguments: &str, is_part: bool) -> Lower {
    static COUNT: AtomicUsize = AtomicUsize::new(0);
    let id = COUNT.fetch_add(1, Ordering::SeqCst);
    let at = |kind: &str| directory.join(format!("lower-{id}.{kind}"));
    // `runas` takes the privileges away, and the program gets the integrity
    // level of its file.
    fs::copy(std::env::current_exe().unwrap(), at("exe")).unwrap();
    icacls(&at("exe"), &["/setintegritylevel", level]);
    let place = match is_part {
        true => directory.to_str().unwrap(),
        false => "",
    };
    let lines = [
        "@echo off".to_string(),
        format!("set {PLACE}={place}"),
        format!(r#""%~dpn0.exe" {arguments} > "%~dpn0.txt" 2>&1"#),
        r#"echo exit code %errorlevel% >> "%~dpn0.txt""#.into(),
    ];
    fs::write(at("cmd"), lines.join("\r\n")).unwrap();
    let command = format!("cmd /c {}", at("cmd").display());
    let output = run("runas", &["/trustlevel:0x20000", &command]);
    assert!(output.status.success(), "{output:?}");
    Lower {
        says: at("txt"),
        deadline: Instant::now() + PATIENCE,
    }
}

/// Starts one of the parts below in a normal process.
fn start_part(name: &str, directory: &Path) -> Lower {
    start("M", directory, &part(name), true)
}

fn part(name: &str) -> String {
    let (_, module) = module_path!().split_once("::").unwrap();
    format!("--exact {module}::{name} --nocapture")
}

impl Lower {
    /// Whether it has ended. Fails if it takes too long, or has failed itself.
    fn has_passed(&self) -> bool {
        let says = fs::read(&self.says).unwrap_or_default();
        let says = String::from_utf8_lossy(&says);
        assert!(Instant::now() < self.deadline, "{says}");
        let has_ended = says.contains("exit code");
        let has_passed = says.contains("exit code 0") && !says.contains(" 0 passed");
        assert!(!has_ended || has_passed, "{says}");
        has_ended
    }

    fn wait(self) {
        while !self.has_passed() {
            std::thread::yield_now();
        }
    }
}

const PLACE: &str = "NATIVANE_TEST_PLACE";

/// Where the test is that has started this process as a part of it. `None` in an
/// ordinary run.
fn place() -> Option<PathBuf> {
    let place = std::env::var_os(PLACE).filter(|place| !place.is_empty());
    place.map(PathBuf::from)
}

/// A part: waits to be killed.
#[test]
fn part_application() {
    if let Some(place) = place() {
        let _server = serve(&place.join("nativane"));
        loop {
            std::thread::park();
        }
    }
}

/// A part: a client that expects only the applications in the file `expected`, all
/// of which run as administrator.
#[test]
fn part_client() {
    let Some(place) = place() else { return };
    assert_eq!(rights().unwrap(), Rights::Normal);
    let expected = fs::read_to_string(place.join("expected")).unwrap();
    let expected: Vec<u32> = expected.lines().map(|pid| pid.parse().unwrap()).collect();
    let path = place.join("nativane");
    let apps = client::applications(&path).unwrap();
    assert!(apps.iter().all(|app| !app.answers));
    let found: Vec<_> = apps.iter().map(|app| app.pid).collect();
    assert_eq!(found, expected);
    let error = client::connect(&path, None).err().unwrap();
    match &expected[..] {
        [] => assert!(matches!(error, ClientError::NoApplication { .. })),
        _ => assert!(matches!(
            error,
            ClientError::Connection(error) if error.kind() == ErrorKind::PermissionDenied
        )),
    }
    for pid in expected {
        let socket = place.join("nativane-elevated").join(format!("{pid}.sock"));
        for rights in CONTROL {
            let error = open_itself(&socket, rights).unwrap_err();
            assert_eq!(error.kind(), ErrorKind::PermissionDenied);
        }
    }
}

/// A part: tries to open what the process whose number is in the file `target`
/// creates again and again.
#[test]
fn part_attacker() {
    let Some(place) = place() else { return };
    assert_eq!(rights().unwrap(), Rights::Normal);
    // What a file without a label would allow.
    for rights in CONTROL {
        open_itself(&place.join("open"), rights).unwrap();
    }
    let pid = fs::read_to_string(place.join("target")).unwrap();
    let mut refused = [
        (format!("{pid}.sock"), 0),
        (format!("{pid}.pair"), 0),
        ("lock".into(), 0),
    ];
    while refused.iter().any(|(_, count)| *count < 50) {
        for (name, count) in &mut refused {
            let path = place.join("nativane-elevated").join(name);
            for rights in CONTROL {
                match open_itself(&path, rights) {
                    Ok(_) => panic!("got {rights:#x} for {}", path.display()),
                    Err(error) if error.kind() == ErrorKind::PermissionDenied => *count += 1,
                    Err(_) => {}
                }
            }
        }
    }
}

/// A part: is first in the place of the directory of elevated applications.
#[test]
fn part_squatter() {
    let Some(place) = place() else { return };
    let path = place.join("nativane-elevated");
    if path.exists() {
        // Nobody uses it, so it can be put away, though not changed.
        fs::rename(&path, place.join("away")).unwrap();
    }
    fs::create_dir(&path).unwrap();
    // It would have to be labelled for that, which takes the rights.
    let labelled = place.join("labelled");
    let security = super::closed(&calls::user().unwrap(), Rights::Elevated);
    let _ = calls::create_directory(&labelled, &security);
    let opened = Place::open(&labelled, Rights::Elevated);
    assert!(!matches!(opened, Ok(Some(_))));
}

/// A part: a process in a sandbox takes no part.
#[test]
fn part_sandboxed() {
    let Some(place) = place() else { return };
    let is_refused = |error: &DirectoryError| {
        let expected = "a process with the integrity level 0x1000 can neither";
        error.to_string().starts_with(expected)
    };
    let path = place.join("nativane");
    let (app, _headless) = nativane_headless::application().unwrap();
    assert!(matches!(
        Server::open(&app, &path),
        Err(StartError::Socket(error)) if is_refused(&error)
    ));
    assert!(matches!(
        client::connect(&path, None),
        Err(ClientError::Directory(error)) if is_refused(&error)
    ));
}

#[test]
fn a_process_with_a_low_level_takes_no_part() {
    if !is_elevated() {
        return;
    }
    let parent = tempfile::tempdir().unwrap();
    start("L", parent.path(), &part("part_sandboxed"), true).wait();
    assert!(!parent.path().join("nativane").exists());
}

/// What an administrator runs uses another directory, so the tests of the
/// transport have to pass without his rights too.
#[test]
fn the_transport_works_in_a_normal_process() {
    if !is_elevated() {
        return;
    }
    let parent = tempfile::tempdir().unwrap();
    let mut normal = start("M", parent.path(), "socket::", false);
    normal.deadline += PATIENCE;
    normal.wait();
}

/// Without a call that closes it afterwards. An elevated directory also has a
/// label that keeps normal processes out.
#[test]
fn everything_in_the_directory_is_as_closed_as_it_from_its_creation() {
    let parent = tempfile::tempdir().unwrap();
    icacls(parent.path(), &["/grant", "*S-1-1-0:(OI)(CI)(F)"]);
    let directory = Directory::own(&parent.path().join("nativane")).unwrap();
    let path = directory.place.path();
    let sockets = ["1.sock", "1.pair"].map(|name| {
        let socket = super::new_socket().unwrap();
        let address = SockAddr::unix(path.join(name)).unwrap();
        socket.bind(&address).unwrap();
        socket
    });
    let lock = directory.lock(Duration::ZERO).unwrap().unwrap();
    let user = calls::user().unwrap();
    let [system, administrators] = TRUSTED;
    let paths = ["1.sock", "1.pair", "lock"].map(|name| (path.join(name), 0));
    for (path, passes_on) in paths
        .into_iter()
        .chain([(path.into(), OBJECT_INHERIT_ACE | CONTAINER_INHERIT_ACE)])
    {
        let found = access(&path);
        assert_eq!(found.allowed, [&user, system, administrators], "{path:?}");
        let labels = found.labels.into_iter().map(|label| Label {
            flags: label.flags & !INHERITED_ACE,
            ..label
        });
        let high = Label {
            level: HIGH,
            policy: SYSTEM_MANDATORY_LABEL_NO_WRITE_UP,
            flags: passes_on,
        };
        let expected = is_elevated().then_some(high);
        assert!(labels.eq(expected), "{path:?}");
    }
    drop((sockets, lock));
}

#[test]
fn a_normal_process_gets_no_handle_while_an_elevated_application_starts() {
    if !is_elevated() {
        return;
    }
    let parent = tempfile::tempdir().unwrap();
    let at = |name: &str| parent.path().join(name);
    fs::write(at("open"), "").unwrap();
    fs::write(at("target"), std::process::id().to_string()).unwrap();
    let attacker = start_part("part_attacker", parent.path());
    let (app, _headless) = nativane_headless::application().unwrap();
    while !attacker.has_passed() {
        drop(Server::open(&app, &at("nativane")).unwrap());
    }
}

#[test]
fn a_directory_that_a_normal_process_has_made_is_refused_for_elevated_ones() {
    if !is_elevated() {
        return;
    }
    let parent = tempfile::tempdir().unwrap();
    let at = |name: &str| parent.path().join(name);
    let path = at("nativane");
    let (app, _headless) = nativane_headless::application().unwrap();
    // First where there is none yet, then in the place of a real one.
    for _ in 0..2 {
        start_part("part_squatter", parent.path()).wait();
        let is_refused = |error: &DirectoryError| matches!(error, DirectoryError::Unprotected(path) if *path == at("nativane-elevated"));
        assert!(matches!(
            Server::open(&app, &path),
            Err(StartError::Socket(error)) if is_refused(&error)
        ));
        assert!(matches!(
            client::connect(&path, None),
            Err(ClientError::Directory(error)) if is_refused(&error)
        ));
        assert_eq!(fs::read_dir(at("nativane-elevated")).unwrap().count(), 0);
        // The others do not need it.
        fs::write(at("expected"), "").unwrap();
        start_part("part_client", parent.path()).wait();

        fs::remove_dir(at("nativane-elevated")).unwrap();
        drop(Server::open(&app, &path).unwrap());
    }
}

/// Kills the process at the end, however that comes about.
struct Killed(Child);

impl Drop for Killed {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

#[test]
fn a_normal_client_sees_an_elevated_application_only_while_it_runs() {
    if !is_elevated() {
        return;
    }
    let parent = tempfile::tempdir().unwrap();
    let at = |name: &str| parent.path().join(name);
    let mut command = Command::new(std::env::current_exe().unwrap());
    command.args(part("part_application").split(' '));
    let mut app = Killed(command.env(PLACE, parent.path()).spawn().unwrap());
    let pid = app.0.id();
    let socket = at("nativane-elevated").join(format!("{pid}.sock"));
    let deadline = Instant::now() + PATIENCE;
    while UnixStream::connect(&socket).is_err() {
        assert!(Instant::now() < deadline);
        std::thread::yield_now();
    }
    fs::write(at("expected"), pid.to_string()).unwrap();
    start_part("part_client", parent.path()).wait();

    // This process still has a handle to it, as others may.
    app.0.kill().unwrap();
    app.0.wait().unwrap();
    fs::write(at("expected"), "").unwrap();
    start_part("part_client", parent.path()).wait();
    // Which cannot remove it.
    assert!(
        Directory::own(&at("nativane"))
            .is_ok_and(|directory| { directory.processes().unwrap() == [pid] })
    );
    assert!(client::applications(&at("nativane")).unwrap().is_empty());
    let directory = Directory::own(&at("nativane")).unwrap();
    assert!(directory.processes().unwrap().is_empty());
}

/// It was put there by a process that may not write to the other directory.
#[test]
fn an_elevated_client_ignores_a_normal_socket_with_the_number_of_an_elevated_one() {
    if !is_elevated() {
        return;
    }
    let parent = tempfile::tempdir().unwrap();
    let path = parent.path().join("nativane");
    let _server = serve(&path);
    fs::create_dir(&path).unwrap();
    let pid = std::process::id();
    let impostor = UnixListener::bind(path.join(format!("{pid}.sock"))).unwrap();
    impostor.set_nonblocking(true).unwrap();
    for only in [None, Some(pid)] {
        assert_eq!(client::connect(&path, only).unwrap().pid(), pid);
    }
    let error = impostor.accept().err().unwrap();
    assert_eq!(error.kind(), ErrorKind::WouldBlock);
}

/// A normal process can do both to an elevated directory, as it may read there.
#[test]
fn whoever_only_reads_the_lock_can_hold_it_but_does_not_disturb_clients() {
    let parent = tempfile::tempdir().unwrap();
    let path = parent.path().join("nativane");
    let _server = serve(&path);
    let directory = Directory::own(&path).unwrap();
    let lock = directory.place.path().join("lock");
    let locked = fs::File::open(&lock).unwrap();
    locked.lock().unwrap();
    assert!(directory.lock(Duration::ZERO).unwrap().is_none());
    client::connect(&path, None).unwrap();
    locked.unlock().unwrap();
    drop(locked);

    let mut alone = fs::OpenOptions::new();
    let alone = alone.read(true).share_mode(0).open(&lock).unwrap();
    assert!(directory.lock(Duration::ZERO).unwrap().is_none());
    client::connect(&path, None).unwrap();
    drop(alone);
    assert!(directory.lock(PATIENCE).unwrap().is_some());
}

/// The number of a process that has ended soon belongs to another one.
#[test]
fn a_socket_from_before_the_start_of_its_process_was_left_by_another() {
    let parent = tempfile::tempdir().unwrap();
    let directory = Directory::own(&parent.path().join("nativane")).unwrap();
    let pid = std::process::id();
    let name = format!("{pid}.sock");
    let path = directory.place.path().join(&name);
    let _listener = UnixListener::bind(&path).unwrap();
    assert!(!directory.place.is_left(&name, pid));
    let earlier = SystemTime::now() - Duration::from_secs(3600);
    let file = open_itself(&path, FILE_WRITE_ATTRIBUTES).unwrap();
    file.set_modified(earlier).unwrap();
    assert!(directory.place.is_left(&name, pid));
}

#[test]
fn a_label_has_to_keep_lower_processes_from_the_sockets() {
    let parent = tempfile::tempdir().unwrap();
    let path = parent.path().join("nativane");
    let list = super::closed(&calls::user().unwrap(), Rights::Normal);
    for (rights, label, is_safe) in [
        (Rights::Normal, "", true),
        (Rights::Normal, "S:(ML;OICI;NW;;;ME)", true),
        (Rights::Normal, "S:(ML;OICI;NW;;;LW)", false),
        (Rights::Normal, "S:(ML;OICIIO;NW;;;LW)", false),
        (Rights::Normal, "S:(ML;OICI;NR;;;ME)", false),
        (Rights::Elevated, "", false),
        (Rights::Elevated, "S:(ML;OICI;NW;;;HI)", true),
        (Rights::Elevated, "S:(ML;OICI;NWNR;;;HI)", true),
        (Rights::Elevated, "S:(ML;OICI;NW;;;ME)", false),
        (Rights::Elevated, "S:(ML;OICI;NR;;;HI)", false),
        (Rights::Elevated, "S:(ML;;NW;;;HI)", false),
        (Rights::Elevated, "S:(ML;OI;NW;;;HI)", false),
        (Rights::Elevated, "S:(ML;OICIIO;NW;;;HI)", false),
        (Rights::Elevated, "S:(ML;OICINP;NW;;;HI)", false),
    ] {
        // Nobody can give a label above his own.
        if rights == Rights::Elevated && !is_elevated() {
            continue;
        }
        calls::create_directory(&path, &format!("{list}{label}")).unwrap();
        match Place::open(&path, rights) {
            Ok(place) => assert!(is_safe && place.is_some(), "{label}"),
            Err(DirectoryError::Unprotected(_)) => assert!(!is_safe, "{label}"),
            Err(error) => panic!("{label}: {error:?}"),
        }
        fs::remove_dir(&path).unwrap();
    }
}

/// Whatever the directory around it allows. Another user tries to connect in
/// `scripts/windows/other-user.ps1`.
#[test]
fn a_new_directory_and_its_sockets_are_for_the_user_only() {
    let parent = tempfile::tempdir().unwrap();
    icacls(parent.path(), &["/grant", "*S-1-1-0:(OI)(CI)(F)"]);
    let path = parent.path().join("nativane");
    let server = serve(&path);
    let user = calls::user().unwrap();
    let [system, administrators] = TRUSTED;
    for path in [&own(&path), &server.path()] {
        assert_eq!(access(path).allowed, [&user, system, administrators]);
    }
}

#[test]
fn a_directory_that_others_could_use_is_refused() {
    let parent = tempfile::tempdir().unwrap();
    for (rights, is_safe) in [
        (["/deny", "*S-1-1-0:(DC)"], true),
        (["/grant", "*S-1-5-32-544:(OI)(CI)(F)"], true),
        (["/grant", "*S-1-1-0:(R)"], false),
        (["/grant", "*S-1-5-11:(W)"], false),
        // Only for the sockets that will be in it.
        (["/grant", "*S-1-1-0:(OI)(IO)(W)"], false),
    ] {
        let path = parent.path().join("nativane");
        fs::create_dir(&path).unwrap();
        icacls(&path, &rights);
        let who = rights[1][1..].split(':').next().unwrap();
        match Directory::open(&path) {
            Ok(directory) => assert!(is_safe && directory.is_some()),
            Err(DirectoryError::Accessible { access, .. }) => {
                assert!(!is_safe);
                assert_eq!(access, who);
            }
            Err(error) => panic!("{rights:?}: {error:?}"),
        }
        fs::remove_dir_all(&path).unwrap();
    }
}

/// Only an administrator can give a directory away.
#[test]
fn a_directory_of_another_user_is_refused() {
    let parent = tempfile::tempdir().unwrap();
    let path = parent.path().join("nativane");
    fs::create_dir(&path).unwrap();
    if !is_elevated() {
        return;
    }
    icacls(&path, &["/setowner", "*S-1-5-19"]);
    let opened = Directory::open(&path);
    assert!(matches!(
        opened,
        Err(DirectoryError::ForeignOwner { owner, .. }) if owner == "S-1-5-19"
    ));
}

#[test]
fn a_link_in_the_place_of_the_directory_is_refused() {
    let parent = tempfile::tempdir().unwrap();
    let at = |name: &str| parent.path().join(name);
    fs::create_dir(at("real")).unwrap();
    fs::create_dir(at("removed")).unwrap();
    let mut links = vec!["junction", "dangling"];
    // An application may use another directory than the normal one.
    let mut all = vec![Rights::Normal, rights().unwrap()];
    all.dedup();
    for rights in all {
        let place = |name: &str| rights.directory(&at(name));
        junction(&place("junction"), &at("real"));
        junction(&place("dangling"), &at("removed"));
        // Not everybody may create one.
        if std::os::windows::fs::symlink_dir(at("real"), place("link")).is_ok() {
            links.push("link");
        }
    }
    fs::remove_dir(at("removed")).unwrap();
    let (app, _headless) = nativane_headless::application().unwrap();
    for link in links {
        let opened = Directory::open(&at(link));
        assert!(matches!(opened, Err(DirectoryError::NoDirectory(_))));
        assert!(Server::open(&app, &at(link)).is_err());
    }
    assert_eq!(fs::read_dir(at("real")).unwrap().count(), 0);
}

#[test]
fn a_directory_in_use_cannot_be_exchanged() {
    let parent = tempfile::tempdir().unwrap();
    let above = parent.path().join("above");
    fs::create_dir(&above).unwrap();
    let path = above.join("nativane");
    let server = serve(&path);
    let path = own(&path);
    let moved = parent.path().join("moved");
    let both = [&path, &above];
    for path in both {
        assert!(fs::rename(path, &moved).is_err(), "{path:?}");
    }
    drop(server);
    for path in both {
        fs::rename(path, &moved).unwrap();
        fs::rename(&moved, path).unwrap();
    }
}

/// Whoever may change a link on the way to the directory does not get another
/// one used than the one that was checked.
#[test]
fn a_link_on_the_way_is_followed_once() {
    let parent = tempfile::tempdir().unwrap();
    let at = |name: &str| parent.path().join(name);
    for name in ["first", "second"] {
        fs::create_dir(at(name)).unwrap();
        fs::create_dir(at(name).join("nativane")).unwrap();
    }
    junction(&at("way"), &at("first"));
    let directory = open(&at("way").join("nativane"));
    fs::remove_dir(at("way")).unwrap();
    junction(&at("way"), &at("second"));
    let _listener = UnixListener::bind(at("first").join("nativane").join("7.sock")).unwrap();
    assert_eq!(directory.processes().unwrap(), [7]);
    directory.connect(7).unwrap();
    assert!(
        open(&at("way").join("nativane"))
            .processes()
            .unwrap()
            .is_empty()
    );
}

#[test]
fn a_directory_of_another_computer_is_refused() {
    let parent = tempfile::tempdir().unwrap();
    let path = parent.path().canonicalize().unwrap();
    let path = path.to_str().unwrap().strip_prefix(r"\\?\").unwrap();
    // Not everybody may use the share, and then it is no directory either.
    let remote = format!(r"\\localhost\{}", path.replacen(':', "$", 1));
    let opened = Directory::open(Path::new(&remote));
    assert!(!matches!(opened, Ok(Some(_))));
}

#[test]
fn a_path_may_have_any_letters_but_only_so_many() {
    let parent = tempfile::tempdir().unwrap();
    let path = parent.path().join("Zo\u{eb} \u{6f22}\u{5b57}");
    fs::create_dir(&path).unwrap();
    let path = path.join("nativane");
    let server = serve(&path);
    client::connect(&path, None).unwrap();
    drop(server);

    let path = parent.path().join("x".repeat(100));
    fs::create_dir(&path).unwrap();
    let (app, _headless) = nativane_headless::application().unwrap();
    assert!(Server::open(&app, &path.join("nativane")).is_err());
}
