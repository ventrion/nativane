//! `nativane mcp` as an agent sees it: the real binary, spoken to with the
//! client of the SDK, against the applications of `support`.
#![cfg(feature = "mcp")]
#![allow(clippy::unwrap_used, clippy::expect_used)]

// The tests of the command use more of it.
#[allow(dead_code)]
mod support;

use std::io::{BufRead, BufReader, Write};
use std::process::{Child, ChildStdin, Stdio};
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Mutex};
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

/// `nativane mcp` spoken to line by line, to write several requests at once.
struct Raw {
    server: Child,
    stdin: Option<ChildStdin>,
    stdout: Receiver<Value>,
}

impl Raw {
    fn start(place: &Place) -> Raw {
        let mut command = place.command(&["mcp"]);
        command.stdin(Stdio::piped()).stdout(Stdio::piped());
        let mut server = command.spawn().unwrap();
        let stdin = server.stdin.take();
        let output = BufReader::new(server.stdout.take().unwrap());
        let (line, stdout) = mpsc::channel();
        std::thread::spawn(move || {
            for text in output.lines().map_while(Result::ok) {
                let _ = line.send(serde_json::from_str(&text).unwrap());
            }
        });
        let mut raw = Raw {
            server,
            stdin,
            stdout,
        };
        raw.write(&[initialize(), initialized()]);
        assert_eq!(raw.read()["id"], 0);
        raw
    }

    /// Writes the messages at once.
    fn write(&mut self, messages: &[Value]) {
        let lines: String = messages.iter().map(|m| format!("{m}\n")).collect();
        let stdin = self.stdin.as_mut().unwrap();
        stdin.write_all(lines.as_bytes()).unwrap();
    }

    fn read(&self) -> Value {
        self.stdout.recv_timeout(PATIENCE).expect("no answer")
    }

    /// Waits for the server to end by itself.
    fn end(mut self) {
        self.stdin = None;
        // Its stdout closes when it ends.
        let ended = self.stdout.recv_timeout(PATIENCE);
        assert!(
            matches!(ended, Err(mpsc::RecvTimeoutError::Disconnected)),
            "{ended:?}"
        );
        assert!(self.server.wait().unwrap().success());
    }
}

impl Drop for Raw {
    fn drop(&mut self) {
        let _ = self.server.kill();
        let _ = self.server.wait();
    }
}

fn initialize() -> Value {
    json!({"jsonrpc": "2.0", "id": 0, "method": "initialize", "params": {
        "protocolVersion": "2025-11-25", "capabilities": {},
        "clientInfo": {"name": "test", "version": "0"}
    }})
}

fn initialized() -> Value {
    json!({"jsonrpc": "2.0", "method": "notifications/initialized"})
}

fn call(id: u32, tool: &str, arguments: Value) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "method": "tools/call",
        "params": {"name": tool, "arguments": arguments}})
}

fn ping(id: u32) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "method": "ping"})
}

/// An application that answers no `tree` until the test lets it, and tells of
/// every request.
fn slow_app(place: &Place) -> (mpsc::Sender<()>, Receiver<String>) {
    let (release, held) = mpsc::channel::<()>();
    let (asked, requests) = mpsc::channel();
    let held = Arc::new(Mutex::new(held));
    FakeApp::start(place, move |request| {
        let method = request["method"].as_str().unwrap().to_string();
        let _ = asked.send(method.clone());
        if method != "tree" {
            return Err(json!({"code": -32601, "message": "no"}));
        }
        // Once the test is over, nothing holds it.
        let _ = held.lock().unwrap().recv();
        Ok(json!({"name": "slow", "backend": "fake", "capabilities": [], "roots": []}))
    });
    (release, requests)
}

/// The configuration that the skill for coding agents shows.
#[test]
fn the_configuration_of_the_skill_starts_the_server() {
    let file = concat!(env!("CARGO_MANIFEST_DIR"), "/../../docs/reference/mcp.json");
    let config: Value = serde_json::from_str(&std::fs::read_to_string(file).unwrap()).unwrap();
    let server = &config["mcpServers"]["nativane"];
    assert_eq!(server["command"], "nativane");
    assert_eq!(server["args"], json!(["mcp"]));
    session(&Place::new(), async |agent| {
        let tools = agent.0.list_all_tools().await.unwrap();
        assert!(tools.iter().any(|tool| tool.name == "issues"));
    });
}

#[test]
fn calls_take_effect_in_the_order_in_which_they_arrive() {
    let place = Place::new();
    let _app = App::start(&place);
    let mut server = Raw::start(&place);
    server.write(&[call(
        1,
        "action",
        json!({"target": "terms", "action": "toggle"}),
    )]);
    server.read();
    for round in 0..50 {
        let (first, name) = (10 * round + 10, format!("name {round}"));
        server.write(&[
            call(
                first,
                "action",
                json!({"target": "name", "action": "set_value", "value": name}),
            ),
            // The command's spelling of another action would do as well.
            call(
                first + 1,
                "action",
                json!({"target": "submit", "action": "click"}),
            ),
            call(first + 2, "node", json!({"target": "status"})),
        ]);
        for id in first..first + 3 {
            let response = server.read();
            assert_eq!(response["id"], id, "{response}");
            if id == first + 2 {
                let line = response["result"]["content"][0]["text"].as_str().unwrap();
                assert!(line.contains(&format!("\"{name}\"")), "{round}: {line}");
            }
        }
    }
    server.end();
}

#[test]
fn a_cancelled_call_that_waits_is_not_run() {
    let place = Place::new();
    let (release, requests) = slow_app(&place);
    let mut server = Raw::start(&place);
    server.write(&[
        call(1, "tree", json!({})),
        call(2, "action", json!({"target": "x", "action": "click"})),
        json!({"jsonrpc": "2.0", "method": "notifications/cancelled",
            "params": {"requestId": 2}}),
        ping(3),
    ]);
    // What was written before the ping has been read.
    assert_eq!(server.read()["id"], 3);
    assert_eq!(requests.recv_timeout(PATIENCE).unwrap(), "tree");
    release.send(()).unwrap();
    drop(release);
    assert_eq!(server.read()["id"], 1);
    server.write(&[call(4, "tree", json!({}))]);
    loop {
        if server.read()["id"] == 4 {
            break;
        }
    }
    server.end();
    let asked: Vec<_> = requests.try_iter().collect();
    assert_eq!(asked, ["tree"]);
}

#[test]
fn an_application_that_does_not_answer_holds_up_neither_ping_nor_the_end() {
    let place = Place::new();
    let (_held, requests) = slow_app(&place);
    let mut server = Raw::start(&place);
    server.write(&[
        call(1, "tree", json!({})),
        call(2, "action", json!({"target": "x", "action": "click"})),
        ping(3),
    ]);
    assert_eq!(server.read()["id"], 3);
    assert_eq!(requests.recv_timeout(PATIENCE).unwrap(), "tree");
    // The end of stdin: what has not begun is not run, and is answered as such.
    server.stdin = None;
    let response = server.read();
    assert_eq!(response["id"], 2, "{response}");
    assert_eq!(response["result"]["isError"], true, "{response}");
    server.end();
    let asked: Vec<_> = requests.try_iter().collect();
    assert_eq!(asked, [""; 0]);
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
        // As the command spells it.
        let spelled = json!({"target": "name", "action": "set-value", "value": "Ada"});
        agent.succeed("action", spelled).await;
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

        let resize = |value| json!({"target": "main", "action": "resize", "value": value});
        let line = agent.succeed("action", resize("600x")).await;
        assert!(
            line.starts_with("main  Window") && line.contains("0,0 600x"),
            "{line}"
        );
        let wrong = agent.fail("action", resize("wide")).await;
        assert!(wrong.contains("\"400x300\""), "{wrong}");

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
            assert!(none.contains(support::PLACE), "{none}");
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
        // A whole number may be written as a float.
        let pid = f64::from(first.pid());
        agent.succeed("tree", json!({"pid": pid})).await;
        let gone = agent.fail("tree", json!({"pid": 1})).await;
        assert!(gone.contains("leave out `pid`"), "{gone}");
        assert!(gone.contains("`apps`"), "{gone}");
    });
}

#[test]
fn records_of_a_table_are_named_by_their_keys() {
    let place = Place::new();
    let table = || {
        json!({
            "id": "files", "path": "files", "kind": "Table", "visible": true, "enabled": true,
            "focused": false, "frame": null, "window_frame": null, "properties": {},
            "issues": [], "children": [], "rows": { "count": 0, "first": 0, "shown": [] },
        })
    };
    let asked = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let log = std::sync::Arc::clone(&asked);
    let _app = FakeApp::start(&place, move |request| match request["method"].as_str() {
        Some("node") => {
            log.lock().unwrap().push(request["params"]["rows"].clone());
            Ok(table())
        }
        Some("action") => {
            log.lock().unwrap().push(request["params"]["value"].clone());
            Ok(json!({ "node": table() }))
        }
        _ => Ok(json!({ "backend": "fake", "roots": [table()] })),
    });
    session(&place, async |agent| {
        let line = agent
            .succeed("node", json!({"target": "files", "rows": "5-9"}))
            .await;
        assert!(line.contains("0 rows"), "{line}");
        let act = |action, value| json!({"target": "files", "action": action, "value": value});
        for (action, value) in [
            ("set_value", json!("a")),
            ("set_value", json!(["a", "b"])),
            ("set_value", json!([])),
            ("scroll_to", json!("a")),
        ] {
            agent.succeed("action", act(action, value)).await;
        }
    });
    let asked = asked.lock().unwrap();
    let sent: Vec<_> = asked.iter().filter(|value| !value.is_null()).collect();
    let expected = [
        json!("5-9"),
        json!(["a"]),
        json!(["a", "b"]),
        json!([]),
        json!("a"),
    ];
    assert_eq!(sent, expected.iter().collect::<Vec<_>>());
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
            ("action", json!({"target": "x", "action": "resize"})),
            (
                "action",
                json!({"target": "x", "action": "toggle", "value": "y"}),
            ),
            (
                "action",
                json!({"target": "x", "action": "resize", "value": ["1x1"]}),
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
            Ok(json!({"node": hidden, "turn_error": "broke\nbadly", "value_unchanged": "3"}))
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
        assert!(failed.contains(r#"the value is still "3";"#), "{failed}");
    });
}

#[test]
fn stdout_is_the_protocols_and_the_server_ends_with_stdin() {
    let place = Place::new();
    for requests in [
        String::new(),
        [initialize(), initialized(), call(1, "tree", json!({}))]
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
        let messages: Vec<Value> = support::out(&output)
            .lines()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect();
        assert!(messages.iter().all(|message| message["jsonrpc"] == "2.0"));
        let answered: Vec<_> = messages.iter().map(|message| &message["id"]).collect();
        let expected: &[u32] = if requests.is_empty() { &[] } else { &[0, 1] };
        assert_eq!(answered, expected);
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
