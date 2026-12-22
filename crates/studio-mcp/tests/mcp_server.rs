//! In-memory `BufRead` / `Write` tests for the `McpStdioServer` JSON-RPC 2.0 MCP server.

use std::fs;
use std::io::Cursor;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::{Value, json};

use studio_mcp::{
    ERROR_INVALID_PARAMS, ERROR_INVALID_REQUEST, ERROR_METHOD_NOT_FOUND, ERROR_PARSE,
    ERROR_SERVER_NOT_INITIALIZED, McpStdioServer, SERVER_NAME, SERVER_VERSION,
};

struct TempWorkspaceGuard {
    dir: PathBuf,
}

impl TempWorkspaceGuard {
    fn new(label: &str) -> Self {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        let dir = std::env::temp_dir().join(format!(
            "scenegrid-mcp-server-{label}-{}-{nanos}",
            std::process::id()
        ));
        fs::create_dir_all(&dir).unwrap();
        Self { dir }
    }
}

impl Drop for TempWorkspaceGuard {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.dir);
    }
}

fn run_lines(server: &mut McpStdioServer, lines: &[&str]) -> Vec<Value> {
    let mut input = lines.join("\n");
    if !input.is_empty() {
        input.push('\n');
    }
    let mut output = Vec::new();
    server
        .run_stdio(Cursor::new(input.into_bytes()), &mut output)
        .unwrap();

    let text = String::from_utf8(output).unwrap();
    if text.is_empty() {
        return Vec::new();
    }
    assert!(
        text.ends_with('\n'),
        "JSON-RPC stdio output must end with newline: {text:?}"
    );
    text.lines()
        .map(|line| serde_json::from_str::<Value>(line).unwrap())
        .collect()
}

#[test]
fn lifecycle_version_negotiation_notifications_and_ping() {
    for (requested, expected) in [
        (Some("2025-03-26"), "2025-03-26"),
        (Some("2024-11-05"), "2024-11-05"),
        (Some("2099-01-01"), "2025-03-26"),
        (None, "2025-03-26"),
    ] {
        let ws = TempWorkspaceGuard::new("init");
        let mut server = McpStdioServer::new(&ws.dir).unwrap();

        let init_params = match requested {
            Some(ver) => json!({
                "protocolVersion": ver,
                "capabilities": {},
                "clientInfo": { "name": "test-client", "version": "1.0.0" }
            }),
            None => json!({ "capabilities": {} }),
        };
        let init_req = json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "initialize",
            "params": init_params
        })
        .to_string();

        let ping_pre = json!({
            "jsonrpc": "2.0",
            "id": "ping-pre",
            "method": "ping"
        })
        .to_string();
        let notif_init = json!({
            "jsonrpc": "2.0",
            "method": "notifications/initialized"
        })
        .to_string();
        let notif_cancel = json!({
            "jsonrpc": "2.0",
            "method": "notifications/cancelled",
            "params": { "requestId": 99 }
        })
        .to_string();
        let notif_custom = json!({
            "jsonrpc": "2.0",
            "method": "notifications/custom"
        })
        .to_string();
        let ping_post = json!({
            "jsonrpc": "2.0",
            "id": 2,
            "method": "ping"
        })
        .to_string();

        let responses = run_lines(
            &mut server,
            &[
                &ping_pre,
                &init_req,
                &notif_init,
                &notif_cancel,
                &notif_custom,
                &ping_post,
            ],
        );

        assert_eq!(responses.len(), 3);

        assert_eq!(responses[0]["jsonrpc"], json!("2.0"));
        assert_eq!(responses[0]["id"], json!("ping-pre"));
        assert_eq!(responses[0]["result"], json!({}));

        assert_eq!(responses[1]["jsonrpc"], json!("2.0"));
        assert_eq!(responses[1]["id"], json!(1));
        assert_eq!(responses[1]["result"]["protocolVersion"], json!(expected));
        assert_eq!(
            responses[1]["result"]["capabilities"],
            json!({ "tools": { "listChanged": false } })
        );
        assert_eq!(
            responses[1]["result"]["serverInfo"],
            json!({ "name": SERVER_NAME, "version": SERVER_VERSION })
        );

        assert_eq!(responses[2]["jsonrpc"], json!("2.0"));
        assert_eq!(responses[2]["id"], json!(2));
        assert_eq!(responses[2]["result"], json!({}));
        assert!(server.is_initialized());
        assert_eq!(server.negotiated_protocol_version(), Some(expected));
    }
}

#[test]
fn pre_initialize_tools_requests_return_server_not_initialized_and_tools_list_uses_camel_case() {
    let ws = TempWorkspaceGuard::new("gating");
    let mut server = McpStdioServer::new(&ws.dir).unwrap();

    let pre_list = json!({
        "jsonrpc": "2.0",
        "id": 10,
        "method": "tools/list"
    })
    .to_string();
    let pre_call = json!({
        "jsonrpc": "2.0",
        "id": "call-early",
        "method": "tools/call",
        "params": { "name": "get_application_status", "arguments": {} }
    })
    .to_string();
    let init_req = json!({
        "jsonrpc": "2.0",
        "id": 11,
        "method": "initialize",
        "params": { "protocolVersion": "2025-03-26" }
    })
    .to_string();
    // Deliberately omit `notifications/initialized` to verify immediate `tools/list` works.
    let post_list = json!({
        "jsonrpc": "2.0",
        "id": 12,
        "method": "tools/list"
    })
    .to_string();

    let responses = run_lines(&mut server, &[&pre_list, &pre_call, &init_req, &post_list]);
    assert_eq!(responses.len(), 4);

    assert_eq!(
        responses[0]["error"]["code"],
        json!(ERROR_SERVER_NOT_INITIALIZED)
    );
    assert_eq!(responses[0]["id"], json!(10));

    assert_eq!(
        responses[1]["error"]["code"],
        json!(ERROR_SERVER_NOT_INITIALIZED)
    );
    assert_eq!(responses[1]["id"], json!("call-early"));

    assert_eq!(responses[2]["id"], json!(11));
    assert!(responses[2]["result"].is_object());

    assert_eq!(responses[3]["id"], json!(12));
    let tools = responses[3]["result"]["tools"].as_array().unwrap();
    assert_eq!(tools.len(), 57);
    for tool in tools {
        let obj = tool.as_object().unwrap();
        assert!(
            obj.contains_key("inputSchema"),
            "tool '{}' missing camelCase inputSchema",
            obj["name"]
        );
        assert!(
            !obj.contains_key("input_schema"),
            "tool '{}' leaked snake_case input_schema",
            obj["name"]
        );
    }
}

#[test]
fn tools_call_roundtrip_creates_project_mutates_bus_undoes_redoes_and_snapshots() {
    let ws = TempWorkspaceGuard::new("roundtrip");
    let mut server = McpStdioServer::new(&ws.dir).unwrap();

    let lines = [
        json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "initialize",
            "params": { "protocolVersion": "2025-03-26" }
        })
        .to_string(),
        json!({
            "jsonrpc": "2.0",
            "method": "notifications/initialized"
        })
        .to_string(),
        json!({
            "jsonrpc": "2.0",
            "id": 2,
            "method": "tools/call",
            "params": {
                "name": "create_project",
                "arguments": { "project_name": "stdio-roundtrip" }
            }
        })
        .to_string(),
        json!({
            "jsonrpc": "2.0",
            "id": 3,
            "method": "tools/call",
            "params": {
                "name": "upsert_bus",
                "arguments": { "id": "sfx", "gain": 0.8 }
            }
        })
        .to_string(),
        json!({
            "jsonrpc": "2.0",
            "id": 4,
            "method": "tools/call",
            "params": { "name": "undo" }
        })
        .to_string(),
        json!({
            "jsonrpc": "2.0",
            "id": 5,
            "method": "tools/call",
            "params": { "name": "redo", "arguments": null }
        })
        .to_string(),
        json!({
            "jsonrpc": "2.0",
            "id": 6,
            "method": "tools/call",
            "params": { "name": "preflight_diagnostics", "arguments": {} }
        })
        .to_string(),
        json!({
            "jsonrpc": "2.0",
            "id": 7,
            "method": "tools/call",
            "params": { "name": "get_project_snapshot" }
        })
        .to_string(),
    ];
    let refs: Vec<&str> = lines.iter().map(String::as_str).collect();
    let responses = run_lines(&mut server, &refs);

    // 7 requests + 1 notification => 7 responses
    assert_eq!(responses.len(), 7);
    for resp in &responses {
        assert!(resp.get("error").is_none(), "unexpected error: {resp}");
    }

    let parse_tool_payload = |resp: &Value| -> Value {
        let result = &resp["result"];
        assert_eq!(result["isError"], json!(false));
        let content = result["content"].as_array().unwrap();
        assert_eq!(content.len(), 1);
        assert_eq!(content[0]["type"], json!("text"));
        serde_json::from_str(content[0]["text"].as_str().unwrap()).unwrap()
    };

    let created = parse_tool_payload(&responses[1]);
    assert_eq!(created["summary"]["project_name"], json!("stdio-roundtrip"));

    let upserted = parse_tool_payload(&responses[2]);
    assert_eq!(upserted["id"], json!("sfx"));

    let undone = parse_tool_payload(&responses[3]);
    assert_eq!(undone["history"]["can_redo"], json!(true));

    let redone = parse_tool_payload(&responses[4]);
    assert_eq!(redone["history"]["can_undo"], json!(true));

    let diag = parse_tool_payload(&responses[5]);
    assert_eq!(diag["is_valid"], json!(false));
    assert_eq!(diag["error_count"], json!(1));
    let diagnostics = diag["diagnostics"].as_array().unwrap();
    assert_eq!(diagnostics.len(), 1);
    assert_eq!(diagnostics[0]["severity"], json!("error"));

    let snapshot = parse_tool_payload(&responses[6]);
    assert_eq!(
        snapshot["summary"]["project_name"],
        json!("stdio-roundtrip")
    );
    let buses = snapshot["buses"].as_array().unwrap();
    assert_eq!(buses.len(), 1);
    assert_eq!(buses[0]["id"], json!("sfx"));
}

#[test]
fn error_mapping_distinguishes_is_error_tool_results_from_jsonrpc_protocol_errors() {
    let ws = TempWorkspaceGuard::new("errors");
    let mut server = McpStdioServer::new(&ws.dir).unwrap();

    let lines = [
        // 0: Malformed JSON -> -32700 (Parse error), server stays alive
        "{not valid json".to_string(),
        // Blank/whitespace-only line ignored
        "   \t  ".to_string(),
        // 1: Non-object JSON -> -32600 (Invalid Request)
        "42".to_string(),
        // 2: Wrong jsonrpc version -> -32600 preserving id
        json!({ "jsonrpc": "1.0", "id": "bad-ver", "method": "ping" }).to_string(),
        // 3: Initialize
        json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize" }).to_string(),
        // 4: Unknown method -> -32601
        json!({ "jsonrpc": "2.0", "id": 2, "method": "resources/list" }).to_string(),
        // 5: Non-object arguments -> -32602
        json!({
            "jsonrpc": "2.0",
            "id": 3,
            "method": "tools/call",
            "params": { "name": "create_project", "arguments": ["bad"] }
        })
        .to_string(),
        // 6: Unknown tool -> -32602
        json!({
            "jsonrpc": "2.0",
            "id": 4,
            "method": "tools/call",
            "params": { "name": "nonexistent_tool", "arguments": {} }
        })
        .to_string(),
        // 7: Domain error (no active project) -> result with isError: true
        json!({
            "jsonrpc": "2.0",
            "id": 5,
            "method": "tools/call",
            "params": { "name": "get_project_snapshot", "arguments": {} }
        })
        .to_string(),
        // 8: Workspace boundary escape -> result with isError: true
        json!({
            "jsonrpc": "2.0",
            "id": 6,
            "method": "tools/call",
            "params": {
                "name": "open_project_file",
                "arguments": { "path": "../outside.studio.json" }
            }
        })
        .to_string(),
        // 9: Invalid tool arguments -> result with isError: true
        json!({
            "jsonrpc": "2.0",
            "id": 7,
            "method": "tools/call",
            "params": {
                "name": "create_project",
                "arguments": { "wrong_field": "x" }
            }
        })
        .to_string(),
        // 10: Subsequent valid ping proves stream recovered after all errors
        json!({ "jsonrpc": "2.0", "id": null, "method": "ping" }).to_string(),
    ];
    let refs: Vec<&str> = lines.iter().map(String::as_str).collect();
    let responses = run_lines(&mut server, &refs);

    assert_eq!(responses.len(), 11);

    // 0: Parse error
    assert_eq!(responses[0]["id"], Value::Null);
    assert_eq!(responses[0]["error"]["code"], json!(ERROR_PARSE));

    // 1: Invalid Request (non-object)
    assert_eq!(responses[1]["id"], Value::Null);
    assert_eq!(responses[1]["error"]["code"], json!(ERROR_INVALID_REQUEST));

    // 2: Invalid Request (wrong jsonrpc version, preserves id)
    assert_eq!(responses[2]["id"], json!("bad-ver"));
    assert_eq!(responses[2]["error"]["code"], json!(ERROR_INVALID_REQUEST));

    // 3: Initialize succeeds
    assert_eq!(responses[3]["id"], json!(1));
    assert!(responses[3]["result"].is_object());

    // 4: Method not found
    assert_eq!(responses[4]["id"], json!(2));
    assert_eq!(responses[4]["error"]["code"], json!(ERROR_METHOD_NOT_FOUND));

    // 5: Non-object arguments -> -32602
    assert_eq!(responses[5]["id"], json!(3));
    assert_eq!(responses[5]["error"]["code"], json!(ERROR_INVALID_PARAMS));

    // 6: Unknown tool -> -32602
    assert_eq!(responses[6]["id"], json!(4));
    assert_eq!(responses[6]["error"]["code"], json!(ERROR_INVALID_PARAMS));

    // 7, 8, 9: Recoverable tool errors -> isError: true
    for (idx, expected_kind, expected_id) in [
        (7, "operation_error", 5),
        (8, "path_outside_workspace", 6),
        (9, "invalid_arguments", 7),
    ] {
        assert_eq!(responses[idx]["id"], json!(expected_id));
        assert!(responses[idx].get("error").is_none());
        assert_eq!(responses[idx]["result"]["isError"], json!(true));
        let text = responses[idx]["result"]["content"][0]["text"]
            .as_str()
            .unwrap();
        let parsed: Value = serde_json::from_str(text).unwrap();
        assert_eq!(parsed["error_kind"], json!(expected_kind));
        assert!(!parsed["message"].as_str().unwrap().is_empty());
    }

    // 10: Server still alive and preserves null id
    assert_eq!(responses[10]["id"], Value::Null);
    assert_eq!(responses[10]["result"], json!({}));
}
