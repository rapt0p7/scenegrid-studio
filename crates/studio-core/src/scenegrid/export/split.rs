//! Split JSON export emitter.

use std::collections::BTreeMap;

use super::combined::to_pretty_json;
use super::dtos::SceneGridCombinedConfig;

pub(super) fn insert_split_json_files(
    combined: &SceneGridCombinedConfig,
    files: &mut BTreeMap<String, String>,
) {
    files.insert("buses.json".to_string(), to_pretty_json(&combined.buses));
    files.insert(
        "snapshots.json".to_string(),
        to_pretty_json(&combined.snapshots),
    );
    files.insert(
        "sound-map.json".to_string(),
        to_pretty_json(&combined.sound_map),
    );
    files.insert("events.json".to_string(), to_pretty_json(&combined.events));
    files.insert("banks.json".to_string(), to_pretty_json(&combined.banks));
    if !combined.rtpc_manifest.is_empty() {
        files.insert(
            "rtpc-manifest.json".to_string(),
            to_pretty_json(&combined.rtpc_manifest),
        );
    }
    if let Some(ref music_fsm) = combined.music_fsm {
        files.insert("music-fsm.json".to_string(), to_pretty_json(music_fsm));
    }
    files.insert(
        "sound-manifest.json".to_string(),
        to_pretty_json(&combined.manifest),
    );
    files.insert(
        "audio-sizes.json".to_string(),
        to_pretty_json(&combined.precalculated_sizes),
    );
}
