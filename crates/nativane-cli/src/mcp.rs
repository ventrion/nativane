//! `nativane mcp`: the inspection as tools of the Model Context Protocol, over
//! stdio. Each tool does what a subcommand does, with the same code, and says
//! what that prints. Nothing else may be written to stdout.

use std::sync::Arc;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use nativane_inspect::protocol::{ActionKind, Button};
use rmcp::model::{
    CallToolRequestParams, CallToolResponse, CallToolResult, ContentBlock, Implementation,
    JsonObject, ListToolsResult, PaginatedRequestParams, ServerCapabilities, ServerConfig, Tool,
    ToolAnnotations,
};
use rmcp::service::{RequestContext, ServerInitializeError};
use rmcp::transport::async_rw::AsyncRwTransport;
use rmcp::{ErrorData, RoleServer, ServerHandler, ServiceExt};
use serde::de::{DeserializeOwned, Error as _};
use serde::{Deserialize, Deserializer};
use serde_json::{Value, json};
use tokio::sync::watch;

use crate::order::{self, InOrder, Turn};
use crate::{Cli, Command, Done, FAILED, Failure, Front, Held, run, text};

/// What a model is told about the server, in every conversation.
const INSTRUCTIONS: &str = "Inspects and operates a running Nativane application, one that was \
    started with NATIVANE_INSPECT=1 and built with the inspection feature. Starting it is not \
    part of these tools. After a change of its source, restart it and look again.";

/// Serves until stdin closes.
pub(crate) fn serve() -> Result<(), Failure> {
    let failed = |error: &dyn std::fmt::Display| {
        Failure::failed(text::visible(&format!("cannot serve the tools: {error}")))
    };
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_time()
        .build()
        .map_err(|error| failed(&error))?;
    let (closed, is_closed) = watch::channel(false);
    let served = runtime.block_on(async {
        let (stdin, stdout) = rmcp::transport::stdio();
        let transport = InOrder::new(AsyncRwTransport::new_server(stdin, stdout), closed);
        let server = Server { closed: is_closed };
        match server.serve(transport).await {
            Ok(service) => service.waiting().await.map(drop).map_err(|e| failed(&e)),
            // Closed before anything was asked.
            Err(ServerInitializeError::ConnectionClosed(_)) => Ok(()),
            Err(error) => Err(failed(&error)),
        }
    });
    // A request to an application that does not answer is not waited for.
    runtime.shutdown_background();
    served
}

struct Server {
    /// Whether stdin has closed.
    closed: watch::Receiver<bool>,
}

impl ServerHandler for Server {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build())
            .with_server_info(Implementation::new("nativane", env!("CARGO_PKG_VERSION")))
            .with_instructions(INSTRUCTIONS)
    }

    async fn list_tools(
        &self,
        _: Option<PaginatedRequestParams>,
        _: RequestContext<RoleServer>,
    ) -> Result<ListToolsResult, ErrorData> {
        Ok(ListToolsResult::with_all_items(tools()))
    }

    async fn call_tool(
        &self,
        request: CallToolRequestParams,
        context: RequestContext<RoleServer>,
    ) -> Result<CallToolResponse, ErrorData> {
        let turn = order::turn(&context.extensions);
        let arguments = Value::Object(request.arguments.unwrap_or_default());
        // Only an action changes something, so only it is given up at the end.
        let acts = request.name == "action";
        let (turn, given_up) = self.wait(turn, acts, &context).await;
        if given_up {
            let why = "not run: the client has cancelled the call or closed the connection";
            return Ok(CallToolResult::error(vec![ContentBlock::text(why)]).into());
        }
        let asked = match Asked::parse(&request.name, arguments) {
            Some(Ok(asked)) => asked,
            // As the SDK answers arguments that do not fit.
            Some(Err(why)) => {
                let why = format!("failed to deserialize parameters: {}", text::visible(&why));
                return Ok(CallToolResult::error(vec![ContentBlock::text(why)]).into());
            }
            None => return Err(ErrorData::invalid_params("tool not found", None)),
        };
        // The application may take long, and the server has one thread.
        // The turn goes with the work, and comes back with its result, so that
        // it lasts until the answer is on its way.
        let answered = tokio::task::spawn_blocking(move || (answer(asked), turn)).await;
        let (result, _turn) =
            answered.map_err(|_| ErrorData::internal_error("the tool failed", None))?;
        Ok(result.into())
    }
}

impl Server {
    /// Waits for the turn of a call, unless it is not to be run any more: one
    /// that is cancelled, or one that acts when stdin has closed.
    async fn wait(
        &self,
        mut turn: Option<Turn>,
        acts: bool,
        context: &RequestContext<RoleServer>,
    ) -> (Option<Turn>, bool) {
        let mut closed = self.closed.clone();
        let given_up = async {
            let ended = async {
                // The sender lives as long as the service.
                if !acts || closed.wait_for(|closed| *closed).await.is_err() {
                    std::future::pending::<()>().await;
                }
            };
            tokio::select! {
                () = context.ct.cancelled() => {}
                () = ended => {}
            }
        };
        let given_up = tokio::select! {
            // Also when the turn has come at the same time.
            biased;
            () = given_up => true,
            () = async {
                if let Some(turn) = &mut turn {
                    turn.come().await;
                }
            } => false,
        };
        (turn, given_up)
    }
}

/// A call with arguments that fit.
enum Asked {
    Applications,
    Run(Cli),
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct NoArguments {}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Application {
    #[serde(default, deserialize_with = "whole")]
    pid: Option<u32>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct OfRows {
    target: String,
    rows: Option<String>,
    #[serde(default, deserialize_with = "whole")]
    pid: Option<u32>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct OfScreenshot {
    target: Option<String>,
    #[serde(default, deserialize_with = "whole")]
    pid: Option<u32>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct OfAction {
    target: String,
    #[serde(deserialize_with = "either_spelling")]
    action: ActionKind,
    value: Option<Value>,
    with: Option<String>,
    button: Option<Button>,
    double: Option<bool>,
    #[serde(default, deserialize_with = "whole")]
    pid: Option<u32>,
}

/// An `integer` of JSON Schema, which may be written as a float.
fn whole<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<u32>, D::Error> {
    let Some(number) = Option::<f64>::deserialize(deserializer)? else {
        return Ok(None);
    };
    if number.fract() != 0.0 || !(0.0..=f64::from(u32::MAX)).contains(&number) {
        return Err(D::Error::custom(format!("{number} is no process id")));
    }
    // It is whole and in range.
    Ok(Some(number as u32))
}

/// An action as the protocol names it, or as the command does: `set-value`.
fn either_spelling<'de, D: Deserializer<'de>>(deserializer: D) -> Result<ActionKind, D::Error> {
    let name = String::deserialize(deserializer)?;
    let name = if name == "set-value" {
        "set_value".into()
    } else {
        name
    };
    serde_json::from_value(Value::String(name)).map_err(D::Error::custom)
}

fn read<T: DeserializeOwned>(arguments: Value) -> Result<T, String> {
    serde_json::from_value(arguments).map_err(|error| error.to_string())
}

impl Asked {
    /// `None` if there is no tool of this name.
    fn parse(tool: &str, arguments: Value) -> Option<Result<Asked, String>> {
        let run = |pid, command| {
            Asked::Run(Cli {
                pid,
                json: false,
                front: Front::Tools,
                command,
            })
        };
        Some(match tool {
            "apps" => read::<NoArguments>(arguments).map(|_| Asked::Applications),
            "tree" => read::<Application>(arguments).map(|a| run(a.pid, Command::Tree)),
            "issues" => read::<Application>(arguments).map(|a| run(a.pid, Command::Issues)),
            "node" => read::<OfRows>(arguments).map(|a| {
                run(
                    a.pid,
                    Command::Node {
                        target: a.target,
                        rows: a.rows,
                    },
                )
            }),
            "screenshot" => read::<OfScreenshot>(arguments).map(|a| {
                let command = Command::Screenshot {
                    target: a.target,
                    output: None,
                    force: false,
                };
                run(a.pid, command)
            }),
            "action" => read::<OfAction>(arguments).and_then(|a| Ok(run(a.pid, action(a)?))),
            _ => return None,
        })
    }
}

/// The subcommand that does an action.
fn action(asked: OfAction) -> Result<Command, String> {
    let OfAction {
        target,
        action,
        value,
        with,
        button,
        double,
        pid: _,
    } = asked;
    let is_pointer = matches!(action, ActionKind::Press | ActionKind::Drag);
    if !is_pointer && (with.is_some() || button.is_some())
        || double.is_some() && action != ActionKind::Press
    {
        return Err("`with` and `button` are for press and drag only, `double` for press".into());
    }
    let held = Held { with, button };
    if action.is_input() {
        let mut texts = match value {
            Some(Value::Array(texts)) => texts,
            Some(text) => vec![text],
            None => Vec::new(),
        }
        .into_iter()
        .map(|text| match text {
            Value::String(text) => Ok(text),
            // The notches of a wheel, a digit to type, or a part that has a number.
            Value::Number(number) => Ok(number.to_string()),
            _ => Err("`value` is a string or a list of strings"),
        })
        .collect::<Result<Vec<String>, _>>()?;
        let command = match (action, &mut texts[..]) {
            (ActionKind::Drag, _) => Command::Drag {
                target,
                places: texts,
                held,
            },
            (ActionKind::Key, _) => Command::Key {
                target,
                keys: texts,
            },
            (ActionKind::Wheel, [place, notches]) => Command::Wheel {
                target,
                place: std::mem::take(place),
                notches: std::mem::take(notches),
            },
            (ActionKind::Wheel, _) => {
                return Err("wheel needs a list as `value`: [\"92,12\", \"3\"]".into());
            }
            (_, [text]) => {
                let text = std::mem::take(text);
                match action {
                    ActionKind::Hover => Command::Hover {
                        target,
                        place: text,
                    },
                    ActionKind::Type => Command::Type { target, text },
                    _ => Command::Press {
                        target,
                        place: text,
                        held,
                        double: double == Some(true),
                    },
                }
            }
            _ => return Err(format!("{} needs one string as `value`", action.name())),
        };
        return Ok(command);
    }
    let mut keys: Option<Vec<String>> = None;
    let value = match value {
        None => None,
        Some(Value::Array(texts)) if texts.iter().all(Value::is_string) => {
            let texts = texts.iter().filter_map(Value::as_str).map(Into::into);
            keys = Some(texts.collect());
            None
        }
        Some(Value::String(value)) => Some(value),
        // A model may well send a check mark as what it is.
        Some(value @ (Value::Bool(_) | Value::Number(_))) => Some(value.to_string()),
        Some(_) => return Err("`value` is a string or a list of strings".into()),
    };
    if keys.is_some() && action != ActionKind::SetValue {
        return Err("a list as `value` is for set_value only".into());
    }
    let takes_one = matches!(
        action,
        ActionKind::SetValue | ActionKind::Resize | ActionKind::ScrollTo | ActionKind::Click
    );
    if !takes_one && value.is_some() {
        return Err("`value` is for click, set_value, scroll_to and resize only".into());
    }
    Ok(match action {
        ActionKind::Click => Command::Click {
            target,
            part: value,
        },
        ActionKind::SetValue => Command::SetValue {
            target,
            value: match &mut keys {
                Some(keys) => (!keys.is_empty()).then(|| keys.remove(0)),
                None => Some(value.ok_or("set_value needs `value`")?),
            },
            more: keys.unwrap_or_default(),
        },
        ActionKind::Toggle => Command::Toggle { target },
        ActionKind::Submit => Command::Submit { target },
        ActionKind::Focus => Command::Focus { target },
        ActionKind::ScrollTo => Command::ScrollTo { target, key: value },
        ActionKind::Close => Command::Close { target },
        ActionKind::Resize => Command::Resize {
            target,
            size: value.ok_or("resize needs `value`")?,
        },
        // Each is above.
        _ => return Err(format!("{} is for a NativeHost", action.name())),
    })
}

fn answer(asked: Asked) -> CallToolResult {
    let (done, picture) = match asked {
        Asked::Applications => (run::applications(Front::Tools), false),
        Asked::Run(cli) => (
            run::run(&cli),
            matches!(cli.command, Command::Screenshot { .. }),
        ),
    };
    match done {
        Ok(done) => result(done, picture),
        Err(failure) => CallToolResult::error(vec![ContentBlock::text(failure.message)]),
    }
}

/// What the subcommand prints, to stdout and then to stderr.
fn result(done: Done, picture: bool) -> CallToolResult {
    let mut content = Vec::new();
    let mut said = String::new();
    if picture {
        let png = STANDARD.encode(&done.output);
        content.push(ContentBlock::image(png, "image/png"));
    } else {
        said = String::from_utf8_lossy(&done.output).into_owned();
    }
    said += done.note.as_deref().unwrap_or_default();
    if !said.is_empty() {
        content.push(ContentBlock::text(said.trim_end()));
    } else if content.is_empty() {
        content.push(ContentBlock::text("no windows"));
    }
    // Issues that were found are an answer like any other.
    if done.code == FAILED {
        CallToolResult::error(content)
    } else {
        CallToolResult::success(content)
    }
}

/// The list, which costs every conversation: keep it short.
fn tools() -> Vec<Tool> {
    let target = json!({"type": "string", "description": "id or path, as `tree` prints it"});
    let read = |name, description, properties: Value, required: &[&str]| {
        tool(name, description, properties, required)
            .with_annotations(ToolAnnotations::new().read_only(true).open_world(false))
    };
    let pid = json!({"type": "integer", "description": "only if several applications run"});
    vec![
        read(
            "apps",
            "The running applications: process id, program, window titles.",
            json!({}),
            &[],
        ),
        read(
            "tree",
            "All windows. A line per node, indented by depth: target, kind, text or value, \
             frame `x,y widthxheight`, states.",
            json!({ "pid": pid }),
            &[],
        ),
        read(
            "node",
            "One node and its subtree, with all properties.",
            json!({
                "target": target,
                "rows": {
                    "type": "string",
                    "description": "of a Table or List these rows, not those in view: \"500-599\""
                },
                "pid": pid
            }),
            &["target"],
        ),
        read(
            "issues",
            "Defects the application finds in itself, such as clipped text: target, type, \
             message. Check after each change.",
            json!({ "pid": pid }),
            &[],
        ),
        read(
            "screenshot",
            "PNG of a node, or of the only window. Not every backend can.",
            json!({ "target": target, "pid": pid }),
            &[],
        ),
        tool(
            "action",
            "Operates a control as a user does; answers with its line afterwards.",
            json!({
                "target": target,
                "action": {
                    "type": "string",
                    "enum": ["click", "set_value", "toggle", "submit", "focus", "scroll_to", "close", "resize", "hover", "press", "drag", "wheel", "key", "type"],
                    "description": "submit is Enter in an input or a Table; close and resize are for a window; hover to type give a NativeHost real pointer and key events, to test your own widget"
                },
                "value": {
                    "type": ["string", "array"],
                    "items": { "type": "string" },
                    "description": "set_value: one of the options for a Select or RadioGroup, \"true\" or \"false\" for a Checkbox or Toggle, a number for a Slider, a list of row keys for a Table, the full path or a list of them for an OpenDialog, one for a SaveDialog. scroll_to: a row key, for a Table or List only. click: a part of a NativeHost, which asks the application, or confirm, reject or cancel for a Message. resize: \"400x300\", \"400x\" or \"x300\". hover, press: a place, \"x,y\" in the host or a part; drag: a list of places; wheel: [place, notches]; key: \"Right\", \"Shift+End\" or a list; type: text"
                },
                "with": { "type": "string", "description": "held for press, drag: \"Ctrl+Shift\"" },
                "button": { "type": "string", "enum": ["left", "right"] },
                "double": { "type": "boolean" },
                "pid": pid
            }),
            &["target", "action"],
        )
        .with_annotations(ToolAnnotations::new().open_world(false)),
    ]
}

fn tool(
    name: &'static str,
    description: &'static str,
    properties: Value,
    required: &[&str],
) -> Tool {
    let mut schema = JsonObject::new();
    schema.insert("type".into(), "object".into());
    schema.insert("properties".into(), properties);
    if !required.is_empty() {
        schema.insert("required".into(), required.into());
    }
    schema.insert("additionalProperties".into(), false.into());
    Tool::new(name, description, Arc::new(schema))
}
