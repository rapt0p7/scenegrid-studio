use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::Value;
use studio_core::StudioCore;
use studio_core::operations::{
    BankUpsertInput, BusSidechainConfig, BusUpsertInput, ContainerMode, ContainerSoundUpsertInput,
    ContainerSourceItem, DuckingTarget, EventActionInput, ExportConfigUpdate, LayerConfig,
    LayeredSoundUpsertInput, OperationError, PackagingModeOption, ScattererSoundUpsertInput,
    SnapshotBusGainInput, SoundDuckingConfig, SwitchSoundUpsertInput,
};
use studio_core::scenegrid::model::{
    BankConfig, BusConfig, ContainerConfig, ExportPackagingMode, LayeredConfig, QuantizeType,
    ScattererConfig, ScattererSyncConfig, SoundConfig, SoundKind, StudioProject, SwitchConfig,
    VariationConfig, WavAssetSpec,
};
use studio_core::scenegrid::validation::{DiagnosticCode, validate_project};

struct TempDirGuard {
    path: PathBuf,
}

impl TempDirGuard {
    fn new(label: &str) -> Self {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        let path = std::env::temp_dir().join(format!(
            "scenegrid-switch-scatterer-{label}-{}-{nanos}",
            std::process::id()
        ));
        fs::create_dir_all(&path).unwrap();
        Self { path }
    }
}

impl Drop for TempDirGuard {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

fn write_pcm_wav(path: &Path, frames: u32, channels: u16, sample_rate: u32) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    let data_bytes = frames * u32::from(channels) * 2;
    let byte_rate = sample_rate * u32::from(channels) * 2;
    let block_align = channels * 2;

    let mut wav = Vec::with_capacity(44 + data_bytes as usize);
    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&(36 + data_bytes).to_le_bytes());
    wav.extend_from_slice(b"WAVE");
    wav.extend_from_slice(b"fmt ");
    wav.extend_from_slice(&16u32.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes());
    wav.extend_from_slice(&channels.to_le_bytes());
    wav.extend_from_slice(&sample_rate.to_le_bytes());
    wav.extend_from_slice(&byte_rate.to_le_bytes());
    wav.extend_from_slice(&block_align.to_le_bytes());
    wav.extend_from_slice(&16u16.to_le_bytes());
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&data_bytes.to_le_bytes());
    wav.resize(wav.len() + data_bytes as usize, 0u8);
    fs::write(path, wav).unwrap();
}

fn build_clean_switch_scatterer_core() -> StudioCore {
    let mut core = StudioCore::new();
    core.create_project("switch-scatterer-clean");
    core.add_bus("master", BusConfig::new(1.0)).unwrap();
    let mut sfx = BusConfig::new(0.85);
    sfx.sends.insert("master".to_string(), 1.0);
    core.add_bus("sfx", sfx).unwrap();

    for stem in ["wood_step", "stone_step", "bird_chirp", "bird_tail"] {
        core.add_wav_asset(WavAssetSpec::new(stem, 0.5, 1, 48_000))
            .unwrap();
        core.add_sound(stem, SoundConfig::leaf("sfx", stem))
            .unwrap();
    }

    core.add_sound(
        "footstep_switch",
        SoundConfig::switch(
            None,
            SwitchConfig {
                switch_group: "surface".to_string(),
                switches: BTreeMap::from([
                    ("0".to_string(), "wood_step".to_string()),
                    ("1".to_string(), "stone_step".to_string()),
                ]),
                default_switch: Some("wood_step".to_string()),
                hysteresis: Some(0.15),
            },
        ),
    )
    .unwrap();

    let mut scatter = SoundConfig::scatterer(ScattererConfig {
        sources: vec![
            ContainerSourceItem::SoundId("bird_chirp".to_string()),
            ContainerSourceItem::Weighted {
                id: "wood_step".to_string(),
                weight: 1.5,
            },
        ],
        spawn_rate: [150.0, 450.0],
        scatter_distance: Some([2.0, 12.0]),
        max_polyphony: Some(4),
        sync: None,
    });
    scatter.tail = Some("bird_tail".to_string());
    core.add_sound("ambient_birds", scatter).unwrap();

    core.add_bank(
        "core",
        BankConfig::new(vec![
            "wood_step".to_string(),
            "stone_step".to_string(),
            "bird_chirp".to_string(),
            "bird_tail".to_string(),
        ]),
    )
    .unwrap();

    core
}

#[test]
fn studio_json_roundtrip_for_switch_and_scatterer_preserves_backward_compatibility() {
    let mut core = build_clean_switch_scatterer_core();
    core.add_sound(
        "routed_switch",
        SoundConfig::switch(
            Some("master".to_string()),
            SwitchConfig {
                switch_group: "material".to_string(),
                switches: BTreeMap::new(),
                default_switch: Some("stone_step".to_string()),
                hysteresis: None,
            },
        ),
    )
    .unwrap();

    let saved = core.save_project_to_string().unwrap();
    let saved_json: Value = serde_json::from_str(&saved).unwrap();

    let sw_obj = saved_json["sounds"]["footstep_switch"].as_object().unwrap();
    assert_eq!(sw_obj["kind"], "switch");
    assert!(!sw_obj.contains_key("bus_id"));
    assert!(!sw_obj.contains_key("asset_stem"));
    assert_eq!(sw_obj["switch"]["switch_group"], "surface");
    assert_eq!(sw_obj["switch"]["switches"]["0"], "wood_step");
    assert_eq!(sw_obj["switch"]["switches"]["1"], "stone_step");
    assert_eq!(sw_obj["switch"]["default_switch"], "wood_step");
    assert_eq!(sw_obj["switch"]["hysteresis"], 0.15);

    let routed_sw = saved_json["sounds"]["routed_switch"].as_object().unwrap();
    assert_eq!(routed_sw["bus_id"], "master");
    assert!(
        !routed_sw["switch"]
            .as_object()
            .unwrap()
            .contains_key("hysteresis")
    );

    let sct_obj = saved_json["sounds"]["ambient_birds"].as_object().unwrap();
    assert_eq!(sct_obj["kind"], "scatterer");
    assert!(!sct_obj.contains_key("bus_id"));
    assert!(!sct_obj.contains_key("asset_stem"));
    assert_eq!(sct_obj["tail"], "bird_tail");
    assert_eq!(sct_obj["scatterer"]["sources"][0], "bird_chirp");
    assert_eq!(sct_obj["scatterer"]["sources"][1]["id"], "wood_step");
    assert_eq!(sct_obj["scatterer"]["sources"][1]["weight"], 1.5);
    assert_eq!(
        sct_obj["scatterer"]["spawn_rate"],
        serde_json::json!([150.0, 450.0])
    );
    assert_eq!(
        sct_obj["scatterer"]["scatter_distance"],
        serde_json::json!([2.0, 12.0])
    );
    assert_eq!(sct_obj["scatterer"]["max_polyphony"], 4);

    let mut reloaded = StudioCore::new();
    reloaded.open_project_from_str(&saved).unwrap();
    assert_eq!(reloaded.project().unwrap(), core.project().unwrap());

    // Existing M1 fixture continues to deserialize and re-serialize identically.
    let m1_fixture = include_str!("fixtures/minimal-valid/project.studio.json");
    let parsed_m1: StudioProject = serde_json::from_str(m1_fixture).unwrap();
    assert_eq!(parsed_m1.sounds["ping"].kind, SoundKind::Leaf);
    assert_eq!(
        serde_json::to_value(&parsed_m1).unwrap(),
        serde_json::from_str::<Value>(m1_fixture).unwrap()
    );
}

#[test]
fn clean_switch_and_scatterer_pass_preflight_with_zero_errors_and_zero_warnings() {
    let mut core = build_clean_switch_scatterer_core();
    // Empty switches with valid default_switch is also clean (0 errors, 0 warnings).
    core.add_sound(
        "fallback_only_switch",
        SoundConfig::switch(
            Some("sfx".to_string()),
            SwitchConfig {
                switch_group: "biome".to_string(),
                switches: BTreeMap::new(),
                default_switch: Some("wood_step".to_string()),
                hysteresis: Some(0.0),
            },
        ),
    )
    .unwrap();

    let report = core.preflight_validate().unwrap();
    assert!(
        report.is_valid(),
        "unexpected errors: {:?}",
        report.errors().collect::<Vec<_>>()
    );
    assert_eq!(
        report.warnings().count(),
        0,
        "unexpected warnings: {:?}",
        report.warnings().collect::<Vec<_>>()
    );
}

#[test]
fn switch_validation_covers_errors_ghost_ducking_and_unused_tail_quirk() {
    let mut core = build_clean_switch_scatterer_core();

    core.upsert_bus_from_input(BusUpsertInput {
        id: "duck_bus".to_string(),
        gain: 1.0,
        send_target: Some("master".to_string()),
        send_gain: Some(1.0),
        filter: None,
        sidechain: Some(BusSidechainConfig { enabled: true }),
    })
    .unwrap();
    core.upsert_bus_from_input(BusUpsertInput {
        id: "silent_bus".to_string(),
        gain: 0.0,
        send_target: Some("master".to_string()),
        send_gain: Some(1.0),
        filter: None,
        sidechain: None,
    })
    .unwrap();
    core.upsert_snapshot_bus_gain(SnapshotBusGainInput {
        snapshot_id: "muted".to_string(),
        bus_id: "silent_bus".to_string(),
        gain: 0.0,
    })
    .unwrap();

    // Invalid Switch with empty group, empty key, unknown switch target, unknown default, negative hysteresis, unknown bus.
    core.add_sound(
        "bad_switch",
        SoundConfig::switch(
            Some("missing_bus".to_string()),
            SwitchConfig {
                switch_group: "   ".to_string(),
                switches: BTreeMap::from([
                    ("".to_string(), "ghost_target".to_string()),
                    ("1".to_string(), "missing_sound".to_string()),
                ]),
                default_switch: Some("missing_default".to_string()),
                hysteresis: Some(-0.2),
            },
        ),
    )
    .unwrap();

    // Empty switches AND omitted default_switch -> EmptySwitchTargets.
    core.add_sound(
        "empty_switch",
        SoundConfig::switch(
            None,
            SwitchConfig {
                switch_group: "surface".to_string(),
                switches: BTreeMap::new(),
                default_switch: None,
                hysteresis: None,
            },
        ),
    )
    .unwrap();

    // Routed Switch with ducking on silent bus + tail -> GhostDuckingRisk + SwitchUnusedTailQuirk.
    let mut quirky_sw = SoundConfig::switch(
        Some("silent_bus".to_string()),
        SwitchConfig {
            switch_group: "surface".to_string(),
            switches: BTreeMap::from([("0".to_string(), "wood_step".to_string())]),
            default_switch: None,
            hysteresis: None,
        },
    );
    quirky_sw.ducking = Some(SoundDuckingConfig {
        target: Some(DuckingTarget::Single("duck_bus".to_string())),
        intensity: Some(0.5),
    });
    quirky_sw.tail = Some("bird_tail".to_string());
    core.add_sound("quirky_sw", quirky_sw).unwrap();

    let report = core.preflight_validate().unwrap();
    assert!(!report.is_valid());
    for (entity_id, code) in [
        ("bad_switch", DiagnosticCode::UnknownBusReference),
        ("bad_switch", DiagnosticCode::EmptyIdentifier),
        ("bad_switch", DiagnosticCode::UnknownSoundReference),
        ("bad_switch", DiagnosticCode::InvalidSwitchHysteresis),
        ("empty_switch", DiagnosticCode::EmptySwitchTargets),
    ] {
        assert!(
            report
                .errors()
                .any(|d| d.entity_id == entity_id && d.code == code),
            "missing error ({entity_id}, {code:?}) in {:?}",
            report.diagnostics
        );
    }

    assert!(
        report
            .warnings()
            .any(|d| d.entity_id == "quirky_sw" && d.code == DiagnosticCode::SwitchUnusedTailQuirk)
    );
    assert!(
        report
            .warnings()
            .any(|d| d.entity_id == "quirky_sw" && d.code == DiagnosticCode::GhostDuckingRisk)
    );

    // Bus-less Switch with ducking does not emit GhostDuckingRisk.
    let mut busless_duck = SoundConfig::switch(
        None,
        SwitchConfig {
            switch_group: "surface".to_string(),
            switches: BTreeMap::from([("0".to_string(), "wood_step".to_string())]),
            default_switch: None,
            hysteresis: None,
        },
    );
    busless_duck.ducking = Some(SoundDuckingConfig {
        target: Some(DuckingTarget::Single("duck_bus".to_string())),
        intensity: Some(0.5),
    });
    core.add_sound("busless_duck", busless_duck).unwrap();
    let r2 = core.preflight_validate().unwrap();
    assert!(
        !r2.warnings()
            .any(|d| d.entity_id == "busless_duck" && d.code == DiagnosticCode::GhostDuckingRisk)
    );
}

#[test]
fn scatterer_validation_covers_forbidden_bus_id_bounds_sync_tail_cross_bank_and_quirks() {
    let mut core = build_clean_switch_scatterer_core();
    core.upsert_bus_from_input(BusUpsertInput {
        id: "duck_bus".to_string(),
        gain: 1.0,
        send_target: Some("master".to_string()),
        send_gain: Some(1.0),
        filter: None,
        sidechain: Some(BusSidechainConfig { enabled: true }),
    })
    .unwrap();
    core.add_wav_asset(WavAssetSpec::new("other_bank_leaf", 0.5, 1, 48_000))
        .unwrap();
    core.add_sound(
        "other_bank_leaf",
        SoundConfig::leaf("sfx", "other_bank_leaf"),
    )
    .unwrap();
    core.add_bank(
        "extra",
        BankConfig::new(vec!["other_bank_leaf".to_string()]),
    )
    .unwrap();

    // Scatterer with forbidden bus_id, empty sources, invalid spawn_rate, invalid scatter_distance,
    // max_polyphony == 0, deferred sync, and self-tail.
    let mut bad_sct = SoundConfig::scatterer(ScattererConfig {
        sources: Vec::new(),
        spawn_rate: [500.0, 100.0],
        scatter_distance: Some([-1.0, 5.0]),
        max_polyphony: Some(0),
        sync: Some(ScattererSyncConfig {
            quantize: QuantizeType::NextBeat,
            reference_track_id: "wood_step".to_string(),
        }),
    });
    bad_sct.bus_id = "sfx".to_string();
    bad_sct.tail = Some("bad_sct".to_string());
    core.add_sound("bad_sct", bad_sct).unwrap();

    // Scatterer with unknown source, non-positive weight, and unknown tail.
    let mut bad_refs_sct = SoundConfig::scatterer(ScattererConfig {
        sources: vec![
            ContainerSourceItem::SoundId("ghost_leaf".to_string()),
            ContainerSourceItem::Weighted {
                id: "wood_step".to_string(),
                weight: 0.0,
            },
        ],
        spawn_rate: [0.0, 0.0],
        scatter_distance: Some([10.0, 2.0]),
        max_polyphony: Some(2),
        sync: None,
    });
    bad_refs_sct.tail = Some("ghost_tail".to_string());
    core.add_sound("bad_refs_sct", bad_refs_sct).unwrap();

    let report = core.preflight_validate().unwrap();
    assert!(!report.is_valid());
    for (entity_id, code) in [
        ("bad_sct", DiagnosticCode::ScattererForbiddenBusId),
        ("bad_sct", DiagnosticCode::EmptyScattererSources),
        ("bad_sct", DiagnosticCode::InvalidScattererSpawnRate),
        ("bad_sct", DiagnosticCode::InvalidScattererDistance),
        ("bad_sct", DiagnosticCode::InvalidScattererMaxPolyphony),
        ("bad_sct", DiagnosticCode::ScattererSyncNonSmartLoop),
        ("bad_sct", DiagnosticCode::SelfSoundTail),
        ("bad_refs_sct", DiagnosticCode::UnknownSoundReference),
        ("bad_refs_sct", DiagnosticCode::InvalidContainerSourceWeight),
        ("bad_refs_sct", DiagnosticCode::InvalidScattererSpawnRate),
        ("bad_refs_sct", DiagnosticCode::InvalidScattererDistance),
    ] {
        assert!(
            report
                .errors()
                .any(|d| d.entity_id == entity_id && d.code == code),
            "missing error ({entity_id}, {code:?}) in {:?}",
            report.diagnostics
        );
    }

    // Valid Scatterer with cross-bank children + variation + ducking emits non-blocking warnings.
    let mut quirk_core = build_clean_switch_scatterer_core();
    quirk_core
        .upsert_bus_from_input(BusUpsertInput {
            id: "duck_bus".to_string(),
            gain: 1.0,
            send_target: Some("master".to_string()),
            send_gain: Some(1.0),
            filter: None,
            sidechain: Some(BusSidechainConfig { enabled: true }),
        })
        .unwrap();
    quirk_core
        .add_wav_asset(WavAssetSpec::new("extra_leaf", 0.5, 1, 48_000))
        .unwrap();
    quirk_core
        .add_sound("extra_leaf", SoundConfig::leaf("sfx", "extra_leaf"))
        .unwrap();
    quirk_core
        .add_bank("extra", BankConfig::new(vec!["extra_leaf".to_string()]))
        .unwrap();

    let mut quirky_sct = SoundConfig::scatterer(ScattererConfig {
        sources: vec![
            ContainerSourceItem::SoundId("wood_step".to_string()),
            ContainerSourceItem::SoundId("extra_leaf".to_string()),
        ],
        spawn_rate: [100.0, 250.0],
        scatter_distance: None,
        max_polyphony: None,
        sync: None,
    });
    quirky_sct.variation = Some(VariationConfig {
        pitch_var: Some(0.1),
        volume_var: None,
        random_offset: None,
    });
    quirky_sct.ducking = Some(SoundDuckingConfig {
        target: Some(DuckingTarget::Single("duck_bus".to_string())),
        intensity: Some(0.6),
    });
    quirk_core.add_sound("quirky_sct", quirky_sct).unwrap();

    let quirk_report = quirk_core.preflight_validate().unwrap();
    assert!(
        quirk_report.is_valid(),
        "unexpected errors: {:?}",
        quirk_report.errors().collect::<Vec<_>>()
    );
    for code in [
        DiagnosticCode::ScattererCrossBankChildren,
        DiagnosticCode::ScattererUnusedVariationQuirk,
        DiagnosticCode::ScattererUnusedDuckingQuirk,
    ] {
        assert!(
            quirk_report
                .warnings()
                .any(|d| d.entity_id == "quirky_sct" && d.code == code),
            "missing warning {code:?} in {:?}",
            quirk_report.diagnostics
        );
    }
    assert!(
        !quirk_report
            .errors()
            .any(|d| d.code == DiagnosticCode::SoundMissingFromBanks
                && matches!(
                    d.entity_id.as_str(),
                    "footstep_switch" | "ambient_birds" | "quirky_sct"
                ))
    );
}

#[test]
fn unified_composite_cycle_detection_catches_self_and_cross_kind_cycles() {
    let mut core = build_clean_switch_scatterer_core();

    // Direct self-references on Switch and Scatterer.
    core.add_sound(
        "self_sw",
        SoundConfig::switch(
            None,
            SwitchConfig {
                switch_group: "surface".to_string(),
                switches: BTreeMap::from([("0".to_string(), "self_sw".to_string())]),
                default_switch: None,
                hysteresis: None,
            },
        ),
    )
    .unwrap();
    core.add_sound(
        "self_sct",
        SoundConfig::scatterer(ScattererConfig {
            sources: vec![ContainerSourceItem::SoundId("self_sct".to_string())],
            spawn_rate: [100.0, 200.0],
            scatter_distance: None,
            max_polyphony: None,
            sync: None,
        }),
    )
    .unwrap();

    // 3-hop cross-kind cycle: Container -> Switch -> Scatterer -> Container.
    core.add_sound(
        "cycle_cnt",
        SoundConfig::container(
            None,
            ContainerConfig {
                mode: ContainerMode::Random,
                sources: vec![ContainerSourceItem::SoundId("cycle_sw".to_string())],
                volume_range: None,
                pitch_range: None,
            },
        ),
    )
    .unwrap();
    core.add_sound(
        "cycle_sw",
        SoundConfig::switch(
            None,
            SwitchConfig {
                switch_group: "surface".to_string(),
                switches: BTreeMap::from([("0".to_string(), "wood_step".to_string())]),
                default_switch: Some("cycle_sct".to_string()),
                hysteresis: None,
            },
        ),
    )
    .unwrap();
    core.add_sound(
        "cycle_sct",
        SoundConfig::scatterer(ScattererConfig {
            sources: vec![ContainerSourceItem::SoundId("cycle_cnt".to_string())],
            spawn_rate: [100.0, 200.0],
            scatter_distance: None,
            max_polyphony: None,
            sync: None,
        }),
    )
    .unwrap();

    let report = core.preflight_validate().unwrap();
    assert!(
        report
            .errors()
            .any(|d| d.entity_id == "self_sw" && d.code == DiagnosticCode::CyclicSoundReference)
    );
    assert!(
        report
            .errors()
            .any(|d| d.entity_id == "self_sct" && d.code == DiagnosticCode::CyclicSoundReference)
    );
    assert!(
        report
            .errors()
            .any(|d| d.code == DiagnosticCode::CyclicSoundReference
                && d.message
                    .contains("cycle_cnt -> cycle_sw -> cycle_sct -> cycle_cnt")),
        "expected closed cross-kind cycle diagnostic, got: {:?}",
        report.diagnostics
    );
}

#[test]
fn composite_cycle_diagnostic_reports_closed_cycle_excluding_acyclic_prefix() {
    let mut core = build_clean_switch_scatterer_core();

    // Lasso graph: a_entry (alphabetically first so BTreeMap DFS visits it first)
    // leads into the 2-node cycle b_cycle -> c_cycle -> b_cycle.
    core.add_sound(
        "a_entry",
        SoundConfig::container(
            None,
            ContainerConfig {
                mode: ContainerMode::Random,
                sources: vec![ContainerSourceItem::SoundId("b_cycle".to_string())],
                volume_range: None,
                pitch_range: None,
            },
        ),
    )
    .unwrap();
    core.add_sound(
        "b_cycle",
        SoundConfig::switch(
            None,
            SwitchConfig {
                switch_group: "surface".to_string(),
                switches: BTreeMap::from([("0".to_string(), "c_cycle".to_string())]),
                default_switch: None,
                hysteresis: None,
            },
        ),
    )
    .unwrap();
    core.add_sound(
        "c_cycle",
        SoundConfig::scatterer(ScattererConfig {
            sources: vec![ContainerSourceItem::SoundId("b_cycle".to_string())],
            spawn_rate: [100.0, 200.0],
            scatter_distance: None,
            max_polyphony: None,
            sync: None,
        }),
    )
    .unwrap();

    let report = core.preflight_validate().unwrap();
    let cycle_errors: Vec<_> = report
        .errors()
        .filter(|d| d.code == DiagnosticCode::CyclicSoundReference)
        .collect();
    assert_eq!(
        cycle_errors.len(),
        1,
        "expected exactly one CyclicSoundReference, got: {cycle_errors:?}"
    );
    assert_eq!(cycle_errors[0].entity_id, "c_cycle");
    assert_eq!(
        cycle_errors[0].field_path,
        "sounds.c_cycle.scatterer.sources[0]"
    );
    assert!(
        cycle_errors[0]
            .message
            .contains("b_cycle -> c_cycle -> b_cycle"),
        "expected closed cycle without prefix, got: {}",
        cycle_errors[0].message
    );
    assert!(
        !cycle_errors[0].message.contains("a_entry"),
        "expected acyclic prefix 'a_entry' to be excluded, got: {}",
        cycle_errors[0].message
    );
}

#[test]
fn safe_rename_updates_switch_scatterer_references_and_undoes_atomically() {
    let mut core = build_clean_switch_scatterer_core();
    core.upsert_switch_sound_from_input(SwitchSoundUpsertInput {
        id: "routed_sw".to_string(),
        bus_id: Some("sfx".to_string()),
        switch_group: "surface".to_string(),
        switches: BTreeMap::from([
            ("0".to_string(), "wood_step".to_string()),
            ("1".to_string(), "stone_step".to_string()),
        ]),
        default_switch: Some("wood_step".to_string()),
        hysteresis: Some(0.25),
        pitch_var: None,
        volume_var: None,
        random_offset: None,
        ducking: None,
        tail: None,
    })
    .unwrap();

    // Also include a Scatterer with deferred sync.reference_track_id to verify future-proof rename.
    core.add_sound(
        "sync_sct",
        SoundConfig::scatterer(ScattererConfig {
            sources: vec![ContainerSourceItem::Weighted {
                id: "wood_step".to_string(),
                weight: 2.0,
            }],
            spawn_rate: [120.0, 240.0],
            scatter_distance: None,
            max_polyphony: None,
            sync: Some(ScattererSyncConfig {
                quantize: QuantizeType::NextBar,
                reference_track_id: "wood_step".to_string(),
            }),
        }),
    )
    .unwrap();

    let snapshot_before_sound_rename = core.project().unwrap().clone();
    let sound_outcome = core.rename_sound("wood_step", "oak_step").unwrap();
    assert!(sound_outcome.changed);
    assert!(
        sound_outcome
            .updated_locations
            .contains(&"sounds.footstep_switch.switch.switches.0".to_string())
    );
    assert!(
        sound_outcome
            .updated_locations
            .contains(&"sounds.footstep_switch.switch.default_switch".to_string())
    );
    assert!(
        sound_outcome
            .updated_locations
            .contains(&"sounds.routed_sw.switch.switches.0".to_string())
    );
    assert!(
        sound_outcome
            .updated_locations
            .contains(&"sounds.routed_sw.switch.default_switch".to_string())
    );
    assert!(
        sound_outcome
            .updated_locations
            .contains(&"sounds.ambient_birds.scatterer.sources[1]".to_string())
    );
    assert!(
        sound_outcome
            .updated_locations
            .contains(&"sounds.sync_sct.scatterer.sources[0]".to_string())
    );
    assert!(
        sound_outcome
            .updated_locations
            .contains(&"sounds.sync_sct.scatterer.sync.referenceTrackId".to_string())
    );

    // Rename a composite Switch sound itself and confirm explicit_stem_mapping stays false.
    let sw_rename = core.rename_sound("routed_sw", "material_sw").unwrap();
    assert!(sw_rename.changed);
    assert!(!core.project().unwrap().sounds["material_sw"].explicit_stem_mapping);

    // Rename bus sfx -> combat_sfx and confirm Switch bus_id updates while Scatterer stays empty.
    let bus_outcome = core.rename_bus("sfx", "combat_sfx").unwrap();
    assert!(
        bus_outcome
            .updated_locations
            .contains(&"sounds.material_sw.bus_id".to_string())
    );
    assert_eq!(
        core.project().unwrap().sounds["material_sw"].bus_id,
        "combat_sfx"
    );
    assert!(
        core.project().unwrap().sounds["ambient_birds"]
            .bus_id
            .is_empty()
    );

    // Undo all 3 renames back to exact prior state, then redo.
    core.undo().unwrap();
    core.undo().unwrap();
    core.undo().unwrap();
    assert_eq!(core.project().unwrap(), &snapshot_before_sound_rename);
    core.redo().unwrap();
    assert_eq!(
        core.project().unwrap().sounds["footstep_switch"]
            .switch
            .as_ref()
            .unwrap()
            .switches["0"],
        "oak_step"
    );
}

#[test]
fn exports_switch_and_scatterer_across_all_three_modes_without_manifest_leaks() {
    let tmp = TempDirGuard::new("export-all-modes");
    let wav_dir = tmp.path.join("wavs");
    for stem in ["wood_step", "stone_step", "bird_chirp", "bird_tail"] {
        write_pcm_wav(&wav_dir.join(format!("{stem}.wav")), 2400, 1, 48_000);
    }

    let mut core = StudioCore::new();
    core.create_project("m6-all-four-composites");
    core.set_project_dir(&tmp.path);
    core.upsert_bus_from_input(BusUpsertInput {
        id: "master".to_string(),
        gain: 1.0,
        send_target: None,
        send_gain: None,
        filter: None,
        sidechain: None,
    })
    .unwrap();
    core.upsert_bus_from_input(BusUpsertInput {
        id: "sfx".to_string(),
        gain: 0.9,
        send_target: Some("master".to_string()),
        send_gain: Some(1.0),
        filter: None,
        sidechain: None,
    })
    .unwrap();
    for stem in ["wood_step", "stone_step", "bird_chirp", "bird_tail"] {
        core.add_wav_asset(WavAssetSpec::with_source(
            stem,
            format!("wavs/{stem}.wav"),
            0.05,
            1,
            48_000,
        ))
        .unwrap();
        core.add_sound(stem, SoundConfig::leaf("sfx", stem))
            .unwrap();
    }
    core.upsert_container_sound_from_input(ContainerSoundUpsertInput {
        id: "step_container".to_string(),
        bus_id: None,
        mode: ContainerMode::RandomNoRepeat,
        sources: vec![
            ContainerSourceItem::SoundId("wood_step".to_string()),
            ContainerSourceItem::SoundId("stone_step".to_string()),
            ContainerSourceItem::SoundId("bird_chirp".to_string()),
        ],
        volume_range: None,
        pitch_range: None,
        pitch_var: None,
        volume_var: None,
        random_offset: None,
        ducking: None,
        tail: None,
    })
    .unwrap();
    core.upsert_layered_sound_from_input(LayeredSoundUpsertInput {
        id: "step_layered".to_string(),
        bus_id: "sfx".to_string(),
        bank_id: Some("core".to_string()),
        layers: vec![LayerConfig::new("wood_step", 0.0, 1.0, 1.0)],
        ducking: None,
    })
    .unwrap();
    core.upsert_switch_sound_from_input(SwitchSoundUpsertInput {
        id: "footstep_switch".to_string(),
        bus_id: None,
        switch_group: "surface".to_string(),
        switches: BTreeMap::from([
            ("0".to_string(), "wood_step".to_string()),
            ("1".to_string(), "stone_step".to_string()),
        ]),
        default_switch: Some("wood_step".to_string()),
        hysteresis: Some(0.1),
        pitch_var: None,
        volume_var: None,
        random_offset: None,
        ducking: None,
        tail: None,
    })
    .unwrap();
    core.upsert_scatterer_sound_from_input(ScattererSoundUpsertInput {
        id: "ambient_birds".to_string(),
        sources: vec![
            ContainerSourceItem::SoundId("bird_chirp".to_string()),
            ContainerSourceItem::Weighted {
                id: "step_container".to_string(),
                weight: 1.5,
            },
        ],
        spawn_rate: [200.0, 500.0],
        scatter_distance: Some([2.0, 10.0]),
        max_polyphony: Some(3),
        sync: None,
        pitch_var: None,
        volume_var: None,
        random_offset: None,
        ducking: None,
        tail: Some("bird_tail".to_string()),
    })
    .unwrap();
    core.upsert_bank_from_input(BankUpsertInput {
        id: "core".to_string(),
        sounds: vec![
            "wood_step".to_string(),
            "stone_step".to_string(),
            "bird_chirp".to_string(),
            "bird_tail".to_string(),
            "step_layered".to_string(),
        ],
    })
    .unwrap();
    core.append_event_action(EventActionInput {
        event_id: "play_switch".to_string(),
        action_type: "play".to_string(),
        target: "footstep_switch".to_string(),
        ..EventActionInput::default()
    })
    .unwrap();
    core.append_event_action(EventActionInput {
        event_id: "play_scatter".to_string(),
        action_type: "play".to_string(),
        target: "ambient_birds".to_string(),
        ..EventActionInput::default()
    })
    .unwrap();

    // Verify 0 errors and 0 warnings.
    let diags = core.preflight_diagnostics_view().unwrap();
    assert!(diags.is_empty(), "expected 0 diagnostics, got {diags:?}");

    // 1) Combined JSON + CLI aliases.json
    core.update_export_config(ExportConfigUpdate {
        packaging_mode: PackagingModeOption::CombinedJson,
        asset_base_url: "assets".to_string(),
        emit_bank_id: false,
        emit_cli_handoff: true,
        emit_registry_augmentation: false,
        export_output_dir: None,
        ram_quota_mb: None,
        global_voice_limit: None,
        seed: None,
    })
    .unwrap();
    let combined_dir = tmp.path.join("out-combined");
    let combined_res = core.export_wav_package_view(&combined_dir).unwrap();
    assert!(combined_res.warnings.is_empty());

    let combined_cfg: Value = serde_json::from_str(
        &fs::read_to_string(combined_dir.join("scenegrid.config.json")).unwrap(),
    )
    .unwrap();
    let manifest: Value = serde_json::from_str(
        &fs::read_to_string(combined_dir.join("sound-manifest.json")).unwrap(),
    )
    .unwrap();
    let sizes: Value =
        serde_json::from_str(&fs::read_to_string(combined_dir.join("audio-sizes.json")).unwrap())
            .unwrap();
    let aliases: Value =
        serde_json::from_str(&fs::read_to_string(combined_dir.join("aliases.json")).unwrap())
            .unwrap();

    for composite_id in [
        "step_container",
        "step_layered",
        "footstep_switch",
        "ambient_birds",
    ] {
        assert!(
            manifest.get(composite_id).is_none(),
            "manifest must omit {composite_id}"
        );
        assert!(
            sizes.get(composite_id).is_none(),
            "audio-sizes must omit {composite_id}"
        );
        assert!(
            aliases.get(composite_id).is_none(),
            "aliases must omit {composite_id}"
        );
    }

    let sw_wire = combined_cfg["soundMap"]["footstep_switch"]
        .as_object()
        .unwrap();
    assert_eq!(sw_wire["isSwitch"], true);
    assert_eq!(sw_wire["switchGroup"], "surface");
    assert_eq!(sw_wire["switches"]["0"], "wood_step");
    assert_eq!(sw_wire["defaultSwitch"], "wood_step");
    assert_eq!(sw_wire["hysteresis"], 0.1);
    assert!(!sw_wire.contains_key("busId"));

    let sct_wire = combined_cfg["soundMap"]["ambient_birds"]
        .as_object()
        .unwrap();
    assert_eq!(sct_wire["isScatterer"], true);
    assert_eq!(sct_wire["spawnRate"], serde_json::json!([200.0, 500.0]));
    assert_eq!(sct_wire["scatterDistance"], serde_json::json!([2.0, 10.0]));
    assert_eq!(sct_wire["maxPolyphony"], 3);
    assert_eq!(sct_wire["tail"], "bird_tail");
    assert!(!sct_wire.contains_key("busId"));
    assert!(!sct_wire.contains_key("sync"));

    // 2) Split JSON matches Combined soundMap identically.
    core.set_export_packaging_mode(ExportPackagingMode::SplitJson)
        .unwrap();
    let split_dir = tmp.path.join("out-split");
    core.export_wav_package_view(&split_dir).unwrap();
    let split_sound_map: Value =
        serde_json::from_str(&fs::read_to_string(split_dir.join("sound-map.json")).unwrap())
            .unwrap();
    assert_eq!(split_sound_map, combined_cfg["soundMap"]);

    // 3) ES TypeScript Barrel + opt-in SceneGridRegistry augmentation.
    core.update_export_config(ExportConfigUpdate {
        packaging_mode: PackagingModeOption::EsTypeScriptBarrel,
        asset_base_url: "assets".to_string(),
        emit_bank_id: false,
        emit_cli_handoff: false,
        emit_registry_augmentation: true,
        export_output_dir: None,
        ram_quota_mb: None,
        global_voice_limit: None,
        seed: None,
    })
    .unwrap();
    let ts_dir = tmp.path.join("out-ts");
    core.export_wav_package_view(&ts_dir).unwrap();
    let sound_map_ts = fs::read_to_string(ts_dir.join("SoundMap.ts")).unwrap();
    assert!(sound_map_ts.contains("\"isSwitch\": true"));
    assert!(sound_map_ts.contains("\"isScatterer\": true"));
    let index_ts = fs::read_to_string(ts_dir.join("index.ts")).unwrap();
    assert!(index_ts.contains("SoundIds: keyof typeof SoundMap;"));
}

#[test]
fn validation_rejects_missing_switch_or_scatterer_payload() {
    let mut proj = StudioProject::new("missing-payloads");
    proj.buses.insert("master".to_string(), BusConfig::new(1.0));
    proj.sounds.insert(
        "broken_sw".to_string(),
        SoundConfig {
            kind: SoundKind::Switch,
            bus_id: String::new(),
            asset_stem: String::new(),
            explicit_stem_mapping: false,
            manifest_priority: Default::default(),
            is_loop: None,
            variation: None,
            voice: None,
            cli_alias: None,
            ducking: None,
            tail: None,
            spatial: None,
            has_panner: None,
            container: None,
            layered: None,
            switch: None,
            scatterer: None,
            smart_loop: None,
            rtpc: BTreeMap::new(),
        },
    );
    proj.sounds.insert(
        "broken_sct".to_string(),
        SoundConfig {
            kind: SoundKind::Scatterer,
            bus_id: String::new(),
            asset_stem: String::new(),
            explicit_stem_mapping: false,
            manifest_priority: Default::default(),
            is_loop: None,
            variation: None,
            voice: None,
            cli_alias: None,
            ducking: None,
            tail: None,
            spatial: None,
            has_panner: None,
            container: None,
            layered: None,
            switch: None,
            scatterer: None,
            smart_loop: None,
            rtpc: BTreeMap::new(),
        },
    );
    proj.sounds
        .insert("leaf".to_string(), SoundConfig::leaf("master", "leaf"));
    proj.assets.insert(
        "leaf".to_string(),
        WavAssetSpec::new("leaf", 1.0, 1, 48_000),
    );
    proj.banks.insert(
        "core".to_string(),
        BankConfig::new(vec!["leaf".to_string()]),
    );

    let report = validate_project(&proj);
    assert!(
        report
            .errors()
            .any(|d| d.entity_id == "broken_sw" && d.code == DiagnosticCode::MissingCompositeConfig)
    );
    assert!(
        report.errors().any(
            |d| d.entity_id == "broken_sct" && d.code == DiagnosticCode::MissingCompositeConfig
        )
    );

    // Unused imports guard: ensure Layered/Container types in this file are exercised.
    let _ = OperationError::NoActiveProject;
    let _ = LayeredConfig::default();
}
