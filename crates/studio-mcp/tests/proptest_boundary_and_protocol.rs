//! Property-based tests for `WorkspaceBoundary` containment and JSON-RPC 2.0 framing.

use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use proptest::prelude::*;
use serde_json::json;
use studio_mcp::WorkspaceBoundary;
use studio_mcp::error::McpToolError;
use studio_mcp::protocol::{
    ERROR_INVALID_REQUEST, ERROR_PARSE, JSONRPC_VERSION, JsonRpcId, JsonRpcMessage,
    PROTOCOL_VERSION_2024_11_05, PROTOCOL_VERSION_LATEST, negotiate_protocol_version,
    parse_message,
};

static TEST_SEQ: AtomicU64 = AtomicU64::new(0);

struct TempWorkspace {
    dir: PathBuf,
    ws_dir: PathBuf,
}

impl TempWorkspace {
    fn new(tag: &str) -> Self {
        let seq = TEST_SEQ.fetch_add(1, Ordering::Relaxed);
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        let dir = std::env::temp_dir().join(format!(
            "scenegrid-mcp-proptest-{tag}-{}-{nanos}-{seq}",
            std::process::id()
        ));
        let ws_dir = dir.join("workspace");
        let sibling_dir = dir.join("workspace-sibling");
        fs::create_dir_all(&ws_dir).unwrap();
        fs::create_dir_all(&sibling_dir).unwrap();
        Self { dir, ws_dir }
    }
}

impl Drop for TempWorkspace {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.dir);
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    #[test]
    fn workspace_boundary_never_resolves_outside_root(
        parts in prop::collection::vec(
            prop_oneof![
                Just(".."),
                Just("."),
                Just("sub"),
                Just("workspace-sibling"),
                Just("file.json"),
                Just(""),
                Just("\0"),
                Just("/"),
                Just("\\"),
                Just("C:rel"),
                Just("/abs/escape"),
            ],
            1..=8,
        ),
        sep in prop_oneof![Just("/"), Just("\\")],
    ) {
        let ws = TempWorkspace::new("contain");
        let boundary = WorkspaceBoundary::new(&ws.ws_dir).unwrap();
        let raw = parts.join(sep);

        if let Ok(resolved) = boundary.resolve_target_path(&raw) {
            prop_assert!(
                resolved.starts_with(boundary.display_root()),
                "resolve_target_path({raw:?}) escaped workspace: {resolved:?} (root: {:?})",
                boundary.display_root()
            );
        }

        if let Ok(export_dir) = boundary.resolve_export_dir(&raw) {
            prop_assert!(
                export_dir.starts_with(boundary.display_root()),
                "resolve_export_dir({raw:?}) escaped workspace: {export_dir:?} (root: {:?})",
                boundary.display_root()
            );
            prop_assert_ne!(
                export_dir,
                boundary.display_root(),
                "resolve_export_dir({:?}) must not resolve to workspace root",
                raw
            );
        }
    }

    #[test]
    fn workspace_boundary_accepts_safe_nested_paths_and_rejects_escapes(
        segments in prop::collection::vec("[A-Za-z0-9_-]{1,12}", 1..=4),
        up_count in 1usize..=4,
        ctrl_byte in 0x00u8..0x20,
    ) {
        let ws = TempWorkspace::new("safe");
        let boundary = WorkspaceBoundary::new(&ws.ws_dir).unwrap();
        let rel = segments.join("/");

        let target = boundary
            .resolve_target_path(&rel)
            .expect("safe relative path should resolve inside workspace");
        prop_assert!(target.starts_with(boundary.display_root()));
        prop_assert_ne!(target, boundary.display_root());

        let export_dir = boundary
            .resolve_export_dir(&rel)
            .expect("safe relative export dir should resolve inside workspace");
        prop_assert!(export_dir.starts_with(boundary.display_root()));
        prop_assert_ne!(export_dir, boundary.display_root());

        let escaped = format!("{}{rel}", "../".repeat(up_count));
        let escaped_is_outside = matches!(
            boundary.resolve_target_path(&escaped),
            Err(McpToolError::PathOutsideWorkspace { .. })
        );
        prop_assert!(
            escaped_is_outside,
            "expected PathOutsideWorkspace for {:?}",
            escaped
        );

        let with_ctrl = format!("safe/{}bad", char::from(ctrl_byte));
        let ctrl_is_invalid = matches!(
            boundary.resolve_target_path(&with_ctrl),
            Err(McpToolError::InvalidPath { .. })
        );
        prop_assert!(ctrl_is_invalid, "expected InvalidPath for {:?}", with_ctrl);
    }
}

proptest! {
    #[test]
    fn jsonrpc_parse_message_never_panics_and_error_frames_are_valid(line in ".*") {
        if let Err(resp) = parse_message(&line) {
            prop_assert_eq!(resp.jsonrpc.as_str(), JSONRPC_VERSION);
            prop_assert!(resp.result.is_none());
            prop_assert!(
                resp.error
                    .as_ref()
                    .is_some_and(|e| e.code == ERROR_PARSE || e.code == ERROR_INVALID_REQUEST)
            );
        }
    }

    #[test]
    fn jsonrpc_valid_requests_and_notifications_round_trip(
        method in "[a-z/_-]{1,24}",
        id_kind in 0u8..4,
        int_id in any::<i64>(),
        str_id in "[A-Za-z0-9_-]{0,16}",
        has_params in any::<bool>(),
    ) {
        let mut obj = serde_json::Map::new();
        obj.insert("jsonrpc".to_string(), json!(JSONRPC_VERSION));
        obj.insert("method".to_string(), json!(method));
        if has_params {
            obj.insert("params".to_string(), json!({ "k": "v" }));
        }

        let expected_id = match id_kind {
            0 => None,
            1 => {
                obj.insert("id".to_string(), json!(int_id));
                Some(JsonRpcId::Number(serde_json::Number::from(int_id)))
            }
            2 => {
                obj.insert("id".to_string(), json!(str_id));
                Some(JsonRpcId::String(str_id))
            }
            _ => {
                obj.insert("id".to_string(), serde_json::Value::Null);
                Some(JsonRpcId::Null)
            }
        };

        let line = serde_json::to_string(&serde_json::Value::Object(obj)).unwrap();
        let parsed = parse_message(&line).expect("valid JSON-RPC 2.0 frame must parse");

        match (expected_id, parsed) {
            (Some(id), JsonRpcMessage::Request(req)) => {
                prop_assert_eq!(req.id, id);
                prop_assert_eq!(req.method, method);
                prop_assert_eq!(req.params.is_some(), has_params);
            }
            (None, JsonRpcMessage::Notification(notif)) => {
                prop_assert_eq!(notif.method, method);
                prop_assert_eq!(notif.params.is_some(), has_params);
            }
            (expected, actual) => {
                prop_assert!(
                    false,
                    "mismatched message kind: expected id {expected:?}, got {actual:?}"
                );
            }
        }
    }

    #[test]
    fn negotiate_protocol_version_returns_expected_supported_version(
        requested in prop::option::of(".*"),
    ) {
        let expected = if requested.as_deref() == Some(PROTOCOL_VERSION_2024_11_05) {
            PROTOCOL_VERSION_2024_11_05
        } else {
            PROTOCOL_VERSION_LATEST
        };
        prop_assert_eq!(negotiate_protocol_version(requested.as_deref()), expected);
    }
}
