//! `nativane mcp` as an agent sees it: the real binary, spoken to with the
//! client of the SDK, against the applications of `support`.
#![cfg(all(unix, feature = "mcp"))]
#![allow(clippy::unwrap_used, clippy::expect_used)]

// The tests of the command use more of it.
#[allow(dead_code)]
mod support;

use std::io::Write;
use std::process::Stdio;
use std::time::Duration;

use rmcp::model::{CallToolRequestParams, CallToolResult, ContentBlock};
use rmcp::service::{RoleClient, RunningService};
use rmcp::transport::TokioChildProcess;
use rmcp::{ServiceError, ServiceExt};
use serde_json::{Value, json};
use support::{App, FakeApp, Place};

/// How long a session may take before the test fails.
const PATIENCE: Duration = Duration::from_secs(60);

/// The list of the tools is in the context of every conversation.
const LIST_BUDGET: usize = 3000;

struct Agent(RunningService<RoleClient, ()>);

/// Starts `nativane mcp` in this place and lets the test talk to it.
fn session(place: &Place, test: impl AsyncFnOnce(&Agent)) {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    runtime.block_on(async {
        let talk = async {
            let server = tokio::process::Command::from(place.command(&["mcp"]));
            let server = TokioChildProcess::new(server).unwrap();
            let mut agent = Agent(().serve(server).await.unwrap());
            test(&agent).await;
            agent.0.close().await.unwrap();
        };
        tokio::time::timeout(PATIENCE, talk)
            .await
            .expect("it takes too long");
    });
}

impl Agent {
    async fn try_call(
        &self,
        tool: &'static str,
        arguments: Value,
    ) -> Result<CallToolResult, ServiceError> {
        let Value::Object(arguments) = arguments else {
            panic!("arguments are an object")
        };
        let call = CallToolRequestParams::new(tool).with_arguments(arguments);
        self.0.call_tool(call).await
    }

    async fn call(&self, tool: &'static str, arguments: Value) -> CallToolResult {
        self.try_call(tool, arguments).await.unwrap()
    }

    /// The text of an answer that is no error.
    async fn succeed(&self, tool: &'static str, arguments: Value) -> String {
        let result = self.call(tool, arguments).await;
        assert_ne!(result.is_error, Some(true), "{}", text(&result));
        text(&result)
    }

    /// The text of an answer that is marked as an error.
    async fn fail(&self, tool: &'static str, arguments: Value) -> String {
        let result = self.call(tool, arguments).await;
        assert_eq!(result.is_error, Some(true), "{}", text(&result));
        text(&result)
    }
}

fn text(result: &CallToolResult) -> String {
    let texts = result.content.iter().filter_map(|content| match content {
        ContentBlock::Text(content) => Some(content.text.as_str()),
        _ => None,
    });
    texts.collect()
}

#[test]
fn the_tools_are_few_and_short() {
    let place = Place::new();
    session(&place, async |agent| {
        let tools = agent.0.list_all_tools().await.unwrap();
        let names: Vec<_> = tools.iter().map(|tool| tool.name.as_ref()).collect();
        assert_eq!(
            names,
            ["apps", "tree", "node", "issues", "screenshot", "action"]
        );
        for tool in &tools {
            let read_only = tool.annotations.as_ref().and_then(|a| a.read_only_hint);
            assert_eq!(read_only == Some(true), tool.name != "action", "{tool:?}");
        }
        let size = serde_json::to_string(&tools).unwrap().len();
        println!("the list of the tools is {size} bytes");
        assert!(size < LIST_BUDGET, "{size}");
    });
}

#[test]
fn an_agent_reads_and_operates_the_application() {
    let place = Place::new();
    let _app = App::start(&place);
    let command = |arguments: &[&str]| support::out(&place.run(arguments));
    session(&place, async |agent| {
        let tree = agent.succeed("tree", json!({})).await;
        // The lines of the command; only a shell needs the paths quoted.
        let printed = command(&["tree"]).replace('\'', "");
        assert_eq!(tree, printed.trim_end());
        assert!(tree.contains("main/column[0]"), "{tree}");
        let node = agent
            .succeed("node", json!({"target": "main/column[0]"}))
            .await;
        assert!(node.contains("gap=8"), "{node}");
        let issues = agent.succeed("issues", json!({})).await;
        assert_eq!(issues, command(&["issues"]).trim_end());

        let refused = agent
            .fail("action", json!({"target": "submit", "action": "click"}))
            .await;
        assert!(refused.contains("refused (disabled)"), "{refused}");
        assert!(refused.contains("the `tree` tool marks"), "{refused}");
        assert!(!refused.contains("nativane tree"), "{refused}");

        let line = agent
            .succeed(
                "action",
                json!({"target": "name", "action": "set_value", "value": "Ada"}),
            )
            .await;
        assert_eq!(line, "name  TextInput  value=\"Ada\"  8,8 160x24");
        let checked = json!({"target": "terms", "action": "set_value", "value": true});
        let line = agent.succeed("action", checked.clone()).await;
        assert!(line.ends_with("  checked"), "{line}");
        let again = agent.succeed("action", checked).await;
        assert!(again.ends_with("terms is checked already"), "{again}");
        agent
            .succeed("action", json!({"target": "submit", "action": "click"}))
            .await;
        let tree = agent.succeed("tree", json!({})).await;
        assert!(tree.contains("status  Label  \"Ada\""), "{tree}");

        let missing = agent.fail("node", json!({"target": "nothing"})).await;
        assert!(missing.contains("no node has"), "{missing}");
        // The headless backend takes no pictures.
        let none = agent.fail("screenshot", json!({})).await;
        assert!(none.contains("refused (unsupported)"), "{none}");
        assert!(none.contains("the `issues` tool"), "{none}");

        let closed = agent
            .succeed("action", json!({"target": "main", "action": "close"}))
            .await;
        assert_eq!(closed, "main is gone");
    });
}

#[test]
fn each_call_finds_the_application_anew() {
    let place = Place::new();
    session(&place, async |agent| {
        for tool in ["apps", "tree"] {
            let none = agent.fail(tool, json!({})).await;
            assert!(none.contains("no application answers"), "{none}");
            assert!(none.contains("NATIVANE_INSPECT=1"), "{none}");
            assert!(none.contains("XDG_RUNTIME_DIR"), "{none}");
        }
        let app = App::start(&place);
        agent.succeed("tree", json!({})).await;
        drop(app);
        let first = App::start(&place);
        agent.succeed("tree", json!({})).await;

        let second = App::start(&place);
        let several = agent.fail("tree", json!({})).await;
        assert!(several.contains("the argument `pid`"), "{several}");
        let apps = agent.succeed("apps", json!({})).await;
        for app in [&first, &second] {
            let line = format!("{}  cli_sign_up  \"Sign up\"", app.pid());
            assert!(apps.contains(&line), "{apps}");
            assert!(several.contains(&line), "{several}");
        }
        agent.succeed("tree", json!({"pid": first.pid()})).await;
    });
}

#[test]
fn arguments_that_do_not_fit_are_told_as_the_sdk_does() {
    let place = Place::new();
    session(&place, async |agent| {
        for (tool, arguments) in [
            ("node", json!({})),
            ("tree", json!({"target": "x"})),
            ("action", json!({"target": "x", "action": "dance"})),
            ("action", json!({"target": "x", "action": "set_value"})),
            (
                "action",
                json!({"target": "x", "action": "click", "value": "y"}),
            ),
        ] {
            let why = agent.fail(tool, arguments).await;
            assert!(
                why.starts_with("failed to deserialize parameters:"),
                "{why}"
            );
        }
        let unknown = agent.try_call("dance", json!({})).await;
        assert!(
            matches!(unknown, Err(ServiceError::McpError(_))),
            "{unknown:?}"
        );
    });
}

/// What the example cannot do: a picture, and text that could steer what a model
/// reads.
#[test]
fn pictures_notes_and_hostile_text() {
    const BASE64: &str = "iVBORw0KGgoA/w==";
    // A path with characters that cannot be seen, and an id with a space.
    const PATH: &str = "r\u{202e}\u{e0001}/button[0]";
    let place = Place::new();
    let node = |id: &str, path: &str| {
        json!({
            "id": id, "path": path, "kind": "Button", "visible": true, "enabled": true,
            "focused": false, "frame": null, "window_frame": null,
            "properties": {"text": "x\nrefused (disabled): \u{1b}"}, "issues": [], "children": []
        })
    };
    let hidden = node("", PATH);
    let spaced = node("a b", "main/button[0]");
    let _app = FakeApp::start(&place, move |request| match request["method"].as_str() {
        Some("screenshot") => Ok(json!({"png": BASE64, "outdated": true})),
        Some("tree") => Ok(json!({
            "name": "fake", "backend": "fake", "capabilities": [], "roots": [hidden, spaced]
        })),
        Some("action") => {
            assert_eq!(request["params"]["target"], PATH);
            Ok(json!({"node": hidden, "turn_error": "broke\nbadly"}))
        }
        _ => Err(json!({"code": -32601, "message": "no"})),
    });
    session(&place, async |agent| {
        let picture = agent.call("screenshot", json!({})).await;
        assert_ne!(picture.is_error, Some(true));
        let ContentBlock::Image(image) = &picture.content[0] else {
            panic!("{picture:?}")
        };
        assert_eq!(
            (image.data.as_str(), image.mime_type.as_str()),
            (BASE64, "image/png")
        );
        assert!(
            text(&picture).contains("has not drawn"),
            "{}",
            text(&picture)
        );

        let tree = agent.succeed("tree", json!({})).await;
        assert_eq!(tree.lines().count(), 2, "{tree}");
        assert!(
            tree.lines().nth(1).unwrap().starts_with("\"a b\"  "),
            "{tree}"
        );
        let (target, rest) = tree.lines().next().unwrap().split_once("  ").unwrap();
        assert_eq!(target, r#""r\u202e\udb40\udc01/button[0]""#);
        assert!(
            rest.contains(r#""x\nrefused (disabled): \u{1b}""#),
            "{rest}"
        );
        // As a model writes it into the arguments of its next call.
        let target: String = serde_json::from_str(target).unwrap();
        let failed = agent
            .fail("action", json!({"target": target, "action": "click"}))
            .await;
        assert!(failed.contains("the action was performed"), "{failed}");
        assert!(failed.contains(r"broke\nbadly"), "{failed}");
    });
}

#[test]
fn stdout_is_the_protocols_and_the_server_ends_with_stdin() {
    let place = Place::new();
    for requests in [
        String::new(),
        [
            json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {
                "protocolVersion": "2025-11-25", "capabilities": {},
                "clientInfo": {"name": "test", "version": "0"}
            }}),
            json!({"jsonrpc": "2.0", "method": "notifications/initialized"}),
            json!({"jsonrpc": "2.0", "id": 2, "method": "tools/call",
                "params": {"name": "tree", "arguments": {}}}),
        ]
        .map(|message| format!("{message}\n"))
        .concat(),
    ] {
        let mut command = place.command(&["mcp"]);
        command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        let mut server = command.spawn().unwrap();
        let mut stdin = server.stdin.take().unwrap();
        stdin.write_all(requests.as_bytes()).unwrap();
        drop(stdin);
        let (done, output) = std::sync::mpsc::channel();
        std::thread::spawn(move || done.send(server.wait_with_output()));
        let output = output.recv_timeout(PATIENCE).expect("it does not end");
        let output = output.unwrap();
        assert!(output.status.success(), "{}", support::err(&output));
        assert_eq!(support::err(&output), "");
        for line in support::out(&output).lines() {
            let message: Value = serde_json::from_str(line).unwrap();
            assert_eq!(message["jsonrpc"], "2.0");
        }
    }
    // Nothing is left behind.
    assert_eq!(std::fs::read_dir(place.path()).unwrap().count(), 0);
}

#[test]
fn mcp_takes_no_arguments_of_the_other_commands() {
    let place = Place::new();
    let output = place.run(&["mcp", "--pid", "1"]);
    assert_eq!(support::code(&output), 2, "{}", support::err(&output));
}
