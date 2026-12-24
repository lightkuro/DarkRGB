//! The Model Context Protocol, over a program's input and output: one
//! JSON-RPC message to a line.
//!
//! Two generations of it are spoken. Since 2026-07-28 every request says
//! which version it is in and nothing is remembered between them; before
//! that a client first sent `initialize`. A server may serve both, telling
//! them apart by how each request looks, and many programs still use the
//! older one.

use std::io::{BufRead, Write};
use std::sync::mpsc;
use std::time::Duration;

use serde_json::{Value, json};

use super::tools;
use crate::app::VERSION;

const MODERN: &str = "2026-07-28";
/// The versions with a handshake, newest first.
const OLDER: [&str; 4] = ["2025-11-25", "2025-06-18", "2025-03-26", "2024-11-05"];
const VERSION_KEY: &str = "io.modelcontextprotocol/protocolVersion";
const SERVER_KEY: &str = "io.modelcontextprotocol/serverInfo";
/// How long a list may be kept by the client: it only changes with darkRGB.
const KEEP_MS: u32 = 3_600_000;

const NOT_JSON: i32 = -32700;
const NOT_A_REQUEST: i32 = -32600;
const NO_SUCH_METHOD: i32 = -32601;
const WRONG_PARAMETERS: i32 = -32602;
const WRONG_VERSION: i32 = -32022;

/// A tool's result that says something went wrong.
pub fn failed(why: &str) -> Value {
    json!({ "content": [{ "type": "text", "text": why }], "isError": true })
}

fn server_info() -> Value {
    json!({ "name": "darkrgb", "title": "darkRGB", "version": VERSION })
}

/// Answers one message. `None` for those that want no answer. `call` runs
/// a tool and gives its result.
pub fn answer(message: &Value, call: &dyn Fn(&str, Value) -> Value) -> Option<Value> {
    // One of the older versions lets several be sent together.
    if let Value::Array(messages) = message {
        let answers: Vec<Value> = messages.iter().filter_map(|m| answer(m, call)).collect();
        return (!answers.is_empty()).then_some(Value::Array(answers));
    }
    let id = message.get("id").cloned();
    let refuse = |code: i32, why: &str, data: Option<Value>| {
        let mut error = json!({ "code": code, "message": why });
        if let Some(data) = data {
            error["data"] = data;
        }
        Some(json!({ "jsonrpc": "2.0", "id": id.clone().unwrap_or(Value::Null), "error": error }))
    };
    let Some(method) = message.get("method").and_then(Value::as_str) else {
        // An answer to something never asked, or nothing at all.
        return match message.get("result").or(message.get("error")) {
            Some(_) => None,
            None => refuse(NOT_A_REQUEST, "that is not a request", None),
        };
    };
    // Notifications have no id and are never answered.
    id.as_ref()?;
    let none = Value::Null;
    let given = message.get("params").unwrap_or(&none);
    let version = given.get("_meta").and_then(|m| m.get(VERSION_KEY));
    let modern = version.is_some() || method == "server/discover";
    if let Some(version) = version
        && version != MODERN
    {
        return refuse(
            WRONG_VERSION,
            "Unsupported protocol version",
            Some(json!({ "supported": [MODERN], "requested": version })),
        );
    }

    let keep = |mut result: Value| {
        if modern {
            result["ttlMs"] = KEEP_MS.into();
            result["cacheScope"] = "public".into();
        }
        result
    };
    let mut result = match method {
        "server/discover" => keep(json!({
            "supportedVersions": [MODERN],
            "capabilities": { "tools": {} },
            "instructions": tools::INSTRUCTIONS,
        })),
        "initialize" => {
            let asked = given.get("protocolVersion").and_then(Value::as_str).unwrap_or_default();
            json!({
                "protocolVersion": OLDER.iter().find(|v| **v == asked).unwrap_or(&OLDER[0]),
                "capabilities": { "tools": {} },
                "serverInfo": server_info(),
                "instructions": tools::INSTRUCTIONS,
            })
        }
        "ping" => json!({}),
        "tools/list" => keep(json!({ "tools": tools::list() })),
        "tools/call" => {
            let name = given.get("name").and_then(Value::as_str).unwrap_or_default();
            let known = tools::list();
            if !known
                .as_array()
                .is_some_and(|all| all.iter().any(|t| t["name"] == name))
            {
                return refuse(WRONG_PARAMETERS, &format!("Unknown tool: {name}"), None);
            }
            call(name, given.get("arguments").cloned().unwrap_or(json!({})))
        }
        _ => return refuse(NO_SUCH_METHOD, &format!("Method not found: {method}"), None),
    };
    if modern {
        result["resultType"] = "complete".into();
        result["_meta"] = json!({ SERVER_KEY: server_info() });
    }
    Some(json!({ "jsonrpc": "2.0", "id": id, "result": result }))
}

/// Serves a client until its input ends. Tools are run one after another
/// in the order asked, on a thread of their own, so that a `ping` is
/// answered while a scene is being tried.
pub fn serve(
    input: impl BufRead,
    output: impl Write + Send + 'static,
    call: impl Fn(&str, Value) -> Value + Send + 'static,
) -> std::io::Result<()> {
    let (answers, to_write) = mpsc::channel::<Value>();
    let writer = std::thread::spawn(move || {
        let mut output = output;
        for answer in to_write {
            // One line, however long: what is in it is escaped.
            if writeln!(output, "{answer}").and_then(|()| output.flush()).is_err() {
                break;
            }
        }
    });
    let (calls, to_do) = mpsc::channel::<Value>();
    let done = answers.clone();
    let worker = std::thread::spawn(move || {
        for message in to_do {
            if let Some(answer) = answer(&message, &call) {
                let _ = done.send(answer);
            }
        }
    });
    for line in input.lines() {
        let line = line?;
        if line.trim().is_empty() {
            continue;
        }
        match serde_json::from_str::<Value>(&line) {
            // Whatever may run a tool waits its turn.
            Ok(message) if message.is_array() || message["method"] == "tools/call" => {
                let _ = calls.send(message);
            }
            Ok(message) => {
                if let Some(answer) = answer(&message, &|_, _| failed("nothing was run")) {
                    let _ = answers.send(answer);
                }
            }
            Err(e) => {
                let _ = answers.send(json!({
                    "jsonrpc": "2.0",
                    "id": null,
                    "error": { "code": NOT_JSON, "message": format!("Parse error: {e}") }
                }));
            }
        }
    }
    // The client has gone: finish what was asked, and stop.
    drop(calls);
    let _ = worker.join();
    drop(answers);
    let _ = writer.join();
    Ok(())
}

/// Passes a call to the darkRGB running on this computer.
fn pass_on(port: u16, tool: &str, given: Value) -> Value {
    let body = json!({ "tool": tool, "arguments": given }).to_string();
    match darkrgb_output::local::ask(port, "/api/assistant", &body, Duration::from_secs(60)) {
        Ok(answer) => serde_json::from_str::<Value>(&answer)
            .ok()
            .filter(|v| v.get("content").is_some())
            .unwrap_or_else(|| {
                failed(
                    "darkRGB is running but did not understand: it may be an older version. Ask the person to update it.",
                )
            }),
        Err(e) => {
            log::warn!("darkRGB did not answer on port {port}: {e}");
            failed("darkRGB is not running on this computer. Ask the person to open it, then try again.")
        }
    }
}

/// `darkrgb mcp`: serves the assistant that started this program, until
/// it closes the program's input. `args` are those after `mcp`.
pub fn run(args: impl IntoIterator<Item = String>) -> std::io::Result<()> {
    let mut args = args.into_iter();
    let mut port = crate::DEFAULT_PORT;
    while let Some(arg) = args.next() {
        if arg == "--port" {
            port = args.next().and_then(|p| p.parse().ok()).unwrap_or(port);
        }
    }
    serve(std::io::stdin().lock(), std::io::stdout(), move |tool, given| {
        pass_on(port, tool, given)
    })
}
