//! `nativane`: the command-line client of the inspection, section 7 of the
//! architecture document.
//!
//! Results go to stdout, everything else to stderr. The command never prompts,
//! because agents run it without a terminal.

// Without the tools some of what is shared is not used.
#![cfg_attr(not(feature = "mcp"), allow(dead_code))]

#[cfg(feature = "mcp")]
mod mcp;
#[cfg(feature = "mcp")]
mod order;
mod run;
mod skill;
mod text;

use std::io::{ErrorKind, Write};
use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Parser, Subcommand};
use nativane_inspect::protocol::Button;

/// `issues` has found some.
const ISSUES_FOUND: u8 = 1;
/// The command line has to change.
const WRONG_USAGE: u8 = 2;
/// Anything else that did not succeed.
const FAILED: u8 = 3;

const HELP: &str = "\
The application must run with NATIVANE_INSPECT=1 and be built with the inspection
feature. A target is the id or the path of a node, as `nativane tree` prints it.

Exit codes:
  0  success
  1  issues found (`issues` only)
  2  wrong usage: the command line has to change, also to choose with --pid
     among several applications
  3  failed: no application, no such node, a refused action or any other error";

const SET_VALUE_HELP: &str = "\
A value that starts with `-` goes behind `--`, or it may be taken for an option:
  nativane set-value name -- --help
So do several keys of a Table if any of them starts with `-`:
  nativane set-value files -- -a -b";

const TREE_HELP: &str = "\
A Window that is `sized-by-platform` asks for another width or height than its
frame has. In a web page the element with the application decides the size, so
this is no defect.";

const RESIZE_HELP: &str = "\
It does what a user does: the platform decides, a window is never smaller than
its content needs, and the line that is printed has the size it got. A part left
out keeps what there is. In a web page the page decides, so it is refused there.

Examples:
  nativane resize main 400x600               narrow and tall
  nativane resize main 1200x                 wider, as high as before";

const INPUT_HELP: &str = "\
The widget gets this as from a user, but only within the application: the real
pointer does not move, and nothing stays pressed. Keys need the focus in the
host, which `focus` or a press gives. Not every backend can; `tree --json` has
`host_input` among its capabilities then.

Examples:
  nativane press level 92,12                 at this place of the host
  nativane press stars 4 --double            in the middle of the part `4`
  nativane drag level 10,12 92,12            more places make a way with corners
  nativane drag level 10,12 -- -5,12         a place that starts with `-`
  nativane wheel level 92,12 -3              three notches up
  nativane key level Right Right Shift+End
  nativane type level 12.5";

const SCREENSHOT_HELP: &str = "\
Examples:
  nativane screenshot -o window.png          the only window
  nativane screenshot submit -o submit.png   the node `submit`";

#[cfg(feature = "mcp")]
const MCP_HELP: &str = "\
The server is for an agent, which starts it: it reads requests from stdin and
ends when that closes. It offers the tools apps, tree, node, issues, screenshot
and action. In the configuration of the agent:
  {\"mcpServers\": {\"nativane\": {\"command\": \"nativane\", \"args\": [\"mcp\"]}}}";

/// Look at and operate a running Nativane application.
#[derive(Debug, Parser)]
#[command(name = "nativane", version, after_help = HELP)]
struct Cli {
    /// The application to use, by process id; needed if several are running
    #[arg(long, global = true, value_name = "PID")]
    pid: Option<u32>,
    /// Print the result of the protocol as JSON on one line
    #[arg(long, global = true)]
    json: bool,
    /// Who the messages are written for.
    #[arg(skip)]
    front: Front,
    #[command(subcommand)]
    command: Command,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// All windows with their nodes
    #[command(after_help = TREE_HELP)]
    Tree,
    /// One node with its subtree and all their properties
    #[command(after_help = TREE_HELP)]
    Node {
        target: String,
        /// Of a Table or List these rows, not those in view, counted from 0: `500-599`,
        /// at most 1000
        #[arg(long, value_name = "FIRST-LAST", value_parser = rows)]
        rows: Option<String>,
    },
    /// The defects the application finds in itself; exit code 1 if there are any
    Issues,
    /// Click a control, or answer a Message; for a part of a NativeHost it asks the application,
    /// and `press` tests the widget itself
    Click {
        target: String,
        /// Of a NativeHost the name of a part; of a Message `confirm`, `reject` or `cancel`
        #[arg(allow_hyphen_values = true)]
        part: Option<String>,
    },
    /// Replace the content of a control; one of the options for a Select or RadioGroup, `true`
    /// or `false` for a Checkbox or Toggle, a number for a Slider, the keys of the rows to
    /// select for a Table, the full paths to choose for an OpenDialog, one for a SaveDialog
    #[command(after_help = SET_VALUE_HELP)]
    SetValue {
        target: String,
        /// Always there on a command line. A tool can also select nothing.
        #[arg(allow_hyphen_values = true, required = true)]
        value: Option<String>,
        /// For a Table or an OpenDialog that takes several
        more: Vec<String>,
    },
    /// Change a check mark to the other state
    Toggle { target: String },
    /// Confirm an input or the selected rows, like the Enter key
    Submit { target: String },
    /// Give a node the keyboard focus
    Focus { target: String },
    /// Scroll until a node is in view, or the row of a Table or List with this key
    ScrollTo {
        target: String,
        /// Of a record, as `tree` prints it
        key: Option<String>,
    },
    /// Ask a window to close, like its close button, or cancel an OpenDialog or a SaveDialog
    Close { target: String },
    /// Change the size of a window, like dragging its border
    #[command(after_help = RESIZE_HELP)]
    Resize {
        target: String,
        /// The content area in logical pixels: `400x300`, `400x` or `x300`
        #[arg(value_name = "WIDTH>x<HEIGHT", value_parser = size)]
        size: String,
    },
    /// Move the pointer over the widget in a NativeHost, where it stays
    #[command(after_help = INPUT_HELP)]
    Hover {
        target: String,
        /// `x,y` from the top left corner of the host, or the name of a part
        place: String,
    },
    /// Press and release a button of the pointer in a NativeHost, as a user does
    #[command(after_help = INPUT_HELP)]
    Press {
        target: String,
        /// `x,y` from the top left corner of the host, or the name of a part
        place: String,
        #[command(flatten)]
        held: Held,
        /// A double click
        #[arg(long)]
        double: bool,
    },
    /// Press a button in a NativeHost, move to the other places and release it
    #[command(after_help = INPUT_HELP)]
    Drag {
        target: String,
        /// Two or more; only the first one has to be in the host
        #[arg(required = true, num_args = 2.., value_name = "PLACE")]
        places: Vec<String>,
        #[command(flatten)]
        held: Held,
    },
    /// Turn the wheel over the widget in a NativeHost
    #[command(after_help = INPUT_HELP)]
    Wheel {
        target: String,
        /// `x,y` from the top left corner of the host, or the name of a part
        place: String,
        /// How far, down; below 0 up
        #[arg(allow_hyphen_values = true)]
        notches: String,
    },
    /// Press keys while the focus is in a NativeHost, such as `Right` or `Shift+End`
    #[command(after_help = INPUT_HELP)]
    Key {
        target: String,
        #[arg(required = true, value_name = "KEY")]
        keys: Vec<String>,
    },
    /// Type a text while the focus is in a NativeHost
    #[command(after_help = INPUT_HELP)]
    Type {
        target: String,
        #[arg(allow_hyphen_values = true)]
        text: String,
    },
    /// A PNG picture of a node, or of the only window
    #[command(after_help = SCREENSHOT_HELP)]
    Screenshot {
        target: Option<String>,
        /// Where to write it; needed if stdout is a terminal
        #[arg(long, short, value_name = "FILE")]
        output: Option<PathBuf>,
        /// Overwrite the file if it exists
        #[arg(long, requires = "output")]
        force: bool,
    },
    /// The skill for coding agents in this project: what there is, or `install` it
    Skill {
        #[command(subcommand)]
        command: Option<skill::SkillCommand>,
    },
    #[cfg(feature = "mcp")]
    /// Serve the inspection as tools of the Model Context Protocol, over stdio
    #[command(after_help = MCP_HELP)]
    Mcp,
}

/// What is held while the pointer does something.
#[derive(Debug, Default, clap::Args)]
struct Held {
    /// Keys to hold meanwhile: `Shift`, `Ctrl` or `Alt`, joined with `+`
    #[arg(long, value_name = "KEYS")]
    with: Option<String>,
    /// The button of the pointer
    #[arg(long, value_name = "BUTTON", value_parser = button)]
    button: Option<Button>,
}

/// Who reads what is said: a person or an agent at a shell, or a model that
/// has the tools of the server.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Front {
    #[default]
    Command,
    Tools,
}

impl Front {
    /// How to name the subcommand or the tool of this name.
    fn name_of(self, name: &str) -> String {
        match self {
            Front::Command => format!("`nativane {name}`"),
            Front::Tools => format!("the `{name}` tool"),
        }
    }
}

/// A command that has done its work.
#[derive(Debug, Default)]
struct Done {
    /// The result, for stdout.
    output: Vec<u8>,
    /// What else there is to say, for stderr.
    note: Option<String>,
    /// The exit code.
    code: u8,
}

impl Done {
    /// Adds a line to what goes to stderr.
    fn add_note(&mut self, line: String) {
        let note = self.note.take().map(|note| note + "\n");
        self.note = Some(note.unwrap_or_default() + &line);
    }
}

/// Why a command has not done its work.
#[derive(Debug)]
struct Failure {
    code: u8,
    message: String,
}

impl Failure {
    fn usage(message: impl Into<String>) -> Failure {
        Failure {
            code: WRONG_USAGE,
            message: message.into(),
        }
    }

    fn failed(message: impl Into<String>) -> Failure {
        Failure {
            code: FAILED,
            message: message.into(),
        }
    }
}

fn button(value: &str) -> Result<Button, &'static str> {
    match value {
        "left" => Ok(Button::Left),
        "right" => Ok(Button::Right),
        _ => Err("a button is `left` or `right`"),
    }
}

/// A size as `resize` takes it, as it is sent to the application.
fn size(value: &str) -> Result<String, &'static str> {
    nativane_inspect::protocol::parse_size(value)
        .map(|_| value.to_owned())
        .ok_or("a size is `400x300`, `400x` or `x300`, in logical pixels above 0")
}

/// Rows as `node` takes them, as they are sent to the application.
fn rows(value: &str) -> Result<String, &'static str> {
    nativane_inspect::protocol::parse_rows(value)
        .map(|_| value.to_owned())
        .ok_or("rows are `500-599` or `500`, counted from 0, and at most 1000")
}

fn main() -> ExitCode {
    let cli = match Cli::try_parse() {
        Ok(cli) => cli,
        // Also `--help` and `--version`.
        Err(error) => {
            let error = if error.use_stderr() {
                harmless(error)
            } else {
                error
            };
            // There is nobody to tell that the message cannot be written.
            let _ = error.print();
            let code = if error.use_stderr() { WRONG_USAGE } else { 0 };
            return ExitCode::from(code);
        }
    };
    let result = match cli.command {
        #[cfg(feature = "mcp")]
        Command::Mcp if cli.pid.is_some() || cli.json => Err(Failure::usage(
            "`mcp` takes no --pid and no --json: the tools have the argument `pid`",
        )),
        #[cfg(feature = "mcp")]
        Command::Mcp => mcp::serve().map(|()| Done::default()),
        Command::Skill { .. } if cli.pid.is_some() => Err(Failure::usage(
            "`skill` takes no --pid: it is about the project, not an application",
        )),
        Command::Skill { ref command } => skill::run(command.as_ref(), cli.json),
        _ => run::run(&cli),
    };
    match result {
        Ok(done) => {
            if let Err(error) = write(&done.output) {
                say(&format!("cannot write the result: {error}"));
                return ExitCode::from(FAILED);
            }
            if let Some(note) = done.note {
                say(&note);
            }
            ExitCode::from(done.code)
        }
        Err(failure) => {
            say(&failure.message);
            ExitCode::from(failure.code)
        }
    }
}

/// The error without what the arguments that it repeats could do to a terminal.
/// clap writes them as they are, so it reads the command line a second time,
/// with the arguments written out as all text of an application is.
fn harmless(error: clap::Error) -> clap::Error {
    let written = std::env::args_os().map(|argument| text::visible(&argument.to_string_lossy()));
    // Only an argument that is not UTF-8 can be accepted now, and clap does not
    // repeat one that it refuses for that.
    Cli::try_parse_from(written).err().unwrap_or(error)
}

/// Writes to stdout. A reader that has had enough, as `head` has, is no error.
fn write(bytes: &[u8]) -> std::io::Result<()> {
    let mut output = std::io::stdout().lock();
    match output.write_all(bytes).and_then(|()| output.flush()) {
        Err(error) if error.kind() == ErrorKind::BrokenPipe => Ok(()),
        result => result,
    }
}

/// Writes to stderr, without the panic of `eprintln!` if that is closed.
fn say(message: &str) {
    let _ = writeln!(std::io::stderr(), "nativane: {message}");
}
