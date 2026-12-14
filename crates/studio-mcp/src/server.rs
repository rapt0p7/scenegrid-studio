//! Generic newline-delimited stdio JSON-RPC 2.0 MCP server loop.

use std::io::{self, BufRead, Write};
use std::path::Path;

use serde_json::{Map, Value, json};

use crate::dispatcher::McpToolDispatcher;
use crate::error::McpToolError;
use crate::protocol::{
    self, ERROR_INVALID_PARAMS, ERROR_METHOD_NOT_FOUND, ERROR_SERVER_NOT_INITIALIZED,
    JsonRpcMessage, JsonRpcNotification, JsonRpcRequest, JsonRpcResponse, McpCallToolResult,
    SERVER_NAME, SERVER_VERSION, negotiate_protocol_version,
};

/// Stateful MCP JSON-RPC 2.0 server backed by [`McpToolDispatcher`].
#[derive(Debug)]
pub struct McpStdioServer {
    dispatcher: McpToolDispatcher,
    initialized: bool,
    negotiated_protocol_version: Option<&'static str>,
}

impl McpStdioServer {
    /// Creates a new MCP server scoped to `workspace_root`.
    pub fn new(workspace_root: impl AsRef<Path>) -> Result<Self, McpToolError> {
        let dispatcher = McpToolDispatcher::new(workspace_root)?;
        Ok(Self::from_dispatcher(dispatcher))
    }

    /// Wraps an existing [`McpToolDispatcher`] in an uninitialized MCP server session.
    pub const fn from_dispatcher(dispatcher: McpToolDispatcher) -> Self {
        Self {
            dispatcher,
            initialized: false,
            negotiated_protocol_version: None,
        }
    }

    /// Returns a shared reference to the underlying [`McpToolDispatcher`].
    pub const fn dispatcher(&self) -> &McpToolDispatcher {
        &self.dispatcher
    }

    /// Returns a mutable reference to the underlying [`McpToolDispatcher`].
    pub const fn dispatcher_mut(&mut self) -> &mut McpToolDispatcher {
        &mut self.dispatcher
    }

    /// Returns `true` after `initialize` has completed on this server session.
    pub const fn is_initialized(&self) -> bool {
        self.initialized
    }

    /// Returns the negotiated MCP protocol version after `initialize`, if any.
    pub const fn negotiated_protocol_version(&self) -> Option<&'static str> {
        self.negotiated_protocol_version
    }

    /// Runs the newline-delimited JSON-RPC 2.0 stdio loop until EOF on `reader`.
    ///
    /// Empty or whitespace-only lines are ignored, notifications produce no output, malformed JSON
    /// lines return a `-32700` Parse error and keep the loop alive, and every response is written
    /// as a single compact JSON line terminated by `\n` and flushed immediately.
    pub fn run_stdio<R: BufRead, W: Write>(
        &mut self,
        mut reader: R,
        mut writer: W,
    ) -> io::Result<()> {
        let mut line = String::new();
        loop {
            line.clear();
            if reader.read_line(&mut line)? == 0 {
                break;
            }
            if let Some(response) = self.handle_line(&line) {
                let encoded = serde_json::to_string(&response).map_err(io::Error::other)?;
                writer.write_all(encoded.as_bytes())?;
                writer.write_all(b"\n")?;
                writer.flush()?;
            }
        }
        Ok(())
    }

    /// Processes a single input line, returning `None` for blank lines and notifications.
    pub fn handle_line(&mut self, line: &str) -> Option<JsonRpcResponse> {
        if line.trim().is_empty() {
            return None;
        }
        match protocol::parse_message(line) {
            Ok(JsonRpcMessage::Notification(notif)) => {
                self.handle_notification(&notif);
                None
            }
            Ok(JsonRpcMessage::Request(req)) => Some(self.handle_request(req)),
            Err(err_resp) => Some(*err_resp),
        }
    }

    fn handle_notification(&mut self, notif: &JsonRpcNotification) {
        match notif.method.as_str() {
            "notifications/initialized" | "notifications/cancelled" => {}
            _ => {}
        }
    }

    /// Dispatches a validated JSON-RPC 2.0 request and returns its response frame.
    pub fn handle_request(&mut self, req: JsonRpcRequest) -> JsonRpcResponse {
        match req.method.as_str() {
            "initialize" => self.handle_initialize(req),
            "ping" => self.handle_ping(req),
            "tools/list" => self.handle_tools_list(req),
            "tools/call" => self.handle_tools_call(req),
            _ => JsonRpcResponse::error(
                req.id,
                ERROR_METHOD_NOT_FOUND,
                format!("method not found: '{}'", req.method),
                None,
            ),
        }
    }

    fn handle_initialize(&mut self, req: JsonRpcRequest) -> JsonRpcResponse {
        let requested_version = match req.params.as_ref() {
            None | Some(Value::Null) => None,
            Some(Value::Object(obj)) => match obj.get("protocolVersion") {
                None | Some(Value::Null) => None,
                Some(Value::String(version)) => Some(version.as_str()),
                Some(_) => {
                    return JsonRpcResponse::error(
                        req.id,
                        ERROR_INVALID_PARAMS,
                        "initialize 'protocolVersion' must be a string",
                        None,
                    );
                }
            },
            Some(_) => {
                return JsonRpcResponse::error(
                    req.id,
                    ERROR_INVALID_PARAMS,
                    "initialize 'params' must be a JSON object",
                    None,
                );
            }
        };

        let negotiated = negotiate_protocol_version(requested_version);
        self.initialized = true;
        self.negotiated_protocol_version = Some(negotiated);

        JsonRpcResponse::ok(
            req.id,
            json!({
                "protocolVersion": negotiated,
                "capabilities": {
                    "tools": {
                        "listChanged": false
                    }
                },
                "serverInfo": {
                    "name": SERVER_NAME,
                    "version": SERVER_VERSION
                }
            }),
        )
    }

    fn handle_ping(&self, req: JsonRpcRequest) -> JsonRpcResponse {
        if !params_are_object_or_absent(req.params.as_ref()) {
            return JsonRpcResponse::error(
                req.id,
                ERROR_INVALID_PARAMS,
                "ping 'params' must be a JSON object when provided",
                None,
            );
        }
        JsonRpcResponse::ok(req.id, json!({}))
    }

    fn handle_tools_list(&self, req: JsonRpcRequest) -> JsonRpcResponse {
        if !self.initialized {
            return not_initialized_response(req.id);
        }
        if !params_are_object_or_absent(req.params.as_ref()) {
            return JsonRpcResponse::error(
                req.id,
                ERROR_INVALID_PARAMS,
                "tools/list 'params' must be a JSON object when provided",
                None,
            );
        }
        JsonRpcResponse::ok(
            req.id,
            json!({
                "tools": self.dispatcher.list_tools()
            }),
        )
    }

    fn handle_tools_call(&mut self, req: JsonRpcRequest) -> JsonRpcResponse {
        if !self.initialized {
            return not_initialized_response(req.id);
        }

        let Some(Value::Object(mut obj)) = req.params else {
            return JsonRpcResponse::error(
                req.id,
                ERROR_INVALID_PARAMS,
                "tools/call 'params' must be a JSON object",
                None,
            );
        };

        let Some(Value::String(tool_name)) = obj.remove("name") else {
            return JsonRpcResponse::error(
                req.id,
                ERROR_INVALID_PARAMS,
                "tools/call requires string field 'name'",
                None,
            );
        };
        if tool_name.is_empty() {
            return JsonRpcResponse::error(
                req.id,
                ERROR_INVALID_PARAMS,
                "tools/call field 'name' must not be empty",
                None,
            );
        }

        let arguments = match obj.remove("arguments") {
            None | Some(Value::Null) => Value::Object(Map::new()),
            Some(args @ Value::Object(_)) => args,
            Some(_) => {
                return JsonRpcResponse::error(
                    req.id,
                    ERROR_INVALID_PARAMS,
                    "tools/call 'arguments' must be a JSON object",
                    None,
                );
            }
        };

        match self.dispatcher.call_tool(&tool_name, arguments) {
            Ok(value) => match McpCallToolResult::success_json(&value) {
                Ok(result) => match serde_json::to_value(result) {
                    Ok(payload) => JsonRpcResponse::ok(req.id, payload),
                    Err(err) => JsonRpcResponse::error(
                        req.id,
                        ERROR_INVALID_PARAMS,
                        format!("failed to serialize MCP tool result: {err}"),
                        None,
                    ),
                },
                Err(err) => JsonRpcResponse::error(
                    req.id,
                    ERROR_INVALID_PARAMS,
                    format!("failed to serialize tool output: {err}"),
                    None,
                ),
            },
            Err(McpToolError::UnknownTool { name }) => JsonRpcResponse::error(
                req.id,
                ERROR_INVALID_PARAMS,
                format!("unknown MCP tool '{name}'"),
                None,
            ),
            Err(err) => {
                let result = McpCallToolResult::from_tool_error(&err);
                match serde_json::to_value(result) {
                    Ok(payload) => JsonRpcResponse::ok(req.id, payload),
                    Err(ser_err) => JsonRpcResponse::error(
                        req.id,
                        ERROR_INVALID_PARAMS,
                        format!("failed to serialize MCP tool error: {ser_err}"),
                        None,
                    ),
                }
            }
        }
    }
}

fn params_are_object_or_absent(params: Option<&Value>) -> bool {
    params.is_none_or(|value| matches!(value, Value::Object(_) | Value::Null))
}

fn not_initialized_response(id: protocol::JsonRpcId) -> JsonRpcResponse {
    JsonRpcResponse::error(
        id,
        ERROR_SERVER_NOT_INITIALIZED,
        "server not initialized; call 'initialize' first",
        None,
    )
}
