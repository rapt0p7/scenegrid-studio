//! ES / TypeScript Barrel export emitter.

use std::collections::BTreeMap;

use serde::Serialize;

use super::combined::to_pretty_json;
use super::dtos::SceneGridCombinedConfig;

/// Controls whether `index.ts` emits `@scene-grid/engine` module augmentation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum RegistryAugmentation {
    Disabled,
    Enabled,
}

impl RegistryAugmentation {
    pub(super) const fn from_enabled(enabled: bool) -> Self {
        if enabled {
            Self::Enabled
        } else {
            Self::Disabled
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum OptionalModuleExport {
    Absent,
    Present,
}

impl OptionalModuleExport {
    const fn from_present(present: bool) -> Self {
        if present { Self::Present } else { Self::Absent }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct TsBarrelIndexOptions {
    registry_augmentation: RegistryAugmentation,
    rtpc_manifest: OptionalModuleExport,
    music_fsm: OptionalModuleExport,
}

pub(super) fn insert_ts_barrel_files(
    combined: &SceneGridCombinedConfig,
    registry_augmentation: RegistryAugmentation,
    files: &mut BTreeMap<String, String>,
) {
    let rtpc_manifest = OptionalModuleExport::from_present(!combined.rtpc_manifest.is_empty());
    let music_fsm = OptionalModuleExport::from_present(combined.music_fsm.is_some());
    files.insert(
        "Buses.ts".to_string(),
        to_ts_default_export(&combined.buses),
    );
    files.insert(
        "Snapshots.ts".to_string(),
        to_ts_default_export(&combined.snapshots),
    );
    files.insert(
        "SoundMap.ts".to_string(),
        to_ts_default_export(&combined.sound_map),
    );
    files.insert(
        "Events.ts".to_string(),
        to_ts_default_export(&combined.events),
    );
    files.insert(
        "BankManifest.ts".to_string(),
        to_ts_default_export(&combined.banks),
    );
    if rtpc_manifest == OptionalModuleExport::Present {
        files.insert(
            "RTPCManifest.ts".to_string(),
            to_ts_default_export(&combined.rtpc_manifest),
        );
    }
    if let Some(ref music_fsm_dto) = combined.music_fsm {
        files.insert(
            "MusicFSM.ts".to_string(),
            to_ts_default_export(music_fsm_dto),
        );
    }
    files.insert(
        "sound-manifest.json".to_string(),
        to_pretty_json(&combined.manifest),
    );
    files.insert(
        "audio-sizes.json".to_string(),
        to_pretty_json(&combined.precalculated_sizes),
    );
    files.insert(
        "index.ts".to_string(),
        ts_barrel_index(TsBarrelIndexOptions {
            registry_augmentation,
            rtpc_manifest,
            music_fsm,
        }),
    );
}

fn to_ts_default_export<T: Serialize>(value: &T) -> String {
    let json =
        serde_json::to_string_pretty(value).expect("SceneGrid export DTOs are always JSON-valid");
    format!("export default {json} as const;\n")
}

fn ts_barrel_index(options: TsBarrelIndexOptions) -> String {
    let has_rtpc_manifest = options.rtpc_manifest == OptionalModuleExport::Present;
    let has_music_fsm = options.music_fsm == OptionalModuleExport::Present;

    if options.registry_augmentation == RegistryAugmentation::Disabled {
        let mut lines = vec![
            "export { default as Buses } from './Buses.js';",
            "export { default as Snapshots } from './Snapshots.js';",
            "export { default as SoundMap } from './SoundMap.js';",
            "export { default as Events } from './Events.js';",
            "export { default as BankManifest } from './BankManifest.js';",
        ];
        if has_rtpc_manifest {
            lines.push("export { default as RTPCManifest } from './RTPCManifest.js';");
        }
        if has_music_fsm {
            lines.push("export { default as MusicFSM } from './MusicFSM.js';");
        }
        lines.push(
            "export { default as AudioSizes } from './audio-sizes.json' with { type: 'json' };",
        );
        lines.push("export { default as SoundManifest } from './sound-manifest.json' with { type: 'json' };");
        lines.push("");
        return lines.join("\n");
    }

    let mut lines = vec![
        "import type {} from '@scene-grid/engine';",
        "import type BankManifest from './BankManifest.js';",
        "import type Events from './Events.js';",
    ];
    if has_rtpc_manifest {
        lines.push("import type RTPCManifest from './RTPCManifest.js';");
    }
    lines.extend([
        "import type Snapshots from './Snapshots.js';",
        "import type SoundMap from './SoundMap.js';",
        "",
        "export { default as Buses } from './Buses.js';",
        "export { default as Snapshots } from './Snapshots.js';",
        "export { default as SoundMap } from './SoundMap.js';",
        "export { default as Events } from './Events.js';",
        "export { default as BankManifest } from './BankManifest.js';",
    ]);
    if has_rtpc_manifest {
        lines.push("export { default as RTPCManifest } from './RTPCManifest.js';");
    }
    if has_music_fsm {
        lines.push("export { default as MusicFSM } from './MusicFSM.js';");
    }
    lines.extend([
        "export { default as AudioSizes } from './audio-sizes.json' with { type: 'json' };",
        "export { default as SoundManifest } from './sound-manifest.json' with { type: 'json' };",
        "",
        "declare module '@scene-grid/engine' {",
        "    export interface SceneGridRegistry {",
        "        SoundIds: keyof typeof SoundMap;",
        "        EventIds: keyof typeof Events;",
        "        BankIds: keyof typeof BankManifest;",
        "        SnapshotIds: keyof typeof Snapshots;",
    ]);
    if has_rtpc_manifest {
        lines.push("        GameParamIds: keyof typeof RTPCManifest;");
    }
    lines.extend(["    }", "}", ""]);
    lines.join("\n")
}
