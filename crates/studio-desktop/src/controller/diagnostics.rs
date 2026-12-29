//! Diagnostic dock state, exhaustive 116-code section routing, and jump spotlight controller.

use studio_core::operations::{DiagnosticView, SoundKind};
use studio_core::scenegrid::validation::{DiagnosticCode, EntityType};

use super::DesktopController;
use super::forms::{
    MIXER_SUBVIEW_INSPECTOR, MUSIC_FSM_EDGE_SCOPE_GLOBAL, MUSIC_FSM_EDGE_SCOPE_STATE,
    RtpcEditorContext, TAB_ASSETS, TAB_BANKS, TAB_BUSES, TAB_EVENTS, TAB_EXPORT, TAB_MUSIC_FSM,
    TAB_RTPC, TAB_SNAPSHOTS, TAB_SOUNDS,
};
use super::helpers::{
    format_opt_f64, matches_asset_filter, matches_bank_filter, matches_bus_filter,
    matches_event_filter, matches_music_state_filter, matches_rtpc_filter, matches_snapshot_filter,
    matches_sound_filter, parse_asset_stem_from_field_path, parse_bus_send_target_from_field_path,
    parse_event_action_index_from_field_path, parse_indexed_segment_from_field_path,
    parse_music_fsm_global_edge_index, parse_music_fsm_state_and_edge,
    parse_rtpc_target_from_field_path, parse_smart_loop_magnet_index_from_field_path,
    parse_smart_loop_region_from_field_path, parse_snapshot_bus_and_send_from_field_path,
    parse_switch_entry_key_from_field_path,
};

/// Total spotlight lifetime in milliseconds (hold + pulse + hold + smooth cubic fade).
pub(crate) const SPOTLIGHT_TOTAL_MS: u32 = 2800;

/// Severity level controlling spotlight accent color and callout pill prefix.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum DiagnosticSpotlightSeverity {
    #[default]
    Info,
    Warning,
    Error,
}

impl DiagnosticSpotlightSeverity {
    pub(crate) const fn as_slint_int(self) -> i32 {
        match self {
            Self::Info => 0,
            Self::Warning => 1,
            Self::Error => 2,
        }
    }

    pub(crate) fn from_severity_str(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "error" => Self::Error,
            "warning" => Self::Warning,
            _ => Self::Info,
        }
    }

    pub(crate) const fn badge_prefix(self) -> &'static str {
        match self {
            Self::Error => "FIX",
            Self::Warning => "CHECK",
            Self::Info => "INFO",
        }
    }
}

/// Targetable editor section IDs spanning all 9 workspace tabs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum DiagnosticSpotlightSection {
    // Tab 0: BusEditor
    BusIdentity,
    BusRouting,
    BusFilter,
    BusSidechain,
    BusRtpc,
    // Tab 1: SoundEditor & SmartLoopEditor
    SoundIdentity,
    SoundLeafSource,
    SoundDucking,
    SoundSpatial,
    SoundTail,
    SoundContainer,
    SoundLayered,
    SoundSwitch,
    SoundScatterer,
    SoundScattererSync,
    SoundSmartLoopTiming,
    SoundSmartLoopRegions,
    SoundSmartLoopMagnets,
    SoundRtpc,
    // Tab 2: BankEditor
    BankIdentity,
    BankSounds,
    BankRamQuota,
    // Tab 3: SnapshotEditor
    SnapshotIdentity,
    SnapshotBusGain,
    SnapshotBusFilter,
    SnapshotBusSends,
    SnapshotBusRtpc,
    // Tab 4: EventEditor
    EventIdentity,
    EventActionTarget,
    EventActionTiming,
    EventActionCondition,
    EventActionMusicOptions,
    // Tab 5: AssetEditor
    AssetSource,
    // Tab 6: ProjectEditor
    ProjectMetadata,
    ProjectSequencer,
    ProjectExport,
    // Tab 7: RtpcTabEditor
    RtpcParamIdentity,
    RtpcParamEnvelope,
    // Tab 8: MusicFsmEditor
    MusicFsmGlobal,
    MusicFsmState,
    MusicFsmStateEdges,
    MusicFsmGlobalEdges,
}

impl DiagnosticSpotlightSection {
    pub(crate) const fn as_str(self) -> &'static str {
        match self {
            Self::BusIdentity => "bus.identity",
            Self::BusRouting => "bus.routing",
            Self::BusFilter => "bus.filter",
            Self::BusSidechain => "bus.sidechain",
            Self::BusRtpc => "bus.rtpc",
            Self::SoundIdentity => "sound.identity",
            Self::SoundLeafSource => "sound.leaf_source",
            Self::SoundDucking => "sound.ducking",
            Self::SoundSpatial => "sound.spatial",
            Self::SoundTail => "sound.tail",
            Self::SoundContainer => "sound.container",
            Self::SoundLayered => "sound.layered",
            Self::SoundSwitch => "sound.switch",
            Self::SoundScatterer => "sound.scatterer",
            Self::SoundScattererSync => "sound.scatterer_sync",
            Self::SoundSmartLoopTiming => "sound.smart_loop_timing",
            Self::SoundSmartLoopRegions => "sound.smart_loop_regions",
            Self::SoundSmartLoopMagnets => "sound.smart_loop_magnets",
            Self::SoundRtpc => "sound.rtpc",
            Self::BankIdentity => "bank.identity",
            Self::BankSounds => "bank.sounds",
            Self::BankRamQuota => "bank.ram_quota",
            Self::SnapshotIdentity => "snapshot.identity",
            Self::SnapshotBusGain => "snapshot.bus_gain",
            Self::SnapshotBusFilter => "snapshot.bus_filter",
            Self::SnapshotBusSends => "snapshot.bus_sends",
            Self::SnapshotBusRtpc => "snapshot.bus_rtpc",
            Self::EventIdentity => "event.identity",
            Self::EventActionTarget => "event.action_target",
            Self::EventActionTiming => "event.action_timing",
            Self::EventActionCondition => "event.action_condition",
            Self::EventActionMusicOptions => "event.action_music_options",
            Self::AssetSource => "asset.source",
            Self::ProjectMetadata => "project.metadata",
            Self::ProjectSequencer => "project.sequencer",
            Self::ProjectExport => "project.export",
            Self::RtpcParamIdentity => "rtpc_param.identity",
            Self::RtpcParamEnvelope => "rtpc_param.envelope",
            Self::MusicFsmGlobal => "music_fsm.global",
            Self::MusicFsmState => "music_fsm.state",
            Self::MusicFsmStateEdges => "music_fsm.state_edges",
            Self::MusicFsmGlobalEdges => "music_fsm.global_edges",
        }
    }

    pub(crate) const fn tab_index(self) -> i32 {
        match self {
            Self::BusIdentity
            | Self::BusRouting
            | Self::BusFilter
            | Self::BusSidechain
            | Self::BusRtpc => TAB_BUSES,
            Self::SoundIdentity
            | Self::SoundLeafSource
            | Self::SoundDucking
            | Self::SoundSpatial
            | Self::SoundTail
            | Self::SoundContainer
            | Self::SoundLayered
            | Self::SoundSwitch
            | Self::SoundScatterer
            | Self::SoundScattererSync
            | Self::SoundSmartLoopTiming
            | Self::SoundSmartLoopRegions
            | Self::SoundSmartLoopMagnets
            | Self::SoundRtpc => TAB_SOUNDS,
            Self::BankIdentity | Self::BankSounds | Self::BankRamQuota => TAB_BANKS,
            Self::SnapshotIdentity
            | Self::SnapshotBusGain
            | Self::SnapshotBusFilter
            | Self::SnapshotBusSends
            | Self::SnapshotBusRtpc => TAB_SNAPSHOTS,
            Self::EventIdentity
            | Self::EventActionTarget
            | Self::EventActionTiming
            | Self::EventActionCondition
            | Self::EventActionMusicOptions => TAB_EVENTS,
            Self::AssetSource => TAB_ASSETS,
            Self::ProjectMetadata | Self::ProjectSequencer | Self::ProjectExport => TAB_EXPORT,
            Self::RtpcParamIdentity | Self::RtpcParamEnvelope => TAB_RTPC,
            Self::MusicFsmGlobal
            | Self::MusicFsmState
            | Self::MusicFsmStateEdges
            | Self::MusicFsmGlobalEdges => TAB_MUSIC_FSM,
        }
    }
}

/// Complete list of all 116 `DiagnosticCode` variants in `studio-core`.
#[cfg(test)]
pub(crate) const ALL_DIAGNOSTIC_CODES: [DiagnosticCode; 116] = [
    DiagnosticCode::EmptyIdentifier,
    DiagnosticCode::NoBusesDefined,
    DiagnosticCode::MissingBusGain,
    DiagnosticCode::InvalidBusGain,
    DiagnosticCode::InvalidBusFilter,
    DiagnosticCode::SelfBusSend,
    DiagnosticCode::UnknownBusReference,
    DiagnosticCode::InvalidSendGain,
    DiagnosticCode::CyclicBusSend,
    DiagnosticCode::DeferredFeatureUnsupported,
    DiagnosticCode::InvalidSoundOption,
    DiagnosticCode::MissingCompositeConfig,
    DiagnosticCode::EmptyContainerSources,
    DiagnosticCode::InvalidContainerSourceWeight,
    DiagnosticCode::InvalidContainerRange,
    DiagnosticCode::CyclicSoundReference,
    DiagnosticCode::EmptyLayeredLayers,
    DiagnosticCode::InvalidLayerOption,
    DiagnosticCode::LayeredNonManifestSource,
    DiagnosticCode::ContainerCrossBankChildren,
    DiagnosticCode::ContainerRandomNoRepeatTwoSourcesQuirk,
    DiagnosticCode::ContainerUnusedRangeQuirk,
    DiagnosticCode::ContainerUnusedTailQuirk,
    DiagnosticCode::LayeredUnusedVolumeQuirk,
    DiagnosticCode::EmptySwitchTargets,
    DiagnosticCode::InvalidSwitchHysteresis,
    DiagnosticCode::SwitchUnusedTailQuirk,
    DiagnosticCode::ScattererForbiddenBusId,
    DiagnosticCode::EmptyScattererSources,
    DiagnosticCode::InvalidScattererSpawnRate,
    DiagnosticCode::InvalidScattererDistance,
    DiagnosticCode::InvalidScattererMaxPolyphony,
    DiagnosticCode::ScattererCrossBankChildren,
    DiagnosticCode::ScattererUnusedVariationQuirk,
    DiagnosticCode::ScattererUnusedDuckingQuirk,
    DiagnosticCode::ScattererSyncNonSmartLoop,
    DiagnosticCode::InvalidQuantize,
    DiagnosticCode::EmptySmartLoopRegions,
    DiagnosticCode::InvalidSmartLoopOption,
    DiagnosticCode::InvalidSmartLoopRegion,
    DiagnosticCode::InvalidSmartLoopMagnet,
    DiagnosticCode::UnknownSmartLoopRegion,
    DiagnosticCode::SmartLoopMissingBpmQuirk,
    DiagnosticCode::SmartLoopSampleRateQuirk,
    DiagnosticCode::SmartLoopRegionRoleMismatch,
    DiagnosticCode::EmptyMusicFsmStates,
    DiagnosticCode::UnknownMusicStateReference,
    DiagnosticCode::MusicStateIdMismatch,
    DiagnosticCode::MusicFsmNonSmartLoop,
    DiagnosticCode::InvalidMusicFsmEdge,
    DiagnosticCode::MusicFsmHysteresisIgnoredQuirk,
    DiagnosticCode::MusicFsmEmptyConditionsQuirk,
    DiagnosticCode::MusicFsmGlobalEdgeSelfRetriggerQuirk,
    DiagnosticCode::MusicFsmMultiSmartLoopQuirk,
    DiagnosticCode::MusicActionNonSmartLoop,
    DiagnosticCode::MusicTransitionDeadBlendModeQuirk,
    DiagnosticCode::MusicTransitionOptionsDefaultInterruptableQuirk,
    DiagnosticCode::StartLoopTaggedCancelPendingQuirk,
    DiagnosticCode::PlayStingerQuantizedTimingQuirk,
    DiagnosticCode::DuckingTargetSidechainDisabled,
    DiagnosticCode::InvalidDuckingConfig,
    DiagnosticCode::DuckingMultiTargetIntensityQuirk,
    DiagnosticCode::GhostDuckingRisk,
    DiagnosticCode::SelfSoundTail,
    DiagnosticCode::InvalidSpatialConfig,
    DiagnosticCode::ShadowedHasPanner,
    DiagnosticCode::InvalidAssetStem,
    DiagnosticCode::MissingAssetSpec,
    DiagnosticCode::MismatchedAssetStem,
    DiagnosticCode::InvalidWavMetadata,
    DiagnosticCode::NoBanksDefined,
    DiagnosticCode::EmptyBank,
    DiagnosticCode::BankIdMismatch,
    DiagnosticCode::UnknownBankReference,
    DiagnosticCode::UnknownSoundReference,
    DiagnosticCode::UnknownSnapshotReference,
    DiagnosticCode::UnknownEventReference,
    DiagnosticCode::DuplicateSoundInBank,
    DiagnosticCode::SoundMissingFromBanks,
    DiagnosticCode::SoundInMultipleBanks,
    DiagnosticCode::MissingSnapshotBusGain,
    DiagnosticCode::InvalidSnapshotBusGain,
    DiagnosticCode::InvalidSnapshotBusFilter,
    DiagnosticCode::InvalidSnapshotSendGain,
    DiagnosticCode::InvalidEventActionOption,
    DiagnosticCode::SelfEventTrigger,
    DiagnosticCode::CyclicEventTrigger,
    DiagnosticCode::CancelPendingStopActiveVoicesQuirk,
    DiagnosticCode::UnsupportedMultiActionEventEdit,
    DiagnosticCode::InvalidRtpcParamConfig,
    DiagnosticCode::RtpcParamLimitExceeded,
    DiagnosticCode::UnknownRtpcParameter,
    DiagnosticCode::InvalidRtpcBinding,
    DiagnosticCode::UnsupportedRtpcTarget,
    DiagnosticCode::RtpcBusBaseGainBelowUnity,
    DiagnosticCode::RtpcMultiplicativeVeto,
    DiagnosticCode::BusRtpcNoopTargetQuirk,
    DiagnosticCode::BusRtpcSendLevelWithoutStaticSendQuirk,
    DiagnosticCode::ScattererUnusedRtpcQuirk,
    DiagnosticCode::SoundRtpcUnsupportedTargetQuirk,
    DiagnosticCode::SoundRtpcPanWithoutPannerQuirk,
    DiagnosticCode::InvalidExportSetting,
    DiagnosticCode::LargeAssetWarning,
    DiagnosticCode::RamQuotaBreach,
    DiagnosticCode::ConflictingAliasLooping,
    DiagnosticCode::AssetSourceMissing,
    DiagnosticCode::AssetSourceNotReadable,
    DiagnosticCode::InvalidRiffWaveHeader,
    DiagnosticCode::UnsupportedWavFormat,
    DiagnosticCode::MalformedOrTruncatedPcmData,
    DiagnosticCode::DuplicateDestinationStem,
    DiagnosticCode::SourceDestinationCollision,
    DiagnosticCode::ExportDirectoryCollision,
    DiagnosticCode::PcmSizeCalculationFailure,
    DiagnosticCode::WriteOrCopyFailure,
    DiagnosticCode::StaleExportArtifact,
];

/// Returns the canonical `snake_case` wire string for a `DiagnosticCode`.
#[cfg(test)]
pub(crate) const fn diagnostic_code_as_str(code: DiagnosticCode) -> &'static str {
    match code {
        DiagnosticCode::EmptyIdentifier => "empty_identifier",
        DiagnosticCode::NoBusesDefined => "no_buses_defined",
        DiagnosticCode::MissingBusGain => "missing_bus_gain",
        DiagnosticCode::InvalidBusGain => "invalid_bus_gain",
        DiagnosticCode::InvalidBusFilter => "invalid_bus_filter",
        DiagnosticCode::SelfBusSend => "self_bus_send",
        DiagnosticCode::UnknownBusReference => "unknown_bus_reference",
        DiagnosticCode::InvalidSendGain => "invalid_send_gain",
        DiagnosticCode::CyclicBusSend => "cyclic_bus_send",
        DiagnosticCode::DeferredFeatureUnsupported => "deferred_feature_unsupported",
        DiagnosticCode::InvalidSoundOption => "invalid_sound_option",
        DiagnosticCode::MissingCompositeConfig => "missing_composite_config",
        DiagnosticCode::EmptyContainerSources => "empty_container_sources",
        DiagnosticCode::InvalidContainerSourceWeight => "invalid_container_source_weight",
        DiagnosticCode::InvalidContainerRange => "invalid_container_range",
        DiagnosticCode::CyclicSoundReference => "cyclic_sound_reference",
        DiagnosticCode::EmptyLayeredLayers => "empty_layered_layers",
        DiagnosticCode::InvalidLayerOption => "invalid_layer_option",
        DiagnosticCode::LayeredNonManifestSource => "layered_non_manifest_source",
        DiagnosticCode::ContainerCrossBankChildren => "container_cross_bank_children",
        DiagnosticCode::ContainerRandomNoRepeatTwoSourcesQuirk => {
            "container_random_no_repeat_two_sources_quirk"
        }
        DiagnosticCode::ContainerUnusedRangeQuirk => "container_unused_range_quirk",
        DiagnosticCode::ContainerUnusedTailQuirk => "container_unused_tail_quirk",
        DiagnosticCode::LayeredUnusedVolumeQuirk => "layered_unused_volume_quirk",
        DiagnosticCode::EmptySwitchTargets => "empty_switch_targets",
        DiagnosticCode::InvalidSwitchHysteresis => "invalid_switch_hysteresis",
        DiagnosticCode::SwitchUnusedTailQuirk => "switch_unused_tail_quirk",
        DiagnosticCode::ScattererForbiddenBusId => "scatterer_forbidden_bus_id",
        DiagnosticCode::EmptyScattererSources => "empty_scatterer_sources",
        DiagnosticCode::InvalidScattererSpawnRate => "invalid_scatterer_spawn_rate",
        DiagnosticCode::InvalidScattererDistance => "invalid_scatterer_distance",
        DiagnosticCode::InvalidScattererMaxPolyphony => "invalid_scatterer_max_polyphony",
        DiagnosticCode::ScattererCrossBankChildren => "scatterer_cross_bank_children",
        DiagnosticCode::ScattererUnusedVariationQuirk => "scatterer_unused_variation_quirk",
        DiagnosticCode::ScattererUnusedDuckingQuirk => "scatterer_unused_ducking_quirk",
        DiagnosticCode::ScattererSyncNonSmartLoop => "scatterer_sync_non_smart_loop",
        DiagnosticCode::InvalidQuantize => "invalid_quantize",
        DiagnosticCode::EmptySmartLoopRegions => "empty_smart_loop_regions",
        DiagnosticCode::InvalidSmartLoopOption => "invalid_smart_loop_option",
        DiagnosticCode::InvalidSmartLoopRegion => "invalid_smart_loop_region",
        DiagnosticCode::InvalidSmartLoopMagnet => "invalid_smart_loop_magnet",
        DiagnosticCode::UnknownSmartLoopRegion => "unknown_smart_loop_region",
        DiagnosticCode::SmartLoopMissingBpmQuirk => "smart_loop_missing_bpm_quirk",
        DiagnosticCode::SmartLoopSampleRateQuirk => "smart_loop_sample_rate_quirk",
        DiagnosticCode::SmartLoopRegionRoleMismatch => "smart_loop_region_role_mismatch",
        DiagnosticCode::EmptyMusicFsmStates => "empty_music_fsm_states",
        DiagnosticCode::UnknownMusicStateReference => "unknown_music_state_reference",
        DiagnosticCode::MusicStateIdMismatch => "music_state_id_mismatch",
        DiagnosticCode::MusicFsmNonSmartLoop => "music_fsm_non_smart_loop",
        DiagnosticCode::InvalidMusicFsmEdge => "invalid_music_fsm_edge",
        DiagnosticCode::MusicFsmHysteresisIgnoredQuirk => "music_fsm_hysteresis_ignored_quirk",
        DiagnosticCode::MusicFsmEmptyConditionsQuirk => "music_fsm_empty_conditions_quirk",
        DiagnosticCode::MusicFsmGlobalEdgeSelfRetriggerQuirk => {
            "music_fsm_global_edge_self_retrigger_quirk"
        }
        DiagnosticCode::MusicFsmMultiSmartLoopQuirk => "music_fsm_multi_smart_loop_quirk",
        DiagnosticCode::MusicActionNonSmartLoop => "music_action_non_smart_loop",
        DiagnosticCode::MusicTransitionDeadBlendModeQuirk => {
            "music_transition_dead_blend_mode_quirk"
        }
        DiagnosticCode::MusicTransitionOptionsDefaultInterruptableQuirk => {
            "music_transition_options_default_interruptable_quirk"
        }
        DiagnosticCode::StartLoopTaggedCancelPendingQuirk => {
            "start_loop_tagged_cancel_pending_quirk"
        }
        DiagnosticCode::PlayStingerQuantizedTimingQuirk => "play_stinger_quantized_timing_quirk",
        DiagnosticCode::DuckingTargetSidechainDisabled => "ducking_target_sidechain_disabled",
        DiagnosticCode::InvalidDuckingConfig => "invalid_ducking_config",
        DiagnosticCode::DuckingMultiTargetIntensityQuirk => "ducking_multi_target_intensity_quirk",
        DiagnosticCode::GhostDuckingRisk => "ghost_ducking_risk",
        DiagnosticCode::SelfSoundTail => "self_sound_tail",
        DiagnosticCode::InvalidSpatialConfig => "invalid_spatial_config",
        DiagnosticCode::ShadowedHasPanner => "shadowed_has_panner",
        DiagnosticCode::InvalidAssetStem => "invalid_asset_stem",
        DiagnosticCode::MissingAssetSpec => "missing_asset_spec",
        DiagnosticCode::MismatchedAssetStem => "mismatched_asset_stem",
        DiagnosticCode::InvalidWavMetadata => "invalid_wav_metadata",
        DiagnosticCode::NoBanksDefined => "no_banks_defined",
        DiagnosticCode::EmptyBank => "empty_bank",
        DiagnosticCode::BankIdMismatch => "bank_id_mismatch",
        DiagnosticCode::UnknownBankReference => "unknown_bank_reference",
        DiagnosticCode::UnknownSoundReference => "unknown_sound_reference",
        DiagnosticCode::UnknownSnapshotReference => "unknown_snapshot_reference",
        DiagnosticCode::UnknownEventReference => "unknown_event_reference",
        DiagnosticCode::DuplicateSoundInBank => "duplicate_sound_in_bank",
        DiagnosticCode::SoundMissingFromBanks => "sound_missing_from_banks",
        DiagnosticCode::SoundInMultipleBanks => "sound_in_multiple_banks",
        DiagnosticCode::MissingSnapshotBusGain => "missing_snapshot_bus_gain",
        DiagnosticCode::InvalidSnapshotBusGain => "invalid_snapshot_bus_gain",
        DiagnosticCode::InvalidSnapshotBusFilter => "invalid_snapshot_bus_filter",
        DiagnosticCode::InvalidSnapshotSendGain => "invalid_snapshot_send_gain",
        DiagnosticCode::InvalidEventActionOption => "invalid_event_action_option",
        DiagnosticCode::SelfEventTrigger => "self_event_trigger",
        DiagnosticCode::CyclicEventTrigger => "cyclic_event_trigger",
        DiagnosticCode::CancelPendingStopActiveVoicesQuirk => {
            "cancel_pending_stop_active_voices_quirk"
        }
        DiagnosticCode::UnsupportedMultiActionEventEdit => "unsupported_multi_action_event_edit",
        DiagnosticCode::InvalidRtpcParamConfig => "invalid_rtpc_param_config",
        DiagnosticCode::RtpcParamLimitExceeded => "rtpc_param_limit_exceeded",
        DiagnosticCode::UnknownRtpcParameter => "unknown_rtpc_parameter",
        DiagnosticCode::InvalidRtpcBinding => "invalid_rtpc_binding",
        DiagnosticCode::UnsupportedRtpcTarget => "unsupported_rtpc_target",
        DiagnosticCode::RtpcBusBaseGainBelowUnity => "rtpc_bus_base_gain_below_unity",
        DiagnosticCode::RtpcMultiplicativeVeto => "rtpc_multiplicative_veto",
        DiagnosticCode::BusRtpcNoopTargetQuirk => "bus_rtpc_noop_target_quirk",
        DiagnosticCode::BusRtpcSendLevelWithoutStaticSendQuirk => {
            "bus_rtpc_send_level_without_static_send_quirk"
        }
        DiagnosticCode::ScattererUnusedRtpcQuirk => "scatterer_unused_rtpc_quirk",
        DiagnosticCode::SoundRtpcUnsupportedTargetQuirk => "sound_rtpc_unsupported_target_quirk",
        DiagnosticCode::SoundRtpcPanWithoutPannerQuirk => "sound_rtpc_pan_without_panner_quirk",
        DiagnosticCode::InvalidExportSetting => "invalid_export_setting",
        DiagnosticCode::LargeAssetWarning => "large_asset_warning",
        DiagnosticCode::RamQuotaBreach => "ram_quota_breach",
        DiagnosticCode::ConflictingAliasLooping => "conflicting_alias_looping",
        DiagnosticCode::AssetSourceMissing => "asset_source_missing",
        DiagnosticCode::AssetSourceNotReadable => "asset_source_not_readable",
        DiagnosticCode::InvalidRiffWaveHeader => "invalid_riff_wave_header",
        DiagnosticCode::UnsupportedWavFormat => "unsupported_wav_format",
        DiagnosticCode::MalformedOrTruncatedPcmData => "malformed_or_truncated_pcm_data",
        DiagnosticCode::DuplicateDestinationStem => "duplicate_destination_stem",
        DiagnosticCode::SourceDestinationCollision => "source_destination_collision",
        DiagnosticCode::ExportDirectoryCollision => "export_directory_collision",
        DiagnosticCode::PcmSizeCalculationFailure => "pcm_size_calculation_failure",
        DiagnosticCode::WriteOrCopyFailure => "write_or_copy_failure",
        DiagnosticCode::StaleExportArtifact => "stale_export_artifact",
    }
}

/// Parses a `snake_case` diagnostic code token into the typed `DiagnosticCode` enum.
pub(crate) fn parse_diagnostic_code(raw: &str) -> Option<DiagnosticCode> {
    let normalized = raw.trim().to_ascii_lowercase();
    match normalized.as_str() {
        "empty_identifier" => Some(DiagnosticCode::EmptyIdentifier),
        "no_buses_defined" => Some(DiagnosticCode::NoBusesDefined),
        "missing_bus_gain" => Some(DiagnosticCode::MissingBusGain),
        "invalid_bus_gain" => Some(DiagnosticCode::InvalidBusGain),
        "invalid_bus_filter" => Some(DiagnosticCode::InvalidBusFilter),
        "self_bus_send" => Some(DiagnosticCode::SelfBusSend),
        "unknown_bus_reference" => Some(DiagnosticCode::UnknownBusReference),
        "invalid_send_gain" => Some(DiagnosticCode::InvalidSendGain),
        "cyclic_bus_send" => Some(DiagnosticCode::CyclicBusSend),
        "deferred_feature_unsupported" => Some(DiagnosticCode::DeferredFeatureUnsupported),
        "invalid_sound_option" => Some(DiagnosticCode::InvalidSoundOption),
        "missing_composite_config" => Some(DiagnosticCode::MissingCompositeConfig),
        "empty_container_sources" => Some(DiagnosticCode::EmptyContainerSources),
        "invalid_container_source_weight" => Some(DiagnosticCode::InvalidContainerSourceWeight),
        "invalid_container_range" => Some(DiagnosticCode::InvalidContainerRange),
        "cyclic_sound_reference" => Some(DiagnosticCode::CyclicSoundReference),
        "empty_layered_layers" => Some(DiagnosticCode::EmptyLayeredLayers),
        "invalid_layer_option" => Some(DiagnosticCode::InvalidLayerOption),
        "layered_non_manifest_source" => Some(DiagnosticCode::LayeredNonManifestSource),
        "container_cross_bank_children" => Some(DiagnosticCode::ContainerCrossBankChildren),
        "container_random_no_repeat_two_sources_quirk" => {
            Some(DiagnosticCode::ContainerRandomNoRepeatTwoSourcesQuirk)
        }
        "container_unused_range_quirk" => Some(DiagnosticCode::ContainerUnusedRangeQuirk),
        "container_unused_tail_quirk" => Some(DiagnosticCode::ContainerUnusedTailQuirk),
        "layered_unused_volume_quirk" => Some(DiagnosticCode::LayeredUnusedVolumeQuirk),
        "empty_switch_targets" => Some(DiagnosticCode::EmptySwitchTargets),
        "invalid_switch_hysteresis" => Some(DiagnosticCode::InvalidSwitchHysteresis),
        "switch_unused_tail_quirk" => Some(DiagnosticCode::SwitchUnusedTailQuirk),
        "scatterer_forbidden_bus_id" => Some(DiagnosticCode::ScattererForbiddenBusId),
        "empty_scatterer_sources" => Some(DiagnosticCode::EmptyScattererSources),
        "invalid_scatterer_spawn_rate" => Some(DiagnosticCode::InvalidScattererSpawnRate),
        "invalid_scatterer_distance" => Some(DiagnosticCode::InvalidScattererDistance),
        "invalid_scatterer_max_polyphony" => Some(DiagnosticCode::InvalidScattererMaxPolyphony),
        "scatterer_cross_bank_children" => Some(DiagnosticCode::ScattererCrossBankChildren),
        "scatterer_unused_variation_quirk" => Some(DiagnosticCode::ScattererUnusedVariationQuirk),
        "scatterer_unused_ducking_quirk" => Some(DiagnosticCode::ScattererUnusedDuckingQuirk),
        "scatterer_sync_non_smart_loop" => Some(DiagnosticCode::ScattererSyncNonSmartLoop),
        "invalid_quantize" => Some(DiagnosticCode::InvalidQuantize),
        "empty_smart_loop_regions" => Some(DiagnosticCode::EmptySmartLoopRegions),
        "invalid_smart_loop_option" => Some(DiagnosticCode::InvalidSmartLoopOption),
        "invalid_smart_loop_region" => Some(DiagnosticCode::InvalidSmartLoopRegion),
        "invalid_smart_loop_magnet" => Some(DiagnosticCode::InvalidSmartLoopMagnet),
        "unknown_smart_loop_region" => Some(DiagnosticCode::UnknownSmartLoopRegion),
        "smart_loop_missing_bpm_quirk" => Some(DiagnosticCode::SmartLoopMissingBpmQuirk),
        "smart_loop_sample_rate_quirk" => Some(DiagnosticCode::SmartLoopSampleRateQuirk),
        "smart_loop_region_role_mismatch" => Some(DiagnosticCode::SmartLoopRegionRoleMismatch),
        "empty_music_fsm_states" => Some(DiagnosticCode::EmptyMusicFsmStates),
        "unknown_music_state_reference" => Some(DiagnosticCode::UnknownMusicStateReference),
        "music_state_id_mismatch" => Some(DiagnosticCode::MusicStateIdMismatch),
        "music_fsm_non_smart_loop" => Some(DiagnosticCode::MusicFsmNonSmartLoop),
        "invalid_music_fsm_edge" => Some(DiagnosticCode::InvalidMusicFsmEdge),
        "music_fsm_hysteresis_ignored_quirk" => {
            Some(DiagnosticCode::MusicFsmHysteresisIgnoredQuirk)
        }
        "music_fsm_empty_conditions_quirk" => Some(DiagnosticCode::MusicFsmEmptyConditionsQuirk),
        "music_fsm_global_edge_self_retrigger_quirk" => {
            Some(DiagnosticCode::MusicFsmGlobalEdgeSelfRetriggerQuirk)
        }
        "music_fsm_multi_smart_loop_quirk" => Some(DiagnosticCode::MusicFsmMultiSmartLoopQuirk),
        "music_action_non_smart_loop" => Some(DiagnosticCode::MusicActionNonSmartLoop),
        "music_transition_dead_blend_mode_quirk" => {
            Some(DiagnosticCode::MusicTransitionDeadBlendModeQuirk)
        }
        "music_transition_options_default_interruptable_quirk" => {
            Some(DiagnosticCode::MusicTransitionOptionsDefaultInterruptableQuirk)
        }
        "start_loop_tagged_cancel_pending_quirk" => {
            Some(DiagnosticCode::StartLoopTaggedCancelPendingQuirk)
        }
        "play_stinger_quantized_timing_quirk" => {
            Some(DiagnosticCode::PlayStingerQuantizedTimingQuirk)
        }
        "ducking_target_sidechain_disabled" => Some(DiagnosticCode::DuckingTargetSidechainDisabled),
        "invalid_ducking_config" => Some(DiagnosticCode::InvalidDuckingConfig),
        "ducking_multi_target_intensity_quirk" => {
            Some(DiagnosticCode::DuckingMultiTargetIntensityQuirk)
        }
        "ghost_ducking_risk" => Some(DiagnosticCode::GhostDuckingRisk),
        "self_sound_tail" => Some(DiagnosticCode::SelfSoundTail),
        "invalid_spatial_config" => Some(DiagnosticCode::InvalidSpatialConfig),
        "shadowed_has_panner" => Some(DiagnosticCode::ShadowedHasPanner),
        "invalid_asset_stem" => Some(DiagnosticCode::InvalidAssetStem),
        "missing_asset_spec" => Some(DiagnosticCode::MissingAssetSpec),
        "mismatched_asset_stem" => Some(DiagnosticCode::MismatchedAssetStem),
        "invalid_wav_metadata" => Some(DiagnosticCode::InvalidWavMetadata),
        "no_banks_defined" => Some(DiagnosticCode::NoBanksDefined),
        "empty_bank" => Some(DiagnosticCode::EmptyBank),
        "bank_id_mismatch" => Some(DiagnosticCode::BankIdMismatch),
        "unknown_bank_reference" => Some(DiagnosticCode::UnknownBankReference),
        "unknown_sound_reference" => Some(DiagnosticCode::UnknownSoundReference),
        "unknown_snapshot_reference" => Some(DiagnosticCode::UnknownSnapshotReference),
        "unknown_event_reference" => Some(DiagnosticCode::UnknownEventReference),
        "duplicate_sound_in_bank" => Some(DiagnosticCode::DuplicateSoundInBank),
        "sound_missing_from_banks" => Some(DiagnosticCode::SoundMissingFromBanks),
        "sound_in_multiple_banks" => Some(DiagnosticCode::SoundInMultipleBanks),
        "missing_snapshot_bus_gain" => Some(DiagnosticCode::MissingSnapshotBusGain),
        "invalid_snapshot_bus_gain" => Some(DiagnosticCode::InvalidSnapshotBusGain),
        "invalid_snapshot_bus_filter" => Some(DiagnosticCode::InvalidSnapshotBusFilter),
        "invalid_snapshot_send_gain" => Some(DiagnosticCode::InvalidSnapshotSendGain),
        "invalid_event_action_option" => Some(DiagnosticCode::InvalidEventActionOption),
        "self_event_trigger" => Some(DiagnosticCode::SelfEventTrigger),
        "cyclic_event_trigger" => Some(DiagnosticCode::CyclicEventTrigger),
        "cancel_pending_stop_active_voices_quirk" => {
            Some(DiagnosticCode::CancelPendingStopActiveVoicesQuirk)
        }
        "unsupported_multi_action_event_edit" => {
            Some(DiagnosticCode::UnsupportedMultiActionEventEdit)
        }
        "invalid_rtpc_param_config" => Some(DiagnosticCode::InvalidRtpcParamConfig),
        "rtpc_param_limit_exceeded" => Some(DiagnosticCode::RtpcParamLimitExceeded),
        "unknown_rtpc_parameter" => Some(DiagnosticCode::UnknownRtpcParameter),
        "invalid_rtpc_binding" => Some(DiagnosticCode::InvalidRtpcBinding),
        "unsupported_rtpc_target" => Some(DiagnosticCode::UnsupportedRtpcTarget),
        "rtpc_bus_base_gain_below_unity" => Some(DiagnosticCode::RtpcBusBaseGainBelowUnity),
        "rtpc_multiplicative_veto" => Some(DiagnosticCode::RtpcMultiplicativeVeto),
        "bus_rtpc_noop_target_quirk" => Some(DiagnosticCode::BusRtpcNoopTargetQuirk),
        "bus_rtpc_send_level_without_static_send_quirk" => {
            Some(DiagnosticCode::BusRtpcSendLevelWithoutStaticSendQuirk)
        }
        "scatterer_unused_rtpc_quirk" => Some(DiagnosticCode::ScattererUnusedRtpcQuirk),
        "sound_rtpc_unsupported_target_quirk" => {
            Some(DiagnosticCode::SoundRtpcUnsupportedTargetQuirk)
        }
        "sound_rtpc_pan_without_panner_quirk" => {
            Some(DiagnosticCode::SoundRtpcPanWithoutPannerQuirk)
        }
        "invalid_export_setting" => Some(DiagnosticCode::InvalidExportSetting),
        "large_asset_warning" => Some(DiagnosticCode::LargeAssetWarning),
        "ram_quota_breach" => Some(DiagnosticCode::RamQuotaBreach),
        "conflicting_alias_looping" => Some(DiagnosticCode::ConflictingAliasLooping),
        "asset_source_missing" => Some(DiagnosticCode::AssetSourceMissing),
        "asset_source_not_readable" => Some(DiagnosticCode::AssetSourceNotReadable),
        "invalid_riff_wave_header" => Some(DiagnosticCode::InvalidRiffWaveHeader),
        "unsupported_wav_format" => Some(DiagnosticCode::UnsupportedWavFormat),
        "malformed_or_truncated_pcm_data" => Some(DiagnosticCode::MalformedOrTruncatedPcmData),
        "duplicate_destination_stem" => Some(DiagnosticCode::DuplicateDestinationStem),
        "source_destination_collision" => Some(DiagnosticCode::SourceDestinationCollision),
        "export_directory_collision" => Some(DiagnosticCode::ExportDirectoryCollision),
        "pcm_size_calculation_failure" => Some(DiagnosticCode::PcmSizeCalculationFailure),
        "write_or_copy_failure" => Some(DiagnosticCode::WriteOrCopyFailure),
        "stale_export_artifact" => Some(DiagnosticCode::StaleExportArtifact),
        _ => None,
    }
}

/// Parses an entity type wire string into `EntityType`.
pub(crate) fn parse_entity_type(raw: &str) -> Option<EntityType> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "project" => Some(EntityType::Project),
        "bus" => Some(EntityType::Bus),
        "sound" => Some(EntityType::Sound),
        "bank" => Some(EntityType::Bank),
        "snapshot" => Some(EntityType::Snapshot),
        "event" => Some(EntityType::Event),
        "asset" | "wav_asset" => Some(EntityType::Asset),
        "alias" => Some(EntityType::Alias),
        "rtpc_param" => Some(EntityType::RtpcParam),
        "music_state" => Some(EntityType::MusicState),
        _ => None,
    }
}

fn snake_to_pascal_case(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for part in raw.split(['_', '-', ' ']) {
        let mut chars = part.chars();
        if let Some(first) = chars.next() {
            out.extend(first.to_uppercase());
            out.push_str(&chars.as_str().to_ascii_lowercase());
        }
    }
    if out.is_empty() {
        "Diagnostic".to_string()
    } else {
        out
    }
}

/// Formats the concise JetBrains-style callout pill label (e.g. `"CHECK · GhostDuckingRisk"`).
pub(crate) fn format_spotlight_badge_text(
    severity: DiagnosticSpotlightSeverity,
    parsed_code: Option<DiagnosticCode>,
    raw_code: &str,
) -> String {
    let code_label = parsed_code.map_or_else(
        || snake_to_pascal_case(raw_code),
        |code| format!("{code:?}"),
    );
    format!("{} · {code_label}", severity.badge_prefix())
}

fn is_event_music_field(field_path: &str) -> bool {
    field_path.contains(".startRegion")
        || field_path.contains(".targetRegion")
        || field_path.contains(".transitionRegionName")
        || field_path.contains(".options.crossfadeDuration")
        || field_path.contains(".options.quantizeInterval")
        || field_path.contains(".options.tailDuration")
        || field_path.contains(".options.blendMode")
        || field_path.contains(".options.interruptable")
        || field_path.contains(".options.offsetMode")
        || field_path.contains(".options.quantize")
        || field_path.contains(".quantize")
        || field_path.contains(".referenceTrackId")
}

fn sound_section_from_field_path(
    field_path: &str,
    default_section: DiagnosticSpotlightSection,
) -> DiagnosticSpotlightSection {
    if field_path.contains(".rtpc") {
        DiagnosticSpotlightSection::SoundRtpc
    } else if field_path.contains(".smart_loop.magnets") {
        DiagnosticSpotlightSection::SoundSmartLoopMagnets
    } else if field_path.contains(".smart_loop.regions")
        || field_path.contains(".smart_loop.transition_regions")
    {
        DiagnosticSpotlightSection::SoundSmartLoopRegions
    } else if field_path.contains(".smart_loop") {
        DiagnosticSpotlightSection::SoundSmartLoopTiming
    } else if field_path.contains(".scatterer.sync") {
        DiagnosticSpotlightSection::SoundScattererSync
    } else if field_path.contains(".scatterer") {
        DiagnosticSpotlightSection::SoundScatterer
    } else if field_path.contains(".container") {
        DiagnosticSpotlightSection::SoundContainer
    } else if field_path.contains(".layered") {
        DiagnosticSpotlightSection::SoundLayered
    } else if field_path.contains(".switch") {
        DiagnosticSpotlightSection::SoundSwitch
    } else if field_path.contains(".ducking") {
        DiagnosticSpotlightSection::SoundDucking
    } else if field_path.contains(".spatial") || field_path.contains(".hasPanner") {
        DiagnosticSpotlightSection::SoundSpatial
    } else if field_path.contains(".tail") {
        DiagnosticSpotlightSection::SoundTail
    } else {
        default_section
    }
}

/// Exhaustively resolves EVERY `DiagnosticCode` variant to its exact editable spotlight section.
///
/// Contains zero wildcard `_ =>` arm on `code` so adding a new `DiagnosticCode` in `studio-core`
/// causes a compile error here until routed explicitly.
pub(crate) fn resolve_diagnostic_spotlight_section(
    code: DiagnosticCode,
    entity_type: EntityType,
    field_path: &str,
) -> DiagnosticSpotlightSection {
    let fp = field_path.trim();
    let is_global_edge = fp.contains("globalEdges");
    let is_state_edge = fp.contains(".edges[");

    match code {
        DiagnosticCode::EmptyIdentifier => match entity_type {
            EntityType::Bus => {
                if fp.contains(".sends.") {
                    DiagnosticSpotlightSection::BusRouting
                } else {
                    DiagnosticSpotlightSection::BusIdentity
                }
            }
            EntityType::Sound => {
                sound_section_from_field_path(fp, DiagnosticSpotlightSection::SoundIdentity)
            }
            EntityType::Bank => DiagnosticSpotlightSection::BankIdentity,
            EntityType::Snapshot => {
                if fp.contains(".sends.") {
                    DiagnosticSpotlightSection::SnapshotBusSends
                } else if fp.contains(".buses.") {
                    DiagnosticSpotlightSection::SnapshotBusGain
                } else {
                    DiagnosticSpotlightSection::SnapshotIdentity
                }
            }
            EntityType::Event => {
                if fp.contains(".condition.") {
                    DiagnosticSpotlightSection::EventActionCondition
                } else if fp.contains(".actions[") && is_event_music_field(fp) {
                    DiagnosticSpotlightSection::EventActionMusicOptions
                } else if fp.contains(".actions[") {
                    DiagnosticSpotlightSection::EventActionTarget
                } else {
                    DiagnosticSpotlightSection::EventIdentity
                }
            }
            EntityType::Asset | EntityType::Alias => DiagnosticSpotlightSection::AssetSource,
            EntityType::RtpcParam => DiagnosticSpotlightSection::RtpcParamIdentity,
            EntityType::MusicState => {
                if is_global_edge {
                    DiagnosticSpotlightSection::MusicFsmGlobalEdges
                } else if is_state_edge {
                    DiagnosticSpotlightSection::MusicFsmStateEdges
                } else if fp == "music_fsm.initialState" || fp == "music_fsm.states" {
                    DiagnosticSpotlightSection::MusicFsmGlobal
                } else {
                    DiagnosticSpotlightSection::MusicFsmState
                }
            }
            EntityType::Project => {
                if fp.starts_with("music_fsm") {
                    DiagnosticSpotlightSection::MusicFsmGlobal
                } else if fp.starts_with("sequencer") {
                    DiagnosticSpotlightSection::ProjectSequencer
                } else {
                    DiagnosticSpotlightSection::ProjectMetadata
                }
            }
        },
        DiagnosticCode::NoBusesDefined => DiagnosticSpotlightSection::BusIdentity,
        DiagnosticCode::MissingBusGain
        | DiagnosticCode::InvalidBusGain
        | DiagnosticCode::InvalidSendGain => DiagnosticSpotlightSection::BusRouting,
        DiagnosticCode::InvalidBusFilter => DiagnosticSpotlightSection::BusFilter,
        DiagnosticCode::SelfBusSend | DiagnosticCode::CyclicBusSend => {
            if entity_type == EntityType::Snapshot {
                DiagnosticSpotlightSection::SnapshotBusSends
            } else {
                DiagnosticSpotlightSection::BusRouting
            }
        }
        DiagnosticCode::UnknownBusReference => match entity_type {
            EntityType::Bus => DiagnosticSpotlightSection::BusRouting,
            EntityType::Snapshot => {
                if fp.contains(".sends.") {
                    DiagnosticSpotlightSection::SnapshotBusSends
                } else {
                    DiagnosticSpotlightSection::SnapshotBusGain
                }
            }
            EntityType::Sound => {
                if fp.contains(".ducking") {
                    DiagnosticSpotlightSection::SoundDucking
                } else {
                    DiagnosticSpotlightSection::SoundIdentity
                }
            }
            _ => DiagnosticSpotlightSection::BusRouting,
        },
        DiagnosticCode::DeferredFeatureUnsupported => match entity_type {
            EntityType::Event => DiagnosticSpotlightSection::EventIdentity,
            EntityType::Sound => DiagnosticSpotlightSection::SoundIdentity,
            _ => DiagnosticSpotlightSection::ProjectExport,
        },
        DiagnosticCode::InvalidSoundOption => {
            sound_section_from_field_path(fp, DiagnosticSpotlightSection::SoundLeafSource)
        }
        DiagnosticCode::MissingCompositeConfig => {
            sound_section_from_field_path(fp, DiagnosticSpotlightSection::SoundIdentity)
        }
        DiagnosticCode::EmptyContainerSources
        | DiagnosticCode::InvalidContainerRange
        | DiagnosticCode::ContainerCrossBankChildren
        | DiagnosticCode::ContainerRandomNoRepeatTwoSourcesQuirk
        | DiagnosticCode::ContainerUnusedRangeQuirk => DiagnosticSpotlightSection::SoundContainer,
        DiagnosticCode::InvalidContainerSourceWeight => {
            if fp.contains(".scatterer.") {
                DiagnosticSpotlightSection::SoundScatterer
            } else {
                DiagnosticSpotlightSection::SoundContainer
            }
        }
        DiagnosticCode::CyclicSoundReference => {
            sound_section_from_field_path(fp, DiagnosticSpotlightSection::SoundContainer)
        }
        DiagnosticCode::EmptyLayeredLayers
        | DiagnosticCode::InvalidLayerOption
        | DiagnosticCode::LayeredNonManifestSource
        | DiagnosticCode::LayeredUnusedVolumeQuirk => DiagnosticSpotlightSection::SoundLayered,
        DiagnosticCode::ContainerUnusedTailQuirk
        | DiagnosticCode::SwitchUnusedTailQuirk
        | DiagnosticCode::SelfSoundTail => DiagnosticSpotlightSection::SoundTail,
        DiagnosticCode::EmptySwitchTargets | DiagnosticCode::InvalidSwitchHysteresis => {
            DiagnosticSpotlightSection::SoundSwitch
        }
        DiagnosticCode::ScattererForbiddenBusId
        | DiagnosticCode::EmptyScattererSources
        | DiagnosticCode::InvalidScattererSpawnRate
        | DiagnosticCode::InvalidScattererDistance
        | DiagnosticCode::InvalidScattererMaxPolyphony
        | DiagnosticCode::ScattererCrossBankChildren
        | DiagnosticCode::ScattererUnusedVariationQuirk => {
            DiagnosticSpotlightSection::SoundScatterer
        }
        DiagnosticCode::ScattererUnusedDuckingQuirk
        | DiagnosticCode::DuckingTargetSidechainDisabled
        | DiagnosticCode::InvalidDuckingConfig
        | DiagnosticCode::DuckingMultiTargetIntensityQuirk
        | DiagnosticCode::GhostDuckingRisk => DiagnosticSpotlightSection::SoundDucking,
        DiagnosticCode::ScattererSyncNonSmartLoop => DiagnosticSpotlightSection::SoundScattererSync,
        DiagnosticCode::InvalidQuantize => match entity_type {
            EntityType::Sound => {
                if fp.contains(".scatterer.sync") {
                    DiagnosticSpotlightSection::SoundScattererSync
                } else {
                    DiagnosticSpotlightSection::SoundSmartLoopMagnets
                }
            }
            EntityType::Event => DiagnosticSpotlightSection::EventActionMusicOptions,
            EntityType::MusicState => {
                if is_global_edge {
                    DiagnosticSpotlightSection::MusicFsmGlobalEdges
                } else {
                    DiagnosticSpotlightSection::MusicFsmStateEdges
                }
            }
            _ => DiagnosticSpotlightSection::ProjectSequencer,
        },
        DiagnosticCode::EmptySmartLoopRegions | DiagnosticCode::InvalidSmartLoopRegion => {
            DiagnosticSpotlightSection::SoundSmartLoopRegions
        }
        DiagnosticCode::InvalidSmartLoopOption | DiagnosticCode::SmartLoopMissingBpmQuirk => {
            DiagnosticSpotlightSection::SoundSmartLoopTiming
        }
        DiagnosticCode::InvalidSmartLoopMagnet => DiagnosticSpotlightSection::SoundSmartLoopMagnets,
        DiagnosticCode::SmartLoopSampleRateQuirk => DiagnosticSpotlightSection::SoundLeafSource,
        DiagnosticCode::UnknownSmartLoopRegion | DiagnosticCode::SmartLoopRegionRoleMismatch => {
            match entity_type {
                EntityType::Event => DiagnosticSpotlightSection::EventActionMusicOptions,
                EntityType::MusicState => {
                    if is_global_edge {
                        DiagnosticSpotlightSection::MusicFsmGlobalEdges
                    } else if is_state_edge {
                        DiagnosticSpotlightSection::MusicFsmStateEdges
                    } else {
                        DiagnosticSpotlightSection::MusicFsmState
                    }
                }
                EntityType::Sound => {
                    if fp.contains(".magnets[") {
                        DiagnosticSpotlightSection::SoundSmartLoopMagnets
                    } else {
                        DiagnosticSpotlightSection::SoundSmartLoopRegions
                    }
                }
                _ => DiagnosticSpotlightSection::SoundSmartLoopRegions,
            }
        }
        DiagnosticCode::EmptyMusicFsmStates | DiagnosticCode::MusicFsmMultiSmartLoopQuirk => {
            DiagnosticSpotlightSection::MusicFsmGlobal
        }
        DiagnosticCode::UnknownMusicStateReference => {
            if is_global_edge {
                DiagnosticSpotlightSection::MusicFsmGlobalEdges
            } else if is_state_edge {
                DiagnosticSpotlightSection::MusicFsmStateEdges
            } else {
                DiagnosticSpotlightSection::MusicFsmGlobal
            }
        }
        DiagnosticCode::MusicStateIdMismatch | DiagnosticCode::MusicFsmNonSmartLoop => {
            DiagnosticSpotlightSection::MusicFsmState
        }
        DiagnosticCode::InvalidMusicFsmEdge
        | DiagnosticCode::MusicFsmHysteresisIgnoredQuirk
        | DiagnosticCode::MusicFsmEmptyConditionsQuirk => {
            if is_global_edge {
                DiagnosticSpotlightSection::MusicFsmGlobalEdges
            } else {
                DiagnosticSpotlightSection::MusicFsmStateEdges
            }
        }
        DiagnosticCode::MusicFsmGlobalEdgeSelfRetriggerQuirk => {
            DiagnosticSpotlightSection::MusicFsmGlobalEdges
        }
        DiagnosticCode::MusicActionNonSmartLoop => {
            if fp.contains(".referenceTrackId") {
                DiagnosticSpotlightSection::EventActionMusicOptions
            } else {
                DiagnosticSpotlightSection::EventActionTarget
            }
        }
        DiagnosticCode::MusicTransitionDeadBlendModeQuirk
        | DiagnosticCode::MusicTransitionOptionsDefaultInterruptableQuirk
        | DiagnosticCode::PlayStingerQuantizedTimingQuirk => {
            DiagnosticSpotlightSection::EventActionMusicOptions
        }
        DiagnosticCode::StartLoopTaggedCancelPendingQuirk => {
            DiagnosticSpotlightSection::EventActionTiming
        }
        DiagnosticCode::InvalidSpatialConfig | DiagnosticCode::ShadowedHasPanner => {
            DiagnosticSpotlightSection::SoundSpatial
        }
        DiagnosticCode::InvalidAssetStem
        | DiagnosticCode::MissingAssetSpec
        | DiagnosticCode::MismatchedAssetStem
        | DiagnosticCode::DuplicateDestinationStem
        | DiagnosticCode::LargeAssetWarning => {
            if entity_type == EntityType::Sound {
                DiagnosticSpotlightSection::SoundLeafSource
            } else {
                DiagnosticSpotlightSection::AssetSource
            }
        }
        DiagnosticCode::InvalidWavMetadata
        | DiagnosticCode::ConflictingAliasLooping
        | DiagnosticCode::AssetSourceMissing
        | DiagnosticCode::AssetSourceNotReadable
        | DiagnosticCode::InvalidRiffWaveHeader
        | DiagnosticCode::UnsupportedWavFormat
        | DiagnosticCode::MalformedOrTruncatedPcmData => DiagnosticSpotlightSection::AssetSource,
        DiagnosticCode::NoBanksDefined | DiagnosticCode::BankIdMismatch => {
            DiagnosticSpotlightSection::BankIdentity
        }
        DiagnosticCode::EmptyBank | DiagnosticCode::DuplicateSoundInBank => {
            DiagnosticSpotlightSection::BankSounds
        }
        DiagnosticCode::UnknownBankReference => {
            if entity_type == EntityType::Event {
                DiagnosticSpotlightSection::EventActionTarget
            } else {
                DiagnosticSpotlightSection::BankIdentity
            }
        }
        DiagnosticCode::UnknownSoundReference => match entity_type {
            EntityType::Bank => DiagnosticSpotlightSection::BankSounds,
            EntityType::Event => {
                if fp.contains(".referenceTrackId") {
                    DiagnosticSpotlightSection::EventActionMusicOptions
                } else {
                    DiagnosticSpotlightSection::EventActionTarget
                }
            }
            EntityType::MusicState => {
                if is_global_edge {
                    DiagnosticSpotlightSection::MusicFsmGlobalEdges
                } else if is_state_edge {
                    DiagnosticSpotlightSection::MusicFsmStateEdges
                } else {
                    DiagnosticSpotlightSection::MusicFsmState
                }
            }
            EntityType::Sound => {
                sound_section_from_field_path(fp, DiagnosticSpotlightSection::SoundIdentity)
            }
            _ => DiagnosticSpotlightSection::SoundIdentity,
        },
        DiagnosticCode::UnknownSnapshotReference => {
            if entity_type == EntityType::MusicState {
                DiagnosticSpotlightSection::MusicFsmState
            } else {
                DiagnosticSpotlightSection::EventActionTarget
            }
        }
        DiagnosticCode::UnknownEventReference
        | DiagnosticCode::SelfEventTrigger
        | DiagnosticCode::CyclicEventTrigger
        | DiagnosticCode::CancelPendingStopActiveVoicesQuirk => {
            DiagnosticSpotlightSection::EventActionTarget
        }
        DiagnosticCode::SoundMissingFromBanks | DiagnosticCode::SoundInMultipleBanks => {
            if entity_type == EntityType::Bank {
                DiagnosticSpotlightSection::BankSounds
            } else {
                DiagnosticSpotlightSection::SoundLeafSource
            }
        }
        DiagnosticCode::MissingSnapshotBusGain
        | DiagnosticCode::InvalidSnapshotBusGain
        | DiagnosticCode::RtpcMultiplicativeVeto => DiagnosticSpotlightSection::SnapshotBusGain,
        DiagnosticCode::InvalidSnapshotBusFilter => DiagnosticSpotlightSection::SnapshotBusFilter,
        DiagnosticCode::InvalidSnapshotSendGain => DiagnosticSpotlightSection::SnapshotBusSends,
        DiagnosticCode::InvalidEventActionOption => {
            if fp.contains(".condition.") {
                DiagnosticSpotlightSection::EventActionCondition
            } else if fp.contains(".delay") || fp.contains(".probability") || fp.contains(".tags") {
                DiagnosticSpotlightSection::EventActionTiming
            } else if is_event_music_field(fp) {
                DiagnosticSpotlightSection::EventActionMusicOptions
            } else {
                DiagnosticSpotlightSection::EventActionTarget
            }
        }
        DiagnosticCode::UnsupportedMultiActionEventEdit => {
            DiagnosticSpotlightSection::EventIdentity
        }
        DiagnosticCode::InvalidRtpcParamConfig => DiagnosticSpotlightSection::RtpcParamEnvelope,
        DiagnosticCode::RtpcParamLimitExceeded => DiagnosticSpotlightSection::RtpcParamIdentity,
        DiagnosticCode::UnknownRtpcParameter => match entity_type {
            EntityType::Event => {
                if fp.contains(".condition.") {
                    DiagnosticSpotlightSection::EventActionCondition
                } else {
                    DiagnosticSpotlightSection::EventActionTarget
                }
            }
            EntityType::MusicState => {
                if is_global_edge {
                    DiagnosticSpotlightSection::MusicFsmGlobalEdges
                } else {
                    DiagnosticSpotlightSection::MusicFsmStateEdges
                }
            }
            EntityType::Sound => {
                if fp.contains(".switch.") {
                    DiagnosticSpotlightSection::SoundSwitch
                } else if fp.contains(".smart_loop.magnets") {
                    DiagnosticSpotlightSection::SoundSmartLoopMagnets
                } else {
                    DiagnosticSpotlightSection::SoundRtpc
                }
            }
            EntityType::Bus => DiagnosticSpotlightSection::BusRtpc,
            EntityType::Snapshot => DiagnosticSpotlightSection::SnapshotBusRtpc,
            _ => DiagnosticSpotlightSection::RtpcParamIdentity,
        },
        DiagnosticCode::InvalidRtpcBinding | DiagnosticCode::UnsupportedRtpcTarget => {
            match entity_type {
                EntityType::Bus => DiagnosticSpotlightSection::BusRtpc,
                EntityType::Snapshot => DiagnosticSpotlightSection::SnapshotBusRtpc,
                EntityType::Sound => DiagnosticSpotlightSection::SoundRtpc,
                _ => DiagnosticSpotlightSection::RtpcParamEnvelope,
            }
        }
        DiagnosticCode::RtpcBusBaseGainBelowUnity => DiagnosticSpotlightSection::BusRtpc,
        DiagnosticCode::BusRtpcNoopTargetQuirk
        | DiagnosticCode::BusRtpcSendLevelWithoutStaticSendQuirk => {
            if entity_type == EntityType::Snapshot {
                DiagnosticSpotlightSection::SnapshotBusRtpc
            } else {
                DiagnosticSpotlightSection::BusRtpc
            }
        }
        DiagnosticCode::ScattererUnusedRtpcQuirk
        | DiagnosticCode::SoundRtpcUnsupportedTargetQuirk
        | DiagnosticCode::SoundRtpcPanWithoutPannerQuirk => DiagnosticSpotlightSection::SoundRtpc,
        DiagnosticCode::InvalidExportSetting => {
            if fp.starts_with("sequencer") {
                DiagnosticSpotlightSection::ProjectSequencer
            } else {
                DiagnosticSpotlightSection::ProjectExport
            }
        }
        DiagnosticCode::RamQuotaBreach => {
            if entity_type == EntityType::Bank {
                DiagnosticSpotlightSection::BankRamQuota
            } else {
                DiagnosticSpotlightSection::ProjectExport
            }
        }
        DiagnosticCode::SourceDestinationCollision
        | DiagnosticCode::ExportDirectoryCollision
        | DiagnosticCode::PcmSizeCalculationFailure
        | DiagnosticCode::StaleExportArtifact => {
            if entity_type == EntityType::Asset {
                DiagnosticSpotlightSection::AssetSource
            } else {
                DiagnosticSpotlightSection::ProjectExport
            }
        }
        DiagnosticCode::WriteOrCopyFailure => DiagnosticSpotlightSection::ProjectExport,
    }
}

fn resolve_fallback_spotlight_section(
    entity_type: &str,
    field_path: &str,
    raw_code: &str,
) -> DiagnosticSpotlightSection {
    let fp = field_path.trim();
    if raw_code == "invalid_metadata_setting" || raw_code == "project_init_error" {
        return DiagnosticSpotlightSection::ProjectMetadata;
    }
    match entity_type {
        "bus" => {
            if fp.contains(".rtpc") {
                DiagnosticSpotlightSection::BusRtpc
            } else if fp.contains(".filter") {
                DiagnosticSpotlightSection::BusFilter
            } else if fp.contains(".sidechain") {
                DiagnosticSpotlightSection::BusSidechain
            } else if fp.contains(".gain") || fp.contains(".sends") {
                DiagnosticSpotlightSection::BusRouting
            } else {
                DiagnosticSpotlightSection::BusIdentity
            }
        }
        "sound" => sound_section_from_field_path(fp, DiagnosticSpotlightSection::SoundIdentity),
        "bank" => DiagnosticSpotlightSection::BankIdentity,
        "snapshot" => {
            if fp.contains(".rtpc") {
                DiagnosticSpotlightSection::SnapshotBusRtpc
            } else if fp.contains(".sends") {
                DiagnosticSpotlightSection::SnapshotBusSends
            } else if fp.contains(".filter") {
                DiagnosticSpotlightSection::SnapshotBusFilter
            } else if fp.contains(".buses.") {
                DiagnosticSpotlightSection::SnapshotBusGain
            } else {
                DiagnosticSpotlightSection::SnapshotIdentity
            }
        }
        "event" => {
            if fp.contains(".condition.") {
                DiagnosticSpotlightSection::EventActionCondition
            } else if fp.contains(".actions[") {
                DiagnosticSpotlightSection::EventActionTarget
            } else {
                DiagnosticSpotlightSection::EventIdentity
            }
        }
        "asset" | "wav_asset" | "alias" => DiagnosticSpotlightSection::AssetSource,
        "rtpc_param" => {
            if fp.contains(".defaultValue") || fp.contains(".attack") || fp.contains(".release") {
                DiagnosticSpotlightSection::RtpcParamEnvelope
            } else {
                DiagnosticSpotlightSection::RtpcParamIdentity
            }
        }
        "music_state" => {
            if fp.contains("globalEdges") {
                DiagnosticSpotlightSection::MusicFsmGlobalEdges
            } else if fp.contains(".edges[") {
                DiagnosticSpotlightSection::MusicFsmStateEdges
            } else {
                DiagnosticSpotlightSection::MusicFsmState
            }
        }
        _ => {
            if fp.starts_with("music_fsm") {
                DiagnosticSpotlightSection::MusicFsmGlobal
            } else if fp.starts_with("sequencer") {
                DiagnosticSpotlightSection::ProjectSequencer
            } else if fp.starts_with("export") {
                DiagnosticSpotlightSection::ProjectExport
            } else {
                DiagnosticSpotlightSection::ProjectMetadata
            }
        }
    }
}

/// Computes the smooth pulse-and-fade spotlight intensity curve in `0.0..=1.0`.
///
/// - `0..350ms`: bright hold at `1.0`
/// - `350..700ms`: subtle pulse dip (`1.0 -> 0.68 -> 1.0`)
/// - `700..1900ms`: steady hold at `1.0`
/// - `1900..2800ms`: smooth cubic fade (`1.0 -> 0.0`)
pub(crate) fn compute_spotlight_intensity(elapsed_ms: u32) -> f32 {
    if elapsed_ms < 350 {
        1.0
    } else if elapsed_ms < 700 {
        let t = (elapsed_ms - 350) as f32 / 350.0;
        1.0 - 0.32 * (t * std::f32::consts::PI).sin()
    } else if elapsed_ms < 1900 {
        1.0
    } else if elapsed_ms < SPOTLIGHT_TOTAL_MS {
        let u = (elapsed_ms - 1900) as f32 / (SPOTLIGHT_TOTAL_MS - 1900) as f32;
        (1.0 - u).powi(3)
    } else {
        0.0
    }
}

/// Computes the callout pill opacity curve in `0.0..=1.0`.
///
/// Keeps the label pill rock-steady at `1.0` during hold and halo pulse (`0..1900ms`),
/// then fades monotonically `1.0 -> 0.0` alongside the halo (`1900..2800ms`).
pub(crate) fn compute_spotlight_pill_opacity(elapsed_ms: u32) -> f32 {
    if elapsed_ms < 1900 {
        1.0
    } else if elapsed_ms < SPOTLIGHT_TOTAL_MS {
        let u = (elapsed_ms - 1900) as f32 / (SPOTLIGHT_TOTAL_MS - 1900) as f32;
        (1.0 - u).powi(3)
    } else {
        0.0
    }
}

impl DesktopController {
    pub(crate) fn toggle_diagnostics_dock(&mut self) {
        self.diagnostics_dock_expanded.toggle();
    }

    #[cfg(test)]
    pub(crate) fn set_diagnostics_dock_expanded(&mut self, expanded: bool) {
        self.diagnostics_dock_expanded = expanded;
    }

    pub(crate) fn spotlight_section_id(&self) -> &'static str {
        self.spotlight_section
            .map_or_default(DiagnosticSpotlightSection::as_str)
    }

    pub(crate) fn is_diagnostic_spotlight_active(&self) -> bool {
        self.spotlight_section.is_some() && self.spotlight_intensity > 0.0
    }

    pub(crate) fn take_spotlight_settle_scroll(&mut self) -> bool {
        std::mem::replace(&mut self.spotlight_needs_settle_scroll, false)
    }

    pub(super) fn activate_diagnostic_spotlight(
        &mut self,
        section: DiagnosticSpotlightSection,
        diag: &DiagnosticView,
        parsed_code: Option<DiagnosticCode>,
    ) {
        let severity = DiagnosticSpotlightSeverity::from_severity_str(&diag.severity);
        self.spotlight_section = Some(section);
        self.spotlight_severity = severity;
        self.spotlight_badge_text = format_spotlight_badge_text(severity, parsed_code, &diag.code);
        self.spotlight_nonce = self.spotlight_nonce.wrapping_add(1).max(1);
        self.spotlight_elapsed_ms = 0;
        self.spotlight_intensity = 1.0;
        self.spotlight_pill_opacity = 1.0;
        self.spotlight_needs_settle_scroll = true;
    }

    pub(crate) fn clear_diagnostic_spotlight(&mut self) {
        self.spotlight_section = None;
        self.spotlight_severity = DiagnosticSpotlightSeverity::Info;
        self.spotlight_badge_text.clear();
        self.spotlight_elapsed_ms = 0;
        self.spotlight_intensity = 0.0;
        self.spotlight_pill_opacity = 0.0;
        self.spotlight_needs_settle_scroll = false;
    }

    pub(crate) fn advance_diagnostic_spotlight(&mut self, delta_ms: u32) -> bool {
        if self.spotlight_section.is_none() {
            return false;
        }
        self.spotlight_elapsed_ms = self.spotlight_elapsed_ms.saturating_add(delta_ms);
        let intensity = compute_spotlight_intensity(self.spotlight_elapsed_ms);
        if self.spotlight_elapsed_ms >= SPOTLIGHT_TOTAL_MS || intensity <= 0.001 {
            self.clear_diagnostic_spotlight();
            false
        } else {
            self.spotlight_intensity = intensity;
            self.spotlight_pill_opacity = compute_spotlight_pill_opacity(self.spotlight_elapsed_ms);
            true
        }
    }

    pub(crate) fn navigate_to_diagnostic(&mut self, index: usize) {
        let Some(diag) = self.diagnostics.get(index).cloned() else {
            self.set_status_info(format!(
                "Diagnostic #{index} is no longer active; run Preflight to refresh."
            ));
            return;
        };

        let entity_type_raw = diag.entity_type.trim().to_ascii_lowercase();
        let parsed_code = parse_diagnostic_code(&diag.code);
        let parsed_entity_type = parse_entity_type(&entity_type_raw);
        let mut section = if let (Some(code), Some(et)) = (parsed_code, parsed_entity_type) {
            resolve_diagnostic_spotlight_section(code, et, &diag.field_path)
        } else {
            resolve_fallback_spotlight_section(&entity_type_raw, &diag.field_path, &diag.code)
        };
        let explorer_needle = self.explorer_filter.trim().to_lowercase();

        match section.tab_index() {
            TAB_BUSES => self.jump_to_bus_diagnostic(&diag, &explorer_needle),
            TAB_SOUNDS => {
                if let Some(refined) = self.jump_to_sound_diagnostic(&diag, &explorer_needle)
                    && section == DiagnosticSpotlightSection::SoundLeafSource
                {
                    section = refined;
                }
            }
            TAB_BANKS => self.jump_to_bank_diagnostic(&diag, &explorer_needle),
            TAB_SNAPSHOTS => self.jump_to_snapshot_diagnostic(&diag, &explorer_needle),
            TAB_EVENTS => self.jump_to_event_diagnostic(&diag, &explorer_needle),
            TAB_ASSETS => self.jump_to_asset_diagnostic(&diag, &explorer_needle),
            TAB_RTPC => self.jump_to_rtpc_diagnostic(&diag, &explorer_needle),
            TAB_MUSIC_FSM => self.jump_to_music_state_diagnostic(&diag, &explorer_needle),
            _ => self.jump_to_project_diagnostic(&diag),
        }

        self.activate_diagnostic_spotlight(section, &diag, parsed_code);
    }

    fn jump_to_bus_diagnostic(&mut self, diag: &DiagnosticView, explorer_needle: &str) {
        let entity_id = diag.entity_id.trim();
        let field_path = diag.field_path.trim();
        self.active_tab = TAB_BUSES;
        self.mixer_subview_mode = MIXER_SUBVIEW_INSPECTOR;
        self.explorer_buses_expanded = true;
        if let Some(bus) = self
            .snapshot
            .buses
            .iter()
            .find(|b| b.id == entity_id)
            .cloned()
        {
            let needle = self.bus_filter.trim().to_lowercase();
            if !needle.is_empty() && !matches_bus_filter(&bus, &needle) {
                self.bus_filter.clear();
            }
            if !explorer_needle.is_empty() && !matches_bus_filter(&bus, explorer_needle) {
                self.explorer_filter.clear();
            }
            self.select_bus(entity_id);
            if let Some(target) = parse_rtpc_target_from_field_path(field_path) {
                self.select_rtpc_target(RtpcEditorContext::Bus, target);
                self.set_status_info(format!(
                    "Jumped to bus '{entity_id}' rtpc.{} ({}).",
                    target.as_str(),
                    diag.code
                ));
            } else if let Some(send_target) =
                parse_bus_send_target_from_field_path(field_path, entity_id)
            {
                self.bus_form.send_target = send_target.clone();
                if let Some((_, gain)) = bus.sends.iter().find(|(t, _)| t == &send_target) {
                    self.bus_form.send_gain = format_opt_f64(Some(*gain));
                }
                self.set_status_info(format!(
                    "Jumped to bus '{entity_id}' send -> '{send_target}' ({}).",
                    diag.code
                ));
            } else {
                self.set_status_info(format!("Jumped to bus '{entity_id}' ({}).", diag.code));
            }
        } else {
            self.set_status_info(format!(
                "Switched to Buses tab; bus '{entity_id}' is not in the current project ({}).",
                diag.code
            ));
        }
    }

    fn jump_to_sound_diagnostic(
        &mut self,
        diag: &DiagnosticView,
        explorer_needle: &str,
    ) -> Option<DiagnosticSpotlightSection> {
        let entity_id = diag.entity_id.trim();
        let field_path = diag.field_path.trim();
        self.active_tab = TAB_SOUNDS;
        self.explorer_sounds_expanded = true;
        let sound_match = self
            .snapshot
            .sounds
            .iter()
            .find(|s| s.id == entity_id)
            .cloned();
        if let Some(sound) = sound_match {
            let needle = self.sound_filter.trim().to_lowercase();
            if !needle.is_empty() && !matches_sound_filter(&sound, &needle) {
                self.sound_filter.clear();
            }
            if !explorer_needle.is_empty() && !matches_sound_filter(&sound, explorer_needle) {
                self.explorer_filter.clear();
            }
            self.select_sound(entity_id);
            if let Some(region_id) = parse_smart_loop_region_from_field_path(field_path, entity_id)
                && self.load_smart_loop_region_draft(&region_id)
            {
                self.set_status_info(format!(
                    "Jumped to SmartLoop '{entity_id}' region '{region_id}' ({}).",
                    diag.code
                ));
            } else if let Some(magnet_idx) =
                parse_smart_loop_magnet_index_from_field_path(field_path, entity_id)
                && self.load_smart_loop_magnet_draft(magnet_idx)
            {
                self.set_status_info(format!(
                    "Jumped to SmartLoop '{entity_id}' magnet #{} ({}).",
                    magnet_idx + 1,
                    diag.code
                ));
            } else if let Some(src_idx) =
                parse_indexed_segment_from_field_path(field_path, ".container.sources[")
            {
                self.select_container_source(src_idx as i32);
                self.set_status_info(format!(
                    "Jumped to Container '{entity_id}' source #{} ({}).",
                    src_idx + 1,
                    diag.code
                ));
            } else if let Some(layer_idx) =
                parse_indexed_segment_from_field_path(field_path, ".layered.layers[")
            {
                self.select_layered_layer(layer_idx as i32);
                self.set_status_info(format!(
                    "Jumped to Layered '{entity_id}' layer #{} ({}).",
                    layer_idx + 1,
                    diag.code
                ));
            } else if let Some(switch_key) =
                parse_switch_entry_key_from_field_path(field_path, entity_id)
            {
                self.select_switch_entry(&switch_key);
                self.set_status_info(format!(
                    "Jumped to Switch '{entity_id}' entry '{switch_key}' ({}).",
                    diag.code
                ));
            } else if let Some(src_idx) =
                parse_indexed_segment_from_field_path(field_path, ".scatterer.sources[")
            {
                self.select_scatterer_source(src_idx as i32);
                self.set_status_info(format!(
                    "Jumped to Scatterer '{entity_id}' source #{} ({}).",
                    src_idx + 1,
                    diag.code
                ));
            } else if field_path.contains(".scatterer.sync.") {
                self.set_status_info(format!(
                    "Jumped to Scatterer '{entity_id}' musical sync ({}).",
                    diag.code
                ));
            } else if let Some(target) = parse_rtpc_target_from_field_path(field_path) {
                self.select_rtpc_target(RtpcEditorContext::Sound, target);
                self.set_status_info(format!(
                    "Jumped to sound '{entity_id}' rtpc.{} ({}).",
                    target.as_str(),
                    diag.code
                ));
            } else {
                self.set_status_info(format!("Jumped to sound '{entity_id}' ({}).", diag.code));
            }
            if sound.kind == SoundKind::Layered {
                return Some(DiagnosticSpotlightSection::SoundLayered);
            }
            None
        } else {
            self.set_status_info(format!(
                "Switched to Sounds tab; sound '{entity_id}' is not in the current project ({}).",
                diag.code
            ));
            None
        }
    }

    fn jump_to_bank_diagnostic(&mut self, diag: &DiagnosticView, explorer_needle: &str) {
        let entity_id = diag.entity_id.trim();
        self.active_tab = TAB_BANKS;
        self.explorer_banks_expanded = true;
        if let Some(bank) = self.snapshot.banks.iter().find(|b| b.id == entity_id) {
            let needle = self.bank_filter.trim().to_lowercase();
            if !needle.is_empty() && !matches_bank_filter(bank, &needle) {
                self.bank_filter.clear();
            }
            if !explorer_needle.is_empty() && !matches_bank_filter(bank, explorer_needle) {
                self.explorer_filter.clear();
            }
            self.select_bank(entity_id);
            self.set_status_info(format!("Jumped to bank '{entity_id}' ({}).", diag.code));
        } else {
            self.set_status_info(format!(
                "Switched to Banks tab; bank '{entity_id}' is not in the current project ({}).",
                diag.code
            ));
        }
    }

    fn jump_to_snapshot_diagnostic(&mut self, diag: &DiagnosticView, explorer_needle: &str) {
        let entity_id = diag.entity_id.trim();
        let field_path = diag.field_path.trim();
        self.active_tab = TAB_SNAPSHOTS;
        self.explorer_snapshots_expanded = true;
        let snap_match = self
            .snapshot
            .snapshots
            .iter()
            .find(|s| s.id == entity_id)
            .cloned();
        if let Some(snap) = snap_match {
            let needle = self.snapshot_filter.trim().to_lowercase();
            if !needle.is_empty() && !matches_snapshot_filter(&snap, &needle) {
                self.snapshot_filter.clear();
            }
            if !explorer_needle.is_empty() && !matches_snapshot_filter(&snap, explorer_needle) {
                self.explorer_filter.clear();
            }
            if let Some((bus_id, maybe_send_target)) =
                parse_snapshot_bus_and_send_from_field_path(field_path, entity_id, &snap)
                && self.load_snapshot_bus_override_into_form(entity_id, &bus_id)
            {
                if let Some(send_target) = maybe_send_target.as_deref()
                    && let Some(send_ov) = self
                        .existing_snapshot_bus_override(entity_id, &bus_id)
                        .and_then(|bo| bo.sends.iter().find(|(t, _)| t == send_target))
                        .map(|(_, s)| *s)
                {
                    self.populate_snapshot_send_draft(send_target, send_ov);
                    self.set_status_info(format!(
                        "Jumped to snapshot '{entity_id}' bus override '{bus_id}' -> '{send_target}' ({}).",
                        diag.code
                    ));
                } else if let Some(target) = parse_rtpc_target_from_field_path(field_path) {
                    self.select_rtpc_target(RtpcEditorContext::SnapshotBus, target);
                    self.set_status_info(format!(
                        "Jumped to snapshot '{entity_id}' bus override '{bus_id}' rtpc.{} ({}).",
                        target.as_str(),
                        diag.code
                    ));
                } else {
                    self.set_status_info(format!(
                        "Jumped to snapshot '{entity_id}' bus override '{bus_id}' ({}).",
                        diag.code
                    ));
                }
            } else {
                self.select_snapshot(entity_id);
                self.set_status_info(format!("Jumped to snapshot '{entity_id}' ({}).", diag.code));
            }
        } else {
            self.set_status_info(format!(
                "Switched to Snapshots tab; snapshot '{entity_id}' is not in the current project ({}).",
                diag.code
            ));
        }
    }

    fn jump_to_event_diagnostic(&mut self, diag: &DiagnosticView, explorer_needle: &str) {
        let entity_id = diag.entity_id.trim();
        let field_path = diag.field_path.trim();
        self.active_tab = TAB_EVENTS;
        self.explorer_events_expanded = true;
        if let Some(evt) = self.snapshot.events.iter().find(|e| e.id == entity_id) {
            let needle = self.event_filter.trim().to_lowercase();
            if !needle.is_empty() && !matches_event_filter(evt, &needle) {
                self.event_filter.clear();
            }
            if !explorer_needle.is_empty() && !matches_event_filter(evt, explorer_needle) {
                self.explorer_filter.clear();
            }
            if let Some(action_idx) =
                parse_event_action_index_from_field_path(field_path, entity_id)
                && self.load_event_action_into_form(entity_id, action_idx)
            {
                self.set_status_info(format!(
                    "Jumped to event '{entity_id}' action #{} ({}).",
                    action_idx + 1,
                    diag.code
                ));
            } else {
                self.select_event(entity_id);
                self.set_status_info(format!("Jumped to event '{entity_id}' ({}).", diag.code));
            }
        } else {
            self.set_status_info(format!(
                "Switched to Events tab; event '{entity_id}' is not in the current project ({}).",
                diag.code
            ));
        }
    }

    fn jump_to_asset_diagnostic(&mut self, diag: &DiagnosticView, explorer_needle: &str) {
        let entity_id = diag.entity_id.trim();
        let field_stem = parse_asset_stem_from_field_path(&diag.field_path);
        self.active_tab = TAB_ASSETS;
        self.explorer_assets_expanded = true;
        let asset_match = self
            .snapshot
            .assets
            .iter()
            .find(|a| a.stem == entity_id)
            .or_else(|| {
                self.snapshot
                    .assets
                    .iter()
                    .find(|a| a.sound_id == entity_id)
            })
            .or_else(|| {
                field_stem
                    .as_deref()
                    .and_then(|stem| self.snapshot.assets.iter().find(|a| a.stem == stem))
            })
            .cloned();
        if let Some(asset) = asset_match {
            let needle = self.asset_filter.trim().to_lowercase();
            if !needle.is_empty() && !matches_asset_filter(&asset, &needle) {
                self.asset_filter.clear();
            }
            if !explorer_needle.is_empty() && !matches_asset_filter(&asset, explorer_needle) {
                self.explorer_filter.clear();
            }
            self.select_asset(&asset.stem);
            self.set_status_info(format!(
                "Jumped to WAV asset '{}' ({}).",
                asset.stem, diag.code
            ));
        } else {
            self.set_status_info(format!(
                "Switched to Assets tab; asset '{entity_id}' is not in the current project ({}).",
                diag.code
            ));
        }
    }

    fn jump_to_rtpc_diagnostic(&mut self, diag: &DiagnosticView, explorer_needle: &str) {
        let entity_id = diag.entity_id.trim();
        let field_path = diag.field_path.trim();
        self.active_tab = TAB_RTPC;
        self.explorer_rtpc_expanded = true;
        if let Some(param) = self.snapshot.rtpc_params.iter().find(|p| p.id == entity_id) {
            let needle = self.rtpc_filter.trim().to_lowercase();
            if !needle.is_empty() && !matches_rtpc_filter(param, &needle) {
                self.rtpc_filter.clear();
            }
            if !explorer_needle.is_empty() && !matches_rtpc_filter(param, explorer_needle) {
                self.explorer_filter.clear();
            }
            self.select_rtpc_param(entity_id);
            self.set_status_info(format!(
                "Jumped to RTPC parameter '{entity_id}' ({}).",
                diag.code
            ));
        } else if entity_id.is_empty() {
            self.set_status_info(format!(
                "Switched to RTPC Params tab for diagnostic '{}' ({field_path}).",
                diag.code
            ));
        } else {
            self.set_status_info(format!(
                "Switched to RTPC Params tab; parameter '{entity_id}' is not in the current project ({}).",
                diag.code
            ));
        }
    }

    fn jump_to_music_state_diagnostic(&mut self, diag: &DiagnosticView, explorer_needle: &str) {
        let entity_id = diag.entity_id.trim();
        let field_path = diag.field_path.trim();
        let cond_idx = parse_indexed_segment_from_field_path(field_path, ".conditions[");
        self.active_tab = TAB_MUSIC_FSM;
        self.explorer_music_fsm_expanded = true;
        if let Some(edge_idx) = parse_music_fsm_global_edge_index(field_path) {
            self.music_fsm_form.edge_scope = MUSIC_FSM_EDGE_SCOPE_GLOBAL;
            if self.load_music_fsm_edge_into_draft(MUSIC_FSM_EDGE_SCOPE_GLOBAL, edge_idx)
                && let Some(c_idx) = cond_idx
            {
                self.select_music_fsm_condition(c_idx as i32);
            }
            self.set_status_info(format!(
                "Jumped to Music FSM global edge #{} ({}).",
                edge_idx + 1,
                diag.code
            ));
        } else if let Some((state_id, maybe_edge_idx)) = parse_music_fsm_state_and_edge(field_path)
        {
            if let Some(ref fsm) = self.snapshot.music_fsm
                && let Some(node) = fsm.states.get(&state_id)
            {
                if !explorer_needle.is_empty()
                    && !matches_music_state_filter(&state_id, node, explorer_needle)
                {
                    self.explorer_filter.clear();
                }
                self.select_music_state(&state_id);
                if let Some(edge_idx) = maybe_edge_idx {
                    self.music_fsm_form.edge_scope = MUSIC_FSM_EDGE_SCOPE_STATE;
                    if self.load_music_fsm_edge_into_draft(MUSIC_FSM_EDGE_SCOPE_STATE, edge_idx)
                        && let Some(c_idx) = cond_idx
                    {
                        self.select_music_fsm_condition(c_idx as i32);
                    }
                    self.set_status_info(format!(
                        "Jumped to Music FSM state '{state_id}' edge #{} ({}).",
                        edge_idx + 1,
                        diag.code
                    ));
                } else {
                    self.set_status_info(format!(
                        "Jumped to Music FSM state '{state_id}' ({}).",
                        diag.code
                    ));
                }
            } else {
                self.set_status_info(format!(
                    "Switched to Music FSM tab; state '{state_id}' is not in the current project ({}).",
                    diag.code
                ));
            }
        } else if let Some(ref fsm) = self.snapshot.music_fsm
            && let Some(node) = fsm.states.get(entity_id)
        {
            if !explorer_needle.is_empty()
                && !matches_music_state_filter(entity_id, node, explorer_needle)
            {
                self.explorer_filter.clear();
            }
            self.select_music_state(entity_id);
            self.set_status_info(format!(
                "Jumped to Music FSM state '{entity_id}' ({}).",
                diag.code
            ));
        } else {
            self.set_status_info(format!(
                "Switched to Music FSM tab for diagnostic '{}' ({field_path}).",
                diag.code
            ));
        }
    }

    fn jump_to_project_diagnostic(&mut self, diag: &DiagnosticView) {
        let field_path = diag.field_path.trim();
        self.active_tab = TAB_EXPORT;
        if field_path.starts_with("sequencer") {
            self.set_status_info(format!(
                "Jumped to Project & Export sequencer settings ({field_path}) ({}).",
                diag.code
            ));
        } else if field_path.is_empty() {
            self.set_status_info(format!(
                "Switched to Export tab for diagnostic '{}'.",
                diag.code
            ));
        } else {
            self.set_status_info(format!(
                "Switched to Export tab for diagnostic '{}' ({field_path}).",
                diag.code
            ));
        }
    }
}
