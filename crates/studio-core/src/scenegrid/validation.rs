//! Pure-Rust Milestone 1 preflight validator with typed structured diagnostics.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use super::model::{
    BusFilterConfig, ContainerMode, ContainerSourceItem, DEFAULT_RAM_QUOTA_MB, DuckingTarget,
    EventActionKind, LARGE_ASSET_WARNING_MB, ManifestPriority, SnapshotConfig,
    SnapshotFilterOverride, SnapshotSendOverride, SoundConfig, SoundDuckingConfig, SoundKind,
    SpatialSetting, StudioProject, VariationConfig,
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
    validate_buses(project, &mut report);
    validate_assets(project, &mut report);
    validate_sounds(project, &mut report);
    validate_banks(project, &mut report);
    validate_snapshots(project, &mut report);
    validate_ghost_ducking(project, &mut report);
    validate_events(project, &mut report);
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
            SoundKind::Switch | SoundKind::Scatterer | SoundKind::SmartLoop => {
                report.push_error(
                    DiagnosticCode::DeferredFeatureUnsupported,
                    EntityType::Sound,
                    sound_id,
                    format!("sounds.{sound_id}.kind"),
                    format!(
                        "Sound '{sound_id}' uses deferred Milestone kind '{:?}'.",
                        sound.kind
                    ),
                );
            }
            SoundKind::Leaf => validate_leaf_sound(project, sound_id, sound, report),
            SoundKind::Container => validate_container_sound(project, sound_id, sound, report),
            SoundKind::Layered => validate_layered_sound(project, sound_id, sound, report),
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
                "Container sound '{sound_id}' sets tail '{tail_id}'; SceneGrid Console 7dfbcb35 AudioRouter.getTailSoundId() resolves the played leaf child ID and ignores Container.tail."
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
                    "Container sound '{sound_id}' uses random_no_repeat with exactly 2 sources; SceneGrid Console 7dfbcb35 ContainerPlaybackPolicy loops infinitely on the 3rd play when history holds both indices."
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
                    "Container sound '{sound_id}' sets volumeRange [{min}, {max}], which is unread at runtime in SceneGrid Console 7dfbcb35."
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
                    "Container sound '{sound_id}' sets pitchRange [{min}, {max}], which is unread at runtime in SceneGrid Console 7dfbcb35."
                ),
            );
        }
    }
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
            if target_sound.kind != SoundKind::Leaf {
                report.push_error(
                    DiagnosticCode::LayeredNonManifestSource,
                    EntityType::Sound,
                    sound_id,
                    format!("{layer_path}.src"),
                    format!(
                        "Layered sound '{sound_id}' layer[{idx}].src '{}' is {:?}; Console AudioRouter.handleLayering() requires a manifest-backed leaf sound.",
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
                    "Layered sound '{sound_id}' layer[{idx}].volume ({}) is not 1.0; SceneGrid Console 7dfbcb35 AudioRouter.handleLayering() does not apply per-layer volume at runtime.",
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
    let mut adjacency = BTreeMap::<&str, BTreeMap<&str, usize>>::new();
    for (sound_id, sound) in &project.sounds {
        if sound.kind != SoundKind::Container {
            continue;
        }
        let Some(ref container) = sound.container else {
            continue;
        };
        let edges = adjacency.entry(sound_id.as_str()).or_default();
        for (idx, item) in container.sources.iter().enumerate() {
            let target = item.sound_id();
            if target == sound_id {
                report.push_error(
                    DiagnosticCode::CyclicSoundReference,
                    EntityType::Sound,
                    sound_id,
                    format!("sounds.{sound_id}.container.sources[{idx}]"),
                    format!("Composite sound '{sound_id}' cannot reference itself in sources."),
                );
            } else if project.sounds.contains_key(target) {
                edges.entry(target).or_insert(idx);
            }
        }
    }

    let mut visited = BTreeSet::<&str>::new();
    let mut visiting = BTreeSet::<&str>::new();
    let mut path = Vec::<&str>::new();

    fn dfs<'a>(
        sound_id: &'a str,
        adjacency: &BTreeMap<&'a str, BTreeMap<&'a str, usize>>,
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
                let source_idx = adjacency
                    .get(origin_sound)
                    .and_then(|targets| targets.get(sound_id))
                    .copied()
                    .unwrap_or(0);
                report.push_error(
                    DiagnosticCode::CyclicSoundReference,
                    EntityType::Sound,
                    origin_sound,
                    format!("sounds.{origin_sound}.container.sources[{source_idx}]"),
                    format!(
                        "Composite sound cycle detected across container sources: {}.",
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
                    "Sound '{sound_id}' sets ducking.intensity ({intensity}) with multiple target buses; SceneGrid Console 7dfbcb35 DuckingManager applies numeric intensity only to target[0] and defaults subsequent targets to 1.0."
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
        if matches!(sound.kind, SoundKind::Leaf | SoundKind::Layered)
            && !sound_to_banks.contains_key(sound_id.as_str())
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
            let mut distinct_banks = BTreeSet::<&str>::new();
            for item in &container.sources {
                if let Some(banks) = sound_to_banks.get(item.sound_id()) {
                    for bank_id in banks {
                        distinct_banks.insert(*bank_id);
                    }
                }
            }
            if distinct_banks.len() > 1 {
                let bank_names: Vec<&str> = distinct_banks.into_iter().collect();
                report.push_warning(
                    DiagnosticCode::ContainerCrossBankChildren,
                    EntityType::Sound,
                    sound_id,
                    format!("sounds.{sound_id}.container.sources"),
                    format!(
                        "Container '{sound_id}' uses sounds from different banks [{}]; ensure they are loaded together to avoid missing sounds.",
                        bank_names.join(", ")
                    ),
                );
            }
        }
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
        }

        detect_snapshot_send_cycles(project, snapshot_id, snapshot, report);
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
            SoundKind::Leaf | SoundKind::Container | SoundKind::Layered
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
                let milestone_label = match action.kind {
                    EventActionKind::SetRtpc { .. } => "M5 (RTPC)",
                    _ => "M6 (Music)",
                };
                report.push_error(
                    DiagnosticCode::DeferredFeatureUnsupported,
                    EntityType::Event,
                    event_id,
                    format!("events.{event_id}.actions[{idx}].type"),
                    format!(
                        "Event '{event_id}' action[{idx}] uses deferred {milestone_label} action type '{}'.",
                        action.kind.action_type()
                    ),
                );
                continue;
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
                                "Event '{event_id}' action[{idx}] sets stopActiveVoices=false; SceneGrid Console 7dfbcb35 AudioEventOrchestrator.handleCancelPendingAction() ignores stopActiveVoices and always stops matching active tagged playbacks."
                            ),
                        );
                    }
                }
                EventActionKind::SetRtpc { .. }
                | EventActionKind::StartLoop { .. }
                | EventActionKind::StopLoop { .. }
                | EventActionKind::MusicTransition { .. }
                | EventActionKind::PlayStinger { .. } => {}
            }
        }
    }

    detect_event_trigger_cycles(project, report);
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
        if sound.kind != SoundKind::Leaf {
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
        if sound.kind != SoundKind::Leaf {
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
