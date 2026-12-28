//! Read-only UI/MCP-neutral snapshot, diagnostic, asset preview, and export outcome views.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

use crate::operations::{
    self, AssetPreviewView, BankView, BusView, DiagnosticView, EventView, ExportOutcomeView,
    ExportPlanPreview, MusicFsmView, OperationError, ProjectSnapshotView, ProjectSummaryView,
    RtpcParamView, SequencerConfigView, SmartLoopRegionView, SmartLoopView,
    SnapshotBusOverrideView, SnapshotView, SoundView, diagnostics_to_views,
};
use crate::scenegrid::export::{self, ValidatedWavAsset};
use crate::scenegrid::model::{ManifestPriority, StudioProject, VoiceVirtualization, WavAssetSpec};
use crate::scenegrid::pcm;
use crate::scenegrid::validation::{self, DiagnosticCode, EntityType, ValidationReport};
use crate::scenegrid::wav;

use super::StudioCore;
use super::event_ops::event_action_to_view;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SoundLoopFlag {
    OneShot,
    Looping,
}

impl SoundLoopFlag {
    const fn from_bool(is_loop: bool) -> Self {
        if is_loop {
            Self::Looping
        } else {
            Self::OneShot
        }
    }

    const fn as_bool(self) -> bool {
        matches!(self, Self::Looping)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CliChunkLoopMode {
    OneShot,
    Looping,
}

impl CliChunkLoopMode {
    const fn from_bool(chunk_is_looping: bool) -> Self {
        if chunk_is_looping {
            Self::Looping
        } else {
            Self::OneShot
        }
    }

    const fn as_bool(self) -> bool {
        matches!(self, Self::Looping)
    }
}

struct AssetPreviewRowInput<'a> {
    sound_id: &'a str,
    stem: &'a str,
    priority: ManifestPriority,
    sound_loop: SoundLoopFlag,
    cli_chunk_loop: CliChunkLoopMode,
    clean_base: &'a str,
}

impl StudioCore {
    /// Returns a complete UI/MCP-neutral snapshot of the active project and live preflight diagnostics.
    pub fn project_snapshot_view(&self) -> Result<ProjectSnapshotView, OperationError> {
        let project = self.project_ref()?;
        let report = self.preflight_report_with_source_wav_checks(project);
        let diagnostics = diagnostics_to_views(&report);

        let summary = build_project_summary_view(project, self.project_file_path.as_deref());
        let buses = build_bus_views(project);
        let sounds = build_sound_views(project);
        let banks = build_bank_views(project);
        let snapshots = build_snapshot_views(project);
        let events = build_event_views(project);
        let rtpc_params = build_rtpc_views(project);
        let assets = self.build_asset_preview_rows(project);

        Ok(ProjectSnapshotView {
            summary,
            buses,
            sounds,
            banks,
            snapshots,
            events,
            rtpc_params,
            sequencer: project
                .sequencer
                .map(|seq| SequencerConfigView { ppqn: seq.ppqn }),
            music_fsm: project.music_fsm.as_ref().map(|fsm| MusicFsmView {
                initial_state: fsm.initial_state.clone(),
                global_edges: fsm.global_edges.clone(),
                states: fsm.states.clone(),
            }),
            assets,
            diagnostics,
        })
    }

    /// Runs Milestone 1 preflight validation and returns structured `DiagnosticView` records.
    pub fn preflight_diagnostics_view(&self) -> Result<Vec<DiagnosticView>, OperationError> {
        let project = self.project_ref()?;
        let report = self.preflight_report_with_source_wav_checks(project);
        Ok(diagnostics_to_views(&report))
    }

    fn preflight_report_with_source_wav_checks(&self, project: &StudioProject) -> ValidationReport {
        let mut report = validation::validate_project(project);
        let stems_with_sources: BTreeSet<&str> = project
            .assets
            .iter()
            .filter_map(|(stem, spec)| spec.source_path.as_ref().map(|_| stem.as_str()))
            .collect();

        if stems_with_sources.is_empty() {
            return report;
        }

        // Replace generic zero-metadata errors on source-backed WAV assets with live
        // on-disk inspection diagnostics (missing source, bad RIFF header, compressed PCM, etc.).
        report.diagnostics.retain(|diag| {
            !(diag.code == DiagnosticCode::InvalidWavMetadata
                && diag.entity_type == EntityType::Asset
                && stems_with_sources.contains(diag.entity_id.as_str()))
        });

        let mut parsed_by_stem = BTreeMap::<String, ValidatedWavAsset>::new();
        for stem in stems_with_sources {
            if let Some(parsed) = export::inspect_wav_asset_into_report(
                project,
                self.project_dir.as_deref(),
                stem,
                &mut report,
            ) {
                parsed_by_stem.insert(stem.to_string(), parsed);
            }
        }
        export::revalidate_smart_loop_wav_bounds_and_rate(project, &parsed_by_stem, &mut report);

        report
    }

    /// Builds a dry-run WAV package export preview without writing files to disk.
    pub fn plan_wav_package_preview(
        &self,
        output_dir: impl AsRef<Path>,
    ) -> Result<ExportPlanPreview, OperationError> {
        let plan = self.plan_wav_package_export(output_dir)?;
        let emit_cli = self.project_ref()?.export_settings.emit_cli_handoff;

        let assets = plan
            .assets
            .iter()
            .map(|planned| {
                let resolved_path = planned.source_path.to_string_lossy().into_owned();
                let source_path = self
                    .active_project
                    .as_ref()
                    .and_then(|p| p.assets.get(&planned.stem))
                    .and_then(|spec| spec.source_path.clone())
                    .unwrap_or_else(|| resolved_path.clone());
                let priority_str = match planned.priority {
                    ManifestPriority::Low => "low",
                    ManifestPriority::High => "high",
                };
                let manifest_entry = format!(
                    "{{\"url\":\"{}\",\"priority\":\"{}\"}}",
                    planned.manifest_url, priority_str
                );
                let chunk_loop =
                    CliChunkLoopMode::from_bool(planned.alias_is_looping == Some(true));
                let alias_entry = if emit_cli {
                    format_alias_preview(&planned.stem, planned.priority, chunk_loop)
                } else {
                    "CLI hand-off disabled".to_string()
                };
                let is_loop = self
                    .active_project
                    .as_ref()
                    .and_then(|p| p.sounds.get(&planned.sound_id))
                    .and_then(|s| s.is_loop)
                    .unwrap_or(false);
                AssetPreviewView {
                    sound_id: planned.sound_id.clone(),
                    stem: planned.stem.clone(),
                    source_path,
                    resolved_path,
                    export_asset_path: planned.destination_relative_path.clone(),
                    pcm_mib_display: format!(
                        "{:.6} MiB ({} frames, {}ch, {} Hz)",
                        planned.pcm_size_mib,
                        planned.sample_frames,
                        planned.channels,
                        planned.sample_rate
                    ),
                    manifest_entry,
                    alias_entry,
                    loop_metadata: format!(
                        "sound.isLoop={is_loop}, cli.isLooping={}",
                        chunk_loop.as_bool()
                    ),
                }
            })
            .collect();

        Ok(ExportPlanPreview {
            packaging_mode: plan.packaging_mode.into(),
            output_dir: plan.output_dir.to_string_lossy().into_owned(),
            emit_registry_augmentation: plan.emit_registry_augmentation,
            notes: plan.notes,
            planned_files: plan.files.keys().cloned().collect(),
            assets,
            warnings: plan
                .warnings
                .iter()
                .map(operations::diagnostic_to_view)
                .collect(),
        })
    }

    /// Executes preflight validation and transactional WAV package export, returning summary views.
    pub fn export_wav_package_view(
        &self,
        output_dir: impl AsRef<Path>,
    ) -> Result<ExportOutcomeView, OperationError> {
        let res = self.export_wav_package(output_dir)?;
        Ok(ExportOutcomeView {
            packaging_mode: res.plan.packaging_mode.into(),
            output_dir: res.plan.output_dir.to_string_lossy().into_owned(),
            emit_registry_augmentation: res.plan.emit_registry_augmentation,
            notes: res.plan.notes,
            written_files: res
                .written_files
                .iter()
                .map(|p| p.to_string_lossy().into_owned())
                .collect(),
            copied_wavs: res
                .copied_wavs
                .iter()
                .map(|p| p.to_string_lossy().into_owned())
                .collect(),
            warnings: res
                .plan
                .warnings
                .iter()
                .map(operations::diagnostic_to_view)
                .collect(),
        })
    }

    fn build_asset_preview_rows(&self, project: &StudioProject) -> Vec<AssetPreviewView> {
        let clean_base = project.export_settings.asset_base_url.trim_end_matches('/');
        let mut rows = Vec::new();
        let mut referenced_stems = BTreeSet::new();

        for (sound_id, sound) in &project.sounds {
            if !sound.kind.owns_wav_asset() {
                continue;
            }
            referenced_stems.insert(sound.asset_stem.as_str());
            rows.push(
                self.preview_row_for(
                    project,
                    AssetPreviewRowInput {
                        sound_id,
                        stem: &sound.asset_stem,
                        priority: sound.manifest_priority,
                        sound_loop: SoundLoopFlag::from_bool(sound.is_loop.unwrap_or(false)),
                        cli_chunk_loop: CliChunkLoopMode::from_bool(
                            sound
                                .cli_alias
                                .as_ref()
                                .and_then(|meta| meta.chunk_is_looping)
                                == Some(true),
                        ),
                        clean_base,
                    },
                ),
            );
        }

        for stem in project.assets.keys() {
            if !referenced_stems.contains(stem.as_str()) {
                rows.push(self.preview_row_for(
                    project,
                    AssetPreviewRowInput {
                        sound_id: "(unassigned)",
                        stem,
                        priority: ManifestPriority::Low,
                        sound_loop: SoundLoopFlag::OneShot,
                        cli_chunk_loop: CliChunkLoopMode::OneShot,
                        clean_base,
                    },
                ));
            }
        }

        rows
    }

    fn preview_row_for(
        &self,
        project: &StudioProject,
        input: AssetPreviewRowInput<'_>,
    ) -> AssetPreviewView {
        let spec = project.assets.get(input.stem);
        let source_path = spec.and_then(|s| s.source_path.clone()).unwrap_or_default();
        let resolved_path = if source_path.is_empty() {
            String::new()
        } else {
            let resolved =
                export::resolve_asset_source_path(&source_path, self.project_dir.as_deref());
            fs::canonicalize(&resolved)
                .unwrap_or(resolved)
                .to_string_lossy()
                .into_owned()
        };

        let pcm_mib_display = format_pcm_mib_display(&resolved_path, spec);
        let priority_str = match input.priority {
            ManifestPriority::Low => "low",
            ManifestPriority::High => "high",
        };
        let manifest_url = format!("{}/{}.wav", input.clean_base, input.stem);
        let manifest_entry =
            format!("{{\"url\":\"{manifest_url}\",\"priority\":\"{priority_str}\"}}");
        let alias_entry = if project.export_settings.emit_cli_handoff {
            format_alias_preview(input.stem, input.priority, input.cli_chunk_loop)
        } else {
            "CLI hand-off disabled".to_string()
        };

        AssetPreviewView {
            sound_id: input.sound_id.to_string(),
            stem: input.stem.to_string(),
            source_path,
            resolved_path,
            export_asset_path: format!("assets/{}.wav", input.stem),
            pcm_mib_display,
            manifest_entry,
            alias_entry,
            loop_metadata: format!(
                "sound.isLoop={}, cli.isLooping={}",
                input.sound_loop.as_bool(),
                input.cli_chunk_loop.as_bool()
            ),
        }
    }
}

fn build_project_summary_view(
    project: &StudioProject,
    project_file_path: Option<&Path>,
) -> ProjectSummaryView {
    ProjectSummaryView {
        project_name: project.metadata.project_name.clone(),
        studio_format_version: project.metadata.studio_format_version.clone(),
        target_console_version: project.metadata.target_console_version.clone(),
        target_console_commit: project
            .metadata
            .target_console_commit
            .clone()
            .unwrap_or_default(),
        project_file_path: project_file_path.map_or_default(|p| p.to_string_lossy().into_owned()),
        source_wav_dir: project
            .metadata
            .project_paths
            .source_wav_dir
            .clone()
            .unwrap_or_default(),
        export_output_dir: project
            .metadata
            .project_paths
            .export_output_dir
            .clone()
            .unwrap_or_default(),
        packaging_mode: project.export_settings.packaging_mode.into(),
        asset_base_url: project.export_settings.asset_base_url.clone(),
        emit_bank_id: project.export_settings.emit_bank_id,
        emit_cli_handoff: project.export_settings.emit_cli_handoff,
        emit_registry_augmentation: project.export_settings.emit_registry_augmentation,
        ram_quota_mb: project.export_settings.ram_quota_mb,
        global_voice_limit: project.export_settings.global_voice_limit,
        seed: project.export_settings.seed,
        sequencer: project
            .sequencer
            .map(|seq| SequencerConfigView { ppqn: seq.ppqn }),
        has_music_fsm: project.music_fsm.is_some(),
        music_fsm_state_count: project.music_fsm.as_ref().map_or(0, |fsm| fsm.states.len()),
        music_fsm_global_edge_count: project
            .music_fsm
            .as_ref()
            .map_or(0, |fsm| fsm.global_edges.len()),
    }
}

fn build_bus_views(project: &StudioProject) -> Vec<BusView> {
    project
        .buses
        .iter()
        .map(|(id, bus)| BusView {
            id: id.clone(),
            gain: bus.gain,
            sends: bus.sends.iter().map(|(k, v)| (k.clone(), *v)).collect(),
            filter: bus.filter.clone(),
            sidechain: bus.sidechain,
            rtpc: bus.rtpc.clone(),
        })
        .collect()
}

fn build_sound_views(project: &StudioProject) -> Vec<SoundView> {
    let mut sound_to_bank = BTreeMap::<&str, &str>::new();
    for (bank_id, bank) in &project.banks {
        for s in &bank.sounds {
            sound_to_bank.entry(s.as_str()).or_insert(bank_id.as_str());
        }
    }

    project
        .sounds
        .iter()
        .map(|(id, sound)| {
            let source_path = sound
                .effective_asset_stem()
                .and_then(|stem| project.assets.get(stem))
                .and_then(|spec| spec.source_path.clone())
                .unwrap_or_default();
            let (pitch_var, volume_var, random_offset) = match sound.variation {
                Some(ref v) => (v.pitch_var, v.volume_var, v.random_offset),
                None => (None, None, None),
            };
            let (voice_priority, voice_virtualization) = match sound.voice {
                Some(ref v) => (
                    v.priority,
                    match v.virtualization {
                        Some(VoiceVirtualization::Kill) => "kill".to_string(),
                        Some(VoiceVirtualization::Virtualize) => "virtualize".to_string(),
                        None => String::new(),
                    },
                ),
                None => (None, String::new()),
            };
            let manifest_priority = if sound.kind.owns_wav_asset() {
                match sound.manifest_priority {
                    ManifestPriority::Low => "low".to_string(),
                    ManifestPriority::High => "high".to_string(),
                }
            } else {
                String::new()
            };
            SoundView {
                id: id.clone(),
                kind: sound.kind,
                bus_id: sound.effective_bus_id().map(ToString::to_string),
                asset_stem: sound.effective_asset_stem().map(ToString::to_string),
                source_path,
                bank_id: sound_to_bank
                    .get(id.as_str())
                    .copied()
                    .unwrap_or("")
                    .to_string(),
                manifest_priority,
                is_loop: sound.is_loop.unwrap_or(false),
                pitch_var,
                volume_var,
                random_offset,
                voice_priority,
                voice_virtualization,
                chunk_is_looping: sound
                    .cli_alias
                    .as_ref()
                    .and_then(|meta| meta.chunk_is_looping)
                    .unwrap_or(false),
                ducking: sound.ducking.clone(),
                tail: sound.tail.clone(),
                spatial: sound.spatial.clone(),
                has_panner: sound.has_panner,
                container: sound.container.clone(),
                layered: sound.layered.clone(),
                switch: sound.switch.clone(),
                scatterer: sound.scatterer.clone(),
                smart_loop: sound.smart_loop.as_ref().map(|sl| SmartLoopView {
                    regions: sl
                        .regions
                        .iter()
                        .map(|(region_id, region)| {
                            (
                                region_id.clone(),
                                SmartLoopRegionView {
                                    start_sample: region.start_sample,
                                    end_sample: region.end_sample,
                                    pre_entry: region.pre_entry,
                                    tail: region.tail,
                                    is_transition: sl.transition_regions.contains(region_id),
                                },
                            )
                        })
                        .collect(),
                    bpm: sl.bpm,
                    beats_per_bar: sl.beats_per_bar,
                    crossfade: sl.crossfade,
                    magnets: sl.magnets.clone(),
                }),
                rtpc: sound.rtpc.clone(),
            }
        })
        .collect()
}

fn build_bank_views(project: &StudioProject) -> Vec<BankView> {
    project
        .banks
        .iter()
        .map(|(id, bank)| BankView {
            id: id.clone(),
            declared_id: bank.id.clone(),
            sounds: bank.sounds.clone(),
        })
        .collect()
}

fn build_snapshot_views(project: &StudioProject) -> Vec<SnapshotView> {
    project
        .snapshots
        .iter()
        .map(|(id, snap)| SnapshotView {
            id: id.clone(),
            bus_gains: snap
                .buses
                .iter()
                .map(|(b, g)| (b.clone(), g.gain))
                .collect(),
            bus_overrides: snap
                .buses
                .iter()
                .map(|(b, cfg)| SnapshotBusOverrideView {
                    bus_id: b.clone(),
                    gain: cfg.gain,
                    filter: cfg.filter.clone(),
                    sends: cfg.sends.iter().map(|(t, s)| (t.clone(), *s)).collect(),
                    rtpc: cfg.rtpc.clone(),
                })
                .collect(),
        })
        .collect()
}

fn build_event_views(project: &StudioProject) -> Vec<EventView> {
    project
        .events
        .iter()
        .map(|(id, evt)| EventView {
            id: id.clone(),
            actions: evt.actions.iter().map(event_action_to_view).collect(),
        })
        .collect()
}

fn build_rtpc_views(project: &StudioProject) -> Vec<RtpcParamView> {
    project
        .rtpc_manifest
        .iter()
        .map(|(id, cfg)| RtpcParamView {
            id: id.clone(),
            default_value: cfg.default_value,
            attack: cfg.attack,
            release: cfg.release,
        })
        .collect()
}

fn format_pcm_mib_display(resolved_path: &str, spec: Option<&WavAssetSpec>) -> String {
    if !resolved_path.is_empty()
        && let Ok(parsed) = wav::parse_wav_file(Path::new(resolved_path))
    {
        format!(
            "{:.6} MiB ({} frames, {}ch, {} Hz)",
            parsed.pcm_size_mib, parsed.sample_frames, parsed.channels, parsed.sample_rate
        )
    } else if let Some(s) = spec
        && s.duration_sec > 0.0
        && s.channels > 0
        && s.sample_rate > 0
    {
        format!(
            "{:.6} MiB (metadata)",
            pcm::calculate_pcm_mib(s.duration_sec, s.channels, s.sample_rate)
        )
    } else {
        "Unvalidated / pending source WAV".to_string()
    }
}

fn format_alias_preview(
    stem: &str,
    priority: ManifestPriority,
    chunk_loop: CliChunkLoopMode,
) -> String {
    let priority_str = match priority {
        ManifestPriority::Low => "low",
        ManifestPriority::High => "high",
    };
    if chunk_loop == CliChunkLoopMode::Looping {
        format!("{{\"file\":\"{stem}\",\"priority\":\"{priority_str}\",\"isLooping\":true}}")
    } else if priority == ManifestPriority::High {
        format!("{{\"file\":\"{stem}\",\"priority\":\"high\"}}")
    } else {
        format!("\"{stem}\"")
    }
}
