//! Property-based fuzzing and schema invariants across all 60 MCP tools in `studio-mcp`.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use proptest::prelude::*;
use serde_json::{Map, Number, Value, json};
use studio_mcp::McpToolDispatcher;
use studio_mcp::error::McpToolError;
use studio_mcp::schema::list_tools;

static TEST_SEQ: AtomicU64 = AtomicU64::new(0);

struct TempWorkspace {
    dir: PathBuf,
    ws_dir: PathBuf,
    sibling_dir: PathBuf,
}

impl TempWorkspace {
    fn new(tag: &str) -> Self {
        let seq = TEST_SEQ.fetch_add(1, Ordering::Relaxed);
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        let dir = std::env::temp_dir().join(format!(
            "scenegrid-mcp-fuzz-{tag}-{}-{nanos}-{seq}",
            std::process::id()
        ));
        let ws_dir = dir.join("workspace");
        let sibling_dir = dir.join("workspace-sibling");
        fs::create_dir_all(&ws_dir).unwrap();
        fs::create_dir_all(&sibling_dir).unwrap();
        Self {
            dir,
            ws_dir,
            sibling_dir,
        }
    }
}

impl Drop for TempWorkspace {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.dir);
    }
}

fn snapshot_outside_workspace(root: &Path, ws_dir: &Path) -> BTreeMap<PathBuf, (bool, u64)> {
    fn walk(current: &Path, ws_dir: &Path, out: &mut BTreeMap<PathBuf, (bool, u64)>) {
        if current == ws_dir {
            return;
        }
        let Ok(entries) = fs::read_dir(current) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path == ws_dir {
                continue;
            }
            let Ok(meta) = fs::symlink_metadata(&path) else {
                continue;
            };
            let is_dir = meta.is_dir();
            let len = if is_dir { 0 } else { meta.len() };
            out.insert(path.clone(), (is_dir, len));
            if is_dir {
                walk(&path, ws_dir, out);
            }
        }
    }

    let mut out = BTreeMap::new();
    walk(root, ws_dir, &mut out);
    out
}

fn build_pcm_wav(frames: usize) -> Vec<u8> {
    let channels = 1u16;
    let sample_rate = 44_100u32;
    let bits_per_sample = 16u16;
    let block_align = channels * (bits_per_sample / 8);
    let byte_rate = sample_rate * u32::from(block_align);
    let data_size = frames * usize::from(block_align);
    let riff_size = 4 + (8 + 16) + (8 + data_size);

    let mut out = Vec::with_capacity(8 + riff_size);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(riff_size as u32).to_le_bytes());
    out.extend_from_slice(b"WAVE");
    out.extend_from_slice(b"fmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&channels.to_le_bytes());
    out.extend_from_slice(&sample_rate.to_le_bytes());
    out.extend_from_slice(&byte_rate.to_le_bytes());
    out.extend_from_slice(&block_align.to_le_bytes());
    out.extend_from_slice(&bits_per_sample.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&(data_size as u32).to_le_bytes());
    out.resize(out.len() + data_size, 0u8);
    out
}

fn seed_active_project(dispatcher: &mut McpToolDispatcher) {
    dispatcher
        .call_tool("create_project", json!({ "project_name": "Fuzz Seed" }))
        .unwrap();
    dispatcher
        .call_tool("upsert_bus", json!({ "id": "master", "gain": 1.0 }))
        .unwrap();
    dispatcher
        .call_tool(
            "upsert_rtpc_param",
            json!({ "id": "intensity", "default_value": 0.5 }),
        )
        .unwrap();
    dispatcher
        .call_tool(
            "upsert_leaf_sound",
            json!({
                "id": "kick",
                "bus_id": "master",
                "bank_id": "core"
            }),
        )
        .unwrap();
}

fn arbitrary_json_string() -> impl Strategy<Value = String> {
    prop_oneof![
        Just(String::new()),
        Just("   ".to_string()),
        Just("\0".to_string()),
        Just("a\x07b".to_string()),
        Just("../escape.json".to_string()),
        Just("..\\escape.json".to_string()),
        Just("../workspace-sibling/escape.json".to_string()),
        Just("/etc/passwd".to_string()),
        Just(r"C:\Windows\win.ini".to_string()),
        Just("🔥🎵".to_string()),
        "[A-Za-z0-9_./\\\\-]{0,32}",
    ]
}

fn arbitrary_json_key() -> impl Strategy<Value = String> {
    prop_oneof![
        Just("path".to_string()),
        Just("output_dir".to_string()),
        Just("source_path".to_string()),
        Just("source_wav_dir".to_string()),
        Just("export_output_dir".to_string()),
        Just("id".to_string()),
        Just("old_id".to_string()),
        Just("new_id".to_string()),
        Just("bus_id".to_string()),
        Just("gain".to_string()),
        Just("regions".to_string()),
        Just("states".to_string()),
        Just("unknown_extra_key".to_string()),
        "[a-z_]{1,12}",
    ]
}

fn arbitrary_json_value() -> impl Strategy<Value = Value> {
    let leaf = prop_oneof![
        Just(Value::Null),
        any::<bool>().prop_map(Value::Bool),
        prop_oneof![
            Just(i64::MIN),
            Just(i64::MAX),
            Just(-1),
            Just(0),
            Just(1),
            -1_000_000i64..=1_000_000,
        ]
        .prop_map(|n| Value::Number(Number::from(n))),
        Just(Value::Number(Number::from(u64::MAX))),
        prop_oneof![
            Just(0.0f64),
            Just(-0.0f64),
            Just(1e308f64),
            Just(-1e308f64),
            Just(1e-308f64),
            -1_000.0f64..=1_000.0,
        ]
        .prop_filter_map("finite JSON float", |f| {
            Number::from_f64(f).map(Value::Number)
        }),
        arbitrary_json_string().prop_map(Value::String),
    ];

    leaf.prop_recursive(3, 32, 6, |inner| {
        prop_oneof![
            prop::collection::vec(inner.clone(), 0..=4).prop_map(Value::Array),
            prop::collection::vec((arbitrary_json_key(), inner), 0..=4).prop_map(|pairs| {
                let mut map = Map::new();
                for (k, v) in pairs {
                    map.insert(k, v);
                }
                Value::Object(map)
            }),
        ]
    })
}

fn assert_boundary_error(tool: &str, path: &str, result: Result<Value, McpToolError>) {
    match result {
        Err(McpToolError::PathOutsideWorkspace { .. } | McpToolError::InvalidPath { .. }) => {}
        other => panic!("expected boundary/path error for {tool}({path:?}), got {other:?}"),
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(32))]

    #[test]
    fn arbitrary_json_fuzz_all_60_tools_never_panics_or_escapes_workspace(
        payload in arbitrary_json_value(),
        with_active_project in any::<bool>(),
    ) {
        let tools = list_tools();
        prop_assert_eq!(tools.len(), 60);

        let ws = TempWorkspace::new("all60");
        let outside_before = snapshot_outside_workspace(&ws.dir, &ws.ws_dir);
        let mut dispatcher = McpToolDispatcher::new(&ws.ws_dir).unwrap();
        if with_active_project {
            seed_active_project(&mut dispatcher);
        }

        for tool in &tools {
            if with_active_project && dispatcher.core().project().is_none() {
                seed_active_project(&mut dispatcher);
            }
            let _ = dispatcher.call_tool(&tool.name, payload.clone());
        }

        let outside_after = snapshot_outside_workspace(&ws.dir, &ws.ws_dir);
        prop_assert_eq!(outside_before, outside_after);
    }

    #[test]
    fn all_60_tools_draft07_schema_invariants_and_determinism(
        repeat_count in 2usize..=5,
        tool_idx in 0usize..60,
    ) {
        let tools = list_tools();
        prop_assert_eq!(tools.len(), 60);

        let mut seen_names = BTreeSet::new();
        for tool in &tools {
            prop_assert!(!tool.name.trim().is_empty());
            prop_assert!(
                seen_names.insert(tool.name.clone()),
                "duplicate tool name '{}'",
                tool.name
            );
            prop_assert!(!tool.description.trim().is_empty());

            let schema = tool
                .input_schema
                .as_object()
                .expect("inputSchema must be a JSON object");
            prop_assert_eq!(schema.get("type").and_then(Value::as_str), Some("object"));

            let properties = schema
                .get("properties")
                .and_then(Value::as_object)
                .expect("inputSchema.properties must be a JSON object");

            if let Some(required) = schema.get("required") {
                let req_arr = required
                    .as_array()
                    .expect("inputSchema.required must be an array");
                for req in req_arr {
                    let req_name = req.as_str().expect("required entry must be a string");
                    prop_assert!(
                        properties.contains_key(req_name),
                        "tool '{}' requires '{}' which is missing from properties",
                        tool.name,
                        req_name
                    );
                }
            }

            prop_assert_eq!(
                schema.get("additionalProperties"),
                Some(&Value::Bool(false)),
                "tool '{}' must set additionalProperties: false",
                tool.name
            );
        }

        let baseline_json = serde_json::to_string(&tools).unwrap();
        for _ in 1..repeat_count {
            let repeated_json = serde_json::to_string(&list_tools()).unwrap();
            prop_assert_eq!(&repeated_json, &baseline_json);
        }

        let round_trip: studio_mcp::schema::McpToolDefinition =
            serde_json::from_str(&serde_json::to_string(&tools[tool_idx]).unwrap()).unwrap();
        prop_assert_eq!(&round_trip, &tools[tool_idx]);
    }
}

fn build_adversarial_path(
    ws: &TempWorkspace,
    variant: u8,
    platform_variant: u8,
    up_count: usize,
    ctrl_byte: u8,
    stem: &str,
) -> String {
    match variant {
        // Cross-platform escapes and invalid paths (all OSes).
        0 => format!("{}{stem}.json", "../".repeat(up_count)),
        1 => format!("../workspace-sibling/{stem}.json"),
        2 => ws
            .sibling_dir
            .join(format!("{stem}.json"))
            .to_string_lossy()
            .into_owned(),
        3 => ws
            .dir
            .join(format!("ext_{stem}.json"))
            .to_string_lossy()
            .into_owned(),
        4 => format!("safe/\0{stem}.wav"),
        5 => format!("safe/{}{stem}.wav", char::from(ctrl_byte)),
        // OS-specific adversarial paths guaranteed to be rejected on the target OS.
        _ => cfg_select! {
            windows => {
                match platform_variant % 6 {
                    0 => format!("{}{stem}.json", "..\\".repeat(up_count)),
                    1 => format!("C:{stem}.json"),
                    2 => format!(r"C:\scenegrid-outside-{stem}.json"),
                    3 => format!(r"\\?\C:\scenegrid-outside-{stem}.json"),
                    4 => format!(r"\abs\{stem}.json"),
                    _ => format!("/abs/{stem}.json"),
                }
            }
            unix => {
                match platform_variant % 3 {
                    0 => "/etc/passwd".to_string(),
                    1 => format!("/tmp/scenegrid-outside-{stem}.json"),
                    _ => format!("/abs/{stem}.json"),
                }
            }
            _ => {
                {
                    let _ = platform_variant;
                    format!("{}{stem}.json", "../".repeat(up_count))
                }
            }
        },
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(48))]

    #[test]
    fn path_containment_fuzz_every_path_accepting_mcp_tool(
        variant in 0u8..9,
        platform_variant in 0u8..6,
        up_count in 1usize..=4,
        ctrl_byte in 0x00u8..0x20,
        stem in "[a-z0-9_]{1,10}",
    ) {
        let ws = TempWorkspace::new("paths");
        let wav_dir = ws.ws_dir.join("assets_src");
        fs::create_dir_all(&wav_dir).unwrap();
        fs::write(wav_dir.join("kick.wav"), build_pcm_wav(1_024)).unwrap();

        let outside_before = snapshot_outside_workspace(&ws.dir, &ws.ws_dir);
        let mut dispatcher = McpToolDispatcher::new(&ws.ws_dir).unwrap();
        dispatcher
            .call_tool("create_project", json!({ "project_name": "Path Fuzz" }))
            .unwrap();
        dispatcher
            .call_tool("upsert_bus", json!({ "id": "master", "gain": 1.0 }))
            .unwrap();
        dispatcher
            .call_tool(
                "upsert_leaf_sound",
                json!({
                    "id": "kick",
                    "bus_id": "master",
                    "asset_stem": "kick",
                    "source_path": "assets_src/kick.wav",
                    "bank_id": "core"
                }),
            )
            .unwrap();

        let bad_path =
            build_adversarial_path(&ws, variant, platform_variant, up_count, ctrl_byte, &stem);

        assert_boundary_error(
            "open_project_file",
            &bad_path,
            dispatcher.call_tool("open_project_file", json!({ "path": bad_path })),
        );
        assert_boundary_error(
            "save_project_file",
            &bad_path,
            dispatcher.call_tool("save_project_file", json!({ "path": bad_path })),
        );
        assert_boundary_error(
            "update_project_metadata(source_wav_dir)",
            &bad_path,
            dispatcher.call_tool(
                "update_project_metadata",
                json!({
                    "project_name": "Path Fuzz",
                    "target_console_version": "0.3.0",
                    "source_wav_dir": bad_path
                }),
            ),
        );
        assert_boundary_error(
            "update_project_metadata(export_output_dir)",
            &bad_path,
            dispatcher.call_tool(
                "update_project_metadata",
                json!({
                    "project_name": "Path Fuzz",
                    "target_console_version": "0.3.0",
                    "export_output_dir": bad_path
                }),
            ),
        );
        assert_boundary_error(
            "upsert_leaf_sound",
            &bad_path,
            dispatcher.call_tool(
                "upsert_leaf_sound",
                json!({
                    "id": "bad_leaf",
                    "bus_id": "master",
                    "source_path": bad_path
                }),
            ),
        );
        assert_boundary_error(
            "upsert_smart_loop_sound",
            &bad_path,
            dispatcher.call_tool(
                "upsert_smart_loop_sound",
                json!({
                    "id": "bad_loop",
                    "bus_id": "master",
                    "source_path": bad_path,
                    "regions": { "main": [0, 1024] }
                }),
            ),
        );
        assert_boundary_error(
            "upsert_wav_asset",
            &bad_path,
            dispatcher.call_tool(
                "upsert_wav_asset",
                json!({
                    "stem": "bad_wav",
                    "source_path": bad_path
                }),
            ),
        );
        assert_boundary_error(
            "update_export_config",
            &bad_path,
            dispatcher.call_tool(
                "update_export_config",
                json!({
                    "packaging_mode": "combined_json",
                    "asset_base_url": "assets",
                    "export_output_dir": bad_path
                }),
            ),
        );
        assert_boundary_error(
            "plan_wav_package_export",
            &bad_path,
            dispatcher.call_tool("plan_wav_package_export", json!({ "output_dir": bad_path })),
        );
        assert_boundary_error(
            "export_wav_package",
            &bad_path,
            dispatcher.call_tool("export_wav_package", json!({ "output_dir": bad_path })),
        );

        // Workspace root itself must be rejected for package export staging safety.
        assert_boundary_error(
            "plan_wav_package_export(.)",
            ".",
            dispatcher.call_tool("plan_wav_package_export", json!({ "output_dir": "." })),
        );
        assert_boundary_error(
            "export_wav_package(.)",
            ".",
            dispatcher.call_tool("export_wav_package", json!({ "output_dir": "." })),
        );

        let outside_after = snapshot_outside_workspace(&ws.dir, &ws.ws_dir);
        prop_assert_eq!(outside_before, outside_after);
    }
}
