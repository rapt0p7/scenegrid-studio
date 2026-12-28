//! Combined JSON export emitter and shared pretty-JSON serializer.

use std::collections::BTreeMap;

use serde::Serialize;

use super::dtos::SceneGridCombinedConfig;

pub(super) fn insert_combined_config_only(
    combined: &SceneGridCombinedConfig,
    files: &mut BTreeMap<String, String>,
) {
    files.insert(
        "scenegrid.config.json".to_string(),
        to_pretty_json(combined),
    );
}

pub(super) fn insert_combined_package_files(
    combined: &SceneGridCombinedConfig,
    files: &mut BTreeMap<String, String>,
) {
    insert_combined_config_only(combined, files);
    files.insert(
        "sound-manifest.json".to_string(),
        to_pretty_json(&combined.manifest),
    );
    files.insert(
        "audio-sizes.json".to_string(),
        to_pretty_json(&combined.precalculated_sizes),
    );
}

pub(super) fn to_pretty_json<T: Serialize>(value: &T) -> String {
    let mut json =
        serde_json::to_string_pretty(value).expect("SceneGrid export DTOs are always JSON-valid");
    json.push('\n');
    json
}
