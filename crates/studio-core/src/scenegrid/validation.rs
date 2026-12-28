//! Pure-Rust Milestone 1 preflight validator with typed structured diagnostics.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use super::model::{
    BusFilterConfig, ConditionConfig, ConditionOperator, ContainerMode, ContainerSourceItem,
    DEFAULT_RAM_QUOTA_MB, DuckingTarget, EventActionKind, LARGE_ASSET_WARNING_MB, MAX_RTPC_PARAMS,
    ManifestPriority, MusicTransitionEdge, QuantizeType, RtpcBindings, RtpcCurve,
    RtpcTargetProperty, SnapshotConfig, SnapshotFilterOverride, SnapshotSendOverride, SoundConfig,
    SoundDuckingConfig, SoundKind, SpatialSetting, StudioProject, VariationConfig,
};
use super::pcm;

/// Upper bound for numeric snapshot send overrides matching Section 10.2 of
/// `docs/SCENEGRID-COMPATIBILITY.md` (`MixerStateResolver.resolveSends()` clamps
/// resolved send values to `[0, 4]`).
const MAX_SNAPSHOT_SEND_MULTIPLIER: f64 = 4.0;
const SPATIAL_MIN_REF_DISTANCE: f64 = 0.1;
const SPATIAL_MAX_REF_DISTANCE: f64 = 10_000.0;
const SPATIAL_DEFAULT_REF_DISTANCE: f64 = 1.0;
const SPATIAL_MAX_DISTANCE: f64 = 100_000.0;
const SPATIAL_MIN_ROLLOFF_FACTOR: f64 = 0.0;
const SPATIAL_MAX_ROLLOFF_FACTOR: f64 = 10.0;

/// Severity level for a preflight validation finding.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DiagnosticSeverity {
    Error,
    Warning,
}

/// Configuration domain owning the diagnosed field or relationship.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EntityType {
    Project,
    Bus,
    Sound,
    Bank,
    Snapshot,
    Event,
    Asset,
    Alias,
    RtpcParam,
    MusicState,
}

/// Machine-readable diagnostic codes for Milestone 1 preflight checks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DiagnosticCode {
    EmptyIdentifier,
    NoBusesDefined,
    MissingBusGain,
    InvalidBusGain,
    InvalidBusFilter,
    SelfBusSend,
    UnknownBusReference,
    InvalidSendGain,
    CyclicBusSend,
    DeferredFeatureUnsupported,
    InvalidSoundOption,
    MissingCompositeConfig,
    EmptyContainerSources,
    InvalidContainerSourceWeight,
    InvalidContainerRange,
    CyclicSoundReference,
    EmptyLayeredLayers,
    InvalidLayerOption,
    LayeredNonManifestSource,
    ContainerCrossBankChildren,
    ContainerRandomNoRepeatTwoSourcesQuirk,
    ContainerUnusedRangeQuirk,
    ContainerUnusedTailQuirk,
    LayeredUnusedVolumeQuirk,
    EmptySwitchTargets,
    InvalidSwitchHysteresis,
    SwitchUnusedTailQuirk,
    ScattererForbiddenBusId,
    EmptyScattererSources,
    InvalidScattererSpawnRate,
    InvalidScattererDistance,
    InvalidScattererMaxPolyphony,
    ScattererCrossBankChildren,
    ScattererUnusedVariationQuirk,
    ScattererUnusedDuckingQuirk,
    ScattererSyncNonSmartLoop,
    InvalidQuantize,
    EmptySmartLoopRegions,
    InvalidSmartLoopOption,
    InvalidSmartLoopRegion,
    InvalidSmartLoopMagnet,
    UnknownSmartLoopRegion,
    SmartLoopMissingBpmQuirk,
    SmartLoopSampleRateQuirk,
    SmartLoopRegionRoleMismatch,
    EmptyMusicFsmStates,
    UnknownMusicStateReference,
    MusicStateIdMismatch,
    MusicFsmNonSmartLoop,
    InvalidMusicFsmEdge,
    MusicFsmHysteresisIgnoredQuirk,
    MusicFsmEmptyConditionsQuirk,
    MusicFsmGlobalEdgeSelfRetriggerQuirk,
    MusicFsmMultiSmartLoopQuirk,
    MusicActionNonSmartLoop,
    MusicTransitionDeadBlendModeQuirk,
    MusicTransitionOptionsDefaultInterruptableQuirk,
    StartLoopTaggedCancelPendingQuirk,
    PlayStingerQuantizedTimingQuirk,
    DuckingTargetSidechainDisabled,
    InvalidDuckingConfig,
    DuckingMultiTargetIntensityQuirk,
    GhostDuckingRisk,
    SelfSoundTail,
    InvalidSpatialConfig,
    ShadowedHasPanner,
    InvalidAssetStem,
    MissingAssetSpec,
    MismatchedAssetStem,
    InvalidWavMetadata,
    NoBanksDefined,
    EmptyBank,
    BankIdMismatch,
    UnknownBankReference,
    UnknownSoundReference,
    UnknownSnapshotReference,
    UnknownEventReference,
    DuplicateSoundInBank,
    SoundMissingFromBanks,
    SoundInMultipleBanks,
    MissingSnapshotBusGain,
    InvalidSnapshotBusGain,
    InvalidSnapshotBusFilter,
    InvalidSnapshotSendGain,
    InvalidEventActionOption,
    SelfEventTrigger,
    CyclicEventTrigger,
    CancelPendingStopActiveVoicesQuirk,
    UnsupportedMultiActionEventEdit,
    InvalidRtpcParamConfig,
    RtpcParamLimitExceeded,
    UnknownRtpcParameter,
    InvalidRtpcBinding,
    UnsupportedRtpcTarget,
    RtpcBusBaseGainBelowUnity,
    RtpcMultiplicativeVeto,
    BusRtpcNoopTargetQuirk,
    BusRtpcSendLevelWithoutStaticSendQuirk,
    ScattererUnusedRtpcQuirk,
    SoundRtpcUnsupportedTargetQuirk,
    SoundRtpcPanWithoutPannerQuirk,
    InvalidExportSetting,
    LargeAssetWarning,
    RamQuotaBreach,
    ConflictingAliasLooping,
    AssetSourceMissing,
    AssetSourceNotReadable,
    InvalidRiffWaveHeader,
    UnsupportedWavFormat,
    MalformedOrTruncatedPcmData,
    DuplicateDestinationStem,
    SourceDestinationCollision,
    ExportDirectoryCollision,
    PcmSizeCalculationFailure,
    WriteOrCopyFailure,
    StaleExportArtifact,
}

/// Structured diagnostic returned by preflight validation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Diagnostic {
    pub severity: DiagnosticSeverity,
    pub code: DiagnosticCode,
    pub entity_type: EntityType,
    pub entity_id: String,
    pub field_path: String,
    pub message: String,
}

/// Full preflight validation report.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ValidationReport {
    pub diagnostics: Vec<Diagnostic>,
}

impl ValidationReport {
    /// Returns `true` when zero error-severity diagnostics are present (warnings allowed).
    pub fn is_valid(&self) -> bool {
        !self
            .diagnostics
            .iter()
            .any(|diag| diag.severity == DiagnosticSeverity::Error)
    }

    /// Iterates over error diagnostics only.
    pub fn errors(&self) -> impl Iterator<Item = &Diagnostic> {
        self.diagnostics
            .iter()
            .filter(|diag| diag.severity == DiagnosticSeverity::Error)
    }

    /// Iterates over warning diagnostics only.
    pub fn warnings(&self) -> impl Iterator<Item = &Diagnostic> {
        self.diagnostics
            .iter()
            .filter(|diag| diag.severity == DiagnosticSeverity::Warning)
    }

    /// Returns `true` if any diagnostic matches `code`.
    pub fn has_code(&self, code: DiagnosticCode) -> bool {
        self.diagnostics.iter().any(|diag| diag.code == code)
    }

    /// Returns `true` if any diagnostic matches `code` and `entity_type`.
    pub fn has_code_for_entity(&self, code: DiagnosticCode, entity_type: EntityType) -> bool {
        self.diagnostics
            .iter()
            .any(|diag| diag.code == code && diag.entity_type == entity_type)
    }

    pub(crate) fn push_error(
        &mut self,
        code: DiagnosticCode,
        entity_type: EntityType,
        entity_id: impl Into<String>,
        field_path: impl Into<String>,
        message: impl Into<String>,
    ) {
        self.diagnostics.push(Diagnostic {
            severity: DiagnosticSeverity::Error,
            code,
            entity_type,
            entity_id: entity_id.into(),
            field_path: field_path.into(),
            message: message.into(),
        });
    }

    pub(crate) fn push_warning(
        &mut self,
        code: DiagnosticCode,
        entity_type: EntityType,
        entity_id: impl Into<String>,
        field_path: impl Into<String>,
        message: impl Into<String>,
    ) {
        self.diagnostics.push(Diagnostic {
            severity: DiagnosticSeverity::Warning,
            code,
            entity_type,
            entity_id: entity_id.into(),
            field_path: field_path.into(),
            message: message.into(),
        });
    }
}

/// Validates a `StudioProject` against Milestone 1 SceneGrid Console compatibility rules.
pub fn validate_project(project: &StudioProject) -> ValidationReport {
    let mut report = ValidationReport::default();

    validate_export_settings(project, &mut report);
    validate_rtpc_manifest(project, &mut report);
    validate_buses(project, &mut report);
    validate_assets(project, &mut report);
    validate_sounds(project, &mut report);
    validate_banks(project, &mut report);
    validate_snapshots(project, &mut report);
    validate_multiplicative_vetoes(project, &mut report);
    validate_ghost_ducking(project, &mut report);
    validate_events(project, &mut report);
    validate_music_fsm(project, &mut report);
    validate_ram_quota(project, &mut report);
    validate_alias_looping(project, &mut report);

    report
}

fn validate_export_settings(project: &StudioProject, report: &mut ValidationReport) {
    let base_url = project.export_settings.asset_base_url.trim();
    let lower = base_url.to_ascii_lowercase();
    let has_invalid_scheme = lower.starts_with("http://localhost")
        || lower.starts_with("https://localhost")
        || lower.starts_with("http://127.0.0.1")
        || lower.starts_with("https://127.0.0.1")
        || lower.starts_with("http://[::1]")
        || lower.starts_with("https://[::1]");

    if base_url.is_empty()
        || base_url.starts_with("//")
        || base_url.contains("..")
        || base_url.chars().any(char::is_whitespace)
        || has_invalid_scheme
    {
        report.push_error(
            DiagnosticCode::InvalidExportSetting,
            EntityType::Project,
            "project",
            "export_settings.asset_base_url",
            format!(
                "Invalid asset_base_url '{}': must be a non-empty relative or allowed base path without whitespace, '..', protocol-relative '//', or loopback URLs.",
                project.export_settings.asset_base_url
            ),
        );
    }

    if let Some(quota) = project.export_settings.ram_quota_mb
        && (!quota.is_finite() || quota <= 0.0)
    {
        report.push_error(
            DiagnosticCode::InvalidExportSetting,
            EntityType::Project,
            "project",
            "export_settings.ram_quota_mb",
            format!("ram_quota_mb must be a finite positive number, got {quota}."),
        );
    }

    if let Some(limit) = project.export_settings.global_voice_limit
        && limit == 0
    {
        report.push_error(
            DiagnosticCode::InvalidExportSetting,
            EntityType::Project,
            "project",
            "export_settings.global_voice_limit",
            "global_voice_limit must be greater than 0 when specified.",
        );
    }
}

fn validate_rtpc_manifest(project: &StudioProject, report: &mut ValidationReport) {
    if project.rtpc_manifest.len() > MAX_RTPC_PARAMS {
        report.push_error(
            DiagnosticCode::RtpcParamLimitExceeded,
            EntityType::Project,
            "project",
            "rtpc_manifest",
            format!(
                "RTPC manifest defines {} parameters, exceeding RTPCManager::MAX_PARAMS ({MAX_RTPC_PARAMS}).",
                project.rtpc_manifest.len()
            ),
        );
    }

    for (param_id, cfg) in &project.rtpc_manifest {
        if param_id.trim().is_empty() {
            report.push_error(
                DiagnosticCode::EmptyIdentifier,
                EntityType::RtpcParam,
                param_id,
                "rtpc_manifest",
                "RTPC parameter identifier must not be empty or whitespace.",
            );
        }

        if let Some(default_value) = cfg.default_value
            && !default_value.is_finite()
        {
            report.push_error(
                DiagnosticCode::InvalidRtpcParamConfig,
                EntityType::RtpcParam,
                param_id,
                format!("rtpc_manifest.{param_id}.defaultValue"),
                format!(
                    "RTPC parameter '{param_id}' defaultValue must be finite, got {default_value}."
                ),
            );
        }

        if let Some(attack) = cfg.attack
            && (!attack.is_finite() || attack < 0.0)
        {
            report.push_error(
                DiagnosticCode::InvalidRtpcParamConfig,
                EntityType::RtpcParam,
                param_id,
                format!("rtpc_manifest.{param_id}.attack"),
                format!(
                    "RTPC parameter '{param_id}' attack must be finite and >= 0.0 ms, got {attack}."
                ),
            );
        }

        if let Some(release) = cfg.release
            && (!release.is_finite() || release < 0.0)
        {
            report.push_error(
                DiagnosticCode::InvalidRtpcParamConfig,
                EntityType::RtpcParam,
                param_id,
                format!("rtpc_manifest.{param_id}.release"),
                format!(
                    "RTPC parameter '{param_id}' release must be finite and >= 0.0 ms, got {release}."
                ),
            );
        }
    }
}

fn validate_buses(project: &StudioProject, report: &mut ValidationReport) {
    if project.buses.is_empty() {
        report.push_error(
            DiagnosticCode::NoBusesDefined,
            EntityType::Project,
            "project",
            "buses",
            "No buses defined in project. At least one bus is required.",
        );
        return;
    }

    for (bus_id, bus) in &project.buses {
        if bus_id.is_empty() {
            report.push_error(
                DiagnosticCode::EmptyIdentifier,
                EntityType::Bus,
                bus_id,
                "buses",
                "Bus identifier must not be empty.",
            );
        }

        match bus.gain {
            None => report.push_error(
                DiagnosticCode::MissingBusGain,
                EntityType::Bus,
                bus_id,
                format!("buses.{bus_id}.gain"),
                format!("Bus '{bus_id}' is missing explicit numeric gain."),
            ),
            Some(gain) if !gain.is_finite() || gain < 0.0 => report.push_error(
                DiagnosticCode::InvalidBusGain,
                EntityType::Bus,
                bus_id,
                format!("buses.{bus_id}.gain"),
                format!("Bus '{bus_id}' has invalid gain {gain}: expected finite number >= 0.0."),
            ),
            Some(_) => {}
        }

        if let Some(ref filter) = bus.filter {
            validate_bus_filter(
                filter,
                EntityType::Bus,
                bus_id,
                &format!("buses.{bus_id}.filter"),
                &format!("Bus '{bus_id}'"),
                DiagnosticCode::InvalidBusFilter,
                report,
            );
        }

        for (target_bus, send_gain) in &bus.sends {
            let field_path = format!("buses.{bus_id}.sends.{target_bus}");
            if !send_gain.is_finite() || *send_gain < 0.0 {
                report.push_error(
                    DiagnosticCode::InvalidSendGain,
                    EntityType::Bus,
                    bus_id,
                    &field_path,
                    format!(
                        "Bus '{bus_id}' send to '{target_bus}' has invalid gain {send_gain}: expected finite number >= 0.0."
                    ),
                );
            }

            if target_bus == bus_id {
                report.push_error(
                    DiagnosticCode::SelfBusSend,
                    EntityType::Bus,
                    bus_id,
                    &field_path,
                    format!("Bus '{bus_id}' sends to itself (feedback loop)."),
                );
            } else if !project.buses.contains_key(target_bus) {
                report.push_error(
                    DiagnosticCode::UnknownBusReference,
                    EntityType::Bus,
                    bus_id,
                    &field_path,
                    format!("Bus '{bus_id}' sends to unknown bus '{target_bus}'."),
                );
            }
        }

        validate_rtpc_bindings(
            project,
            EntityType::Bus,
            bus_id,
            &format!("buses.{bus_id}.rtpc"),
            Some(bus_id.as_str()),
            &bus.rtpc,
            report,
        );
        for (target, binding) in &bus.rtpc {
            let binding_path = format!("buses.{bus_id}.rtpc.{}", target.as_str());
            match target {
                RtpcTargetProperty::Pan | RtpcTargetProperty::Pitch => {
                    report.push_warning(
                        DiagnosticCode::BusRtpcNoopTargetQuirk,
                        EntityType::Bus,
                        bus_id,
                        binding_path,
                        format!(
                            "Bus '{bus_id}' binds rtpc.{}; on buses this target is a no-op in SceneGrid Console 0.4.0 (5792402d).",
                            target.as_str()
                        ),
                    );
                }
                RtpcTargetProperty::SendLevel => {
                    if let Some(ref target_bus) = binding.send_target_bus
                        && !target_bus.trim().is_empty()
                        && target_bus != bus_id
                        && project.buses.contains_key(target_bus)
                        && !bus
                            .sends
                            .get(target_bus)
                            .is_some_and(|g| g.is_finite() && *g > 0.0)
                    {
                        report.push_warning(
                            DiagnosticCode::BusRtpcSendLevelWithoutStaticSendQuirk,
                            EntityType::Bus,
                            bus_id,
                            binding_path,
                            format!(
                                "Bus '{bus_id}' binds rtpc.sendLevel targeting '{target_bus}', which has no non-zero static send on '{bus_id}'; SceneGrid Console 0.4.0 (5792402d) only modulates existing non-zero sends."
                            ),
                        );
                    }
                }
                RtpcTargetProperty::Gain | RtpcTargetProperty::FilterFrequency => {}
            }
        }
    }

    detect_bus_send_cycles(project, report);
}

pub(crate) fn validate_bus_filter(
    filter: &BusFilterConfig,
    entity_type: EntityType,
    entity_id: &str,
    filter_path: &str,
    subject: &str,
    code: DiagnosticCode,
    report: &mut ValidationReport,
) {
    match filter {
        BusFilterConfig::Biquad { frequency, q, .. } => {
            if !frequency.is_finite() || *frequency <= 0.0 {
                report.push_error(
                    code,
                    entity_type,
                    entity_id,
                    format!("{filter_path}.frequency"),
                    format!(
                        "{subject} filter frequency must be a finite number > 0.0, got {frequency}."
                    ),
                );
            }
            if let Some(q_val) = q
                && (!q_val.is_finite() || *q_val <= 0.0)
            {
                report.push_error(
                    code,
                    entity_type,
                    entity_id,
                    format!("{filter_path}.Q"),
                    format!("{subject} filter Q must be a finite number > 0.0, got {q_val}."),
                );
            }
        }
        BusFilterConfig::Reverb {
            reverb_time,
            reverb_decay,
        } => {
            if let Some(time) = reverb_time
                && (!time.is_finite() || *time <= 0.0)
            {
                report.push_error(
                    code,
                    entity_type,
                    entity_id,
                    format!("{filter_path}.reverbTime"),
                    format!(
                        "{subject} filter reverbTime must be a finite number > 0.0, got {time}."
                    ),
                );
            }
            if let Some(decay) = reverb_decay
                && (!decay.is_finite() || *decay <= 0.0)
            {
                report.push_error(
                    code,
                    entity_type,
                    entity_id,
                    format!("{filter_path}.reverbDecay"),
                    format!(
                        "{subject} filter reverbDecay must be a finite number > 0.0, got {decay}."
                    ),
                );
            }
        }
    }
}

fn detect_bus_send_cycles(project: &StudioProject, report: &mut ValidationReport) {
    let mut visited = BTreeSet::<&str>::new();
    let mut visiting = BTreeSet::<&str>::new();
    let mut path = Vec::<&str>::new();

    fn dfs<'a>(
        bus_id: &'a str,
        project: &'a StudioProject,
        visited: &mut BTreeSet<&'a str>,
        visiting: &mut BTreeSet<&'a str>,
        path: &mut Vec<&'a str>,
        report: &mut ValidationReport,
    ) {
        if visiting.contains(bus_id) {
            if let Some(cycle_start) = path.iter().position(|id| *id == bus_id) {
                let mut cycle: Vec<&str> = path[cycle_start..].to_vec();
                cycle.push(bus_id);
                let origin_bus = path.last().copied().unwrap_or(bus_id);
                report.push_error(
                    DiagnosticCode::CyclicBusSend,
                    EntityType::Bus,
                    origin_bus,
                    format!("buses.{origin_bus}.sends.{bus_id}"),
                    format!(
                        "Audio routing loop detected in bus sends: {}.",
                        cycle.join(" -> ")
                    ),
                );
            }
            return;
        }

        if visited.contains(bus_id) {
            return;
        }

        visiting.insert(bus_id);
        path.push(bus_id);

        if let Some(bus) = project.buses.get(bus_id) {
            for target_bus in bus.sends.keys() {
                if target_bus != bus_id && project.buses.contains_key(target_bus) {
                    dfs(target_bus, project, visited, visiting, path, report);
                }
            }
        }

        path.pop();
        visiting.remove(bus_id);
        visited.insert(bus_id);
    }

    for bus_id in project.buses.keys() {
        if !visited.contains(bus_id.as_str()) {
            dfs(
                bus_id.as_str(),
                project,
                &mut visited,
                &mut visiting,
                &mut path,
                report,
            );
        }
    }
}

fn validate_assets(project: &StudioProject, report: &mut ValidationReport) {
    for (asset_key, spec) in &project.assets {
        if !pcm::is_valid_single_dot_stem(asset_key) {
            report.push_error(
                DiagnosticCode::InvalidAssetStem,
                EntityType::Asset,
                asset_key,
                format!("assets.{asset_key}"),
                format!(
                    "Asset map key '{asset_key}' must be a valid single-dot stem ([A-Za-z0-9_-]+, no spaces or dots)."
                ),
            );
        }

        if !pcm::is_valid_single_dot_stem(&spec.stem) {
            report.push_error(
                DiagnosticCode::InvalidAssetStem,
                EntityType::Asset,
                asset_key,
                format!("assets.{asset_key}.stem"),
                format!(
                    "Asset spec stem '{}' must be a valid single-dot stem ([A-Za-z0-9_-]+, no spaces or dots).",
                    spec.stem
                ),
            );
        }

        if asset_key != &spec.stem {
            report.push_error(
                DiagnosticCode::MismatchedAssetStem,
                EntityType::Asset,
                asset_key,
                format!("assets.{asset_key}.stem"),
                format!(
                    "Asset entry key '{asset_key}' does not match spec.stem '{}'.",
                    spec.stem
                ),
            );
        }

        if !spec.duration_sec.is_finite() || spec.duration_sec <= 0.0 {
            report.push_error(
                DiagnosticCode::InvalidWavMetadata,
                EntityType::Asset,
                asset_key,
                format!("assets.{asset_key}.duration_sec"),
                format!(
                    "WAV asset '{asset_key}' must have finite duration_sec > 0.0, got {}.",
                    spec.duration_sec
                ),
            );
        }

        if spec.channels == 0 {
            report.push_error(
                DiagnosticCode::InvalidWavMetadata,
                EntityType::Asset,
                asset_key,
                format!("assets.{asset_key}.channels"),
                format!("WAV asset '{asset_key}' must have channels > 0."),
            );
        }

        if spec.sample_rate == 0 {
            report.push_error(
                DiagnosticCode::InvalidWavMetadata,
                EntityType::Asset,
                asset_key,
                format!("assets.{asset_key}.sample_rate"),
                format!("WAV asset '{asset_key}' must have sample_rate > 0."),
            );
        }
    }
}

fn validate_sounds(project: &StudioProject, report: &mut ValidationReport) {
    for (sound_id, sound) in &project.sounds {
        if sound_id.is_empty() {
            report.push_error(
                DiagnosticCode::EmptyIdentifier,
                EntityType::Sound,
                sound_id,
                "sounds",
                "Sound identifier must not be empty.",
            );
        }

        match sound.kind {
            SoundKind::SmartLoop => validate_smart_loop_sound(project, sound_id, sound, report),
            SoundKind::Leaf => validate_leaf_sound(project, sound_id, sound, report),
            SoundKind::Container => validate_container_sound(project, sound_id, sound, report),
            SoundKind::Layered => validate_layered_sound(project, sound_id, sound, report),
            SoundKind::Switch => validate_switch_sound(project, sound_id, sound, report),
            SoundKind::Scatterer => validate_scatterer_sound(project, sound_id, sound, report),
        }
    }

    detect_composite_sound_cycles(project, report);
}

fn validate_leaf_sound(
    project: &StudioProject,
    sound_id: &str,
    sound: &SoundConfig,
    report: &mut ValidationReport,
) {
    if sound.container.is_some() {
        report.push_error(
            DiagnosticCode::InvalidSoundOption,
            EntityType::Sound,
            sound_id,
            format!("sounds.{sound_id}.container"),
            format!("Leaf sound '{sound_id}' must not define container configuration."),
        );
    }
    if sound.layered.is_some() {
        report.push_error(
            DiagnosticCode::InvalidSoundOption,
            EntityType::Sound,
            sound_id,
            format!("sounds.{sound_id}.layered"),
            format!("Leaf sound '{sound_id}' must not define layered configuration."),
        );
    }
    if sound.switch.is_some() {
        report.push_error(
            DiagnosticCode::InvalidSoundOption,
            EntityType::Sound,
            sound_id,
            format!("sounds.{sound_id}.switch"),
            format!("Leaf sound '{sound_id}' must not define switch configuration."),
        );
    }
    if sound.scatterer.is_some() {
        report.push_error(
            DiagnosticCode::InvalidSoundOption,
            EntityType::Sound,
            sound_id,
            format!("sounds.{sound_id}.scatterer"),
            format!("Leaf sound '{sound_id}' must not define scatterer configuration."),
        );
    }
    if sound.smart_loop.is_some() {
        report.push_error(
            DiagnosticCode::InvalidSoundOption,
            EntityType::Sound,
            sound_id,
            format!("sounds.{sound_id}.smart_loop"),
            format!("Leaf sound '{sound_id}' must not define smart_loop configuration."),
        );
    }

    if !project.buses.contains_key(&sound.bus_id) {
        report.push_error(
            DiagnosticCode::UnknownBusReference,
            EntityType::Sound,
            sound_id,
            format!("sounds.{sound_id}.bus_id"),
            format!(
                "Sound '{sound_id}' references unknown bus '{}'.",
                sound.bus_id
            ),
        );
    }

    if !pcm::is_valid_single_dot_stem(&sound.asset_stem) {
        report.push_error(
            DiagnosticCode::InvalidAssetStem,
            EntityType::Sound,
            sound_id,
            format!("sounds.{sound_id}.asset_stem"),
            format!(
                "Sound '{sound_id}' has invalid asset_stem '{}': expected single-dot stem ([A-Za-z0-9_-]+).",
                sound.asset_stem
            ),
        );
    } else if !project.assets.contains_key(&sound.asset_stem) {
        report.push_error(
            DiagnosticCode::MissingAssetSpec,
            EntityType::Sound,
            sound_id,
            format!("sounds.{sound_id}.asset_stem"),
            format!(
                "Sound '{sound_id}' references asset stem '{}', which is missing from project assets.",
                sound.asset_stem
            ),
        );
    }

    if let Some(ref variation) = sound.variation {
        validate_sound_variation(sound_id, variation, report);
    }

    if let Some(ref voice) = sound.voice
        && let Some(priority) = voice.priority
        && !priority.is_finite()
    {
        report.push_error(
            DiagnosticCode::InvalidSoundOption,
            EntityType::Sound,
            sound_id,
            format!("sounds.{sound_id}.voice.priority"),
            format!("Sound '{sound_id}' voice.priority must be finite."),
        );
    }

    if let Some(ref ducking) = sound.ducking {
        validate_sound_ducking(project, sound_id, ducking, report);
    }

    if let Some(ref tail_id) = sound.tail {
        validate_sound_tail(project, sound_id, tail_id, report);
    }

    validate_sound_spatial_and_panner(sound_id, sound, report);

    validate_rtpc_bindings(
        project,
        EntityType::Sound,
        sound_id,
        &format!("sounds.{sound_id}.rtpc"),
        None,
        &sound.rtpc,
        report,
    );
    validate_sound_rtpc_quirks(sound_id, sound, report);
}

fn validate_container_sound(
    project: &StudioProject,
    sound_id: &str,
    sound: &SoundConfig,
    report: &mut ValidationReport,
) {
    if let Some(bus_id) = sound.effective_bus_id()
        && !project.buses.contains_key(bus_id)
    {
        report.push_error(
            DiagnosticCode::UnknownBusReference,
            EntityType::Sound,
            sound_id,
            format!("sounds.{sound_id}.bus_id"),
            format!("Container sound '{sound_id}' references unknown bus '{bus_id}'."),
        );
    }

    if sound.layered.is_some() {
        report.push_error(
            DiagnosticCode::InvalidSoundOption,
            EntityType::Sound,
            sound_id,
            format!("sounds.{sound_id}.layered"),
            format!("Container sound '{sound_id}' must not define layered configuration."),
        );
    }
    if sound.switch.is_some() {
        report.push_error(
            DiagnosticCode::InvalidSoundOption,
            EntityType::Sound,
            sound_id,
            format!("sounds.{sound_id}.switch"),
            format!("Container sound '{sound_id}' must not define switch configuration."),
        );
    }
    if sound.scatterer.is_some() {
        report.push_error(
            DiagnosticCode::InvalidSoundOption,
            EntityType::Sound,
            sound_id,
            format!("sounds.{sound_id}.scatterer"),
            format!("Container sound '{sound_id}' must not define scatterer configuration."),
        );
    }
    if sound.smart_loop.is_some() {
        report.push_error(
            DiagnosticCode::InvalidSoundOption,
            EntityType::Sound,
            sound_id,
            format!("sounds.{sound_id}.smart_loop"),
            format!("Container sound '{sound_id}' must not define smart_loop configuration."),
        );
    }
    if !sound.asset_stem.is_empty() {
        report.push_error(
            DiagnosticCode::InvalidSoundOption,
            EntityType::Sound,
            sound_id,
            format!("sounds.{sound_id}.asset_stem"),
            format!("Container sound '{sound_id}' does not own a WAV asset_stem."),
        );
    }
    if sound.is_loop.is_some() {
        report.push_error(
            DiagnosticCode::InvalidSoundOption,
            EntityType::Sound,
            sound_id,
            format!("sounds.{sound_id}.is_loop"),
            format!("Container sound '{sound_id}' does not support isLoop."),
        );
    }
    if sound.voice.is_some() {
        report.push_error(
            DiagnosticCode::InvalidSoundOption,
            EntityType::Sound,
            sound_id,
            format!("sounds.{sound_id}.voice"),
            format!("Container sound '{sound_id}' does not support voice settings."),
        );
    }
    if sound.cli_alias.is_some() {
        report.push_error(
            DiagnosticCode::InvalidSoundOption,
            EntityType::Sound,
            sound_id,
            format!("sounds.{sound_id}.cli_alias"),
            format!("Container sound '{sound_id}' does not support CLI alias metadata."),
        );
    }
    if sound.spatial.is_some() {
        report.push_error(
            DiagnosticCode::InvalidSoundOption,
            EntityType::Sound,
            sound_id,
            format!("sounds.{sound_id}.spatial"),
            format!("Container sound '{sound_id}' does not support spatial settings."),
        );
        validate_sound_spatial_and_panner(sound_id, sound, report);
    }
    if sound.has_panner.is_some() {
        report.push_error(
            DiagnosticCode::InvalidSoundOption,
            EntityType::Sound,
            sound_id,
            format!("sounds.{sound_id}.hasPanner"),
            format!("Container sound '{sound_id}' does not support hasPanner."),
        );
    }

    if let Some(ref variation) = sound.variation {
        validate_sound_variation(sound_id, variation, report);
    }

    if let Some(ref ducking) = sound.ducking {
        validate_sound_ducking(project, sound_id, ducking, report);
    }

    if let Some(ref tail_id) = sound.tail {
        validate_sound_tail(project, sound_id, tail_id, report);
        report.push_warning(
            DiagnosticCode::ContainerUnusedTailQuirk,
            EntityType::Sound,
            sound_id,
            format!("sounds.{sound_id}.tail"),
            format!(
                "Container sound '{sound_id}' sets tail '{tail_id}'; SceneGrid Console 0.4.0 (5792402d) AudioRouter.getTailSoundId() resolves the played leaf child ID and ignores Container.tail."
            ),
        );
    }

    let Some(ref container) = sound.container else {
        report.push_error(
            DiagnosticCode::MissingCompositeConfig,
            EntityType::Sound,
            sound_id,
            format!("sounds.{sound_id}.container"),
            format!("Container sound '{sound_id}' is missing its container configuration."),
        );
        validate_rtpc_bindings(
            project,
            EntityType::Sound,
            sound_id,
            &format!("sounds.{sound_id}.rtpc"),
            None,
            &sound.rtpc,
            report,
        );
        validate_sound_rtpc_quirks(sound_id, sound, report);
        return;
    };

    if container.sources.is_empty() {
        report.push_error(
            DiagnosticCode::EmptyContainerSources,
            EntityType::Sound,
            sound_id,
            format!("sounds.{sound_id}.container.sources"),
            format!("Container sound '{sound_id}' must define at least one source."),
        );
    } else {
        for (idx, item) in container.sources.iter().enumerate() {
            let item_path = format!("sounds.{sound_id}.container.sources[{idx}]");
            let target_id = item.sound_id();
            if target_id.trim().is_empty() {
                report.push_error(
                    DiagnosticCode::EmptyIdentifier,
                    EntityType::Sound,
                    sound_id,
                    &item_path,
                    format!("Container sound '{sound_id}' source[{idx}] must not be empty."),
                );
            } else if !project.sounds.contains_key(target_id) {
                report.push_error(
                    DiagnosticCode::UnknownSoundReference,
                    EntityType::Sound,
                    sound_id,
                    &item_path,
                    format!(
                        "Container sound '{sound_id}' source[{idx}] references unknown sound '{target_id}'."
                    ),
                );
            }

            if let ContainerSourceItem::Weighted { weight, .. } = item
                && (!weight.is_finite() || *weight <= 0.0)
            {
                report.push_error(
                    DiagnosticCode::InvalidContainerSourceWeight,
                    EntityType::Sound,
                    sound_id,
                    format!("{item_path}.weight"),
                    format!(
                        "Container sound '{sound_id}' source[{idx}] weight must be finite and > 0.0, got {weight}."
                    ),
                );
            }
        }

        if container.mode == ContainerMode::RandomNoRepeat && container.sources.len() == 2 {
            report.push_warning(
                DiagnosticCode::ContainerRandomNoRepeatTwoSourcesQuirk,
                EntityType::Sound,
                sound_id,
                format!("sounds.{sound_id}.container.sources"),
                format!(
                    "Container sound '{sound_id}' uses random_no_repeat with exactly 2 sources; SceneGrid Console 0.4.0 (5792402d) ContainerPlaybackPolicy loops infinitely on the 3rd play when history holds both indices."
                ),
            );
        }
    }

    if let Some([min, max]) = container.volume_range {
        let field_path = format!("sounds.{sound_id}.container.volume_range");
        if !min.is_finite() || !max.is_finite() || min > max {
            report.push_error(
                DiagnosticCode::InvalidContainerRange,
                EntityType::Sound,
                sound_id,
                field_path,
                format!(
                    "Container sound '{sound_id}' volume_range [{min}, {max}] must be finite with min <= max."
                ),
            );
        } else {
            report.push_warning(
                DiagnosticCode::ContainerUnusedRangeQuirk,
                EntityType::Sound,
                sound_id,
                field_path,
                format!(
                    "Container sound '{sound_id}' sets volumeRange [{min}, {max}], which is unread at runtime in SceneGrid Console 0.4.0 (5792402d)."
                ),
            );
        }
    }

    if let Some([min, max]) = container.pitch_range {
        let field_path = format!("sounds.{sound_id}.container.pitch_range");
        if !min.is_finite() || !max.is_finite() || min > max {
            report.push_error(
                DiagnosticCode::InvalidContainerRange,
                EntityType::Sound,
                sound_id,
                field_path,
                format!(
                    "Container sound '{sound_id}' pitch_range [{min}, {max}] must be finite with min <= max."
                ),
            );
        } else {
            report.push_warning(
                DiagnosticCode::ContainerUnusedRangeQuirk,
                EntityType::Sound,
                sound_id,
                field_path,
                format!(
                    "Container sound '{sound_id}' sets pitchRange [{min}, {max}], which is unread at runtime in SceneGrid Console 0.4.0 (5792402d)."
                ),
            );
        }
    }

    validate_rtpc_bindings(
        project,
        EntityType::Sound,
        sound_id,
        &format!("sounds.{sound_id}.rtpc"),
        None,
        &sound.rtpc,
        report,
    );
    validate_sound_rtpc_quirks(sound_id, sound, report);
}

fn validate_layered_sound(
    project: &StudioProject,
    sound_id: &str,
    sound: &SoundConfig,
    report: &mut ValidationReport,
) {
    if sound.bus_id.trim().is_empty() || !project.buses.contains_key(&sound.bus_id) {
        report.push_error(
            DiagnosticCode::UnknownBusReference,
            EntityType::Sound,
            sound_id,
            format!("sounds.{sound_id}.bus_id"),
            format!(
                "Layered sound '{sound_id}' references unknown or missing bus '{}'.",
                sound.bus_id
            ),
        );
    }

    if sound.container.is_some() {
        report.push_error(
            DiagnosticCode::InvalidSoundOption,
            EntityType::Sound,
            sound_id,
            format!("sounds.{sound_id}.container"),
            format!("Layered sound '{sound_id}' must not define container configuration."),
        );
    }
    if sound.switch.is_some() {
        report.push_error(
            DiagnosticCode::InvalidSoundOption,
            EntityType::Sound,
            sound_id,
            format!("sounds.{sound_id}.switch"),
            format!("Layered sound '{sound_id}' must not define switch configuration."),
        );
    }
    if sound.scatterer.is_some() {
        report.push_error(
            DiagnosticCode::InvalidSoundOption,
            EntityType::Sound,
            sound_id,
            format!("sounds.{sound_id}.scatterer"),
            format!("Layered sound '{sound_id}' must not define scatterer configuration."),
        );
    }
    if sound.smart_loop.is_some() {
        report.push_error(
            DiagnosticCode::InvalidSoundOption,
            EntityType::Sound,
            sound_id,
            format!("sounds.{sound_id}.smart_loop"),
            format!("Layered sound '{sound_id}' must not define smart_loop configuration."),
        );
    }
    if !sound.asset_stem.is_empty() {
        report.push_error(
            DiagnosticCode::InvalidSoundOption,
            EntityType::Sound,
            sound_id,
            format!("sounds.{sound_id}.asset_stem"),
            format!("Layered sound '{sound_id}' does not own a WAV asset_stem."),
        );
    }
    if sound.is_loop.is_some() {
        report.push_error(
            DiagnosticCode::InvalidSoundOption,
            EntityType::Sound,
            sound_id,
            format!("sounds.{sound_id}.is_loop"),
            format!("Layered sound '{sound_id}' does not support isLoop."),
        );
    }
    if sound.variation.is_some() {
        report.push_error(
            DiagnosticCode::InvalidSoundOption,
            EntityType::Sound,
            sound_id,
            format!("sounds.{sound_id}.variation"),
            format!("Layered sound '{sound_id}' does not support variation settings."),
        );
    }
    if sound.voice.is_some() {
        report.push_error(
            DiagnosticCode::InvalidSoundOption,
            EntityType::Sound,
            sound_id,
            format!("sounds.{sound_id}.voice"),
            format!("Layered sound '{sound_id}' does not support voice settings."),
        );
    }
    if sound.cli_alias.is_some() {
        report.push_error(
            DiagnosticCode::InvalidSoundOption,
            EntityType::Sound,
            sound_id,
            format!("sounds.{sound_id}.cli_alias"),
            format!("Layered sound '{sound_id}' does not support CLI alias metadata."),
        );
    }
    if sound.tail.is_some() {
        report.push_error(
            DiagnosticCode::InvalidSoundOption,
            EntityType::Sound,
            sound_id,
            format!("sounds.{sound_id}.tail"),
            format!("Layered sound '{sound_id}' does not support tail."),
        );
    }
    if sound.spatial.is_some() {
        report.push_error(
            DiagnosticCode::InvalidSoundOption,
            EntityType::Sound,
            sound_id,
            format!("sounds.{sound_id}.spatial"),
            format!("Layered sound '{sound_id}' does not support spatial settings."),
        );
    }
    if sound.has_panner.is_some() {
        report.push_error(
            DiagnosticCode::InvalidSoundOption,
            EntityType::Sound,
            sound_id,
            format!("sounds.{sound_id}.hasPanner"),
            format!("Layered sound '{sound_id}' does not support hasPanner."),
        );
    }
    if !sound.rtpc.is_empty() {
        report.push_error(
            DiagnosticCode::UnsupportedRtpcTarget,
            EntityType::Sound,
            sound_id,
            format!("sounds.{sound_id}.rtpc"),
            format!(
                "Layered sound '{sound_id}' does not support inline rtpc bindings in SceneGrid Console's TS/schema contract."
            ),
        );
    }

    if let Some(ref ducking) = sound.ducking {
        validate_sound_ducking(project, sound_id, ducking, report);
    }

    let Some(ref layered) = sound.layered else {
        report.push_error(
            DiagnosticCode::MissingCompositeConfig,
            EntityType::Sound,
            sound_id,
            format!("sounds.{sound_id}.layered"),
            format!("Layered sound '{sound_id}' is missing its layered configuration."),
        );
        return;
    };

    if layered.layers.is_empty() {
        report.push_error(
            DiagnosticCode::EmptyLayeredLayers,
            EntityType::Sound,
            sound_id,
            format!("sounds.{sound_id}.layered.layers"),
            format!("Layered sound '{sound_id}' must define at least one layer."),
        );
        return;
    }

    for (idx, layer) in layered.layers.iter().enumerate() {
        let layer_path = format!("sounds.{sound_id}.layered.layers[{idx}]");
        if layer.src.trim().is_empty() {
            report.push_error(
                DiagnosticCode::EmptyIdentifier,
                EntityType::Sound,
                sound_id,
                format!("{layer_path}.src"),
                format!("Layered sound '{sound_id}' layer[{idx}].src must not be empty."),
            );
        } else if let Some(target_sound) = project.sounds.get(&layer.src) {
            if !target_sound.kind.owns_wav_asset() {
                report.push_error(
                    DiagnosticCode::LayeredNonManifestSource,
                    EntityType::Sound,
                    sound_id,
                    format!("{layer_path}.src"),
                    format!(
                        "Layered sound '{sound_id}' layer[{idx}].src '{}' is {:?}; Console AudioRouter.handleLayering() requires a manifest-backed sound (Leaf or SmartLoop).",
                        layer.src, target_sound.kind
                    ),
                );
            }
        } else {
            report.push_error(
                DiagnosticCode::UnknownSoundReference,
                EntityType::Sound,
                sound_id,
                format!("{layer_path}.src"),
                format!(
                    "Layered sound '{sound_id}' layer[{idx}] references unknown sound '{}'.",
                    layer.src
                ),
            );
        }

        if !layer.delay.is_finite() || layer.delay < 0.0 {
            report.push_error(
                DiagnosticCode::InvalidLayerOption,
                EntityType::Sound,
                sound_id,
                format!("{layer_path}.delay"),
                format!(
                    "Layered sound '{sound_id}' layer[{idx}].delay must be finite and >= 0.0, got {}.",
                    layer.delay
                ),
            );
        }

        if !layer.volume.is_finite() || layer.volume < 0.0 {
            report.push_error(
                DiagnosticCode::InvalidLayerOption,
                EntityType::Sound,
                sound_id,
                format!("{layer_path}.volume"),
                format!(
                    "Layered sound '{sound_id}' layer[{idx}].volume must be finite and >= 0.0, got {}.",
                    layer.volume
                ),
            );
        } else if (layer.volume - 1.0).abs() > f64::EPSILON {
            report.push_warning(
                DiagnosticCode::LayeredUnusedVolumeQuirk,
                EntityType::Sound,
                sound_id,
                format!("{layer_path}.volume"),
                format!(
                    "Layered sound '{sound_id}' layer[{idx}].volume ({}) is not 1.0; SceneGrid Console 0.4.0 (5792402d) AudioRouter.handleLayering() does not apply per-layer volume at runtime.",
                    layer.volume
                ),
            );
        }

        if !layer.rate.is_finite() || layer.rate <= 0.0 {
            report.push_error(
                DiagnosticCode::InvalidLayerOption,
                EntityType::Sound,
                sound_id,
                format!("{layer_path}.rate"),
                format!(
                    "Layered sound '{sound_id}' layer[{idx}].rate must be finite and > 0.0, got {}.",
                    layer.rate
                ),
            );
        }
    }
}

fn reject_disallowed_composite_leaf_fields(
    sound_id: &str,
    kind_label: &str,
    sound: &SoundConfig,
    report: &mut ValidationReport,
) {
    if !sound.asset_stem.is_empty() {
        report.push_error(
            DiagnosticCode::InvalidSoundOption,
            EntityType::Sound,
            sound_id,
            format!("sounds.{sound_id}.asset_stem"),
            format!("{kind_label} sound '{sound_id}' does not own a WAV asset_stem."),
        );
    }
    if sound.is_loop.is_some() {
        report.push_error(
            DiagnosticCode::InvalidSoundOption,
            EntityType::Sound,
            sound_id,
            format!("sounds.{sound_id}.is_loop"),
            format!("{kind_label} sound '{sound_id}' does not support isLoop."),
        );
    }
    if sound.voice.is_some() {
        report.push_error(
            DiagnosticCode::InvalidSoundOption,
            EntityType::Sound,
            sound_id,
            format!("sounds.{sound_id}.voice"),
            format!("{kind_label} sound '{sound_id}' does not support voice settings."),
        );
    }
    if sound.cli_alias.is_some() {
        report.push_error(
            DiagnosticCode::InvalidSoundOption,
            EntityType::Sound,
            sound_id,
            format!("sounds.{sound_id}.cli_alias"),
            format!("{kind_label} sound '{sound_id}' does not support CLI alias metadata."),
        );
    }
    if sound.spatial.is_some() {
        report.push_error(
            DiagnosticCode::InvalidSoundOption,
            EntityType::Sound,
            sound_id,
            format!("sounds.{sound_id}.spatial"),
            format!("{kind_label} sound '{sound_id}' does not support spatial settings."),
        );
    }
    if sound.has_panner.is_some() {
        report.push_error(
            DiagnosticCode::InvalidSoundOption,
            EntityType::Sound,
            sound_id,
            format!("sounds.{sound_id}.hasPanner"),
            format!("{kind_label} sound '{sound_id}' does not support hasPanner."),
        );
    }
}

fn validate_composite_source_list(
    project: &StudioProject,
    sound_id: &str,
    kind_label: &str,
    field_prefix: &str,
    empty_code: DiagnosticCode,
    sources: &[ContainerSourceItem],
    report: &mut ValidationReport,
) {
    if sources.is_empty() {
        report.push_error(
            empty_code,
            EntityType::Sound,
            sound_id,
            field_prefix,
            format!("{kind_label} sound '{sound_id}' must define at least one source."),
        );
        return;
    }

    for (idx, item) in sources.iter().enumerate() {
        let item_path = format!("{field_prefix}[{idx}]");
        let target_id = item.sound_id();
        if target_id.trim().is_empty() {
            report.push_error(
                DiagnosticCode::EmptyIdentifier,
                EntityType::Sound,
                sound_id,
                &item_path,
                format!("{kind_label} sound '{sound_id}' source[{idx}] must not be empty."),
            );
        } else if !project.sounds.contains_key(target_id) {
            report.push_error(
                DiagnosticCode::UnknownSoundReference,
                EntityType::Sound,
                sound_id,
                &item_path,
                format!(
                    "{kind_label} sound '{sound_id}' source[{idx}] references unknown sound '{target_id}'."
                ),
            );
        }

        if let ContainerSourceItem::Weighted { weight, .. } = item
            && (!weight.is_finite() || *weight <= 0.0)
        {
            report.push_error(
                DiagnosticCode::InvalidContainerSourceWeight,
                EntityType::Sound,
                sound_id,
                format!("{item_path}.weight"),
                format!(
                    "{kind_label} sound '{sound_id}' source[{idx}] weight must be finite and > 0.0, got {weight}."
                ),
            );
        }
    }
}

fn validate_switch_sound(
    project: &StudioProject,
    sound_id: &str,
    sound: &SoundConfig,
    report: &mut ValidationReport,
) {
    if let Some(bus_id) = sound.effective_bus_id()
        && !project.buses.contains_key(bus_id)
    {
        report.push_error(
            DiagnosticCode::UnknownBusReference,
            EntityType::Sound,
            sound_id,
            format!("sounds.{sound_id}.bus_id"),
            format!("Switch sound '{sound_id}' references unknown bus '{bus_id}'."),
        );
    }

    if sound.container.is_some() {
        report.push_error(
            DiagnosticCode::InvalidSoundOption,
            EntityType::Sound,
            sound_id,
            format!("sounds.{sound_id}.container"),
            format!("Switch sound '{sound_id}' must not define container configuration."),
        );
    }
    if sound.layered.is_some() {
        report.push_error(
            DiagnosticCode::InvalidSoundOption,
            EntityType::Sound,
            sound_id,
            format!("sounds.{sound_id}.layered"),
            format!("Switch sound '{sound_id}' must not define layered configuration."),
        );
    }
    if sound.scatterer.is_some() {
        report.push_error(
            DiagnosticCode::InvalidSoundOption,
            EntityType::Sound,
            sound_id,
            format!("sounds.{sound_id}.scatterer"),
            format!("Switch sound '{sound_id}' must not define scatterer configuration."),
        );
    }
    if sound.smart_loop.is_some() {
        report.push_error(
            DiagnosticCode::InvalidSoundOption,
            EntityType::Sound,
            sound_id,
            format!("sounds.{sound_id}.smart_loop"),
            format!("Switch sound '{sound_id}' must not define smart_loop configuration."),
        );
    }
    reject_disallowed_composite_leaf_fields(sound_id, "Switch", sound, report);

    if let Some(ref variation) = sound.variation {
        validate_sound_variation(sound_id, variation, report);
    }

    if let Some(ref ducking) = sound.ducking {
        validate_sound_ducking(project, sound_id, ducking, report);
    }

    if let Some(ref tail_id) = sound.tail {
        validate_sound_tail(project, sound_id, tail_id, report);
        report.push_warning(
            DiagnosticCode::SwitchUnusedTailQuirk,
            EntityType::Sound,
            sound_id,
            format!("sounds.{sound_id}.tail"),
            format!(
                "Switch sound '{sound_id}' sets tail '{tail_id}'; SceneGrid Console 0.4.0 (5792402d) AudioRouter.getTailSoundId() resolves the played leaf child ID and ignores Switch.tail."
            ),
        );
    }

    let Some(ref switch) = sound.switch else {
        report.push_error(
            DiagnosticCode::MissingCompositeConfig,
            EntityType::Sound,
            sound_id,
            format!("sounds.{sound_id}.switch"),
            format!("Switch sound '{sound_id}' is missing its switch configuration."),
        );
        validate_rtpc_bindings(
            project,
            EntityType::Sound,
            sound_id,
            &format!("sounds.{sound_id}.rtpc"),
            None,
            &sound.rtpc,
            report,
        );
        validate_sound_rtpc_quirks(sound_id, sound, report);
        return;
    };

    if switch.switch_group.trim().is_empty() {
        report.push_error(
            DiagnosticCode::EmptyIdentifier,
            EntityType::Sound,
            sound_id,
            format!("sounds.{sound_id}.switch.switch_group"),
            format!("Switch sound '{sound_id}' switch_group must not be empty."),
        );
    } else if !project.rtpc_manifest.is_empty()
        && !project.rtpc_manifest.contains_key(&switch.switch_group)
    {
        report.push_error(
            DiagnosticCode::UnknownRtpcParameter,
            EntityType::Sound,
            sound_id,
            format!("sounds.{sound_id}.switch.switch_group"),
            format!(
                "Switch sound '{sound_id}' uses unknown switchGroup (RTPC param) '{}'; declare it in rtpc_manifest.",
                switch.switch_group
            ),
        );
    }

    for (state_key, target_id) in &switch.switches {
        if state_key.trim().is_empty() {
            report.push_error(
                DiagnosticCode::EmptyIdentifier,
                EntityType::Sound,
                sound_id,
                format!("sounds.{sound_id}.switch.switches"),
                format!("Switch sound '{sound_id}' contains an empty switch key."),
            );
        }
        let target_path = format!("sounds.{sound_id}.switch.switches.{state_key}");
        if target_id.trim().is_empty() {
            report.push_error(
                DiagnosticCode::EmptyIdentifier,
                EntityType::Sound,
                sound_id,
                target_path,
                format!("Switch sound '{sound_id}' switch '{state_key}' target must not be empty."),
            );
        } else if !project.sounds.contains_key(target_id) {
            report.push_error(
                DiagnosticCode::UnknownSoundReference,
                EntityType::Sound,
                sound_id,
                target_path,
                format!(
                    "Switch sound '{sound_id}' switch '{state_key}' references unknown sound '{target_id}'."
                ),
            );
        }
    }

    if let Some(ref default_id) = switch.default_switch {
        let default_path = format!("sounds.{sound_id}.switch.default_switch");
        if default_id.trim().is_empty() {
            report.push_error(
                DiagnosticCode::EmptyIdentifier,
                EntityType::Sound,
                sound_id,
                default_path,
                format!("Switch sound '{sound_id}' default_switch must not be empty."),
            );
        } else if !project.sounds.contains_key(default_id) {
            report.push_error(
                DiagnosticCode::UnknownSoundReference,
                EntityType::Sound,
                sound_id,
                default_path,
                format!(
                    "Switch sound '{sound_id}' default_switch references unknown sound '{default_id}'."
                ),
            );
        }
    }

    if switch.switches.is_empty()
        && switch
            .default_switch
            .as_deref()
            .is_none_or(|s| s.trim().is_empty())
    {
        report.push_error(
            DiagnosticCode::EmptySwitchTargets,
            EntityType::Sound,
            sound_id,
            format!("sounds.{sound_id}.switch.switches"),
            format!(
                "Switch sound '{sound_id}' must define at least one switch mapping or a default_switch."
            ),
        );
    }

    if let Some(hysteresis) = switch.hysteresis
        && (!hysteresis.is_finite() || hysteresis < 0.0)
    {
        report.push_error(
            DiagnosticCode::InvalidSwitchHysteresis,
            EntityType::Sound,
            sound_id,
            format!("sounds.{sound_id}.switch.hysteresis"),
            format!(
                "Switch sound '{sound_id}' hysteresis must be finite and >= 0.0, got {hysteresis}."
            ),
        );
    }

    validate_rtpc_bindings(
        project,
        EntityType::Sound,
        sound_id,
        &format!("sounds.{sound_id}.rtpc"),
        None,
        &sound.rtpc,
        report,
    );
    validate_sound_rtpc_quirks(sound_id, sound, report);
}

fn validate_scatterer_sound(
    project: &StudioProject,
    sound_id: &str,
    sound: &SoundConfig,
    report: &mut ValidationReport,
) {
    if !sound.bus_id.is_empty() {
        report.push_error(
            DiagnosticCode::ScattererForbiddenBusId,
            EntityType::Sound,
            sound_id,
            format!("sounds.{sound_id}.bus_id"),
            format!(
                "Scatterer sound '{sound_id}' does not support bus_id; scatterer voices inherit routing from child sounds."
            ),
        );
    }

    if sound.container.is_some() {
        report.push_error(
            DiagnosticCode::InvalidSoundOption,
            EntityType::Sound,
            sound_id,
            format!("sounds.{sound_id}.container"),
            format!("Scatterer sound '{sound_id}' must not define container configuration."),
        );
    }
    if sound.layered.is_some() {
        report.push_error(
            DiagnosticCode::InvalidSoundOption,
            EntityType::Sound,
            sound_id,
            format!("sounds.{sound_id}.layered"),
            format!("Scatterer sound '{sound_id}' must not define layered configuration."),
        );
    }
    if sound.switch.is_some() {
        report.push_error(
            DiagnosticCode::InvalidSoundOption,
            EntityType::Sound,
            sound_id,
            format!("sounds.{sound_id}.switch"),
            format!("Scatterer sound '{sound_id}' must not define switch configuration."),
        );
    }
    if sound.smart_loop.is_some() {
        report.push_error(
            DiagnosticCode::InvalidSoundOption,
            EntityType::Sound,
            sound_id,
            format!("sounds.{sound_id}.smart_loop"),
            format!("Scatterer sound '{sound_id}' must not define smart_loop configuration."),
        );
    }
    reject_disallowed_composite_leaf_fields(sound_id, "Scatterer", sound, report);

    if let Some(ref variation) = sound.variation {
        validate_sound_variation(sound_id, variation, report);
        report.push_warning(
            DiagnosticCode::ScattererUnusedVariationQuirk,
            EntityType::Sound,
            sound_id,
            format!("sounds.{sound_id}.variation"),
            format!(
                "Scatterer sound '{sound_id}' sets variation, which is unused at runtime in SceneGrid Console 0.4.0 (5792402d) AudioRouter.handleScatterer()."
            ),
        );
    }

    if let Some(ref ducking) = sound.ducking {
        validate_sound_ducking(project, sound_id, ducking, report);
        report.push_warning(
            DiagnosticCode::ScattererUnusedDuckingQuirk,
            EntityType::Sound,
            sound_id,
            format!("sounds.{sound_id}.ducking"),
            format!(
                "Scatterer sound '{sound_id}' sets ducking, which is unused at runtime in SceneGrid Console 0.4.0 (5792402d) AudioRouter.handleScatterer()."
            ),
        );
    }

    if let Some(ref tail_id) = sound.tail {
        validate_sound_tail(project, sound_id, tail_id, report);
    }

    validate_rtpc_bindings(
        project,
        EntityType::Sound,
        sound_id,
        &format!("sounds.{sound_id}.rtpc"),
        None,
        &sound.rtpc,
        report,
    );
    if !sound.rtpc.is_empty() {
        report.push_warning(
            DiagnosticCode::ScattererUnusedRtpcQuirk,
            EntityType::Sound,
            sound_id,
            format!("sounds.{sound_id}.rtpc"),
            format!(
                "Scatterer sound '{sound_id}' defines inline rtpc bindings, which are ignored at runtime in SceneGrid Console 0.4.0 (5792402d) AudioRouter.handleScatterer()."
            ),
        );
    }

    let Some(ref scatterer) = sound.scatterer else {
        report.push_error(
            DiagnosticCode::MissingCompositeConfig,
            EntityType::Sound,
            sound_id,
            format!("sounds.{sound_id}.scatterer"),
            format!("Scatterer sound '{sound_id}' is missing its scatterer configuration."),
        );
        return;
    };

    validate_composite_source_list(
        project,
        sound_id,
        "Scatterer",
        &format!("sounds.{sound_id}.scatterer.sources"),
        DiagnosticCode::EmptyScattererSources,
        &scatterer.sources,
        report,
    );

    let [spawn_min, spawn_max] = scatterer.spawn_rate;
    if !spawn_min.is_finite()
        || !spawn_max.is_finite()
        || spawn_min < 0.0
        || spawn_max <= 0.0
        || spawn_min > spawn_max
    {
        report.push_error(
            DiagnosticCode::InvalidScattererSpawnRate,
            EntityType::Sound,
            sound_id,
            format!("sounds.{sound_id}.scatterer.spawn_rate"),
            format!(
                "Scatterer sound '{sound_id}' spawn_rate [{spawn_min}, {spawn_max}] must be finite with min >= 0.0, max > 0.0, and min <= max."
            ),
        );
    }

    if let Some([dist_min, dist_max]) = scatterer.scatter_distance
        && (!dist_min.is_finite() || !dist_max.is_finite() || dist_min < 0.0 || dist_min > dist_max)
    {
        report.push_error(
            DiagnosticCode::InvalidScattererDistance,
            EntityType::Sound,
            sound_id,
            format!("sounds.{sound_id}.scatterer.scatter_distance"),
            format!(
                "Scatterer sound '{sound_id}' scatter_distance [{dist_min}, {dist_max}] must be finite with min >= 0.0 and min <= max."
            ),
        );
    }

    if let Some(max_polyphony) = scatterer.max_polyphony
        && max_polyphony == 0
    {
        report.push_error(
            DiagnosticCode::InvalidScattererMaxPolyphony,
            EntityType::Sound,
            sound_id,
            format!("sounds.{sound_id}.scatterer.max_polyphony"),
            format!("Scatterer sound '{sound_id}' max_polyphony must be > 0, got 0."),
        );
    }

    if let Some(ref sync) = scatterer.sync {
        let sync_prefix = format!("sounds.{sound_id}.scatterer.sync");
        validate_quantize(
            &sync.quantize,
            EntityType::Sound,
            sound_id,
            &format!("{sync_prefix}.quantize"),
            report,
        );

        let ref_id = sync.reference_track_id.trim();
        let ref_path = format!("{sync_prefix}.referenceTrackId");
        if ref_id.is_empty() {
            report.push_error(
                DiagnosticCode::EmptyIdentifier,
                EntityType::Sound,
                sound_id,
                ref_path,
                format!("Scatterer sound '{sound_id}' sync.referenceTrackId must not be empty."),
            );
        } else if let Some(target_sound) = project.sounds.get(ref_id) {
            if target_sound.kind != SoundKind::SmartLoop {
                report.push_error(
                    DiagnosticCode::ScattererSyncNonSmartLoop,
                    EntityType::Sound,
                    sound_id,
                    ref_path,
                    format!(
                        "Scatterer sound '{sound_id}' sync.referenceTrackId '{ref_id}' is {:?}; ScattererSoundRule requires a SmartLoop sound.",
                        target_sound.kind
                    ),
                );
            }
        } else {
            report.push_error(
                DiagnosticCode::UnknownSoundReference,
                EntityType::Sound,
                sound_id,
                ref_path,
                format!(
                    "Scatterer sound '{sound_id}' sync.referenceTrackId references unknown sound '{ref_id}'."
                ),
            );
        }
    }
}

/// Validates a `QuantizeType` value against Console `QuantizeRule` (Section 13.1/13.4).
pub(crate) fn validate_quantize(
    quantize: &QuantizeType,
    entity_type: EntityType,
    entity_id: &str,
    field_path: &str,
    report: &mut ValidationReport,
) {
    if let QuantizeType::ExactPulse { pulse_offset } = quantize
        && (!pulse_offset.is_finite() || *pulse_offset < 0.0 || pulse_offset.fract() != 0.0)
    {
        report.push_error(
            DiagnosticCode::InvalidQuantize,
            entity_type,
            entity_id,
            format!("{field_path}.pulseOffset"),
            format!(
                "QuantizeType ExactPulse.pulseOffset must be a finite non-negative integer, got {pulse_offset}."
            ),
        );
    }
}

/// Console `0.4.0` (`5792402d`) `AudioContextManager(44_100)` sample-rate constant used by `Sequencer`.
pub(crate) const CONSOLE_AUDIO_CONTEXT_SAMPLE_RATE: u32 = 44_100;

/// Checks a `SmartLoop`'s `endSample` bounds and sample rate against authoritative WAV parameters.
pub(crate) fn push_smart_loop_wav_checks(
    sound_id: &str,
    sound: &SoundConfig,
    sample_rate: u32,
    sample_frames: Option<u64>,
    report: &mut ValidationReport,
) {
    if sample_rate > 0 && sample_rate != CONSOLE_AUDIO_CONTEXT_SAMPLE_RATE {
        report.push_warning(
            DiagnosticCode::SmartLoopSampleRateQuirk,
            EntityType::Sound,
            sound_id,
            format!("sounds.{sound_id}.asset_stem"),
            format!(
                "SmartLoop '{sound_id}' WAV sample rate is {sample_rate} Hz; SceneGrid Console 0.4.0 (5792402d) AudioContextManager defaults to {CONSOLE_AUDIO_CONTEXT_SAMPLE_RATE} Hz and Sequencer divides sample indices by AudioContext.sampleRate."
            ),
        );
    }

    if let Some(frames) = sample_frames
        && let Some(ref sl) = sound.smart_loop
    {
        let frames_f64 = frames as f64;
        for (region_id, region) in &sl.regions {
            if region.end_sample.is_finite()
                && region.end_sample >= 0.0
                && region.end_sample.fract() == 0.0
                && region.end_sample > frames_f64
            {
                report.push_error(
                    DiagnosticCode::InvalidSmartLoopRegion,
                    EntityType::Sound,
                    sound_id,
                    format!("sounds.{sound_id}.smart_loop.regions.{region_id}[1]"),
                    format!(
                        "SmartLoop '{sound_id}' region '{region_id}' endSample ({}) exceeds WAV sample frame count ({frames}).",
                        region.end_sample
                    ),
                );
            }
        }
    }
}

fn validate_smart_loop_sound(
    project: &StudioProject,
    sound_id: &str,
    sound: &SoundConfig,
    report: &mut ValidationReport,
) {
    if sound.container.is_some() {
        report.push_error(
            DiagnosticCode::InvalidSoundOption,
            EntityType::Sound,
            sound_id,
            format!("sounds.{sound_id}.container"),
            format!("SmartLoop sound '{sound_id}' must not define container configuration."),
        );
    }
    if sound.layered.is_some() {
        report.push_error(
            DiagnosticCode::InvalidSoundOption,
            EntityType::Sound,
            sound_id,
            format!("sounds.{sound_id}.layered"),
            format!("SmartLoop sound '{sound_id}' must not define layered configuration."),
        );
    }
    if sound.switch.is_some() {
        report.push_error(
            DiagnosticCode::InvalidSoundOption,
            EntityType::Sound,
            sound_id,
            format!("sounds.{sound_id}.switch"),
            format!("SmartLoop sound '{sound_id}' must not define switch configuration."),
        );
    }
    if sound.scatterer.is_some() {
        report.push_error(
            DiagnosticCode::InvalidSoundOption,
            EntityType::Sound,
            sound_id,
            format!("sounds.{sound_id}.scatterer"),
            format!("SmartLoop sound '{sound_id}' must not define scatterer configuration."),
        );
    }
    // Section 13.1: ISmartLoopSoundConfig does not extend IBaseSoundConfig; only busId and smartLoop exist.
    if sound.is_loop.is_some() {
        report.push_error(
            DiagnosticCode::InvalidSoundOption,
            EntityType::Sound,
            sound_id,
            format!("sounds.{sound_id}.is_loop"),
            format!("SmartLoop sound '{sound_id}' does not support isLoop."),
        );
    }
    if sound.variation.is_some() {
        report.push_error(
            DiagnosticCode::InvalidSoundOption,
            EntityType::Sound,
            sound_id,
            format!("sounds.{sound_id}.variation"),
            format!("SmartLoop sound '{sound_id}' does not support variation settings."),
        );
    }
    if sound.voice.is_some() {
        report.push_error(
            DiagnosticCode::InvalidSoundOption,
            EntityType::Sound,
            sound_id,
            format!("sounds.{sound_id}.voice"),
            format!("SmartLoop sound '{sound_id}' does not support voice settings."),
        );
    }
    if sound.ducking.is_some() {
        report.push_error(
            DiagnosticCode::InvalidSoundOption,
            EntityType::Sound,
            sound_id,
            format!("sounds.{sound_id}.ducking"),
            format!("SmartLoop sound '{sound_id}' does not support ducking."),
        );
    }
    if sound.tail.is_some() {
        report.push_error(
            DiagnosticCode::InvalidSoundOption,
            EntityType::Sound,
            sound_id,
            format!("sounds.{sound_id}.tail"),
            format!("SmartLoop sound '{sound_id}' does not support tail."),
        );
    }
    if sound.spatial.is_some() {
        report.push_error(
            DiagnosticCode::InvalidSoundOption,
            EntityType::Sound,
            sound_id,
            format!("sounds.{sound_id}.spatial"),
            format!("SmartLoop sound '{sound_id}' does not support spatial settings."),
        );
    }
    if sound.has_panner.is_some() {
        report.push_error(
            DiagnosticCode::InvalidSoundOption,
            EntityType::Sound,
            sound_id,
            format!("sounds.{sound_id}.hasPanner"),
            format!("SmartLoop sound '{sound_id}' does not support hasPanner."),
        );
    }
    if !sound.rtpc.is_empty() {
        report.push_error(
            DiagnosticCode::UnsupportedRtpcTarget,
            EntityType::Sound,
            sound_id,
            format!("sounds.{sound_id}.rtpc"),
            format!(
                "SmartLoop sound '{sound_id}' does not support inline rtpc bindings in SceneGrid Console's TS/schema contract (use smartLoop.magnets[].condition)."
            ),
        );
    }

    if !project.buses.contains_key(&sound.bus_id) {
        report.push_error(
            DiagnosticCode::UnknownBusReference,
            EntityType::Sound,
            sound_id,
            format!("sounds.{sound_id}.bus_id"),
            format!(
                "SmartLoop sound '{sound_id}' references unknown bus '{}'.",
                sound.bus_id
            ),
        );
    }

    let asset_spec = if !pcm::is_valid_single_dot_stem(&sound.asset_stem) {
        report.push_error(
            DiagnosticCode::InvalidAssetStem,
            EntityType::Sound,
            sound_id,
            format!("sounds.{sound_id}.asset_stem"),
            format!(
                "SmartLoop sound '{sound_id}' has invalid asset_stem '{}': expected single-dot stem ([A-Za-z0-9_-]+).",
                sound.asset_stem
            ),
        );
        None
    } else if let Some(spec) = project.assets.get(&sound.asset_stem) {
        Some(spec)
    } else {
        report.push_error(
            DiagnosticCode::MissingAssetSpec,
            EntityType::Sound,
            sound_id,
            format!("sounds.{sound_id}.asset_stem"),
            format!(
                "SmartLoop sound '{sound_id}' references asset stem '{}', which is missing from project assets.",
                sound.asset_stem
            ),
        );
        None
    };

    let Some(ref sl) = sound.smart_loop else {
        report.push_error(
            DiagnosticCode::MissingCompositeConfig,
            EntityType::Sound,
            sound_id,
            format!("sounds.{sound_id}.smart_loop"),
            format!("SmartLoop sound '{sound_id}' is missing its smart_loop configuration."),
        );
        return;
    };

    match sl.bpm {
        None => {
            report.push_warning(
                DiagnosticCode::SmartLoopMissingBpmQuirk,
                EntityType::Sound,
                sound_id,
                format!("sounds.{sound_id}.smart_loop.bpm"),
                format!(
                    "SmartLoop '{sound_id}' omits bpm; SceneGrid Console 0.4.0 (5792402d) Sequencer defaults omitted bpm to 120 in getPlaybackInfo() but 60 in calculateTransitionTargetTime()."
                ),
            );
        }
        Some(bpm) if !bpm.is_finite() || bpm <= 0.0 => {
            report.push_error(
                DiagnosticCode::InvalidSmartLoopOption,
                EntityType::Sound,
                sound_id,
                format!("sounds.{sound_id}.smart_loop.bpm"),
                format!("SmartLoop '{sound_id}' bpm must be finite and > 0.0, got {bpm}."),
            );
        }
        Some(_) => {}
    }

    if let Some(bpb) = sl.beats_per_bar
        && (!bpb.is_finite() || bpb <= 0.0)
    {
        report.push_error(
            DiagnosticCode::InvalidSmartLoopOption,
            EntityType::Sound,
            sound_id,
            format!("sounds.{sound_id}.smart_loop.beatsPerBar"),
            format!("SmartLoop '{sound_id}' beatsPerBar must be finite and > 0.0, got {bpb}."),
        );
    }

    if let Some(cf) = sl.crossfade
        && (!cf.is_finite() || cf < 0.0)
    {
        report.push_error(
            DiagnosticCode::InvalidSmartLoopOption,
            EntityType::Sound,
            sound_id,
            format!("sounds.{sound_id}.smart_loop.crossfade"),
            format!("SmartLoop '{sound_id}' crossfade must be finite and >= 0.0 ms, got {cf}."),
        );
    }

    if sl.regions.is_empty() {
        report.push_error(
            DiagnosticCode::EmptySmartLoopRegions,
            EntityType::Sound,
            sound_id,
            format!("sounds.{sound_id}.smart_loop.regions"),
            format!("SmartLoop '{sound_id}' must define at least one region."),
        );
    } else {
        for (region_id, region) in &sl.regions {
            let region_path = format!("sounds.{sound_id}.smart_loop.regions.{region_id}");
            if region_id.trim().is_empty() {
                report.push_error(
                    DiagnosticCode::EmptyIdentifier,
                    EntityType::Sound,
                    sound_id,
                    format!("sounds.{sound_id}.smart_loop.regions"),
                    format!("SmartLoop '{sound_id}' contains an empty region identifier."),
                );
            }

            let start_ok = region.start_sample.is_finite()
                && region.start_sample >= 0.0
                && region.start_sample.fract() == 0.0;
            if !start_ok {
                report.push_error(
                    DiagnosticCode::InvalidSmartLoopRegion,
                    EntityType::Sound,
                    sound_id,
                    format!("{region_path}[0]"),
                    format!(
                        "SmartLoop '{sound_id}' region '{region_id}' startSample must be a finite non-negative integer, got {}.",
                        region.start_sample
                    ),
                );
            }

            let end_ok = region.end_sample.is_finite()
                && region.end_sample >= 0.0
                && region.end_sample.fract() == 0.0;
            if !end_ok {
                report.push_error(
                    DiagnosticCode::InvalidSmartLoopRegion,
                    EntityType::Sound,
                    sound_id,
                    format!("{region_path}[1]"),
                    format!(
                        "SmartLoop '{sound_id}' region '{region_id}' endSample must be a finite non-negative integer, got {}.",
                        region.end_sample
                    ),
                );
            }

            if start_ok && end_ok && region.start_sample >= region.end_sample {
                report.push_error(
                    DiagnosticCode::InvalidSmartLoopRegion,
                    EntityType::Sound,
                    sound_id,
                    region_path.clone(),
                    format!(
                        "SmartLoop '{sound_id}' region '{region_id}' requires startSample ({}) < endSample ({}).",
                        region.start_sample, region.end_sample
                    ),
                );
            }

            if !region.pre_entry.is_finite() || region.pre_entry < 0.0 {
                report.push_error(
                    DiagnosticCode::InvalidSmartLoopRegion,
                    EntityType::Sound,
                    sound_id,
                    format!("{region_path}[2]"),
                    format!(
                        "SmartLoop '{sound_id}' region '{region_id}' preEntry must be finite and >= 0.0 ms, got {}.",
                        region.pre_entry
                    ),
                );
            }

            if !region.tail.is_finite() || region.tail < 0.0 {
                report.push_error(
                    DiagnosticCode::InvalidSmartLoopRegion,
                    EntityType::Sound,
                    sound_id,
                    format!("{region_path}[3]"),
                    format!(
                        "SmartLoop '{sound_id}' region '{region_id}' tail must be finite and >= 0.0 ms, got {}.",
                        region.tail
                    ),
                );
            }
        }
    }

    if let Some(spec) = asset_spec {
        let max_frames =
            (spec.duration_sec.is_finite() && spec.duration_sec > 0.0 && spec.sample_rate > 0)
                .then(|| (spec.duration_sec * f64::from(spec.sample_rate)).round() as u64);
        push_smart_loop_wav_checks(sound_id, sound, spec.sample_rate, max_frames, report);
    }

    for region_id in &sl.transition_regions {
        if !sl.regions.contains_key(region_id) {
            report.push_error(
                DiagnosticCode::UnknownSmartLoopRegion,
                EntityType::Sound,
                sound_id,
                format!("sounds.{sound_id}.smart_loop.transition_regions.{region_id}"),
                format!(
                    "SmartLoop '{sound_id}' transition_regions lists unknown region '{region_id}'."
                ),
            );
        }
    }

    for (idx, magnet) in sl.magnets.iter().enumerate() {
        let magnet_path = format!("sounds.{sound_id}.smart_loop.magnets[{idx}]");
        if magnet.region.trim().is_empty() {
            report.push_error(
                DiagnosticCode::EmptyIdentifier,
                EntityType::Sound,
                sound_id,
                format!("{magnet_path}.region"),
                format!("SmartLoop '{sound_id}' magnet[{idx}].region must not be empty."),
            );
        } else if !sl.regions.contains_key(&magnet.region) {
            report.push_error(
                DiagnosticCode::UnknownSmartLoopRegion,
                EntityType::Sound,
                sound_id,
                format!("{magnet_path}.region"),
                format!(
                    "SmartLoop '{sound_id}' magnet[{idx}].region references unknown region '{}'.",
                    magnet.region
                ),
            );
        } else if sl.transition_regions.contains(&magnet.region) {
            report.push_warning(
                DiagnosticCode::SmartLoopRegionRoleMismatch,
                EntityType::Sound,
                sound_id,
                format!("{magnet_path}.region"),
                format!(
                    "SmartLoop '{sound_id}' magnet[{idx}].region '{}' is marked as a transition region (is_transition=true) but used as a loop source slot.",
                    magnet.region
                ),
            );
        }

        if magnet.target_region.trim().is_empty() {
            report.push_error(
                DiagnosticCode::EmptyIdentifier,
                EntityType::Sound,
                sound_id,
                format!("{magnet_path}.targetRegion"),
                format!("SmartLoop '{sound_id}' magnet[{idx}].targetRegion must not be empty."),
            );
        } else if !sl.regions.contains_key(&magnet.target_region) {
            report.push_error(
                DiagnosticCode::UnknownSmartLoopRegion,
                EntityType::Sound,
                sound_id,
                format!("{magnet_path}.targetRegion"),
                format!(
                    "SmartLoop '{sound_id}' magnet[{idx}].targetRegion references unknown region '{}'.",
                    magnet.target_region
                ),
            );
        } else if sl.transition_regions.contains(&magnet.target_region) {
            report.push_warning(
                DiagnosticCode::SmartLoopRegionRoleMismatch,
                EntityType::Sound,
                sound_id,
                format!("{magnet_path}.targetRegion"),
                format!(
                    "SmartLoop '{sound_id}' magnet[{idx}].targetRegion '{}' is marked as a transition region (is_transition=true) but used as a loop target slot.",
                    magnet.target_region
                ),
            );
        }

        if let Some(ref transition_region) = magnet.transition_region_name {
            if transition_region.trim().is_empty() {
                report.push_error(
                    DiagnosticCode::EmptyIdentifier,
                    EntityType::Sound,
                    sound_id,
                    format!("{magnet_path}.transitionRegionName"),
                    format!(
                        "SmartLoop '{sound_id}' magnet[{idx}].transitionRegionName must not be empty."
                    ),
                );
            } else if !sl.regions.contains_key(transition_region) {
                report.push_error(
                    DiagnosticCode::UnknownSmartLoopRegion,
                    EntityType::Sound,
                    sound_id,
                    format!("{magnet_path}.transitionRegionName"),
                    format!(
                        "SmartLoop '{sound_id}' magnet[{idx}].transitionRegionName references unknown region '{transition_region}'."
                    ),
                );
            } else if !sl.transition_regions.is_empty()
                && !sl.transition_regions.contains(transition_region)
            {
                report.push_warning(
                    DiagnosticCode::SmartLoopRegionRoleMismatch,
                    EntityType::Sound,
                    sound_id,
                    format!("{magnet_path}.transitionRegionName"),
                    format!(
                        "SmartLoop '{sound_id}' magnet[{idx}].transitionRegionName '{transition_region}' is not marked as a transition region (is_transition=false) while this SmartLoop defines transition regions."
                    ),
                );
            }
        }

        validate_quantize(
            &magnet.quantize,
            EntityType::Sound,
            sound_id,
            &format!("{magnet_path}.quantize"),
            report,
        );

        if let Some(cf) = magnet.crossfade_duration
            && (!cf.is_finite() || cf < 0.0)
        {
            report.push_error(
                DiagnosticCode::InvalidSmartLoopMagnet,
                EntityType::Sound,
                sound_id,
                format!("{magnet_path}.crossfadeDuration"),
                format!(
                    "SmartLoop '{sound_id}' magnet[{idx}].crossfadeDuration must be finite and >= 0.0 ms, got {cf}."
                ),
            );
        }

        if let Some(tail) = magnet.tail_duration
            && (!tail.is_finite() || tail < 0.0)
        {
            report.push_error(
                DiagnosticCode::InvalidSmartLoopMagnet,
                EntityType::Sound,
                sound_id,
                format!("{magnet_path}.tailDuration"),
                format!(
                    "SmartLoop '{sound_id}' magnet[{idx}].tailDuration must be finite and >= 0.0 ms, got {tail}."
                ),
            );
        }

        let cond_path = format!("{magnet_path}.condition");
        if magnet.condition.param.trim().is_empty() {
            report.push_error(
                DiagnosticCode::EmptyIdentifier,
                EntityType::Sound,
                sound_id,
                format!("{cond_path}.param"),
                format!("SmartLoop '{sound_id}' magnet[{idx}].condition.param must not be empty."),
            );
        } else if !project.rtpc_manifest.is_empty()
            && !project.rtpc_manifest.contains_key(&magnet.condition.param)
        {
            report.push_error(
                DiagnosticCode::UnknownRtpcParameter,
                EntityType::Sound,
                sound_id,
                format!("{cond_path}.param"),
                format!(
                    "SmartLoop '{sound_id}' magnet[{idx}] uses unknown RTPC param '{}'; declare it in rtpc_manifest.",
                    magnet.condition.param
                ),
            );
        }

        if !magnet.condition.value.is_finite() {
            report.push_error(
                DiagnosticCode::InvalidSmartLoopMagnet,
                EntityType::Sound,
                sound_id,
                format!("{cond_path}.value"),
                format!(
                    "SmartLoop '{sound_id}' magnet[{idx}].condition.value must be finite, got {}.",
                    magnet.condition.value
                ),
            );
        }

        if let Some(hysteresis) = magnet.condition.hysteresis
            && (!hysteresis.is_finite() || hysteresis < 0.0)
        {
            report.push_error(
                DiagnosticCode::InvalidSmartLoopMagnet,
                EntityType::Sound,
                sound_id,
                format!("{cond_path}.hysteresis"),
                format!(
                    "SmartLoop '{sound_id}' magnet[{idx}].condition.hysteresis must be finite and >= 0.0, got {hysteresis}."
                ),
            );
        }
    }
}

fn validate_sound_variation(
    sound_id: &str,
    variation: &VariationConfig,
    report: &mut ValidationReport,
) {
    if let Some(pitch) = variation.pitch_var
        && (!pitch.is_finite() || pitch < 0.0)
    {
        report.push_error(
            DiagnosticCode::InvalidSoundOption,
            EntityType::Sound,
            sound_id,
            format!("sounds.{sound_id}.variation.pitch_var"),
            format!("Sound '{sound_id}' pitch_var must be finite and >= 0.0, got {pitch}."),
        );
    }
    if let Some(vol) = variation.volume_var
        && (!vol.is_finite() || vol < 0.0)
    {
        report.push_error(
            DiagnosticCode::InvalidSoundOption,
            EntityType::Sound,
            sound_id,
            format!("sounds.{sound_id}.variation.volume_var"),
            format!("Sound '{sound_id}' volume_var must be finite and >= 0.0, got {vol}."),
        );
    }
    if let Some(offset) = variation.random_offset
        && (!offset.is_finite() || offset < 0.0)
    {
        report.push_error(
            DiagnosticCode::InvalidSoundOption,
            EntityType::Sound,
            sound_id,
            format!("sounds.{sound_id}.variation.random_offset"),
            format!("Sound '{sound_id}' random_offset must be finite and >= 0.0, got {offset}."),
        );
    }
}

fn validate_sound_tail(
    project: &StudioProject,
    sound_id: &str,
    tail_id: &str,
    report: &mut ValidationReport,
) {
    let tail_path = format!("sounds.{sound_id}.tail");
    if tail_id.is_empty() {
        report.push_error(
            DiagnosticCode::EmptyIdentifier,
            EntityType::Sound,
            sound_id,
            tail_path,
            format!("Sound '{sound_id}' tail SoundId must not be empty."),
        );
    } else if tail_id == sound_id {
        report.push_error(
            DiagnosticCode::SelfSoundTail,
            EntityType::Sound,
            sound_id,
            tail_path,
            format!("Sound '{sound_id}' cannot reference itself as its own tail."),
        );
    } else if !project.sounds.contains_key(tail_id) {
        report.push_error(
            DiagnosticCode::UnknownSoundReference,
            EntityType::Sound,
            sound_id,
            tail_path,
            format!("Sound '{sound_id}' references unknown tail sound '{tail_id}'."),
        );
    }
}

fn detect_composite_sound_cycles(project: &StudioProject, report: &mut ValidationReport) {
    let mut adjacency = BTreeMap::<&str, BTreeMap<&str, String>>::new();

    for (sound_id, sound) in &project.sounds {
        let mut record_edge = |target: &str, field_path: String| {
            if target == sound_id {
                report.push_error(
                    DiagnosticCode::CyclicSoundReference,
                    EntityType::Sound,
                    sound_id,
                    field_path,
                    format!("Composite sound '{sound_id}' cannot reference itself."),
                );
            } else if let Some((existing_target, _)) = project.sounds.get_key_value(target) {
                adjacency
                    .entry(sound_id.as_str())
                    .or_default()
                    .entry(existing_target.as_str())
                    .or_insert(field_path);
            }
        };

        match sound.kind {
            SoundKind::Container => {
                if let Some(ref container) = sound.container {
                    for (idx, item) in container.sources.iter().enumerate() {
                        record_edge(
                            item.sound_id(),
                            format!("sounds.{sound_id}.container.sources[{idx}]"),
                        );
                    }
                }
            }
            SoundKind::Switch => {
                if let Some(ref switch) = sound.switch {
                    for (state_key, target) in &switch.switches {
                        record_edge(
                            target.as_str(),
                            format!("sounds.{sound_id}.switch.switches.{state_key}"),
                        );
                    }
                    if let Some(ref default_id) = switch.default_switch {
                        record_edge(
                            default_id.as_str(),
                            format!("sounds.{sound_id}.switch.default_switch"),
                        );
                    }
                }
            }
            SoundKind::Scatterer => {
                if let Some(ref scatterer) = sound.scatterer {
                    for (idx, item) in scatterer.sources.iter().enumerate() {
                        record_edge(
                            item.sound_id(),
                            format!("sounds.{sound_id}.scatterer.sources[{idx}]"),
                        );
                    }
                }
            }
            SoundKind::Layered => {
                if let Some(ref layered) = sound.layered {
                    for (idx, layer) in layered.layers.iter().enumerate() {
                        record_edge(
                            layer.src.as_str(),
                            format!("sounds.{sound_id}.layered.layers[{idx}].src"),
                        );
                    }
                }
            }
            SoundKind::Leaf | SoundKind::SmartLoop => {}
        }
    }

    let mut visited = BTreeSet::<&str>::new();
    let mut visiting = BTreeSet::<&str>::new();
    let mut path = Vec::<&str>::new();

    fn dfs<'a>(
        sound_id: &'a str,
        adjacency: &BTreeMap<&'a str, BTreeMap<&'a str, String>>,
        visited: &mut BTreeSet<&'a str>,
        visiting: &mut BTreeSet<&'a str>,
        path: &mut Vec<&'a str>,
        report: &mut ValidationReport,
    ) {
        if visiting.contains(sound_id) {
            if let Some(cycle_start) = path.iter().position(|id| *id == sound_id) {
                let mut cycle: Vec<&str> = path[cycle_start..].to_vec();
                cycle.push(sound_id);
                let origin_sound = path.last().copied().unwrap_or(sound_id);
                let field_path = adjacency
                    .get(origin_sound)
                    .and_then(|targets| targets.get(sound_id))
                    .cloned()
                    .unwrap_or_else(|| format!("sounds.{origin_sound}"));
                report.push_error(
                    DiagnosticCode::CyclicSoundReference,
                    EntityType::Sound,
                    origin_sound,
                    field_path,
                    format!(
                        "Composite sound cycle detected across composite references: {}.",
                        cycle.join(" -> ")
                    ),
                );
            }
            return;
        }

        if visited.contains(sound_id) {
            return;
        }

        visiting.insert(sound_id);
        path.push(sound_id);

        if let Some(targets) = adjacency.get(sound_id) {
            for target_sound in targets.keys() {
                dfs(target_sound, adjacency, visited, visiting, path, report);
            }
        }

        path.pop();
        visiting.remove(sound_id);
        visited.insert(sound_id);
    }

    for sound_id in adjacency.keys() {
        if !visited.contains(sound_id) {
            dfs(
                sound_id,
                &adjacency,
                &mut visited,
                &mut visiting,
                &mut path,
                report,
            );
        }
    }
}

fn validate_sound_ducking(
    project: &StudioProject,
    sound_id: &str,
    ducking: &SoundDuckingConfig,
    report: &mut ValidationReport,
) {
    if let Some(ref target) = ducking.target {
        let is_multiple = matches!(target, DuckingTarget::Multiple(_));
        for (idx, target_bus) in target.as_slice().iter().enumerate() {
            let field_path = if is_multiple {
                format!("sounds.{sound_id}.ducking.target[{idx}]")
            } else {
                format!("sounds.{sound_id}.ducking.target")
            };

            if let Some(bus_cfg) = project.buses.get(target_bus) {
                if !bus_cfg.sidechain.is_some_and(|sc| sc.enabled) {
                    report.push_error(
                        DiagnosticCode::DuckingTargetSidechainDisabled,
                        EntityType::Sound,
                        sound_id,
                        field_path,
                        format!(
                            "Sound '{sound_id}' targets bus '{target_bus}' for ducking, but sidechain is not enabled on '{target_bus}' bus."
                        ),
                    );
                }
            } else {
                report.push_error(
                    DiagnosticCode::UnknownBusReference,
                    EntityType::Sound,
                    sound_id,
                    field_path,
                    format!("Sound '{sound_id}' has invalid ducking target '{target_bus}'."),
                );
            }
        }
    }

    if let Some(intensity) = ducking.intensity {
        let intensity_path = format!("sounds.{sound_id}.ducking.intensity");
        if !intensity.is_finite() || intensity < 0.0 {
            report.push_error(
                DiagnosticCode::InvalidDuckingConfig,
                EntityType::Sound,
                sound_id,
                intensity_path,
                format!(
                    "Sound '{sound_id}' ducking.intensity must be a finite number >= 0.0, got {intensity}."
                ),
            );
        } else if ducking
            .target
            .as_ref()
            .is_some_and(|t| t.as_slice().len() > 1)
            && (intensity - 1.0).abs() > f64::EPSILON
        {
            report.push_warning(
                DiagnosticCode::DuckingMultiTargetIntensityQuirk,
                EntityType::Sound,
                sound_id,
                intensity_path,
                format!(
                    "Sound '{sound_id}' sets ducking.intensity ({intensity}) with multiple target buses; SceneGrid Console 0.4.0 (5792402d) DuckingManager applies numeric intensity only to target[0] and defaults subsequent targets to 1.0."
                ),
            );
        }
    }
}

fn validate_sound_spatial_and_panner(
    sound_id: &str,
    sound: &super::model::SoundConfig,
    report: &mut ValidationReport,
) {
    if let Some(SpatialSetting::Config(ref cfg)) = sound.spatial {
        let ref_valid = if let Some(ref_dist) = cfg.ref_distance {
            if !ref_dist.is_finite()
                || !(SPATIAL_MIN_REF_DISTANCE..=SPATIAL_MAX_REF_DISTANCE).contains(&ref_dist)
            {
                report.push_error(
                    DiagnosticCode::InvalidSpatialConfig,
                    EntityType::Sound,
                    sound_id,
                    format!("sounds.{sound_id}.spatial.refDistance"),
                    format!(
                        "Sound '{sound_id}' spatial.refDistance must be a finite number in {SPATIAL_MIN_REF_DISTANCE}..={SPATIAL_MAX_REF_DISTANCE}, got {ref_dist}."
                    ),
                );
                None
            } else {
                Some(ref_dist)
            }
        } else {
            Some(SPATIAL_DEFAULT_REF_DISTANCE)
        };

        if let Some(max_dist) = cfg.max_distance {
            let max_path = format!("sounds.{sound_id}.spatial.maxDistance");
            if !max_dist.is_finite()
                || !(SPATIAL_MIN_REF_DISTANCE..=SPATIAL_MAX_DISTANCE).contains(&max_dist)
            {
                report.push_error(
                    DiagnosticCode::InvalidSpatialConfig,
                    EntityType::Sound,
                    sound_id,
                    max_path,
                    format!(
                        "Sound '{sound_id}' spatial.maxDistance must be a finite number in {SPATIAL_MIN_REF_DISTANCE}..={SPATIAL_MAX_DISTANCE}, got {max_dist}."
                    ),
                );
            } else if let Some(effective_ref) = ref_valid
                && max_dist < effective_ref
            {
                report.push_error(
                    DiagnosticCode::InvalidSpatialConfig,
                    EntityType::Sound,
                    sound_id,
                    max_path,
                    format!(
                        "Sound '{sound_id}' spatial.maxDistance ({max_dist}) must be >= effective refDistance ({effective_ref})."
                    ),
                );
            }
        }

        if let Some(rolloff) = cfg.rolloff_factor
            && (!rolloff.is_finite()
                || !(SPATIAL_MIN_ROLLOFF_FACTOR..=SPATIAL_MAX_ROLLOFF_FACTOR).contains(&rolloff))
        {
            report.push_error(
                DiagnosticCode::InvalidSpatialConfig,
                EntityType::Sound,
                sound_id,
                format!("sounds.{sound_id}.spatial.rolloffFactor"),
                format!(
                    "Sound '{sound_id}' spatial.rolloffFactor must be a finite number in {SPATIAL_MIN_ROLLOFF_FACTOR}..={SPATIAL_MAX_ROLLOFF_FACTOR}, got {rolloff}."
                ),
            );
        }
    }

    if sound
        .spatial
        .as_ref()
        .is_some_and(SpatialSetting::is_enabled)
        && sound.has_panner == Some(true)
    {
        report.push_warning(
            DiagnosticCode::ShadowedHasPanner,
            EntityType::Sound,
            sound_id,
            format!("sounds.{sound_id}.hasPanner"),
            format!(
                "Sound '{sound_id}' enables both 3D spatialization ('spatial') and 2D panner ('hasPanner: true'); Console creates a 3D PannerNode and ignores hasPanner."
            ),
        );
    }
}

fn validate_banks(project: &StudioProject, report: &mut ValidationReport) {
    if project.banks.is_empty() {
        report.push_error(
            DiagnosticCode::NoBanksDefined,
            EntityType::Project,
            "project",
            "banks",
            "No banks defined in project. At least one bank is required.",
        );
        return;
    }

    let mut sound_to_banks = BTreeMap::<&str, Vec<&str>>::new();

    for (bank_id, bank) in &project.banks {
        if bank_id.is_empty() {
            report.push_error(
                DiagnosticCode::EmptyIdentifier,
                EntityType::Bank,
                bank_id,
                "banks",
                "Bank identifier must not be empty.",
            );
        }

        if let Some(ref declared_id) = bank.id {
            if declared_id.is_empty() {
                report.push_error(
                    DiagnosticCode::EmptyIdentifier,
                    EntityType::Bank,
                    bank_id,
                    format!("banks.{bank_id}.id"),
                    format!("Bank '{bank_id}' specifies an empty optional id."),
                );
            } else if declared_id != bank_id {
                if !project.banks.contains_key(declared_id) {
                    report.push_error(
                        DiagnosticCode::UnknownBankReference,
                        EntityType::Bank,
                        bank_id,
                        format!("banks.{bank_id}.id"),
                        format!(
                            "Bank '{bank_id}' declares optional id '{declared_id}', which does not match any known bank."
                        ),
                    );
                } else {
                    report.push_error(
                        DiagnosticCode::BankIdMismatch,
                        EntityType::Bank,
                        bank_id,
                        format!("banks.{bank_id}.id"),
                        format!(
                            "Bank '{bank_id}' declares optional id '{declared_id}' that mismatches map key '{bank_id}'."
                        ),
                    );
                }
            }
        }

        if bank.sounds.is_empty() {
            report.push_error(
                DiagnosticCode::EmptyBank,
                EntityType::Bank,
                bank_id,
                format!("banks.{bank_id}.sounds"),
                format!("Bank '{bank_id}' must contain at least one sound."),
            );
        }

        let mut seen_in_bank = BTreeSet::<&str>::new();
        for (idx, sound_ref) in bank.sounds.iter().enumerate() {
            let field_path = format!("banks.{bank_id}.sounds[{idx}]");
            if !seen_in_bank.insert(sound_ref.as_str()) {
                report.push_error(
                    DiagnosticCode::DuplicateSoundInBank,
                    EntityType::Bank,
                    bank_id,
                    &field_path,
                    format!("Bank '{bank_id}' lists sound '{sound_ref}' more than once."),
                );
            } else {
                sound_to_banks
                    .entry(sound_ref.as_str())
                    .or_default()
                    .push(bank_id.as_str());
            }

            if !project.sounds.contains_key(sound_ref) {
                report.push_error(
                    DiagnosticCode::UnknownSoundReference,
                    EntityType::Bank,
                    bank_id,
                    &field_path,
                    format!("Bank '{bank_id}' references unknown sound '{sound_ref}'."),
                );
            }
        }
    }

    for (sound_id, bank_list) in &sound_to_banks {
        if bank_list.len() > 1 {
            report.push_error(
                DiagnosticCode::SoundInMultipleBanks,
                EntityType::Sound,
                *sound_id,
                "banks",
                format!(
                    "Sound '{sound_id}' belongs to multiple banks [{}]; SceneGrid requires exactly one bank per bank-assigned sound.",
                    bank_list.join(", ")
                ),
            );
        }
    }

    for (sound_id, sound) in &project.sounds {
        if matches!(
            sound.kind,
            SoundKind::Leaf | SoundKind::Layered | SoundKind::SmartLoop
        ) && !sound_to_banks.contains_key(sound_id.as_str())
        {
            report.push_error(
                DiagnosticCode::SoundMissingFromBanks,
                EntityType::Sound,
                sound_id,
                "banks",
                format!(
                    "Sound '{sound_id}' ({:?}) is not assigned to any bank and cannot be loaded.",
                    sound.kind
                ),
            );
        }

        if sound.kind == SoundKind::Container
            && let Some(ref container) = sound.container
        {
            check_cross_bank_sources(
                sound_id,
                "Container",
                &format!("sounds.{sound_id}.container.sources"),
                DiagnosticCode::ContainerCrossBankChildren,
                &container.sources,
                &sound_to_banks,
                report,
            );
        }

        if sound.kind == SoundKind::Scatterer
            && let Some(ref scatterer) = sound.scatterer
        {
            check_cross_bank_sources(
                sound_id,
                "Scatterer",
                &format!("sounds.{sound_id}.scatterer.sources"),
                DiagnosticCode::ScattererCrossBankChildren,
                &scatterer.sources,
                &sound_to_banks,
                report,
            );
        }
    }
}

fn check_cross_bank_sources(
    sound_id: &str,
    kind_label: &str,
    field_path: &str,
    code: DiagnosticCode,
    sources: &[ContainerSourceItem],
    sound_to_banks: &BTreeMap<&str, Vec<&str>>,
    report: &mut ValidationReport,
) {
    let mut distinct_banks = BTreeSet::<&str>::new();
    for item in sources {
        if let Some(banks) = sound_to_banks.get(item.sound_id()) {
            for bank_id in banks {
                distinct_banks.insert(*bank_id);
            }
        }
    }
    if distinct_banks.len() > 1 {
        let bank_names: Vec<&str> = distinct_banks.into_iter().collect();
        report.push_warning(
            code,
            EntityType::Sound,
            sound_id,
            field_path,
            format!(
                "{kind_label} '{sound_id}' uses sounds from different banks [{}]; ensure they are loaded together to avoid missing sounds.",
                bank_names.join(", ")
            ),
        );
    }
}

fn validate_snapshots(project: &StudioProject, report: &mut ValidationReport) {
    for (snapshot_id, snapshot) in &project.snapshots {
        if snapshot_id.is_empty() {
            report.push_error(
                DiagnosticCode::EmptyIdentifier,
                EntityType::Snapshot,
                snapshot_id,
                "snapshots",
                "Snapshot identifier must not be empty.",
            );
        }

        for (bus_id, bus_state) in &snapshot.buses {
            let bus_field = format!("snapshots.{snapshot_id}.buses.{bus_id}");
            if !project.buses.contains_key(bus_id) {
                report.push_error(
                    DiagnosticCode::UnknownBusReference,
                    EntityType::Snapshot,
                    snapshot_id,
                    &bus_field,
                    format!("Snapshot '{snapshot_id}' references unknown bus '{bus_id}'."),
                );
            }

            match bus_state.gain {
                None => report.push_error(
                    DiagnosticCode::MissingSnapshotBusGain,
                    EntityType::Snapshot,
                    snapshot_id,
                    format!("{bus_field}.gain"),
                    format!("Snapshot '{snapshot_id}' bus '{bus_id}' is missing numeric gain."),
                ),
                Some(gain) if !gain.is_finite() || gain < 0.0 => report.push_error(
                    DiagnosticCode::InvalidSnapshotBusGain,
                    EntityType::Snapshot,
                    snapshot_id,
                    format!("{bus_field}.gain"),
                    format!(
                        "Snapshot '{snapshot_id}' bus '{bus_id}' has invalid gain {gain}: expected finite number >= 0.0."
                    ),
                ),
                Some(_) => {}
            }

            if let SnapshotFilterOverride::Set(ref filter) = bus_state.filter {
                validate_bus_filter(
                    filter,
                    EntityType::Snapshot,
                    snapshot_id,
                    &format!("{bus_field}.filter"),
                    &format!("Snapshot '{snapshot_id}' bus '{bus_id}'"),
                    DiagnosticCode::InvalidSnapshotBusFilter,
                    report,
                );
            }

            for (target_bus, send_override) in &bus_state.sends {
                let send_field = format!("{bus_field}.sends.{target_bus}");
                // Section 10.2: MixerStateResolver.resolveSends() clamps numeric send levels to [0, 4].
                if let SnapshotSendOverride::Set(multiplier) = send_override
                    && (!multiplier.is_finite()
                        || !(0.0..=MAX_SNAPSHOT_SEND_MULTIPLIER).contains(multiplier))
                {
                    report.push_error(
                        DiagnosticCode::InvalidSnapshotSendGain,
                        EntityType::Snapshot,
                        snapshot_id,
                        &send_field,
                        format!(
                            "Snapshot '{snapshot_id}' bus '{bus_id}' send to '{target_bus}' has invalid multiplier {multiplier}: expected finite number in 0.0..={MAX_SNAPSHOT_SEND_MULTIPLIER}."
                        ),
                    );
                }

                // Section 10.2: SnapshotsRule requires every targetBus (numeric or null) to exist in buses,
                // and Studio defensively rejects snapshot self-sends (feedback loops).
                if !project.buses.contains_key(target_bus) {
                    report.push_error(
                        DiagnosticCode::UnknownBusReference,
                        EntityType::Snapshot,
                        snapshot_id,
                        &send_field,
                        format!(
                            "Snapshot '{snapshot_id}' bus '{bus_id}' sends to unknown bus '{target_bus}'."
                        ),
                    );
                } else if target_bus == bus_id {
                    report.push_error(
                        DiagnosticCode::SelfBusSend,
                        EntityType::Snapshot,
                        snapshot_id,
                        &send_field,
                        format!(
                            "Snapshot '{snapshot_id}' bus '{bus_id}' sends to itself (feedback loop)."
                        ),
                    );
                }
            }

            validate_rtpc_bindings(
                project,
                EntityType::Snapshot,
                snapshot_id,
                &format!("{bus_field}.rtpc"),
                Some(bus_id.as_str()),
                &bus_state.rtpc,
                report,
            );
            for (target, binding) in &bus_state.rtpc {
                let binding_path = format!("{bus_field}.rtpc.{}", target.as_str());
                match target {
                    RtpcTargetProperty::Pan | RtpcTargetProperty::Pitch => {
                        report.push_warning(
                            DiagnosticCode::BusRtpcNoopTargetQuirk,
                            EntityType::Snapshot,
                            snapshot_id,
                            binding_path,
                            format!(
                                "Snapshot '{snapshot_id}' bus '{bus_id}' binds rtpc.{}; on buses this target is a no-op in SceneGrid Console 0.4.0 (5792402d).",
                                target.as_str()
                            ),
                        );
                    }
                    RtpcTargetProperty::SendLevel => {
                        if let Some(ref target_bus) = binding.send_target_bus
                            && !target_bus.trim().is_empty()
                            && target_bus != bus_id
                            && project.buses.contains_key(target_bus)
                        {
                            let has_effective_send = match bus_state.sends.get(target_bus) {
                                Some(SnapshotSendOverride::Set(g)) => g.is_finite() && *g > 0.0,
                                Some(SnapshotSendOverride::Remove) => false,
                                None => project
                                    .buses
                                    .get(bus_id)
                                    .and_then(|b| b.sends.get(target_bus))
                                    .is_some_and(|g| g.is_finite() && *g > 0.0),
                            };
                            if !has_effective_send {
                                report.push_warning(
                                    DiagnosticCode::BusRtpcSendLevelWithoutStaticSendQuirk,
                                    EntityType::Snapshot,
                                    snapshot_id,
                                    binding_path,
                                    format!(
                                        "Snapshot '{snapshot_id}' bus '{bus_id}' binds rtpc.sendLevel targeting '{target_bus}', which has no effective non-zero send; SceneGrid Console 0.4.0 (5792402d) only modulates existing non-zero sends."
                                    ),
                                );
                            }
                        }
                    }
                    RtpcTargetProperty::Gain | RtpcTargetProperty::FilterFrequency => {}
                }
            }
        }

        detect_snapshot_send_cycles(project, snapshot_id, snapshot, report);
    }
}

fn validate_rtpc_bindings(
    project: &StudioProject,
    entity_type: EntityType,
    entity_id: &str,
    rtpc_path_prefix: &str,
    owning_bus_id: Option<&str>,
    bindings: &RtpcBindings,
    report: &mut ValidationReport,
) {
    for (target, binding) in bindings {
        let target_key = target.as_str();
        let binding_path = format!("{rtpc_path_prefix}.{target_key}");

        if binding.game_param.trim().is_empty() {
            report.push_error(
                DiagnosticCode::EmptyIdentifier,
                entity_type,
                entity_id,
                format!("{binding_path}.gameParam"),
                format!("Inline RTPC binding '{binding_path}' gameParam must not be empty."),
            );
        } else if !project.rtpc_manifest.is_empty()
            && !project.rtpc_manifest.contains_key(&binding.game_param)
        {
            report.push_error(
                DiagnosticCode::UnknownRtpcParameter,
                entity_type,
                entity_id,
                format!("{binding_path}.gameParam"),
                format!(
                    "Inline RTPC binding '{binding_path}' references unknown RTPC param '{}'; declare it in rtpc_manifest.",
                    binding.game_param
                ),
            );
        }

        if let Some(smoothing) = binding.smoothing
            && (!smoothing.is_finite() || smoothing < 0.0)
        {
            report.push_error(
                DiagnosticCode::InvalidRtpcBinding,
                entity_type,
                entity_id,
                format!("{binding_path}.smoothing"),
                format!(
                    "Inline RTPC binding '{binding_path}' smoothing must be finite and >= 0.0 ms, got {smoothing}."
                ),
            );
        }

        if *target == RtpcTargetProperty::SendLevel {
            match binding.send_target_bus.as_deref() {
                None => report.push_error(
                    DiagnosticCode::InvalidRtpcBinding,
                    entity_type,
                    entity_id,
                    format!("{binding_path}.sendTargetBus"),
                    format!(
                        "Inline RTPC binding '{binding_path}' is missing required 'sendTargetBus'."
                    ),
                ),
                Some(target_bus) if target_bus.trim().is_empty() => report.push_error(
                    DiagnosticCode::EmptyIdentifier,
                    entity_type,
                    entity_id,
                    format!("{binding_path}.sendTargetBus"),
                    format!(
                        "Inline RTPC binding '{binding_path}' sendTargetBus must not be empty."
                    ),
                ),
                Some(target_bus) if owning_bus_id == Some(target_bus) => report.push_error(
                    DiagnosticCode::SelfBusSend,
                    entity_type,
                    entity_id,
                    format!("{binding_path}.sendTargetBus"),
                    format!(
                        "Inline RTPC binding '{binding_path}' sendTargetBus '{target_bus}' cannot target its own bus."
                    ),
                ),
                Some(target_bus) if !project.buses.contains_key(target_bus) => report.push_error(
                    DiagnosticCode::UnknownBusReference,
                    entity_type,
                    entity_id,
                    format!("{binding_path}.sendTargetBus"),
                    format!(
                        "Inline RTPC binding '{binding_path}' references unknown bus '{target_bus}'."
                    ),
                ),
                Some(_) => {}
            }
        } else if binding.send_target_bus.is_some() {
            report.push_error(
                DiagnosticCode::InvalidRtpcBinding,
                entity_type,
                entity_id,
                format!("{binding_path}.sendTargetBus"),
                format!(
                    "Inline RTPC binding '{binding_path}' specifies 'sendTargetBus', but target property is '{target_key}', not 'sendLevel'."
                ),
            );
        }

        match &binding.curve {
            RtpcCurve::Points(points) => {
                if points.len() < 2 {
                    report.push_error(
                        DiagnosticCode::InvalidRtpcBinding,
                        entity_type,
                        entity_id,
                        format!("{binding_path}.curve"),
                        format!(
                            "Inline RTPC binding '{binding_path}' curve needs at least 2 points, got {}.",
                            points.len()
                        ),
                    );
                } else {
                    let mut all_finite = true;
                    for (idx, pt) in points.iter().enumerate() {
                        if !pt.x.is_finite() || !pt.y.is_finite() {
                            all_finite = false;
                            report.push_error(
                                DiagnosticCode::InvalidRtpcBinding,
                                entity_type,
                                entity_id,
                                format!("{binding_path}.curve[{idx}]"),
                                format!(
                                    "Inline RTPC binding '{binding_path}' curve point[{idx}] must have finite x and y, got ({}, {}).",
                                    pt.x, pt.y
                                ),
                            );
                        }
                    }
                    if all_finite {
                        for (idx, &[p1, p2]) in points.array_windows::<2>().enumerate() {
                            if p1.x >= p2.x {
                                report.push_error(
                                    DiagnosticCode::InvalidRtpcBinding,
                                    entity_type,
                                    entity_id,
                                    format!("{binding_path}.curve[{}]", idx + 1),
                                    format!(
                                        "Inline RTPC binding '{binding_path}' curve points must have strictly increasing x values (got {} then {}) to prevent unsorted curves and 0/0 = NaN.",
                                        p1.x, p2.x
                                    ),
                                );
                            }
                        }
                    }
                }
            }
            RtpcCurve::Preset {
                min_x,
                max_x,
                min_y,
                max_y,
                ..
            } => {
                for (field, value) in [
                    ("minX", *min_x),
                    ("maxX", *max_x),
                    ("minY", *min_y),
                    ("maxY", *max_y),
                ] {
                    if !value.is_finite() {
                        report.push_error(
                            DiagnosticCode::InvalidRtpcBinding,
                            entity_type,
                            entity_id,
                            format!("{binding_path}.curve.{field}"),
                            format!(
                                "Inline RTPC binding '{binding_path}' curve.{field} must be finite, got {value}."
                            ),
                        );
                    }
                }
                if min_x.is_finite() && max_x.is_finite() && min_x >= max_x {
                    report.push_error(
                        DiagnosticCode::InvalidRtpcBinding,
                        entity_type,
                        entity_id,
                        format!("{binding_path}.curve"),
                        format!(
                            "Inline RTPC binding '{binding_path}' preset curve requires minX < maxX (got minX={min_x}, maxX={max_x})."
                        ),
                    );
                }
            }
        }
    }
}

fn validate_sound_rtpc_quirks(sound_id: &str, sound: &SoundConfig, report: &mut ValidationReport) {
    if !matches!(
        sound.kind,
        SoundKind::Leaf | SoundKind::Container | SoundKind::Switch
    ) {
        return;
    }

    for target in sound.rtpc.keys() {
        let binding_path = format!("sounds.{sound_id}.rtpc.{}", target.as_str());
        match target {
            RtpcTargetProperty::FilterFrequency => {
                report.push_warning(
                    DiagnosticCode::SoundRtpcUnsupportedTargetQuirk,
                    EntityType::Sound,
                    sound_id,
                    binding_path,
                    format!(
                        "Sound '{sound_id}' binds rtpc.filterFrequency; config-driven voices have no filter in SceneGrid Console 0.4.0 (5792402d)."
                    ),
                );
            }
            RtpcTargetProperty::SendLevel => {
                report.push_warning(
                    DiagnosticCode::SoundRtpcUnsupportedTargetQuirk,
                    EntityType::Sound,
                    sound_id,
                    binding_path,
                    format!(
                        "Sound '{sound_id}' binds rtpc.sendLevel; InstanceRTPCBinder ignores sendLevel on sound instances in SceneGrid Console 0.4.0 (5792402d)."
                    ),
                );
            }
            RtpcTargetProperty::Pan if sound.kind == SoundKind::Leaf => {
                let has_spatial = sound
                    .spatial
                    .as_ref()
                    .is_some_and(SpatialSetting::is_enabled);
                if sound.has_panner != Some(true) || has_spatial {
                    report.push_warning(
                        DiagnosticCode::SoundRtpcPanWithoutPannerQuirk,
                        EntityType::Sound,
                        sound_id,
                        binding_path,
                        format!(
                            "Sound '{sound_id}' binds rtpc.pan, which requires hasPanner=true without truthy 3D spatial in SceneGrid Console 0.4.0 (5792402d)."
                        ),
                    );
                }
            }
            RtpcTargetProperty::Gain | RtpcTargetProperty::Pitch | RtpcTargetProperty::Pan => {}
        }
    }
}

/// Mirrors Console `MultiplicativeVetoesRule` (Section 12.2): inspects base bus `rtpc.gain` only.
fn validate_multiplicative_vetoes(project: &StudioProject, report: &mut ValidationReport) {
    let mut rtpc_gain_buses = BTreeSet::<&str>::new();

    for (bus_id, bus_cfg) in &project.buses {
        if bus_cfg.rtpc.contains_key(&RtpcTargetProperty::Gain) {
            rtpc_gain_buses.insert(bus_id.as_str());
            if let Some(gain) = bus_cfg.gain
                && gain.is_finite()
                && (0.0..1.0).contains(&gain)
            {
                report.push_warning(
                    DiagnosticCode::RtpcBusBaseGainBelowUnity,
                    EntityType::Bus,
                    bus_id,
                    format!("buses.{bus_id}.rtpc.gain"),
                    format!(
                        "[Orchestration Rule] Bus \"{bus_id}\" is RTPC-driven for gain, but its base gain is {gain}. RTPC values will be scaled down. Consider setting base gain to 1.0."
                    ),
                );
            }
        }
    }

    if rtpc_gain_buses.is_empty() {
        return;
    }

    for (snapshot_id, snapshot) in &project.snapshots {
        for (bus_id, bus_state) in &snapshot.buses {
            if rtpc_gain_buses.contains(bus_id.as_str())
                && let Some(gain) = bus_state.gain
                && gain.is_finite()
                && gain >= 0.0
                && gain != 1.0
            {
                let action = if gain == 0.0 { "MUTES" } else { "SCALES" };
                report.push_warning(
                    DiagnosticCode::RtpcMultiplicativeVeto,
                    EntityType::Snapshot,
                    snapshot_id,
                    format!("snapshots.{snapshot_id}.buses.{bus_id}.gain"),
                    format!(
                        "[Multiplicative Veto] Snapshot \"{snapshot_id}\" explicitly {action} gain ({gain}) for bus \"{bus_id}\", which is RTPC-driven. This overrides the RTPC curve (Final = {gain} * RTPC)."
                    ),
                );
            }
        }
    }
}

/// Checks the effective base-bus + snapshot send graph for routing cycles introduced by this snapshot
/// (closing the Section 10.2 gap where `SnapshotsRule` and `RoutingCyclesRule` inspect base sends only).
fn detect_snapshot_send_cycles(
    project: &StudioProject,
    snapshot_id: &str,
    snapshot: &SnapshotConfig,
    report: &mut ValidationReport,
) {
    if snapshot.buses.values().all(|b| {
        !b.sends
            .values()
            .any(|send| matches!(send, SnapshotSendOverride::Set(_)))
    }) {
        return;
    }

    let mut effective = BTreeMap::<&str, BTreeSet<&str>>::new();
    for (bus_id, bus) in &project.buses {
        let targets = effective.entry(bus_id.as_str()).or_default();
        for target_bus in bus.sends.keys() {
            if target_bus != bus_id && project.buses.contains_key(target_bus) {
                targets.insert(target_bus.as_str());
            }
        }
    }

    let mut introduced_edges = BTreeSet::<(&str, &str)>::new();
    for (bus_id, bus_state) in &snapshot.buses {
        let Some(base_bus) = project.buses.get(bus_id) else {
            continue;
        };
        let targets = effective.entry(bus_id.as_str()).or_default();
        for (target_bus, send_override) in &bus_state.sends {
            if target_bus == bus_id || !project.buses.contains_key(target_bus) {
                continue;
            }
            match send_override {
                SnapshotSendOverride::Remove => {
                    targets.remove(target_bus.as_str());
                }
                SnapshotSendOverride::Set(_) => {
                    targets.insert(target_bus.as_str());
                    if !base_bus.sends.contains_key(target_bus) {
                        introduced_edges.insert((bus_id.as_str(), target_bus.as_str()));
                    }
                }
            }
        }
    }

    if introduced_edges.is_empty() {
        return;
    }

    let mut visited = BTreeSet::<&str>::new();
    let mut visiting = BTreeSet::<&str>::new();
    let mut path = Vec::<&str>::new();

    #[expect(
        clippy::too_many_arguments,
        reason = "recursive DFS helper mirrors detect_bus_send_cycles without extra wrapper structs"
    )]
    fn dfs<'a>(
        bus_id: &'a str,
        snapshot_id: &str,
        effective: &BTreeMap<&'a str, BTreeSet<&'a str>>,
        introduced_edges: &BTreeSet<(&'a str, &'a str)>,
        visited: &mut BTreeSet<&'a str>,
        visiting: &mut BTreeSet<&'a str>,
        path: &mut Vec<&'a str>,
        report: &mut ValidationReport,
    ) {
        if visiting.contains(bus_id) {
            if let Some(cycle_start) = path.iter().position(|id| *id == bus_id) {
                let mut cycle: Vec<&str> = path[cycle_start..].to_vec();
                cycle.push(bus_id);
                if let Some(&[origin, target]) = cycle
                    .array_windows::<2>()
                    .find(|[u, v]| introduced_edges.contains(&(*u, *v)))
                {
                    report.push_error(
                        DiagnosticCode::CyclicBusSend,
                        EntityType::Snapshot,
                        snapshot_id,
                        format!("snapshots.{snapshot_id}.buses.{origin}.sends.{target}"),
                        format!(
                            "Audio routing loop detected in snapshot '{snapshot_id}' effective sends: {}.",
                            cycle.join(" -> ")
                        ),
                    );
                }
            }
            return;
        }

        if visited.contains(bus_id) {
            return;
        }

        visiting.insert(bus_id);
        path.push(bus_id);

        if let Some(targets) = effective.get(bus_id) {
            for target_bus in targets {
                dfs(
                    target_bus,
                    snapshot_id,
                    effective,
                    introduced_edges,
                    visited,
                    visiting,
                    path,
                    report,
                );
            }
        }

        path.pop();
        visiting.remove(bus_id);
        visited.insert(bus_id);
    }

    for bus_id in project.buses.keys() {
        if !visited.contains(bus_id.as_str()) {
            dfs(
                bus_id.as_str(),
                snapshot_id,
                &effective,
                &introduced_edges,
                &mut visited,
                &mut visiting,
                &mut path,
                report,
            );
        }
    }
}

/// Mirrors Console `GhostDuckingRule` (Section 10.2): warns when a sound with `ducking`
/// routes to a bus whose resolved `logicalGain == 0.0` in any snapshot.
fn validate_ghost_ducking(project: &StudioProject, report: &mut ValidationReport) {
    if project.snapshots.is_empty() || project.sounds.is_empty() || project.buses.is_empty() {
        return;
    }

    for (sound_id, sound) in &project.sounds {
        if !matches!(
            sound.kind,
            SoundKind::Leaf | SoundKind::Container | SoundKind::Layered | SoundKind::Switch
        ) {
            continue;
        }
        let Some(ref ducking) = sound.ducking else {
            continue;
        };
        let Some(bus_id) = sound.effective_bus_id() else {
            continue;
        };
        let Some(parent_bus) = project.buses.get(bus_id) else {
            continue;
        };

        let targets_str = ducking
            .target
            .as_ref()
            .map_or_default(|t| t.as_slice().join(", "));

        for (snapshot_id, snapshot) in &project.snapshots {
            let logical_gain = snapshot
                .buses
                .get(bus_id)
                .and_then(|b| b.gain)
                .or(parent_bus.gain)
                .unwrap_or(1.0);

            if logical_gain == 0.0 {
                report.push_warning(
                    DiagnosticCode::GhostDuckingRisk,
                    EntityType::Sound,
                    sound_id,
                    format!("sounds.{sound_id}.ducking"),
                    format!(
                        "Ghost Ducking Risk: Sound '{sound_id}' on bus '{bus_id}' triggers ducking on [{targets_str}]. However, bus '{bus_id}' has a logical gain of 0 in snapshot '{snapshot_id}'. This will cause silent ducking."
                    ),
                );
            }
        }
    }
}

fn validate_sound_target(
    project: &StudioProject,
    event_id: &str,
    idx: usize,
    target: &str,
    target_field: &str,
    report: &mut ValidationReport,
) {
    if target.trim().is_empty() {
        report.push_error(
            DiagnosticCode::EmptyIdentifier,
            EntityType::Event,
            event_id,
            target_field,
            format!("Event '{event_id}' action[{idx}] sound target must not be empty."),
        );
    } else if !project.sounds.contains_key(target) {
        report.push_error(
            DiagnosticCode::UnknownSoundReference,
            EntityType::Event,
            event_id,
            target_field,
            format!("Event '{event_id}' action[{idx}] targets unknown sound '{target}'."),
        );
    }
}

fn validate_snapshot_target(
    project: &StudioProject,
    event_id: &str,
    idx: usize,
    snapshot_name: &str,
    field_path: &str,
    report: &mut ValidationReport,
) {
    if snapshot_name.trim().is_empty() {
        report.push_error(
            DiagnosticCode::EmptyIdentifier,
            EntityType::Event,
            event_id,
            field_path,
            format!("Event '{event_id}' action[{idx}] snapshotName must not be empty."),
        );
    } else if !project.snapshots.contains_key(snapshot_name) {
        report.push_error(
            DiagnosticCode::UnknownSnapshotReference,
            EntityType::Event,
            event_id,
            field_path,
            format!(
                "Event '{event_id}' action[{idx}] references unknown snapshot '{snapshot_name}'."
            ),
        );
    }
}

fn validate_bank_target(
    project: &StudioProject,
    event_id: &str,
    idx: usize,
    target: &str,
    field_path: &str,
    report: &mut ValidationReport,
) {
    if target.trim().is_empty() {
        report.push_error(
            DiagnosticCode::EmptyIdentifier,
            EntityType::Event,
            event_id,
            field_path,
            format!("Event '{event_id}' action[{idx}] bank target must not be empty."),
        );
    } else if !project.banks.contains_key(target) {
        report.push_error(
            DiagnosticCode::UnknownBankReference,
            EntityType::Event,
            event_id,
            field_path,
            format!("Event '{event_id}' action[{idx}] targets unknown bank '{target}'."),
        );
    }
}

fn validate_events(project: &StudioProject, report: &mut ValidationReport) {
    for (event_id, event) in &project.events {
        if event_id.is_empty() {
            report.push_error(
                DiagnosticCode::EmptyIdentifier,
                EntityType::Event,
                event_id,
                "events",
                "Event identifier must not be empty.",
            );
        }

        for (idx, action) in event.actions.iter().enumerate() {
            if action.kind.is_deferred() {
                report.push_error(
                    DiagnosticCode::DeferredFeatureUnsupported,
                    EntityType::Event,
                    event_id,
                    format!("events.{event_id}.actions[{idx}].type"),
                    format!(
                        "Event '{event_id}' action[{idx}] uses deferred M8 (Music) action type '{}'.",
                        action.kind.action_type()
                    ),
                );
                continue;
            }

            if let Some(ref condition) = action.condition {
                let cond_prefix = format!("events.{event_id}.actions[{idx}].condition");
                if condition.param.trim().is_empty() {
                    report.push_error(
                        DiagnosticCode::EmptyIdentifier,
                        EntityType::Event,
                        event_id,
                        format!("{cond_prefix}.param"),
                        format!(
                            "Event '{event_id}' action[{idx}] condition.param must not be empty."
                        ),
                    );
                } else if !project.rtpc_manifest.is_empty()
                    && !project.rtpc_manifest.contains_key(&condition.param)
                {
                    report.push_error(
                        DiagnosticCode::UnknownRtpcParameter,
                        EntityType::Event,
                        event_id,
                        format!("{cond_prefix}.param"),
                        format!(
                            "Event '{event_id}' uses unknown RTPC param '{}' in condition at {cond_prefix}.",
                            condition.param
                        ),
                    );
                }

                if !condition.value.is_finite() {
                    report.push_error(
                        DiagnosticCode::InvalidEventActionOption,
                        EntityType::Event,
                        event_id,
                        format!("{cond_prefix}.value"),
                        format!(
                            "Event '{event_id}' action[{idx}] condition.value must be finite, got {}.",
                            condition.value
                        ),
                    );
                }

                if let Some(hysteresis) = condition.hysteresis
                    && (!hysteresis.is_finite() || hysteresis < 0.0)
                {
                    report.push_error(
                        DiagnosticCode::InvalidEventActionOption,
                        EntityType::Event,
                        event_id,
                        format!("{cond_prefix}.hysteresis"),
                        format!(
                            "Event '{event_id}' action[{idx}] condition.hysteresis must be finite and >= 0.0, got {hysteresis}."
                        ),
                    );
                }
            }

            if let Some(delay) = action.delay
                && (!delay.is_finite() || delay < 0.0)
            {
                report.push_error(
                    DiagnosticCode::InvalidEventActionOption,
                    EntityType::Event,
                    event_id,
                    format!("events.{event_id}.actions[{idx}].delay"),
                    format!(
                        "Event '{event_id}' action[{idx}] delay must be finite and >= 0.0, got {delay}."
                    ),
                );
            }

            if let Some(probability) = action.probability
                && (!probability.is_finite() || !(0.0..=1.0).contains(&probability))
            {
                report.push_error(
                    DiagnosticCode::InvalidEventActionOption,
                    EntityType::Event,
                    event_id,
                    format!("events.{event_id}.actions[{idx}].probability"),
                    format!(
                        "Event '{event_id}' action[{idx}] probability must be finite and in 0.0..=1.0, got {probability}."
                    ),
                );
            }

            for (t_idx, tag) in action.tags.iter().enumerate() {
                if tag.trim().is_empty() {
                    report.push_error(
                        DiagnosticCode::InvalidEventActionOption,
                        EntityType::Event,
                        event_id,
                        format!("events.{event_id}.actions[{idx}].tags[{t_idx}]"),
                        format!(
                            "Event '{event_id}' action[{idx}] tags[{t_idx}] must not be empty or whitespace."
                        ),
                    );
                }
            }

            let target_field = format!("events.{event_id}.actions[{idx}].target");
            match &action.kind {
                EventActionKind::Play { target }
                | EventActionKind::Pause { target }
                | EventActionKind::Resume { target } => {
                    validate_sound_target(project, event_id, idx, target, &target_field, report);
                }
                EventActionKind::Stop { target, options } => {
                    validate_sound_target(project, event_id, idx, target, &target_field, report);
                    if let Some(opts) = options
                        && let Some(fade_out) = opts.fade_out
                        && (!fade_out.is_finite() || fade_out < 0.0)
                    {
                        report.push_error(
                            DiagnosticCode::InvalidEventActionOption,
                            EntityType::Event,
                            event_id,
                            format!("events.{event_id}.actions[{idx}].options.fade_out"),
                            format!(
                                "Event '{event_id}' action[{idx}] fade_out must be finite and >= 0.0, got {fade_out}."
                            ),
                        );
                    }
                }
                EventActionKind::SetMixerState { snapshot_name } => {
                    let snapshot_field = format!("events.{event_id}.actions[{idx}].snapshotName");
                    validate_snapshot_target(
                        project,
                        event_id,
                        idx,
                        snapshot_name,
                        &snapshot_field,
                        report,
                    );
                }
                EventActionKind::AddMixerModifier {
                    snapshot_name,
                    modifier_id,
                    priority,
                } => {
                    let snapshot_field = format!("events.{event_id}.actions[{idx}].snapshotName");
                    validate_snapshot_target(
                        project,
                        event_id,
                        idx,
                        snapshot_name,
                        &snapshot_field,
                        report,
                    );
                    if modifier_id.trim().is_empty() {
                        report.push_error(
                            DiagnosticCode::EmptyIdentifier,
                            EntityType::Event,
                            event_id,
                            format!("events.{event_id}.actions[{idx}].modifierId"),
                            format!(
                                "Event '{event_id}' action[{idx}] modifierId must not be empty."
                            ),
                        );
                    }
                    if let Some(prio) = priority
                        && !prio.is_finite()
                    {
                        report.push_error(
                            DiagnosticCode::InvalidEventActionOption,
                            EntityType::Event,
                            event_id,
                            format!("events.{event_id}.actions[{idx}].priority"),
                            format!(
                                "Event '{event_id}' action[{idx}] priority must be finite, got {prio}."
                            ),
                        );
                    }
                }
                EventActionKind::RemoveMixerModifier { modifier_id } => {
                    if modifier_id.trim().is_empty() {
                        report.push_error(
                            DiagnosticCode::EmptyIdentifier,
                            EntityType::Event,
                            event_id,
                            format!("events.{event_id}.actions[{idx}].modifierId"),
                            format!(
                                "Event '{event_id}' action[{idx}] modifierId must not be empty."
                            ),
                        );
                    }
                }
                EventActionKind::TriggerEvent { target } => {
                    if target.trim().is_empty() {
                        report.push_error(
                            DiagnosticCode::EmptyIdentifier,
                            EntityType::Event,
                            event_id,
                            target_field,
                            format!(
                                "Event '{event_id}' action[{idx}] trigger_event target must not be empty."
                            ),
                        );
                    } else if target == event_id {
                        report.push_error(
                            DiagnosticCode::SelfEventTrigger,
                            EntityType::Event,
                            event_id,
                            target_field,
                            format!(
                                "Event '{event_id}' action[{idx}] triggers itself (self-loop)."
                            ),
                        );
                    } else if !project.events.contains_key(target) {
                        report.push_error(
                            DiagnosticCode::UnknownEventReference,
                            EntityType::Event,
                            event_id,
                            target_field,
                            format!(
                                "Event '{event_id}' action[{idx}] targets unknown event '{target}'."
                            ),
                        );
                    }
                }
                EventActionKind::LoadBank { target } | EventActionKind::UnloadBank { target } => {
                    validate_bank_target(project, event_id, idx, target, &target_field, report);
                }
                EventActionKind::CancelPending {
                    target_tags,
                    stop_active_voices,
                } => {
                    if target_tags.is_empty() {
                        report.push_error(
                            DiagnosticCode::InvalidEventActionOption,
                            EntityType::Event,
                            event_id,
                            format!("events.{event_id}.actions[{idx}].targetTags"),
                            format!(
                                "Event '{event_id}' action[{idx}] cancel_pending requires at least one target tag."
                            ),
                        );
                    } else {
                        for (t_idx, tag) in target_tags.iter().enumerate() {
                            if tag.trim().is_empty() {
                                report.push_error(
                                    DiagnosticCode::InvalidEventActionOption,
                                    EntityType::Event,
                                    event_id,
                                    format!("events.{event_id}.actions[{idx}].targetTags[{t_idx}]"),
                                    format!(
                                        "Event '{event_id}' action[{idx}] targetTags[{t_idx}] must not be empty or whitespace."
                                    ),
                                );
                            }
                        }
                    }

                    if *stop_active_voices == Some(false) {
                        report.push_warning(
                            DiagnosticCode::CancelPendingStopActiveVoicesQuirk,
                            EntityType::Event,
                            event_id,
                            format!("events.{event_id}.actions[{idx}].stopActiveVoices"),
                            format!(
                                "Event '{event_id}' action[{idx}] sets stopActiveVoices=false; SceneGrid Console 0.4.0 (5792402d) AudioEventOrchestrator.handleCancelPendingAction() ignores stopActiveVoices and always stops matching active tagged playbacks."
                            ),
                        );
                    }
                }
                EventActionKind::SetRtpc { param, value } => {
                    let param_field = format!("events.{event_id}.actions[{idx}].param");
                    if param.trim().is_empty() {
                        report.push_error(
                            DiagnosticCode::EmptyIdentifier,
                            EntityType::Event,
                            event_id,
                            param_field,
                            format!(
                                "Event '{event_id}' action[{idx}] set_rtpc param must not be empty."
                            ),
                        );
                    } else if !project.rtpc_manifest.is_empty()
                        && !project.rtpc_manifest.contains_key(param)
                    {
                        report.push_error(
                            DiagnosticCode::UnknownRtpcParameter,
                            EntityType::Event,
                            event_id,
                            param_field,
                            format!(
                                "Event '{event_id}' uses unknown RTPC param '{param}' at events.{event_id}.actions[{idx}]."
                            ),
                        );
                    }
                    if !value.is_finite() {
                        report.push_error(
                            DiagnosticCode::InvalidEventActionOption,
                            EntityType::Event,
                            event_id,
                            format!("events.{event_id}.actions[{idx}].value"),
                            format!(
                                "Event '{event_id}' action[{idx}] set_rtpc value must be finite, got {value}."
                            ),
                        );
                    }
                }
                EventActionKind::StartLoop {
                    target,
                    start_region,
                } => {
                    let sl = validate_music_action_smart_loop_target(
                        project,
                        event_id,
                        idx,
                        target,
                        &target_field,
                        "start_loop",
                        report,
                    );
                    let region_field = format!("events.{event_id}.actions[{idx}].startRegion");
                    if start_region.trim().is_empty() {
                        report.push_error(
                            DiagnosticCode::EmptyIdentifier,
                            EntityType::Event,
                            event_id,
                            region_field,
                            format!(
                                "Event '{event_id}' action[{idx}] start_loop startRegion must not be empty."
                            ),
                        );
                    } else if let Some(sl) = sl {
                        if !sl.regions.contains_key(start_region) {
                            report.push_error(
                                DiagnosticCode::UnknownSmartLoopRegion,
                                EntityType::Event,
                                event_id,
                                region_field,
                                format!(
                                    "Event '{event_id}' action[{idx}] start_loop startRegion '{start_region}' does not exist on SmartLoop '{target}'."
                                ),
                            );
                        } else if sl.transition_regions.contains(start_region) {
                            report.push_warning(
                                DiagnosticCode::SmartLoopRegionRoleMismatch,
                                EntityType::Event,
                                event_id,
                                region_field,
                                format!(
                                    "Event '{event_id}' action[{idx}] start_loop startRegion '{start_region}' on SmartLoop '{target}' is marked as a transition region (is_transition=true)."
                                ),
                            );
                        }
                    }
                    if !action.tags.is_empty() {
                        report.push_warning(
                            DiagnosticCode::StartLoopTaggedCancelPendingQuirk,
                            EntityType::Event,
                            event_id,
                            format!("events.{event_id}.actions[{idx}].tags"),
                            format!(
                                "Event '{event_id}' action[{idx}] sets tags on start_loop; in SceneGrid Console 0.4.0 (5792402d) AudioEventOrchestrator.isTrackedPlaybackStopped() has an inverted check, so cancel_pending cannot stop already-running tagged loops after 1 tick."
                            ),
                        );
                    }
                }
                EventActionKind::StopLoop { target } => {
                    let _ = validate_music_action_smart_loop_target(
                        project,
                        event_id,
                        idx,
                        target,
                        &target_field,
                        "stop_loop",
                        report,
                    );
                }
                EventActionKind::MusicTransition {
                    target,
                    target_region,
                    transition_region_name,
                    options,
                } => {
                    let sl = validate_music_action_smart_loop_target(
                        project,
                        event_id,
                        idx,
                        target,
                        &target_field,
                        "music_transition",
                        report,
                    );
                    let target_region_field =
                        format!("events.{event_id}.actions[{idx}].targetRegion");
                    if target_region.trim().is_empty() {
                        report.push_error(
                            DiagnosticCode::EmptyIdentifier,
                            EntityType::Event,
                            event_id,
                            target_region_field,
                            format!(
                                "Event '{event_id}' action[{idx}] music_transition targetRegion must not be empty."
                            ),
                        );
                    } else if let Some(sl) = sl {
                        if !sl.regions.contains_key(target_region) {
                            report.push_error(
                                DiagnosticCode::UnknownSmartLoopRegion,
                                EntityType::Event,
                                event_id,
                                target_region_field,
                                format!(
                                    "Event '{event_id}' action[{idx}] music_transition targetRegion '{target_region}' does not exist on SmartLoop '{target}'."
                                ),
                            );
                        } else if sl.transition_regions.contains(target_region) {
                            report.push_warning(
                                DiagnosticCode::SmartLoopRegionRoleMismatch,
                                EntityType::Event,
                                event_id,
                                target_region_field,
                                format!(
                                    "Event '{event_id}' action[{idx}] music_transition targetRegion '{target_region}' on SmartLoop '{target}' is marked as a transition region (is_transition=true)."
                                ),
                            );
                        }
                    }

                    if let Some(tr) = transition_region_name {
                        let tr_field =
                            format!("events.{event_id}.actions[{idx}].transitionRegionName");
                        if tr.trim().is_empty() {
                            report.push_error(
                                DiagnosticCode::EmptyIdentifier,
                                EntityType::Event,
                                event_id,
                                tr_field,
                                format!(
                                    "Event '{event_id}' action[{idx}] music_transition transitionRegionName must not be empty."
                                ),
                            );
                        } else if let Some(sl) = sl {
                            if !sl.regions.contains_key(tr) {
                                report.push_error(
                                    DiagnosticCode::UnknownSmartLoopRegion,
                                    EntityType::Event,
                                    event_id,
                                    tr_field,
                                    format!(
                                        "Event '{event_id}' action[{idx}] music_transition transitionRegionName '{tr}' does not exist on SmartLoop '{target}'."
                                    ),
                                );
                            } else if !sl.transition_regions.is_empty()
                                && !sl.transition_regions.contains(tr)
                            {
                                report.push_warning(
                                    DiagnosticCode::SmartLoopRegionRoleMismatch,
                                    EntityType::Event,
                                    event_id,
                                    tr_field,
                                    format!(
                                        "Event '{event_id}' action[{idx}] music_transition transitionRegionName '{tr}' on SmartLoop '{target}' is not marked as a transition region (is_transition=false) while this SmartLoop defines transition regions."
                                    ),
                                );
                            }
                        }
                    }

                    if let Some(opts) = options {
                        let opts_prefix = format!("events.{event_id}.actions[{idx}].options");
                        if let Some(ref quantize) = opts.quantize {
                            validate_quantize(
                                quantize,
                                EntityType::Event,
                                event_id,
                                &format!("{opts_prefix}.quantize"),
                                report,
                            );
                        }
                        if let Some(interval) = opts.quantize_interval
                            && (!interval.is_finite() || interval <= 0.0)
                        {
                            report.push_error(
                                DiagnosticCode::InvalidEventActionOption,
                                EntityType::Event,
                                event_id,
                                format!("{opts_prefix}.quantizeInterval"),
                                format!(
                                    "Event '{event_id}' action[{idx}] options.quantizeInterval must be finite and > 0.0, got {interval}."
                                ),
                            );
                        }
                        if let Some(cf) = opts.crossfade_duration
                            && (!cf.is_finite() || cf < 0.0)
                        {
                            report.push_error(
                                DiagnosticCode::InvalidEventActionOption,
                                EntityType::Event,
                                event_id,
                                format!("{opts_prefix}.crossfadeDuration"),
                                format!(
                                    "Event '{event_id}' action[{idx}] options.crossfadeDuration must be finite and >= 0.0 ms, got {cf}."
                                ),
                            );
                        }
                        if let Some(tail) = opts.tail_duration
                            && (!tail.is_finite() || tail < 0.0)
                        {
                            report.push_error(
                                DiagnosticCode::InvalidEventActionOption,
                                EntityType::Event,
                                event_id,
                                format!("{opts_prefix}.tailDuration"),
                                format!(
                                    "Event '{event_id}' action[{idx}] options.tailDuration must be finite and >= 0.0 ms, got {tail}."
                                ),
                            );
                        }
                        if opts.blend_mode.is_some() {
                            report.push_warning(
                                DiagnosticCode::MusicTransitionDeadBlendModeQuirk,
                                EntityType::Event,
                                event_id,
                                format!("{opts_prefix}.blendMode"),
                                format!(
                                    "Event '{event_id}' action[{idx}] sets options.blendMode, which is a dead field with zero runtime consumers in SceneGrid Console 0.4.0 (5792402d)."
                                ),
                            );
                        }
                        if opts.interruptable.is_none() {
                            report.push_warning(
                                DiagnosticCode::MusicTransitionOptionsDefaultInterruptableQuirk,
                                EntityType::Event,
                                event_id,
                                format!("{opts_prefix}.interruptable"),
                                format!(
                                    "Event '{event_id}' action[{idx}] provides options without explicit interruptable; SceneGrid Console 0.4.0 (5792402d) defaults missing options.interruptable to false (whereas omitting options entirely defaults to true)."
                                ),
                            );
                        }
                    }
                }
                EventActionKind::PlayStinger {
                    target,
                    quantize,
                    reference_track_id,
                } => {
                    validate_sound_target(project, event_id, idx, target, &target_field, report);
                    if let Some(q) = quantize {
                        validate_quantize(
                            q,
                            EntityType::Event,
                            event_id,
                            &format!("events.{event_id}.actions[{idx}].quantize"),
                            report,
                        );
                    }
                    if let Some(ref_id) = reference_track_id {
                        let ref_field =
                            format!("events.{event_id}.actions[{idx}].referenceTrackId");
                        let _ = validate_music_action_smart_loop_target(
                            project,
                            event_id,
                            idx,
                            ref_id,
                            &ref_field,
                            "play_stinger referenceTrackId",
                            report,
                        );
                    }
                    if !matches!(quantize, Some(QuantizeType::Immediate)) {
                        report.push_warning(
                            DiagnosticCode::PlayStingerQuantizedTimingQuirk,
                            EntityType::Event,
                            event_id,
                            format!("events.{event_id}.actions[{idx}].quantize"),
                            format!(
                                "Event '{event_id}' action[{idx}] play_stinger uses quantized timing (omitted quantize defaults to 'NextBeat'); in SceneGrid Console 0.4.0 (5792402d) Sequencer.playStinger() passes absolute targetTime to AudioRouter.play({{ when }}), which adds currentTime a second time. Set quantize to 'Immediate' to avoid this quirk."
                            ),
                        );
                    }
                }
            }
        }
    }

    detect_event_trigger_cycles(project, report);
}

fn validate_music_action_smart_loop_target<'a>(
    project: &'a StudioProject,
    event_id: &str,
    idx: usize,
    target: &str,
    field_path: &str,
    label: &str,
    report: &mut ValidationReport,
) -> Option<&'a super::model::SmartLoopConfig> {
    if target.trim().is_empty() {
        report.push_error(
            DiagnosticCode::EmptyIdentifier,
            EntityType::Event,
            event_id,
            field_path,
            format!("Event '{event_id}' action[{idx}] {label} must not be empty."),
        );
        return None;
    }
    let Some(sound) = project.sounds.get(target) else {
        report.push_error(
            DiagnosticCode::UnknownSoundReference,
            EntityType::Event,
            event_id,
            field_path,
            format!(
                "Event '{event_id}' action[{idx}] {label} references unknown sound '{target}'."
            ),
        );
        return None;
    };
    if sound.kind != SoundKind::SmartLoop {
        report.push_error(
            DiagnosticCode::MusicActionNonSmartLoop,
            EntityType::Event,
            event_id,
            field_path,
            format!(
                "Event '{event_id}' action[{idx}] {label} '{target}' is {:?}; expected a SmartLoop sound.",
                sound.kind
            ),
        );
        return None;
    }
    sound.smart_loop.as_ref()
}

fn evaluate_condition_at_value(cond: &ConditionConfig, actual: f64) -> bool {
    match cond.operator {
        ConditionOperator::Eq => (actual - cond.value).abs() <= f64::EPSILON,
        ConditionOperator::Ne => (actual - cond.value).abs() > f64::EPSILON,
        ConditionOperator::Gt => actual > cond.value,
        ConditionOperator::Gte => actual >= cond.value,
        ConditionOperator::Lt => actual < cond.value,
        ConditionOperator::Lte => actual <= cond.value,
    }
}

fn validate_music_fsm(project: &StudioProject, report: &mut ValidationReport) {
    let Some(ref fsm) = project.music_fsm else {
        return;
    };

    if fsm.states.is_empty() {
        report.push_error(
            DiagnosticCode::EmptyMusicFsmStates,
            EntityType::Project,
            "musicFSM",
            "music_fsm.states",
            "musicFSM must define at least one state node.",
        );
    }

    let initial = fsm.initial_state.trim();
    if initial.is_empty() {
        report.push_error(
            DiagnosticCode::EmptyIdentifier,
            EntityType::MusicState,
            &fsm.initial_state,
            "music_fsm.initialState",
            "musicFSM.initialState must not be empty.",
        );
    } else if !fsm.states.contains_key(&fsm.initial_state) {
        report.push_error(
            DiagnosticCode::UnknownMusicStateReference,
            EntityType::MusicState,
            &fsm.initial_state,
            "music_fsm.initialState",
            format!(
                "musicFSM.initialState \"{}\" is missing from states dictionary.",
                fsm.initial_state
            ),
        );
    }

    let mut distinct_smart_loop_ids = BTreeSet::<&str>::new();
    for node in fsm.states.values() {
        if let Some(sound) = project.sounds.get(&node.sound_id)
            && sound.kind == SoundKind::SmartLoop
        {
            distinct_smart_loop_ids.insert(node.sound_id.as_str());
        }
    }
    if distinct_smart_loop_ids.len() > 1 {
        let names: Vec<&str> = distinct_smart_loop_ids.into_iter().collect();
        report.push_warning(
            DiagnosticCode::MusicFsmMultiSmartLoopQuirk,
            EntityType::Project,
            "musicFSM",
            "music_fsm.states",
            format!(
                "musicFSM states reference multiple SmartLoop sounds [{}]; in SceneGrid Console 0.4.0 (5792402d) MusicConductor.executeTransition() does not stop the previous track or start an idle target track, so cross-SmartLoop transitions silently fail.",
                names.join(", ")
            ),
        );
    }

    for (state_key, node) in &fsm.states {
        let node_path = format!("music_fsm.states.{state_key}");
        if state_key.trim().is_empty() {
            report.push_error(
                DiagnosticCode::EmptyIdentifier,
                EntityType::MusicState,
                state_key,
                "music_fsm.states",
                "musicFSM state key must not be empty.",
            );
        }

        if node.id != *state_key {
            report.push_error(
                DiagnosticCode::MusicStateIdMismatch,
                EntityType::MusicState,
                state_key,
                format!("{node_path}.id"),
                format!(
                    "musicFSM state '{state_key}' has node.id '{}' which does not match its map key.",
                    node.id
                ),
            );
        }

        let sound_sl = if node.sound_id.trim().is_empty() {
            report.push_error(
                DiagnosticCode::EmptyIdentifier,
                EntityType::MusicState,
                state_key,
                format!("{node_path}.soundId"),
                format!("musicFSM state '{state_key}' soundId must not be empty."),
            );
            None
        } else if let Some(sound) = project.sounds.get(&node.sound_id) {
            if sound.kind != SoundKind::SmartLoop {
                report.push_error(
                    DiagnosticCode::MusicFsmNonSmartLoop,
                    EntityType::MusicState,
                    state_key,
                    format!("{node_path}.soundId"),
                    format!(
                        "{node_path}.soundId \"{}\" is linked to MusicFSM, but its config type in soundMap is NOT smartLoop.",
                        node.sound_id
                    ),
                );
                None
            } else {
                sound.smart_loop.as_ref()
            }
        } else {
            report.push_error(
                DiagnosticCode::UnknownSoundReference,
                EntityType::MusicState,
                state_key,
                format!("{node_path}.soundId"),
                format!(
                    "musicFSM state '{state_key}' soundId references unknown sound '{}'.",
                    node.sound_id
                ),
            );
            None
        };

        if node.sequencer_region.trim().is_empty() {
            report.push_error(
                DiagnosticCode::EmptyIdentifier,
                EntityType::MusicState,
                state_key,
                format!("{node_path}.sequencerRegion"),
                format!("musicFSM state '{state_key}' sequencerRegion must not be empty."),
            );
        } else if let Some(sl) = sound_sl {
            if !sl.regions.contains_key(&node.sequencer_region) {
                report.push_error(
                    DiagnosticCode::UnknownSmartLoopRegion,
                    EntityType::MusicState,
                    state_key,
                    format!("{node_path}.sequencerRegion"),
                    format!(
                        "musicFSM state '{state_key}' sequencerRegion '{}' does not exist on SmartLoop '{}'.",
                        node.sequencer_region, node.sound_id
                    ),
                );
            } else if sl.transition_regions.contains(&node.sequencer_region) {
                report.push_warning(
                    DiagnosticCode::SmartLoopRegionRoleMismatch,
                    EntityType::MusicState,
                    state_key,
                    format!("{node_path}.sequencerRegion"),
                    format!(
                        "musicFSM state '{state_key}' sequencerRegion '{}' on SmartLoop '{}' is marked as a transition region (is_transition=true) but used as a looping state slot.",
                        node.sequencer_region, node.sound_id
                    ),
                );
            }
        }

        if let Some(ref snap) = node.active_snapshot {
            if snap.trim().is_empty() {
                report.push_error(
                    DiagnosticCode::EmptyIdentifier,
                    EntityType::MusicState,
                    state_key,
                    format!("{node_path}.activeSnapshot"),
                    format!("musicFSM state '{state_key}' activeSnapshot must not be empty."),
                );
            } else if !project.snapshots.contains_key(snap) {
                report.push_error(
                    DiagnosticCode::UnknownSnapshotReference,
                    EntityType::MusicState,
                    state_key,
                    format!("{node_path}.activeSnapshot"),
                    format!(
                        "{node_path}.activeSnapshot \"{snap}\" does not exist in global snapshots configuration."
                    ),
                );
            }
        }

        for (edge_idx, edge) in node.edges.iter().enumerate() {
            validate_music_fsm_edge(
                project,
                fsm,
                Some(state_key.as_str()),
                &format!("{node_path}.edges[{edge_idx}]"),
                state_key,
                edge,
                report,
            );
        }
    }

    for (edge_idx, edge) in fsm.global_edges.iter().enumerate() {
        validate_music_fsm_edge(
            project,
            fsm,
            None,
            &format!("music_fsm.globalEdges[{edge_idx}]"),
            "musicFSM",
            edge,
            report,
        );
    }
}

fn validate_music_fsm_edge(
    project: &StudioProject,
    fsm: &super::model::MusicFsmConfig,
    source_state: Option<&str>,
    edge_path: &str,
    entity_id: &str,
    edge: &MusicTransitionEdge,
    report: &mut ValidationReport,
) {
    let target_node = if edge.target_state.trim().is_empty() {
        report.push_error(
            DiagnosticCode::EmptyIdentifier,
            EntityType::MusicState,
            entity_id,
            format!("{edge_path}.targetState"),
            format!("{edge_path}.targetState must not be empty."),
        );
        None
    } else if let Some(node) = fsm.states.get(&edge.target_state) {
        if source_state == Some(edge.target_state.as_str()) {
            report.push_warning(
                DiagnosticCode::MusicFsmGlobalEdgeSelfRetriggerQuirk,
                EntityType::MusicState,
                entity_id,
                format!("{edge_path}.targetState"),
                format!(
                    "{edge_path} targets its own state '{}' and can self-retrigger on every tick in SceneGrid Console 0.4.0 (5792402d).",
                    edge.target_state
                ),
            );
        }
        Some(node)
    } else {
        report.push_error(
            DiagnosticCode::UnknownMusicStateReference,
            EntityType::MusicState,
            entity_id,
            format!("{edge_path}.targetState"),
            format!(
                "{edge_path}.targetState \"{}\" points to a non-existent state node.",
                edge.target_state
            ),
        );
        None
    };

    validate_quantize(
        &edge.sync_rule,
        EntityType::MusicState,
        entity_id,
        &format!("{edge_path}.syncRule"),
        report,
    );

    if let Some(cf) = edge.crossfade_duration
        && (!cf.is_finite() || cf < 0.0)
    {
        report.push_error(
            DiagnosticCode::InvalidMusicFsmEdge,
            EntityType::MusicState,
            entity_id,
            format!("{edge_path}.crossfadeDuration"),
            format!("{edge_path}.crossfadeDuration must be finite and >= 0.0 ms, got {cf}."),
        );
    }

    if let Some(ref tr) = edge.transition_region_name {
        let tr_path = format!("{edge_path}.transitionRegionName");
        if tr.trim().is_empty() {
            report.push_error(
                DiagnosticCode::EmptyIdentifier,
                EntityType::MusicState,
                entity_id,
                tr_path,
                format!("{edge_path}.transitionRegionName must not be empty."),
            );
        } else if let Some(target_node) = target_node
            && let Some(target_sound) = project.sounds.get(&target_node.sound_id)
            && target_sound.kind == SoundKind::SmartLoop
            && let Some(ref sl) = target_sound.smart_loop
        {
            if !sl.regions.contains_key(tr) {
                report.push_error(
                    DiagnosticCode::UnknownSmartLoopRegion,
                    EntityType::MusicState,
                    entity_id,
                    tr_path,
                    format!(
                        "{edge_path}.transitionRegionName '{tr}' does not exist on target state SmartLoop '{}'.",
                        target_node.sound_id
                    ),
                );
            } else if !sl.transition_regions.is_empty() && !sl.transition_regions.contains(tr) {
                report.push_warning(
                    DiagnosticCode::SmartLoopRegionRoleMismatch,
                    EntityType::MusicState,
                    entity_id,
                    tr_path,
                    format!(
                        "{edge_path}.transitionRegionName '{tr}' on SmartLoop '{}' is not marked as a transition region (is_transition=false) while this SmartLoop defines transition regions.",
                        target_node.sound_id
                    ),
                );
            }
        }
    }

    if let Some(ref stinger_id) = edge.stinger_id {
        let stinger_path = format!("{edge_path}.stingerId");
        if stinger_id.trim().is_empty() {
            report.push_error(
                DiagnosticCode::EmptyIdentifier,
                EntityType::MusicState,
                entity_id,
                stinger_path,
                format!("{edge_path}.stingerId must not be empty."),
            );
        } else if !project.sounds.contains_key(stinger_id) {
            report.push_error(
                DiagnosticCode::UnknownSoundReference,
                EntityType::MusicState,
                entity_id,
                stinger_path,
                format!("{edge_path}.stingerId references unknown sound '{stinger_id}'."),
            );
        }
    }

    if edge.conditions.is_empty() {
        report.push_warning(
            DiagnosticCode::MusicFsmEmptyConditionsQuirk,
            EntityType::MusicState,
            entity_id,
            format!("{edge_path}.conditions"),
            format!(
                "{edge_path}.conditions is empty; MusicFsmEvaluator.evaluateConditions([]) vacuously returns true every tick in SceneGrid Console 0.4.0 (5792402d)."
            ),
        );
    }

    let mut all_valid_and_true_at_default = !edge.conditions.is_empty();
    for (c_idx, cond) in edge.conditions.iter().enumerate() {
        let cond_path = format!("{edge_path}.conditions[{c_idx}]");
        if cond.param.trim().is_empty() {
            all_valid_and_true_at_default = false;
            report.push_error(
                DiagnosticCode::EmptyIdentifier,
                EntityType::MusicState,
                entity_id,
                format!("{cond_path}.param"),
                format!("{cond_path}.param must not be empty."),
            );
        } else if let Some(param_cfg) = project.rtpc_manifest.get(&cond.param) {
            // Section 13.3: MusicFSMRule checks rtpcManifest[cond.param] unconditionally.
            let default_val = param_cfg.default_value.unwrap_or(0.0);
            if !cond.value.is_finite() || !evaluate_condition_at_value(cond, default_val) {
                all_valid_and_true_at_default = false;
            }
        } else {
            all_valid_and_true_at_default = false;
            report.push_error(
                DiagnosticCode::UnknownRtpcParameter,
                EntityType::MusicState,
                entity_id,
                format!("{cond_path}.param"),
                format!(
                    "{cond_path}.param \"{}\" is missing from global RTPCManifest.",
                    cond.param
                ),
            );
        }

        if !cond.value.is_finite() {
            all_valid_and_true_at_default = false;
            report.push_error(
                DiagnosticCode::InvalidMusicFsmEdge,
                EntityType::MusicState,
                entity_id,
                format!("{cond_path}.value"),
                format!("{cond_path}.value must be finite, got {}.", cond.value),
            );
        }

        if let Some(hysteresis) = cond.hysteresis {
            if !hysteresis.is_finite() || hysteresis < 0.0 {
                report.push_error(
                    DiagnosticCode::InvalidMusicFsmEdge,
                    EntityType::MusicState,
                    entity_id,
                    format!("{cond_path}.hysteresis"),
                    format!("{cond_path}.hysteresis must be finite and >= 0.0, got {hysteresis}."),
                );
            } else {
                report.push_warning(
                    DiagnosticCode::MusicFsmHysteresisIgnoredQuirk,
                    EntityType::MusicState,
                    entity_id,
                    format!("{cond_path}.hysteresis"),
                    format!(
                        "{cond_path}.hysteresis ({hysteresis}) is ignored by MusicConductor.checkCondition() in SceneGrid Console 0.4.0 (5792402d)."
                    ),
                );
            }
        }
    }

    if source_state.is_none() && all_valid_and_true_at_default {
        report.push_warning(
            DiagnosticCode::MusicFsmGlobalEdgeSelfRetriggerQuirk,
            EntityType::MusicState,
            entity_id,
            edge_path,
            format!(
                "{edge_path} evaluates true at default RTPC values and MusicConductor does not skip targetState === currentStateId, so this globalEdge can self-retrigger every tick in SceneGrid Console 0.4.0 (5792402d)."
            ),
        );
    }
}

fn detect_event_trigger_cycles(project: &StudioProject, report: &mut ValidationReport) {
    let mut adjacency = BTreeMap::<&str, BTreeMap<&str, usize>>::new();
    for (event_id, event) in &project.events {
        let edges = adjacency.entry(event_id.as_str()).or_default();
        for (idx, action) in event.actions.iter().enumerate() {
            if let EventActionKind::TriggerEvent { target } = &action.kind
                && target != event_id
                && project.events.contains_key(target)
            {
                edges.entry(target.as_str()).or_insert(idx);
            }
        }
    }

    let mut visited = BTreeSet::<&str>::new();
    let mut visiting = BTreeSet::<&str>::new();
    let mut path = Vec::<&str>::new();

    fn dfs<'a>(
        event_id: &'a str,
        adjacency: &BTreeMap<&'a str, BTreeMap<&'a str, usize>>,
        visited: &mut BTreeSet<&'a str>,
        visiting: &mut BTreeSet<&'a str>,
        path: &mut Vec<&'a str>,
        report: &mut ValidationReport,
    ) {
        if visiting.contains(event_id) {
            if let Some(cycle_start) = path.iter().position(|id| *id == event_id) {
                let mut cycle: Vec<&str> = path[cycle_start..].to_vec();
                cycle.push(event_id);
                let origin_event = path.last().copied().unwrap_or(event_id);
                let action_idx = adjacency
                    .get(origin_event)
                    .and_then(|targets| targets.get(event_id))
                    .copied()
                    .unwrap_or(0);
                report.push_error(
                    DiagnosticCode::CyclicEventTrigger,
                    EntityType::Event,
                    origin_event,
                    format!("events.{origin_event}.actions[{action_idx}].target"),
                    format!(
                        "Event trigger cycle detected across trigger_event actions: {}.",
                        cycle.join(" -> ")
                    ),
                );
            }
            return;
        }

        if visited.contains(event_id) {
            return;
        }

        visiting.insert(event_id);
        path.push(event_id);

        if let Some(targets) = adjacency.get(event_id) {
            for target_event in targets.keys() {
                dfs(target_event, adjacency, visited, visiting, path, report);
            }
        }

        path.pop();
        visiting.remove(event_id);
        visited.insert(event_id);
    }

    for event_id in project.events.keys() {
        if !visited.contains(event_id.as_str()) {
            dfs(
                event_id.as_str(),
                &adjacency,
                &mut visited,
                &mut visiting,
                &mut path,
                report,
            );
        }
    }
}

fn validate_ram_quota(project: &StudioProject, report: &mut ValidationReport) {
    let effective_quota = project
        .export_settings
        .ram_quota_mb
        .unwrap_or(DEFAULT_RAM_QUOTA_MB);

    let mut total_high_priority_mib = 0.0_f64;

    for (sound_id, sound) in &project.sounds {
        if !sound.kind.owns_wav_asset() {
            continue;
        }
        let Some(spec) = project.assets.get(&sound.asset_stem) else {
            continue;
        };
        if !spec.duration_sec.is_finite()
            || spec.duration_sec <= 0.0
            || spec.channels == 0
            || spec.sample_rate == 0
        {
            continue;
        }

        let size_mib = pcm::calculate_pcm_mib(spec.duration_sec, spec.channels, spec.sample_rate);
        if size_mib > LARGE_ASSET_WARNING_MB {
            report.push_warning(
                DiagnosticCode::LargeAssetWarning,
                EntityType::Sound,
                sound_id,
                format!("sounds.{sound_id}.asset_stem"),
                format!(
                    "Asset '{}' for sound '{sound_id}' is ~{size_mib:.1} MB (> {LARGE_ASSET_WARNING_MB:.1} MB threshold).",
                    spec.stem
                ),
            );
        }

        if sound.manifest_priority == ManifestPriority::High {
            total_high_priority_mib += size_mib;
        }
    }

    if effective_quota.is_finite()
        && effective_quota > 0.0
        && total_high_priority_mib > effective_quota
    {
        report.push_error(
            DiagnosticCode::RamQuotaBreach,
            EntityType::Project,
            "project",
            "export_settings.ram_quota_mb",
            format!(
                "RAM quota breach: high-priority assets require {total_high_priority_mib:.2} MiB, exceeding quota of {effective_quota:.2} MiB."
            ),
        );
    }
}

fn validate_alias_looping(project: &StudioProject, report: &mut ValidationReport) {
    let mut looping_by_stem = BTreeMap::<&str, Vec<(&str, bool)>>::new();

    for (sound_id, sound) in &project.sounds {
        if !sound.kind.owns_wav_asset() {
            continue;
        }
        if let Some(ref alias) = sound.cli_alias
            && let Some(is_looping) = alias.chunk_is_looping
        {
            looping_by_stem
                .entry(sound.asset_stem.as_str())
                .or_default()
                .push((sound_id.as_str(), is_looping));
        }
    }

    for (stem, entries) in looping_by_stem {
        let has_true = entries.iter().any(|(_, val)| *val);
        let has_false = entries.iter().any(|(_, val)| !*val);
        if has_true && has_false {
            let names: Vec<&str> = entries.iter().map(|(id, _)| *id).collect();
            report.push_error(
                DiagnosticCode::ConflictingAliasLooping,
                EntityType::Alias,
                stem,
                format!("aliases.{stem}.isLooping"),
                format!(
                    "Conflicting CLI alias isLooping values for shared asset stem '{stem}' across sounds [{}].",
                    names.join(", ")
                ),
            );
        }
    }
}
