//! Structured diagnostic types and report accumulator for preflight validation.

use serde::{Deserialize, Serialize};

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
