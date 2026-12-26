//! `nativane mcp`: the inspection as tools of the Model Context Protocol, over
//! stdio. Each tool does what a subcommand does, with the same code, and says
//! what that prints. Nothing else may be written to stdout.

use std::sync::Arc;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use nativane_inspect::protocol::ActionKind;
use rmcp::model::{
    CallToolRequestParams, CallToolResponse, CallToolResult, ContentBlock, Implementation,
    JsonObject, ListToolsResult, PaginatedRequestParams, ServerCapabilities, ServerConfig, Tool,
    ToolAnnotations,
};
use rmcp::service::{RequestContext, ServerInitializeError};
use rmcp::{ErrorData, RoleServer, ServerHandler, ServiceExt};
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

use crate::{Cli, Command, Done, FAILED, Failure, Front, run, text};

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
    let served = runtime.block_on(async {
        match Server.serve(rmcp::transport::stdio()).await {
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

struct Server;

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
        _: RequestContext<RoleServer>,
    ) -> Result<CallToolResponse, ErrorData> {
        let arguments = Value::Object(request.arguments.unwrap_or_default());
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
        let answered = tokio::task::spawn_blocking(move || answer(asked)).await;
        let result = answered.map_err(|_| ErrorData::internal_error("the tool failed", None))?;
        Ok(result.into())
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
    pid: Option<u32>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct OfNode {
    target: String,
    pid: Option<u32>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct OfScreenshot {
    target: Option<String>,
    pid: Option<u32>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct OfAction {
    target: String,
    action: ActionKind,
    value: Option<Value>,
    pid: Option<u32>,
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
            "node" => {
                read::<OfNode>(arguments).map(|a| run(a.pid, Command::Node { target: a.target }))
            }
            "screenshot" => read::<OfScreenshot>(arguments).map(|a| {
                let command = Command::Screenshot {
                    target: a.target,
                    output: None,
                    force: false,
                };
                run(a.pid, command)
            }),
            "action" => read::<OfAction>(arguments)
                .and_then(|a| Ok(run(a.pid, action(a.target, a.action, a.value)?))),
            _ => return None,
        })
    }
}

/// The subcommand that does an action.
fn action(target: String, action: ActionKind, value: Option<Value>) -> Result<Command, String> {
    let value = match value {
        None => None,
        Some(Value::String(value)) => Some(value),
        // A model may well send a check mark as what it is.
        Some(value @ (Value::Bool(_) | Value::Number(_))) => Some(value.to_string()),
        Some(_) => return Err("`value` is a string".into()),
    };
    if action != ActionKind::SetValue && value.is_some() {
        return Err("`value` is for set_value only".into());
    }
    Ok(match action {
        ActionKind::Click => Command::Click { target },
        ActionKind::SetValue => Command::SetValue {
            target,
            value: value.ok_or("set_value needs `value`")?,
        },
        ActionKind::Toggle => Command::Toggle { target },
        ActionKind::Submit => Command::Submit { target },
        ActionKind::Focus => Command::Focus { target },
        ActionKind::Close => Command::Close { target },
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
            json!({ "target": target, "pid": pid }),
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
                    "enum": ["click", "set_value", "toggle", "submit", "focus", "close"],
                    "description": "submit is Enter in an input; close closes a window"
                },
                "value": {
                    "type": "string",
                    "description": "set_value only; \"true\" or \"false\" for a Checkbox"
                },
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
