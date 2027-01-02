//! What each subcommand does.

use std::error::Error as _;
use std::fs::{File, Metadata};
use std::io::{ErrorKind, IsTerminal, Write};
use std::path::{Path, PathBuf};

use serde::de::DeserializeOwned;

use nativane_inspect::Directory;
use nativane_inspect::client::{self, App, Client, ClientError, Reply};
use nativane_inspect::protocol::{
    ActionKind, ActionParams, ActionResult, Argument, Call, Error, Issues, Node, NodeParams,
    PropertyValue, Refusal, Screenshot, ScreenshotParams, Tree, codes,
};

use crate::text::{self, Targets};
use crate::{Cli, Command, Done, Failure, Front, ISSUES_FOUND};

pub(super) fn run(cli: &Cli) -> Result<Done, Failure> {
    match &cli.command {
        Command::Tree => tree(cli),
        Command::Node { target, rows } => node(cli, target, rows.as_deref()),
        Command::Issues => issues(cli),
        Command::Click { target, part } => click(cli, target, part.as_deref()),
        Command::SetValue {
            target,
            value,
            more,
        } => set_value(cli, target, value.iter().chain(more).cloned().collect()),
        Command::Toggle { target } => act(cli, target, ActionKind::Toggle),
        Command::Submit { target } => act(cli, target, ActionKind::Submit),
        Command::Focus { target } => act(cli, target, ActionKind::Focus),
        Command::ScrollTo {
            target,
            key: Some(key),
        } => scroll_to(cli, target, key),
        Command::ScrollTo { target, key: None } => act(cli, target, ActionKind::ScrollTo),
        Command::Close { target } => act(cli, target, ActionKind::Close),
        Command::Resize { target, size } => resize(cli, target, size),
        Command::Hover { target, place } => {
            let value = Argument::String(place.clone());
            input(
                cli,
                ActionParams::new(target, ActionKind::Hover, Some(value)),
            )
        }
        Command::Press {
            target,
            place,
            held,
            double,
        } => {
            let value = Argument::String(place.clone());
            let press = ActionParams::new(target, ActionKind::Press, Some(value));
            input(
                cli,
                ActionParams {
                    with: held.with.clone(),
                    button: held.button,
                    double: double.then_some(true),
                    ..press
                },
            )
        }
        Command::Drag {
            target,
            places,
            held,
        } => {
            let value = Argument::Strings(places.clone());
            let drag = ActionParams::new(target, ActionKind::Drag, Some(value));
            input(
                cli,
                ActionParams {
                    with: held.with.clone(),
                    button: held.button,
                    ..drag
                },
            )
        }
        Command::Wheel {
            target,
            place,
            notches,
        } => {
            let value = Argument::Strings(vec![place.clone(), notches.clone()]);
            input(
                cli,
                ActionParams::new(target, ActionKind::Wheel, Some(value)),
            )
        }
        Command::Key { target, keys } => {
            let value = Argument::Strings(keys.clone());
            input(cli, ActionParams::new(target, ActionKind::Key, Some(value)))
        }
        Command::Type { target, text } => {
            let value = Argument::String(text.clone());
            input(
                cli,
                ActionParams::new(target, ActionKind::Type, Some(value)),
            )
        }
        Command::Screenshot {
            target,
            output,
            force,
        } => screenshot(cli, target.clone(), output.as_deref(), *force),
        Command::Skill { .. } => Err(Failure::usage("`skill` is not about an application")),
        // `main` serves the tools itself.
        #[cfg(feature = "mcp")]
        Command::Mcp => Err(Failure::usage("`mcp` is not a tool")),
    }
}

/// The running applications, a line for each.
pub(super) fn applications(front: Front) -> Result<Done, Failure> {
    let directory = Directory::default_path();
    let apps = client::applications(&directory).map_err(|error| failure(front, error))?;
    if apps.is_empty() {
        let none = ClientError::NoApplication {
            pid: None,
            directory,
        };
        return Err(failure(front, none));
    }
    Ok(printed(
        apps.iter().map(|app| app_line(app) + "\n").collect(),
    ))
}

fn connect(cli: &Cli) -> Result<Client, Failure> {
    let client = client::connect(&Directory::default_path(), cli.pid);
    client.map_err(|error| failure(cli.front, error))
}

fn call(front: Front, client: &mut Client, call: Call) -> Result<Reply, Failure> {
    client.call(call).map_err(|error| failure(front, error))
}

fn read<T: DeserializeOwned>(front: Front, reply: &Reply) -> Result<T, Failure> {
    reply.read().map_err(|error| failure(front, error))
}

/// The ids that can be printed as targets. Without the tree, as when the
/// application is just ending, nodes are named by their paths.
fn targets(front: Front, client: &mut Client) -> Targets {
    let tree = client
        .call(Call::Tree)
        .and_then(|reply| reply.read::<Tree>());
    match tree {
        Ok(tree) => Targets::new(&tree, front),
        Err(_) => Targets::unknown(front),
    }
}

fn printed(output: String) -> Done {
    Done {
        output: output.into_bytes(),
        ..Done::default()
    }
}

/// The result as the application has sent it.
fn json(reply: &Reply) -> Done {
    printed(text::json_line(reply.json()))
}

fn tree(cli: &Cli) -> Result<Done, Failure> {
    let reply = call(cli.front, &mut connect(cli)?, Call::Tree)?;
    if cli.json {
        return Ok(json(&reply));
    }
    let tree: Tree = read(cli.front, &reply)?;
    let targets = Targets::new(&tree, cli.front);
    let mut output = String::new();
    for root in &tree.roots {
        text::subtree(&mut output, root, &targets, false);
    }
    let mut done = printed(output);
    let outdated = tree.roots.iter().filter(|root| root.outdated);
    let windows: Vec<_> = outdated
        .map(|root| targets.of(&root.id, &root.path))
        .collect();
    if !windows.is_empty() {
        done.add_note(outdated_note(&windows.join(", ")));
    }
    Ok(done)
}

/// What to do about an answer from before the last change.
fn outdated_note(shown: &str) -> String {
    format!(
        "the platform has not drawn {shown} since the last change, so what is said of its \
         frames, focus and issues may be from before it. Is the window minimized, or on another \
         workspace? Show it and ask again."
    )
}

fn node(cli: &Cli, target: &str, rows: Option<&str>) -> Result<Done, Failure> {
    let mut client = connect(cli)?;
    let params = NodeParams {
        target: target.into(),
        rows: rows.map(Into::into),
    };
    let reply = call(cli.front, &mut client, Call::Node(params))?;
    if cli.json {
        return Ok(json(&reply));
    }
    let node: Node = read(cli.front, &reply)?;
    let mut output = String::new();
    text::subtree(&mut output, &node, &targets(cli.front, &mut client), true);
    let mut done = printed(output);
    if node.outdated {
        done.add_note(outdated_note(&text::target_argument(cli.front, target)));
    }
    Ok(done)
}

fn issues(cli: &Cli) -> Result<Done, Failure> {
    let mut client = connect(cli)?;
    let reply = call(cli.front, &mut client, Call::Issues)?;
    let found: Issues = read(cli.front, &reply)?;
    let mut done = if cli.json {
        json(&reply)
    } else if found.issues.is_empty() {
        Done {
            note: Some("no issues".into()),
            ..Done::default()
        }
    } else {
        let targets = targets(cli.front, &mut client);
        let lines = found.issues.iter();
        printed(lines.map(|issue| text::issue(issue, &targets)).collect())
    };
    if !found.outdated.is_empty() && !cli.json {
        let windows = found
            .outdated
            .iter()
            .map(|path| text::path_argument(cli.front, path));
        done.add_note(outdated_note(&windows.collect::<Vec<_>>().join(", ")));
    }
    if !found.issues.is_empty() {
        done.code = ISSUES_FOUND;
    }
    Ok(done)
}

fn scroll_to(cli: &Cli, target: &str, key: &str) -> Result<Done, Failure> {
    let value = Some(Argument::String(key.into()));
    let (done, _) = perform(cli, &mut connect(cli)?, target, ActionKind::ScrollTo, value)?;
    Ok(done)
}

fn act(cli: &Cli, target: &str, action: ActionKind) -> Result<Done, Failure> {
    let (done, _) = perform(cli, &mut connect(cli)?, target, action, None)?;
    Ok(done)
}

/// The pointer or keys for the widget in a NativeHost.
fn input(cli: &Cli, params: ActionParams) -> Result<Done, Failure> {
    Ok(send(cli, &mut connect(cli)?, params)?.0)
}

/// `part` is that of a NativeHost, or a button of a Message.
fn click(cli: &Cli, target: &str, part: Option<&str>) -> Result<Done, Failure> {
    let value = part.map(|part| Argument::String(part.into()));
    let (done, _) = perform(cli, &mut connect(cli)?, target, ActionKind::Click, value)?;
    Ok(done)
}

fn resize(cli: &Cli, target: &str, size: &str) -> Result<Done, Failure> {
    let value = Some(Argument::String(size.into()));
    let (done, _) = perform(cli, &mut connect(cli)?, target, ActionKind::Resize, value)?;
    Ok(done)
}

/// `values` are several only for a Table or an OpenDialog, and none only from a tool.
fn set_value(cli: &Cli, target: &str, values: Vec<String>) -> Result<Done, Failure> {
    let mut client = connect(cli)?;
    let params = NodeParams {
        target: target.into(),
        rows: None,
    };
    let reply = call(cli.front, &mut client, Call::Node(params))?;
    let node: Node = read(cli.front, &reply)?;
    let value = match &values[..] {
        _ if node.kind == "Table" => {
            let value = Some(Argument::Strings(values));
            return Ok(perform(cli, &mut client, target, ActionKind::SetValue, value)?.0);
        }
        _ if node.kind == "OpenDialog" && values.len() > 1 => {
            let value = Some(Argument::Strings(values));
            return Ok(perform(cli, &mut client, target, ActionKind::SetValue, value)?.0);
        }
        [value] => value,
        _ => {
            return Err(Failure::usage(format!(
                "a {} takes one value",
                text::visible(&node.kind)
            )));
        }
    };
    if node.kind == "Checkbox" || node.kind == "Toggle" {
        return set_checked(cli, &mut client, target, value, &node, &reply);
    }
    let value = if node.kind == "Slider" {
        let number = value.parse().ok().filter(|number: &f64| number.is_finite());
        let Some(number) = number else {
            return Err(Failure::usage(format!(
                "a Slider takes a number, not {}",
                text::quoted(value)
            )));
        };
        Some(Argument::Number(number))
    } else {
        Some(Argument::String(value.into()))
    };
    let (done, _) = perform(cli, &mut client, target, ActionKind::SetValue, value)?;
    Ok(done)
}

/// No control takes `set_value` for a check mark or a switch: a user can only toggle it, so
/// that is done if it is not as wanted.
fn set_checked(
    cli: &Cli,
    client: &mut Client,
    target: &str,
    value: &str,
    node: &Node,
    reply: &Reply,
) -> Result<Done, Failure> {
    let Ok(wanted) = value.parse::<bool>() else {
        return Err(Failure::usage(format!(
            "a {} takes `true` or `false`, not {}",
            node.kind,
            text::quoted(value)
        )));
    };
    let state = |checked| if checked { "checked" } else { "unchecked" };
    if wanted != is_checked(node) {
        let (mut done, after) = perform(cli, client, target, ActionKind::Toggle, None)?;
        // The state may have changed between the look at it and the toggle.
        if let Some(after) = after
            && is_checked(&after) != wanted
        {
            done.code = crate::FAILED;
            done.add_note(format!(
                "{} is {}, not as asked: something else has changed it, or the application has \
                 set it back. Look at it before you try again.",
                text::target_argument(cli.front, target),
                state(!wanted)
            ));
        }
        return Ok(done);
    }
    // Nothing to do. The JSON has the form of the result of an action.
    let mut done = if cli.json {
        printed(text::json_line(&format!("{{\"node\":{}}}", reply.json())))
    } else {
        printed(text::line(node, &targets(cli.front, client), false) + "\n")
    };
    done.add_note(format!(
        "{} is {} already",
        text::target_argument(cli.front, target),
        state(wanted)
    ));
    Ok(done)
}

fn is_checked(node: &Node) -> bool {
    node.properties.get("checked") == Some(&PropertyValue::Bool(true))
}

fn perform(
    cli: &Cli,
    client: &mut Client,
    target: &str,
    action: ActionKind,
    value: Option<Argument>,
) -> Result<(Done, Option<Node>), Failure> {
    send(cli, client, ActionParams::new(target, action, value))
}

fn send(
    cli: &Cli,
    client: &mut Client,
    params: ActionParams,
) -> Result<(Done, Option<Node>), Failure> {
    let target = &*params.target.clone();
    let name = params.action.name();
    let reply = client.call(Call::Action(params)).map_err(|error| {
        // Which of several commands has ended the application is the first question.
        let is_lost = matches!(error, ClientError::Connection(_));
        let mut failure = failure(cli.front, error);
        if is_lost {
            let target = text::target_argument(cli.front, target);
            failure.message = format!("{name} on {target}: {}", failure.message);
        }
        failure
    })?;
    let result: ActionResult = read(cli.front, &reply)?;
    let mut done = match &result.node {
        _ if cli.json => json(&reply),
        Some(node) => printed(text::line(node, &targets(cli.front, client), false) + "\n"),
        None => Done {
            note: Some(format!(
                "{} is gone",
                text::target_argument(cli.front, target)
            )),
            ..Done::default()
        },
    };
    if !cli.json && result.node.as_ref().is_some_and(|node| node.outdated) {
        done.add_note(outdated_note(&text::target_argument(cli.front, target)));
    }
    if let Some(value) = result.value_unchanged.as_ref().filter(|_| !cli.json) {
        done.add_note(format!(
            "the value is still {}; the application may take it later or not at all, look again",
            text::quoted(value)
        ));
    }
    if let Some(size) = result.size_instead.as_ref().filter(|_| !cli.json) {
        done.add_note(format!(
            "the size is {size}, not the one asked for: the platform decides what a window gets"
        ));
    }
    if let Some(error) = &result.turn_error {
        done.code = crate::FAILED;
        done.add_note(format!(
            "the action was performed, but the application reported a problem: {}",
            text::visible(error)
        ));
    }
    Ok((done, result.node))
}

fn screenshot(
    cli: &Cli,
    target: Option<String>,
    output: Option<&Path>,
    force: bool,
) -> Result<Done, Failure> {
    // Before the application is asked, which may take a while.
    match output {
        Some(_) if cli.json => {
            return Err(Failure::usage(
                "--json prints the result, so it cannot be used with --output",
            ));
        }
        Some(file) if !force && file.symlink_metadata().is_ok() => return Err(exists(file)),
        None if cli.front == Front::Command && !cli.json && std::io::stdout().is_terminal() => {
            return Err(for_a_terminal());
        }
        _ => {}
    }
    let params = ScreenshotParams {
        target: target.clone(),
    };
    let reply = connect(cli)?.call(Call::Screenshot(params));
    let reply = reply.map_err(|error| match error {
        ClientError::Refused(error) => no_picture(cli.front, &error, target.as_deref(), output),
        error => failure(cli.front, error),
    })?;
    if cli.json {
        return Ok(json(&reply));
    }
    let picture: Screenshot = read(cli.front, &reply)?;
    let mut done = Done::default();
    if picture.outdated {
        done.add_note(
            "the platform has not drawn the window since the last change, so the picture is from \
             before it. Is the window minimized, or on another workspace? Show it and ask again."
                .into(),
        );
    }
    let Some(file) = output else {
        done.output = picture.png;
        return Ok(done);
    };
    match save(file, &picture.png, force) {
        Ok(true) => Ok(done),
        Ok(false) => Err(for_a_terminal()),
        Err(error) if error.kind() == ErrorKind::AlreadyExists => Err(exists(file)),
        Err(error) => Err(Failure::failed(format!(
            "cannot write {}: {error}",
            file.display()
        ))),
    }
}

/// Writes a file whole or not at all: into a temporary one next to it, which
/// then takes its name, and is removed if that does not happen. Without `force`
/// only if nothing has the name, not even a dangling link.
///
/// With `force` a link stays and the file that it points to is replaced, which
/// keeps its mode; on Windows it gets the access list of a new file. What is no
/// file is written to as it is. Says `false`, and writes nothing, if that is a
/// terminal.
fn save(file: &Path, content: &[u8], force: bool) -> std::io::Result<bool> {
    let existing = match force.then(|| file.metadata()) {
        Some(Ok(metadata)) => Some(metadata),
        Some(Err(error)) if error.kind() != ErrorKind::NotFound => return Err(error),
        _ => None,
    };
    if existing.as_ref().is_some_and(|found| !found.is_file()) {
        // Neither created nor truncated: it is there, and has no length.
        let mut there = File::options().write(true).open(file)?;
        if there.is_terminal() {
            return Ok(false);
        }
        there.write_all(content)?;
        return Ok(true);
    }
    let file = if force {
        replaced(file, existing.as_ref())?
    } else {
        file.into()
    };
    let directory = file.parent().filter(|path| !path.as_os_str().is_empty());
    #[cfg_attr(windows, allow(unused_mut))]
    let mut builder = tempfile::Builder::new();
    #[cfg(unix)]
    let mode = existing.map(|found| found.permissions());
    #[cfg(unix)]
    builder.permissions(mode.clone().unwrap_or_else(|| {
        // Less the umask, as for any new file.
        std::os::unix::fs::PermissionsExt::from_mode(0o666)
    }));
    let mut temporary = builder.tempfile_in(directory.unwrap_or(Path::new(".")))?;
    #[cfg(unix)]
    if let Some(mode) = mode {
        // All of it, also what the umask has taken, before there is content.
        temporary.as_file().set_permissions(mode)?;
    }
    temporary.write_all(content)?;
    let renamed = if force {
        temporary.persist(&file)
    } else {
        temporary.persist_noclobber(&file)
    };
    renamed.map(|_| true).map_err(|error| error.error)
}

/// The name of the file to replace: where the links end that start at this name.
fn replaced(file: &Path, existing: Option<&Metadata>) -> std::io::Result<PathBuf> {
    if existing.is_some() {
        return file.canonicalize();
    }
    // Nothing is there, so a link points to a name that is still free. A chain
    // that does not end has failed to be looked at already.
    let mut name = file.to_path_buf();
    while let Ok(target) = name.read_link() {
        name = name.parent().unwrap_or(Path::new("")).join(target);
    }
    Ok(name)
}

/// Why there is no picture, and how to get one.
fn no_picture(front: Front, error: &Error, target: Option<&str>, output: Option<&Path>) -> Failure {
    let reason = error.data.as_ref().and_then(|data| data.reason);
    if reason == Some(Refusal::Unsupported) {
        return Failure::failed(format!(
            "refused (unsupported): {}\n{} has the frames and {} checks them. A picture of a \
             web page only comes from the tools of the browser.",
            text::visible(&error.message),
            front.name_of("tree"),
            front.name_of("issues")
        ));
    }
    let mut failure = refused(front, error);
    if error.code == codes::TARGET_NOT_FOUND
        && front == Front::Command
        && output.is_none()
        && let Some(file) = target.filter(|target| looks_like_a_file(target))
    {
        failure.message += &format!(
            "\nIf that is the file to write the picture to, give it as --output {}",
            text::argument(file)
        );
    }
    failure
}

/// Whether a target that no node has was meant as the file for a picture.
fn looks_like_a_file(target: &str) -> bool {
    let file = Path::new(target);
    let is_picture = file
        .extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case("png"));
    // The root directory is not one: a target may start with a slash.
    let directory = file.parent().filter(|path| path.parent().is_some());
    is_picture || directory.is_some_and(Path::is_dir)
}

fn for_a_terminal() -> Failure {
    Failure::usage("a picture is not for a terminal: name a file with --output <FILE>, or pipe it")
}

fn exists(file: &Path) -> Failure {
    Failure::usage(format!(
        "{} exists already; add --force to overwrite it",
        file.display()
    ))
}

fn failure(front: Front, error: ClientError) -> Failure {
    match error {
        ClientError::NoApplication { pid, .. } => {
            let mut message = format!(
                "{error}\nAn application can be inspected if it runs with NATIVANE_INSPECT=1 and \
                 is built with the inspection feature."
            );
            if pid.is_some() {
                let leave = match front {
                    Front::Command => "leave out --pid",
                    Front::Tools => "leave out `pid`, or call `apps`",
                };
                message += &format!(
                    "\nA restarted application has another process id: {leave} to find it."
                );
            }
            if front == Front::Tools {
                // Some agents give a server only a few of their variables.
                let variable = match cfg!(windows) {
                    true => "the LOCALAPPDATA",
                    false => "the XDG_RUNTIME_DIR, or else the TMPDIR,",
                };
                message += &format!(
                    " If one does, this server may look in another directory than it: give the \
                     server {variable} of the application."
                );
            }
            Failure::failed(message)
        }
        ClientError::Several(apps) => several(front, &apps),
        ClientError::Refused(error) => refused(front, &error),
        ClientError::Connection(cause)
            if matches!(
                cause.kind(),
                ErrorKind::UnexpectedEof | ErrorKind::BrokenPipe | ErrorKind::ConnectionReset
            ) =>
        {
            Failure::failed(format!(
                "the application closed the connection before it answered: it may have ended. \
                 An action may still have taken effect. ({cause})"
            ))
        }
        ClientError::Connection(cause)
            if matches!(cause.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) =>
        {
            Failure::failed(format!(
                "the application did not answer in time: it may be stopped or busy. An action \
                 may still take effect. ({cause})"
            ))
        }
        ClientError::Connection(cause)
            if cfg!(windows) && cause.kind() == ErrorKind::PermissionDenied =>
        {
            Failure::failed(format!(
                "the application runs as administrator, and only what does so too can inspect \
                 it. ({cause})"
            ))
        }
        error => {
            let causes = std::iter::successors(error.source(), |&cause| cause.source());
            let causes: String = causes.map(|cause| format!(": {cause}")).collect();
            Failure::failed(text::visible(&format!("{error}{causes}")))
        }
    }
}

fn several(front: Front, apps: &[App]) -> Failure {
    let choose = match front {
        Front::Command => "choose one with --pid <PID>",
        Front::Tools => "give one as the argument `pid`",
    };
    let mut message = format!("several applications are running, {choose}:");
    for app in apps {
        message += &format!("\n  {}", app_line(app));
    }
    Failure::usage(message)
}

/// Process id, program and the titles of the windows.
fn app_line(app: &App) -> String {
    let mut line = app.pid.to_string();
    if let Some(name) = &app.name {
        line += &format!("  {}", text::visible(name));
    }
    for title in &app.titles {
        line += &format!("  {}", text::quoted(title));
    }
    if !app.answers {
        line += "  (does not answer)";
    }
    line
}

/// The application's own words, and what to do about them.
fn refused(front: Front, error: &Error) -> Failure {
    let data = error.data.clone().unwrap_or_default();
    let message = text::visible(&error.message);
    if error.code == codes::TARGET_AMBIGUOUS && !data.paths.is_empty() {
        let paths = data
            .paths
            .iter()
            .map(|path| text::path_argument(front, path));
        let paths: Vec<_> = paths.collect();
        return Failure::failed(format!(
            "{message}\nUse one of these targets:\n  {}",
            paths.join("\n  ")
        ));
    }
    let Some(reason) = data.reason else {
        return Failure::failed(message);
    };
    let tree = front.name_of("tree");
    let (reason, advice) = match reason {
        Refusal::Hidden => (
            "hidden",
            format!(
                "The node or a parent is not shown. Do what shows it first; {tree} marks what is \
                 hidden."
            ),
        ),
        Refusal::Covered => (
            "covered",
            format!(
                "Answer the Dialog as a user would, or close it, a Message with `click` and one of \
                 its buttons, and an OpenDialog or a SaveDialog with `set-value` and a path, or \
                 `close`; {tree} shows what is in it, with the window that it is over as \
                 its owner."
            ),
        ),
        Refusal::Disabled => (
            "disabled",
            format!(
                "Do what enables it first, such as filling in what is required; {tree} marks what \
                 is disabled."
            ),
        ),
        Refusal::Unsupported => (
            "unsupported",
            format!("This control cannot do that; {tree} shows the kind of each node."),
        ),
        Refusal::NotReady => (
            "not_ready",
            "The application has not settled, or the platform has not drawn the window yet. Show \
             the window if it is minimized or on another workspace, and try again. Look at the \
             application's output if it stays so."
                .into(),
        ),
        Refusal::Failed => (
            "failed",
            format!(
                "The message says what could not be done, and {tree} shows what there is now. \
                 If it names nothing to change in the request, look at the application's \
                 output."
            ),
        ),
    };
    Failure::failed(format!("refused ({reason}): {message}\n{advice}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Through the binary this takes as long as the client waits, too long for
    /// a test.
    #[test]
    fn an_application_that_does_not_answer_is_named() {
        for kind in [ErrorKind::WouldBlock, ErrorKind::TimedOut] {
            let failure = failure(Front::Tools, ClientError::Connection(kind.into()));
            let message = failure.message;
            assert!(message.contains("did not answer in time"), "{message}");
            assert!(message.contains("may still take effect"), "{message}");
        }
    }
}
