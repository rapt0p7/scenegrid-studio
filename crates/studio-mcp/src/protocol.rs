//! JSON-RPC 2.0 framing and Model Context Protocol (MCP) message types.

use serde::{Deserialize, Serialize};
use serde_json::{Number, Value, json};

use crate::error::McpToolError;

/// JSON-RPC protocol version required on all MCP messages.
pub const JSONRPC_VERSION: &str = "2.0";

/// Latest MCP protocol revision supported by `studio-mcp`.
pub const PROTOCOL_VERSION_LATEST: &str = "2025-03-26";

/// Prior MCP protocol revision supported for backward compatibility.
pub const PROTOCOL_VERSION_2024_11_05: &str = "2024-11-05";

/// Ordered list of supported MCP protocol revisions.
pub const SUPPORTED_PROTOCOL_VERSIONS: &[&str] =
    &[PROTOCOL_VERSION_LATEST, PROTOCOL_VERSION_2024_11_05];

/// MCP server implementation identifier returned in `initialize` responses.
pub const SERVER_NAME: &str = "scenegrid-studio-mcp";

/// MCP server version string returned in `initialize` responses and `--version`.
pub const SERVER_VERSION: &str = env!("CARGO_PKG_VERSION");

/// JSON-RPC 2.0 Parse error code.
pub const ERROR_PARSE: i64 = -32700;

/// JSON-RPC 2.0 Invalid Request error code.
pub const ERROR_INVALID_REQUEST: i64 = -32600;

/// JSON-RPC 2.0 Method not found error code.
pub const ERROR_METHOD_NOT_FOUND: i64 = -32601;

/// JSON-RPC 2.0 Invalid params error code.
pub const ERROR_INVALID_PARAMS: i64 = -32602;

/// MCP Server not initialized error code.
pub const ERROR_SERVER_NOT_INITIALIZED: i64 = -32002;

/// JSON-RPC 2.0 request/response identifier preserving exact JSON numbers, strings, and `null`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum JsonRpcId {
    Number(Number),
    String(String),
    Null,
}

/// Validated incoming JSON-RPC 2.0 request (carries an `id` and expects a response).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JsonRpcRequest {
    pub id: JsonRpcId,
    pub method: String,
    pub params: Option<Value>,
}

/// Validated incoming JSON-RPC 2.0 notification (omits `id` and must never emit a response).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JsonRpcNotification {
    pub method: String,
    pub params: Option<Value>,
}

/// Parsed JSON-RPC 2.0 message dispatched by [`crate::McpStdioServer`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum JsonRpcMessage {
    Request(JsonRpcRequest),
    Notification(JsonRpcNotification),
}

/// JSON-RPC 2.0 error object embedded in failed [`JsonRpcResponse`] frames.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct JsonRpcError {
    pub code: i64,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub data: Option<Value>,
}

/// Outgoing JSON-RPC 2.0 response frame.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct JsonRpcResponse {
    pub jsonrpc: String,
    pub id: JsonRpcId,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub result: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<JsonRpcError>,
}

impl JsonRpcResponse {
    /// Builds a successful JSON-RPC 2.0 response for `id`.
    pub fn ok(id: JsonRpcId, result: Value) -> Self {
        Self {
            jsonrpc: JSONRPC_VERSION.to_string(),
            id,
            result: Some(result),
            error: None,
        }
    }

    /// Builds a JSON-RPC 2.0 error response for `id`.
    pub fn error(
        id: JsonRpcId,
        code: i64,
        message: impl Into<String>,
        data: Option<Value>,
    ) -> Self {
        Self {
            jsonrpc: JSONRPC_VERSION.to_string(),
            id,
            result: None,
            error: Some(JsonRpcError {
                code,
                message: message.into(),
                data,
            }),
        }
    }
}

/// Text content item returned inside an MCP `tools/call` result.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct McpTextContent {
    #[serde(rename = "type")]
    pub content_type: String,
    pub text: String,
}

/// MCP `tools/call` result payload (`content` array + `isError` flag).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct McpCallToolResult {
    pub content: Vec<McpTextContent>,
    #[serde(rename = "isError")]
    pub is_error: bool,
}

impl McpCallToolResult {
    /// Serializes a successful tool JSON payload into an MCP text-content result.
    pub fn success_json(value: &Value) -> Result<Self, serde_json::Error> {
        let text = serde_json::to_string(value)?;
        Ok(Self {
            content: vec![McpTextContent {
                content_type: "text".to_string(),
                text,
            }],
            is_error: false,
        })
    }

    /// Formats a recoverable tool/domain/workspace-boundary error as an MCP `isError: true` result.
    pub fn from_tool_error(err: &McpToolError) -> Self {
        let error_kind = match err {
            McpToolError::UnknownTool { .. } => "unknown_tool",
            McpToolError::InvalidArguments { .. } => "invalid_arguments",
            McpToolError::PathOutsideWorkspace { .. } => "path_outside_workspace",
            McpToolError::InvalidPath { .. } => "invalid_path",
            McpToolError::Operation(_) => "operation_error",
        };
        let text = json!({
            "error_kind": error_kind,
            "message": err.to_string(),
        })
        .to_string();
        Self {
            content: vec![McpTextContent {
                content_type: "text".to_string(),
                text,
            }],
            is_error: true,
        }
    }
}

/// Negotiates the MCP protocol revision, echoing supported client versions and falling back to
/// [`PROTOCOL_VERSION_LATEST`] for unknown or omitted versions.
pub fn negotiate_protocol_version(requested: Option<&str>) -> &'static str {
    match requested {
        Some(PROTOCOL_VERSION_2024_11_05) => PROTOCOL_VERSION_2024_11_05,
        Some(PROTOCOL_VERSION_LATEST) | None | Some(_) => PROTOCOL_VERSION_LATEST,
    }
}

/// Parses and validates a single JSON-RPC 2.0 request or notification line.
///
/// Returns a ready-to-serialize [`JsonRpcResponse`] on parse (`-32700`) or invalid-request
/// (`-32600`) failures, preserving valid request `id`s when available.
pub fn parse_message(line: &str) -> Result<JsonRpcMessage, Box<JsonRpcResponse>> {
    let value: Value = serde_json::from_str(line).map_err(|err| {
        Box::new(JsonRpcResponse::error(
            JsonRpcId::Null,
            ERROR_PARSE,
            format!("parse error: {err}"),
            None,
        ))
    })?;

    let Value::Object(mut map) = value else {
        return Err(Box::new(JsonRpcResponse::error(
            JsonRpcId::Null,
            ERROR_INVALID_REQUEST,
            "JSON-RPC message must be a JSON object",
            None,
        )));
    };

    let id = match map.remove("id") {
        None => None,
        Some(Value::Number(n)) => Some(JsonRpcId::Number(n)),
        Some(Value::String(s)) => Some(JsonRpcId::String(s)),
        Some(Value::Null) => Some(JsonRpcId::Null),
        Some(_) => {
            return Err(Box::new(JsonRpcResponse::error(
                JsonRpcId::Null,
                ERROR_INVALID_REQUEST,
                "invalid JSON-RPC 'id' type; expected string, number, or null",
                None,
            )));
        }
    };
    let response_id = id.clone().unwrap_or(JsonRpcId::Null);

    match map.remove("jsonrpc") {
        Some(Value::String(version)) if version == JSONRPC_VERSION => {}
        _ => {
            return Err(Box::new(JsonRpcResponse::error(
                response_id,
                ERROR_INVALID_REQUEST,
                "field 'jsonrpc' must equal \"2.0\"",
                None,
            )));
        }
    }

    let method = match map.remove("method") {
        Some(Value::String(method)) if !method.is_empty() => method,
        _ => {
            return Err(Box::new(JsonRpcResponse::error(
                response_id,
                ERROR_INVALID_REQUEST,
                "field 'method' must be a non-empty string",
                None,
            )));
        }
    };

    let params = map.remove("params");

    if let Some(id) = id {
        Ok(JsonRpcMessage::Request(JsonRpcRequest {
            id,
            method,
            params,
        }))
    } else {
        Ok(JsonRpcMessage::Notification(JsonRpcNotification {
            method,
            params,
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn jsonrpc_and_mcp_error_codes_match_wire_specification() {
        assert_eq!(ERROR_PARSE, -32_700);
        assert_eq!(ERROR_INVALID_REQUEST, -32_600);
        assert_eq!(ERROR_METHOD_NOT_FOUND, -32_601);
        assert_eq!(ERROR_INVALID_PARAMS, -32_602);
        assert_eq!(ERROR_SERVER_NOT_INITIALIZED, -32_002);
    }

    #[test]
    fn parse_message_rejects_empty_method_for_requests_and_notifications() {
        let req_err = parse_message(r#"{"jsonrpc":"2.0","id":7,"method":""}"#)
            .expect_err("request with empty method must be rejected");
        assert_eq!(req_err.id, JsonRpcId::Number(7.into()));
        assert_eq!(req_err.error.as_ref().unwrap().code, -32_600);

        let notif_err = parse_message(r#"{"jsonrpc":"2.0","method":""}"#)
            .expect_err("notification with empty method must be rejected");
        assert_eq!(notif_err.id, JsonRpcId::Null);
        assert_eq!(notif_err.error.as_ref().unwrap().code, -32_600);
    }
}
