//! Deterministic Milestone 1 WAV asset planning and SceneGrid export generators.
//!
//! All three packaging modes (`CombinedJson`, `SplitJson`, `EsTypeScriptBarrel`) are derived
//! from one validated, normalized `SceneGridCombinedConfig` and never emit Studio metadata.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use serde::Serialize;

use super::model::{ExportPackagingMode, ManifestPriority, SoundKind, StudioProject};
use super::pcm;
use super::validation::{Diagnostic, ValidationReport, validate_project};

/// Planned export location and manifest metadata for one sound's WAV asset.
#[derive(Debug, Clone, PartialEq)]
pub struct PlannedWavAsset {
    pub sound_id: String,
    pub stem: String,
    pub relative_path: String,
    pub manifest_url: String,
    pub priority: ManifestPriority,
    pub pcm_size_mib: f64,
    pub raw_asset_path: Option<String>,
    pub source_path: Option<String>,
}

/// Complete deterministic WAV asset plan generated without copying audio bytes.
#[derive(Debug, Clone, PartialEq)]
pub struct WavAssetPlan {
    pub assets: Vec<PlannedWavAsset>,
    pub raw_assets_dir_enabled: bool,
}

/// Complete deterministic text/config export bundle ready for inspection or writing to disk.
#[derive(Debug, Clone, PartialEq)]
pub struct ExportBundle {
    pub packaging_mode: ExportPackagingMode,
    pub files: BTreeMap<String, String>,
    pub wav_plan: WavAssetPlan,
    pub warnings: Vec<Diagnostic>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct ManifestEntryDto {
    url: String,
    priority: ManifestPriority,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct BusDto {
    gain: f64,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    sends: BTreeMap<String, f64>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct SnapshotBusDto {
    gain: f64,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct SnapshotDto {
    buses: BTreeMap<String, SnapshotBusDto>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct VariationDto {
    #[serde(skip_serializing_if = "Option::is_none")]
    pitch_var: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    volume_var: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    random_offset: Option<f64>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct VoiceDto {
    #[serde(skip_serializing_if = "Option::is_none")]
    priority: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    virtualization: Option<super::model::VoiceVirtualization>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct LeafSoundDto {
    bus_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    is_loop: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    variation: Option<VariationDto>,
    #[serde(skip_serializing_if = "Option::is_none")]
    voice: Option<VoiceDto>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct StopOptionsDto {
    #[serde(skip_serializing_if = "Option::is_none")]
    allow_tail: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    fade_out: Option<f64>,
}

#[derive(Debug, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum EventActionDto {
    Play {
        target: String,
    },
    Stop {
        target: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        options: Option<StopOptionsDto>,
    },
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct EventDto {
    actions: Vec<EventActionDto>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct BankDto {
    #[serde(skip_serializing_if = "Option::is_none")]
    id: Option<String>,
    sounds: Vec<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct SceneGridCombinedConfig {
    manifest: BTreeMap<String, ManifestEntryDto>,
    buses: BTreeMap<String, BusDto>,
    snapshots: BTreeMap<String, SnapshotDto>,
    sound_map: BTreeMap<String, LeafSoundDto>,
    events: BTreeMap<String, EventDto>,
    banks: BTreeMap<String, BankDto>,
    precalculated_sizes: BTreeMap<String, f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    ram_quota_mb: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    global_voice_limit: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    seed: Option<u64>,
}

#[derive(Debug, Serialize)]
#[serde(untagged)]
enum AliasEntryDto {
    Shorthand(String),
    Structured {
        file: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        priority: Option<ManifestPriority>,
        #[serde(rename = "isLooping", skip_serializing_if = "Option::is_none")]
        is_looping: Option<bool>,
    },
}

/// Validates the project and constructs a deterministic WAV asset plan without copying audio files.
pub fn plan_wav_assets(project: &StudioProject) -> Result<WavAssetPlan, ValidationReport> {
    let report = validate_project(project);
    if !report.is_valid() {
        return Err(report);
    }
    Ok(build_wav_plan_unchecked(project))
}

/// Validates and exports the project in the configured packaging mode.
pub fn export_project(project: &StudioProject) -> Result<ExportBundle, ValidationReport> {
    let report = validate_project(project);
    if !report.is_valid() {
        return Err(report);
    }

    let wav_plan = build_wav_plan_unchecked(project);
    let combined = normalize_project_config(project, &wav_plan);
    let mut files = BTreeMap::<String, String>::new();

    match project.export_settings.packaging_mode {
        ExportPackagingMode::CombinedJson => {
            files.insert(
                "scenegrid.config.json".to_string(),
                to_pretty_json(&combined),
            );
        }
        ExportPackagingMode::SplitJson => {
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
            files.insert(
                "sound-manifest.json".to_string(),
                to_pretty_json(&combined.manifest),
            );
            files.insert(
                "audio-sizes.json".to_string(),
                to_pretty_json(&combined.precalculated_sizes),
            );
        }
        ExportPackagingMode::EsTypeScriptBarrel => {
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
            files.insert(
                "sound-manifest.json".to_string(),
                to_pretty_json(&combined.manifest),
            );
            files.insert(
                "audio-sizes.json".to_string(),
                to_pretty_json(&combined.precalculated_sizes),
            );
            files.insert("index.ts".to_string(), ts_barrel_index());
        }
    }

    if project.export_settings.emit_cli_handoff {
        let aliases = build_aliases(project);
        files.insert("aliases.json".to_string(), to_pretty_json(&aliases));
    }

    Ok(ExportBundle {
        packaging_mode: project.export_settings.packaging_mode,
        files,
        wav_plan,
        warnings: report.warnings().cloned().collect(),
    })
}

/// Writes an `ExportBundle`'s generated configuration and manifest files to `output_dir`.
///
/// Audio bytes are intentionally not copied; `bundle.wav_plan` holds the planned asset layout.
pub fn write_export_bundle_to_dir(
    bundle: &ExportBundle,
    output_dir: &Path,
) -> std::io::Result<Vec<PathBuf>> {
    fs::create_dir_all(output_dir)?;
    let mut written = Vec::with_capacity(bundle.files.len());
    for (relative_name, content) in &bundle.files {
        let target_path = output_dir.join(relative_name);
        if let Some(parent) = target_path.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(&target_path, content)?;
        written.push(target_path);
    }
    Ok(written)
}

fn build_wav_plan_unchecked(project: &StudioProject) -> WavAssetPlan {
    let clean_base = project.export_settings.asset_base_url.trim_end_matches('/');
    let raw_assets_dir_enabled = project.export_settings.emit_cli_handoff;

    let mut assets = Vec::with_capacity(project.sounds.len());
    for (sound_id, sound) in &project.sounds {
        if sound.kind != SoundKind::Leaf {
            continue;
        }
        let spec = &project.assets[&sound.asset_stem];
        let pcm_size_mib =
            pcm::calculate_pcm_mib(spec.duration_sec, spec.channels, spec.sample_rate);
        let relative_path = format!("assets/{}.wav", sound.asset_stem);
        let manifest_url = format!("{clean_base}/{}.wav", sound.asset_stem);
        let raw_asset_path = if raw_assets_dir_enabled {
            Some(format!("raw-assets/{}.wav", sound.asset_stem))
        } else {
            None
        };

        assets.push(PlannedWavAsset {
            sound_id: sound_id.clone(),
            stem: sound.asset_stem.clone(),
            relative_path,
            manifest_url,
            priority: sound.manifest_priority,
            pcm_size_mib,
            raw_asset_path,
            source_path: spec.source_path.clone(),
        });
    }

    WavAssetPlan {
        assets,
        raw_assets_dir_enabled,
    }
}

fn normalize_project_config(
    project: &StudioProject,
    wav_plan: &WavAssetPlan,
) -> SceneGridCombinedConfig {
    let mut manifest = BTreeMap::new();
    let mut precalculated_sizes = BTreeMap::new();

    for planned in &wav_plan.assets {
        manifest.insert(
            planned.sound_id.clone(),
            ManifestEntryDto {
                url: planned.manifest_url.clone(),
                priority: planned.priority,
            },
        );
        precalculated_sizes.insert(planned.stem.clone(), planned.pcm_size_mib);
    }

    let buses = project
        .buses
        .iter()
        .map(|(bus_id, bus)| {
            (
                bus_id.clone(),
                BusDto {
                    gain: bus.gain.unwrap_or(1.0),
                    sends: bus.sends.clone(),
                },
            )
        })
        .collect();

    let snapshots = project
        .snapshots
        .iter()
        .map(|(snapshot_id, snapshot)| {
            let snap_buses = snapshot
                .buses
                .iter()
                .map(|(bus_id, bus_cfg)| {
                    (
                        bus_id.clone(),
                        SnapshotBusDto {
                            gain: bus_cfg.gain.unwrap_or(1.0),
                        },
                    )
                })
                .collect();
            (snapshot_id.clone(), SnapshotDto { buses: snap_buses })
        })
        .collect();

    let sound_map = project
        .sounds
        .iter()
        .map(|(sound_id, sound)| {
            let variation = sound.variation.as_ref().map(|v| VariationDto {
                pitch_var: v.pitch_var,
                volume_var: v.volume_var,
                random_offset: v.random_offset,
            });
            let voice = sound.voice.as_ref().map(|v| VoiceDto {
                priority: v.priority,
                virtualization: v.virtualization,
            });
            (
                sound_id.clone(),
                LeafSoundDto {
                    bus_id: sound.bus_id.clone(),
                    is_loop: sound.is_loop,
                    variation,
                    voice,
                },
            )
        })
        .collect();

    let events = project
        .events
        .iter()
        .map(|(event_id, event)| {
            let actions = event
                .actions
                .iter()
                .map(|action| match action {
                    super::model::EventAction::Play { target } => EventActionDto::Play {
                        target: target.clone(),
                    },
                    super::model::EventAction::Stop { target, options } => EventActionDto::Stop {
                        target: target.clone(),
                        options: options.as_ref().map(|opts| StopOptionsDto {
                            allow_tail: opts.allow_tail,
                            fade_out: opts.fade_out,
                        }),
                    },
                })
                .collect();
            (event_id.clone(), EventDto { actions })
        })
        .collect();

    let banks = project
        .banks
        .iter()
        .map(|(bank_id, bank)| {
            let emitted_id = if project.export_settings.emit_bank_id {
                Some(bank_id.clone())
            } else {
                None
            };
            (
                bank_id.clone(),
                BankDto {
                    id: emitted_id,
                    sounds: bank.sounds.clone(),
                },
            )
        })
        .collect();

    SceneGridCombinedConfig {
        manifest,
        buses,
        snapshots,
        sound_map,
        events,
        banks,
        precalculated_sizes,
        ram_quota_mb: project.export_settings.ram_quota_mb,
        global_voice_limit: project.export_settings.global_voice_limit,
        seed: project.export_settings.seed,
    }
}

fn build_aliases(project: &StudioProject) -> BTreeMap<String, AliasEntryDto> {
    let mut aliases = BTreeMap::new();

    for (sound_id, sound) in &project.sounds {
        let force_structured = sound
            .cli_alias
            .as_ref()
            .is_some_and(|meta| meta.force_structured);
        let is_looping_true = sound
            .cli_alias
            .as_ref()
            .and_then(|meta| meta.chunk_is_looping)
            .unwrap_or(sound.is_loop.unwrap_or(false));
        let has_non_default_priority = sound.manifest_priority == ManifestPriority::High;

        let entry = if is_looping_true || has_non_default_priority || force_structured {
            AliasEntryDto::Structured {
                file: sound.asset_stem.clone(),
                priority: Some(sound.manifest_priority),
                is_looping: if is_looping_true { Some(true) } else { None },
            }
        } else {
            AliasEntryDto::Shorthand(sound.asset_stem.clone())
        };

        aliases.insert(sound_id.clone(), entry);
    }

    aliases
}

fn to_pretty_json<T: Serialize>(value: &T) -> String {
    let mut json =
        serde_json::to_string_pretty(value).expect("SceneGrid export DTOs are always JSON-valid");
    json.push('\n');
    json
}

fn to_ts_default_export<T: Serialize>(value: &T) -> String {
    let json =
        serde_json::to_string_pretty(value).expect("SceneGrid export DTOs are always JSON-valid");
    format!("export default {json} as const;\n")
}

fn ts_barrel_index() -> String {
    [
        "export { default as Buses } from './Buses.js';",
        "export { default as Snapshots } from './Snapshots.js';",
        "export { default as SoundMap } from './SoundMap.js';",
        "export { default as Events } from './Events.js';",
        "export { default as BankManifest } from './BankManifest.js';",
        "export { default as AudioSizes } from './audio-sizes.json' with { type: 'json' };",
        "export { default as SoundManifest } from './sound-manifest.json' with { type: 'json' };",
        "",
    ]
    .join("\n")
}
