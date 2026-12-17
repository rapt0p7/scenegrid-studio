use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::Value;
use studio_core::StudioCore;
use studio_core::operations::{
    BankUpsertInput, BusSidechainConfig, BusUpsertInput, ContainerMode, ContainerSoundUpsertInput,
    ContainerSourceItem, DuckingTarget, EventActionInput, ExportConfigUpdate, LayerConfig,
    LayeredSoundUpsertInput, LeafSoundUpsertInput, OperationError, PackagingModeOption,
    SnapshotBusGainInput, SoundDuckingConfig,
};
use studio_core::scenegrid::model::{
    BankConfig, BusConfig, ContainerConfig, ExportPackagingMode, LayeredConfig, SoundConfig,
    SoundKind, StudioProject, VariationConfig, WavAssetSpec,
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
            "scenegrid-composite-test-{label}-{}-{nanos}",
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

fn build_clean_composite_core() -> StudioCore {
    let mut core = StudioCore::new();
    core.create_project("composite-clean");
    core.add_bus("master", BusConfig::new(1.0)).unwrap();
    let mut sfx = BusConfig::new(0.85);
    sfx.sends.insert("master".to_string(), 1.0);
    core.add_bus("sfx", sfx).unwrap();

    for stem in ["step_a", "step_b", "step_c", "thud"] {
        core.add_wav_asset(WavAssetSpec::new(stem, 0.5, 1, 48_000))
            .unwrap();
        core.add_sound(stem, SoundConfig::leaf("sfx", stem))
            .unwrap();
    }

    core.add_sound(
        "footsteps_rnd",
        SoundConfig::container(
            None,
            ContainerConfig {
                mode: ContainerMode::RandomNoRepeat,
                sources: vec![
                    ContainerSourceItem::SoundId("step_a".to_string()),
                    ContainerSourceItem::Weighted {
                        id: "step_b".to_string(),
                        weight: 2.5,
                    },
                    ContainerSourceItem::SoundId("step_c".to_string()),
                ],
                volume_range: None,
                pitch_range: None,
            },
        ),
    )
    .unwrap();

    core.add_sound(
        "heavy_impact",
        SoundConfig::layered(
            "sfx",
            LayeredConfig {
                layers: vec![
                    LayerConfig::new("step_a", 0.0, 1.0, 1.0),
                    LayerConfig::new("thud", 12.5, 1.0, 0.92),
                ],
            },
        ),
    )
    .unwrap();

    core.add_bank(
        "core",
        BankConfig::new(vec![
            "step_a".to_string(),
            "step_b".to_string(),
            "step_c".to_string(),
            "thud".to_string(),
            "heavy_impact".to_string(),
        ]),
    )
    .unwrap();

    core
}

#[test]
fn studio_json_roundtrip_for_container_layered_and_m1_m5_backward_compatibility() {
    let mut core = build_clean_composite_core();
    let mut routed_container = SoundConfig::container(
        Some("master".to_string()),
        ContainerConfig {
            mode: ContainerMode::Sequence,
            sources: vec![
                ContainerSourceItem::SoundId("step_a".to_string()),
                ContainerSourceItem::Weighted {
                    id: "step_b".to_string(),
                    weight: 1.5,
                },
            ],
            volume_range: Some([0.8, 1.0]),
            pitch_range: Some([0.95, 1.05]),
        },
    );
    routed_container.variation = Some(VariationConfig {
        pitch_var: Some(0.05),
        volume_var: None,
        random_offset: None,
    });
    core.add_sound("footsteps_seq", routed_container).unwrap();

    let saved = core.save_project_to_string().unwrap();
    let saved_json: Value = serde_json::from_str(&saved).unwrap();

    // Container without bus_id omits bus_id and asset_stem cleanly.
    let rnd_obj = saved_json["sounds"]["footsteps_rnd"].as_object().unwrap();
    assert_eq!(rnd_obj["kind"], "container");
    assert!(!rnd_obj.contains_key("bus_id"));
    assert!(!rnd_obj.contains_key("asset_stem"));
    assert_eq!(rnd_obj["container"]["mode"], "random_no_repeat");
    assert_eq!(rnd_obj["container"]["sources"][0], "step_a");
    assert_eq!(rnd_obj["container"]["sources"][1]["id"], "step_b");
    assert_eq!(rnd_obj["container"]["sources"][1]["weight"], 2.5);

    // Container with bus_id persists bus_id and omits asset_stem.
    let seq_obj = saved_json["sounds"]["footsteps_seq"].as_object().unwrap();
    assert_eq!(seq_obj["bus_id"], "master");
    assert!(!seq_obj.contains_key("asset_stem"));

    // Layered persists bus_id and all 4 layer fields, omitting asset_stem.
    let layered_obj = saved_json["sounds"]["heavy_impact"].as_object().unwrap();
    assert_eq!(layered_obj["kind"], "layered");
    assert_eq!(layered_obj["bus_id"], "sfx");
    assert!(!layered_obj.contains_key("asset_stem"));
    assert_eq!(layered_obj["layered"]["layers"][1]["delay"], 12.5);
    assert_eq!(layered_obj["layered"]["layers"][1]["volume"], 1.0);
    assert_eq!(layered_obj["layered"]["layers"][1]["rate"], 0.92);

    // Round-trip reload matches exactly.
    let mut reloaded = StudioCore::new();
    reloaded.open_project_from_str(&saved).unwrap();
    assert_eq!(reloaded.project().unwrap(), core.project().unwrap());

    // M1–M5 leaf fixture deserializes unchanged and re-serializes identically.
    let m1_fixture = include_str!("fixtures/minimal-valid/project.studio.json");
    let parsed_m1: StudioProject = serde_json::from_str(m1_fixture).unwrap();
    assert_eq!(parsed_m1.sounds["ping"].kind, SoundKind::Leaf);
    assert_eq!(parsed_m1.sounds["ping"].bus_id, "master");
    assert_eq!(parsed_m1.sounds["ping"].asset_stem, "ping");
    let reserialized_m1 = serde_json::to_value(&parsed_m1).unwrap();
    let expected_m1: Value = serde_json::from_str(m1_fixture).unwrap();
    assert_eq!(reserialized_m1, expected_m1);
}

#[test]
fn clean_container_and_layered_pass_preflight_with_zero_errors_and_zero_warnings() {
    let core = build_clean_composite_core();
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
fn container_validation_covers_errors_cycles_bank_exemption_and_quirk_warnings() {
    let mut core = build_clean_composite_core();

    // 1. Empty sources, missing source ref, non-positive weight, invalid ranges.
    core.add_sound(
        "empty_c",
        SoundConfig::container(
            None,
            ContainerConfig {
                mode: ContainerMode::Random,
                sources: vec![],
                volume_range: None,
                pitch_range: None,
            },
        ),
    )
    .unwrap();
    core.add_sound(
        "bad_c",
        SoundConfig::container(
            Some("missing_bus".to_string()),
            ContainerConfig {
                mode: ContainerMode::RandomNoRepeat,
                sources: vec![
                    ContainerSourceItem::SoundId("ghost_sound".to_string()),
                    ContainerSourceItem::Weighted {
                        id: "step_a".to_string(),
                        weight: 0.0,
                    },
                ],
                volume_range: Some([1.2, 0.5]),
                pitch_range: Some([f64::NAN, 1.0]),
            },
        ),
    )
    .unwrap();

    // 2. Direct self-cycle and multi-hop cycle (c_a -> c_b -> c_a).
    core.add_sound(
        "self_c",
        SoundConfig::container(
            None,
            ContainerConfig {
                mode: ContainerMode::Sequence,
                sources: vec![ContainerSourceItem::SoundId("self_c".to_string())],
                volume_range: None,
                pitch_range: None,
            },
        ),
    )
    .unwrap();
    core.add_sound(
        "cycle_a",
        SoundConfig::container(
            None,
            ContainerConfig {
                mode: ContainerMode::Sequence,
                sources: vec![ContainerSourceItem::SoundId("cycle_b".to_string())],
                volume_range: None,
                pitch_range: None,
            },
        ),
    )
    .unwrap();
    core.add_sound(
        "cycle_b",
        SoundConfig::container(
            None,
            ContainerConfig {
                mode: ContainerMode::Sequence,
                sources: vec![ContainerSourceItem::SoundId("cycle_a".to_string())],
                volume_range: None,
                pitch_range: None,
            },
        ),
    )
    .unwrap();

    let report = core.preflight_validate().unwrap();
    assert!(!report.is_valid());
    assert!(report.has_code(DiagnosticCode::EmptyContainerSources));
    assert!(report.has_code(DiagnosticCode::UnknownBusReference));
    assert!(report.has_code(DiagnosticCode::UnknownSoundReference));
    assert!(report.has_code(DiagnosticCode::InvalidContainerSourceWeight));
    assert!(report.has_code(DiagnosticCode::InvalidContainerRange));
    assert!(report.has_code(DiagnosticCode::CyclicSoundReference));

    let bad_c_two_source_warnings = report
        .warnings()
        .filter(|d| {
            d.entity_id == "bad_c"
                && d.code == DiagnosticCode::ContainerRandomNoRepeatTwoSourcesQuirk
        })
        .count();
    assert_eq!(bad_c_two_source_warnings, 1);

    // 3. Quirk warnings + cross-bank children warning + GhostDuckingRisk only when bus_id is set.
    let mut quirk_core = build_clean_composite_core();
    quirk_core
        .upsert_bus_from_input(BusUpsertInput {
            id: "ducked_bus".to_string(),
            gain: 1.0,
            send_target: Some("master".to_string()),
            send_gain: Some(1.0),
            filter: None,
            sidechain: Some(BusSidechainConfig { enabled: true }),
        })
        .unwrap();
    quirk_core
        .add_wav_asset(WavAssetSpec::new("other_step", 0.4, 1, 48_000))
        .unwrap();
    quirk_core
        .add_sound("other_step", SoundConfig::leaf("sfx", "other_step"))
        .unwrap();
    quirk_core
        .add_bank("aux_bank", BankConfig::new(vec!["other_step".to_string()]))
        .unwrap();
    quirk_core
        .upsert_snapshot_bus_gain(SnapshotBusGainInput {
            snapshot_id: "muted".to_string(),
            bus_id: "sfx".to_string(),
            gain: 0.0,
        })
        .unwrap();

    let mut busless_duck = SoundConfig::container(
        None,
        ContainerConfig {
            mode: ContainerMode::RandomNoRepeat,
            sources: vec![
                ContainerSourceItem::SoundId("step_a".to_string()),
                ContainerSourceItem::SoundId("other_step".to_string()),
            ],
            volume_range: Some([0.7, 1.0]),
            pitch_range: Some([0.9, 1.1]),
        },
    );
    busless_duck.ducking = Some(SoundDuckingConfig {
        target: Some(DuckingTarget::Single("ducked_bus".to_string())),
        intensity: Some(0.5),
    });
    busless_duck.tail = Some("thud".to_string());
    quirk_core.add_sound("busless_c", busless_duck).unwrap();

    let mut routed_duck = SoundConfig::container(
        Some("sfx".to_string()),
        ContainerConfig {
            mode: ContainerMode::Sequence,
            sources: vec![ContainerSourceItem::SoundId("step_a".to_string())],
            volume_range: None,
            pitch_range: None,
        },
    );
    routed_duck.ducking = Some(SoundDuckingConfig {
        target: Some(DuckingTarget::Single("ducked_bus".to_string())),
        intensity: Some(0.5),
    });
    quirk_core.add_sound("routed_c", routed_duck).unwrap();

    let quirk_report = quirk_core.preflight_validate().unwrap();
    assert!(
        quirk_report.is_valid(),
        "unexpected errors: {:?}",
        quirk_report.errors().collect::<Vec<_>>()
    );
    assert!(quirk_report.has_code(DiagnosticCode::ContainerCrossBankChildren));
    assert!(quirk_report.has_code(DiagnosticCode::ContainerRandomNoRepeatTwoSourcesQuirk));
    assert!(quirk_report.has_code(DiagnosticCode::ContainerUnusedRangeQuirk));
    assert!(quirk_report.has_code(DiagnosticCode::ContainerUnusedTailQuirk));

    let ghost_ids: Vec<&str> = quirk_report
        .warnings()
        .filter(|d| d.code == DiagnosticCode::GhostDuckingRisk)
        .map(|d| d.entity_id.as_str())
        .collect();
    assert_eq!(ghost_ids, vec!["routed_c"]);
}

#[test]
fn layered_validation_enforces_bank_membership_leaf_src_bounds_and_quirks() {
    let mut core = build_clean_composite_core();

    // 1. Layered in 0 banks -> SoundMissingFromBanks
    core.add_sound(
        "unbanked_layer",
        SoundConfig::layered(
            "sfx",
            LayeredConfig {
                layers: vec![LayerConfig::new("step_a", 0.0, 1.0, 1.0)],
            },
        ),
    )
    .unwrap();
    let r_unbanked = core.preflight_validate().unwrap();
    assert!(r_unbanked.errors().any(
        |d| d.code == DiagnosticCode::SoundMissingFromBanks && d.entity_id == "unbanked_layer"
    ));

    // 2. Layered in 2 banks -> SoundInMultipleBanks
    core.add_bank(
        "second_bank",
        BankConfig::new(vec!["unbanked_layer".to_string()]),
    )
    .unwrap();
    core.assign_sound_to_bank("core", "unbanked_layer").unwrap();
    let r_dup_bank = core.preflight_validate().unwrap();
    assert!(
        r_dup_bank
            .errors()
            .any(|d| d.code == DiagnosticCode::SoundInMultipleBanks
                && d.entity_id == "unbanked_layer")
    );

    // 3. Non-leaf layer.src, empty layers, invalid delay/volume/rate, unsupported leaf-only fields.
    let mut bad_core = build_clean_composite_core();
    bad_core
        .add_sound(
            "empty_l",
            SoundConfig::layered("sfx", LayeredConfig { layers: vec![] }),
        )
        .unwrap();
    let mut invalid_l = SoundConfig::layered(
        "sfx",
        LayeredConfig {
            layers: vec![
                LayerConfig::new("footsteps_rnd", -1.0, -0.5, 0.0),
                LayerConfig::new("missing_leaf", 0.0, 1.0, 1.0),
            ],
        },
    );
    invalid_l.tail = Some("step_a".to_string());
    invalid_l.is_loop = Some(true);
    bad_core.add_sound("invalid_l", invalid_l).unwrap();
    bad_core.assign_sound_to_bank("core", "empty_l").unwrap();
    bad_core.assign_sound_to_bank("core", "invalid_l").unwrap();

    let r_bad = bad_core.preflight_validate().unwrap();
    assert!(!r_bad.is_valid());
    assert!(r_bad.has_code(DiagnosticCode::EmptyLayeredLayers));
    assert!(r_bad.has_code(DiagnosticCode::LayeredNonManifestSource));
    assert!(r_bad.has_code(DiagnosticCode::UnknownSoundReference));
    assert!(r_bad.has_code(DiagnosticCode::InvalidLayerOption));
    assert!(r_bad.has_code(DiagnosticCode::InvalidSoundOption));

    // 4. Layered volume != 1.0 quirk warning + GhostDuckingRisk, while valid.
    let mut quirk_core = build_clean_composite_core();
    quirk_core
        .upsert_bus_from_input(BusUpsertInput {
            id: "music".to_string(),
            gain: 1.0,
            send_target: Some("master".to_string()),
            send_gain: Some(1.0),
            filter: None,
            sidechain: Some(BusSidechainConfig { enabled: true }),
        })
        .unwrap();
    quirk_core
        .upsert_snapshot_bus_gain(SnapshotBusGainInput {
            snapshot_id: "muted".to_string(),
            bus_id: "sfx".to_string(),
            gain: 0.0,
        })
        .unwrap();
    quirk_core
        .upsert_layered_sound_from_input(LayeredSoundUpsertInput {
            id: "vol_quirk_layer".to_string(),
            bus_id: "sfx".to_string(),
            bank_id: Some("core".to_string()),
            layers: vec![LayerConfig::new("step_a", 0.0, 0.75, 1.0)],
            ducking: Some(SoundDuckingConfig {
                target: Some(DuckingTarget::Single("music".to_string())),
                intensity: Some(0.4),
            }),
        })
        .unwrap();
    let r_quirk = quirk_core.preflight_validate().unwrap();
    assert!(r_quirk.is_valid());
    assert!(r_quirk.has_code(DiagnosticCode::LayeredUnusedVolumeQuirk));
    assert!(
        r_quirk
            .warnings()
            .any(|d| d.code == DiagnosticCode::GhostDuckingRisk && d.entity_id == "vol_quirk_layer")
    );
}

#[test]
fn deferred_smart_loop_remains_rejected_while_unconfigured_switch_scatterer_require_config() {
    let mut proj = StudioProject::new("deferred-check");
    proj.buses.insert("master".to_string(), BusConfig::new(1.0));
    for (id, kind, expected_code) in [
        (
            "sw",
            SoundKind::Switch,
            DiagnosticCode::MissingCompositeConfig,
        ),
        (
            "sc",
            SoundKind::Scatterer,
            DiagnosticCode::MissingCompositeConfig,
        ),
        (
            "sl",
            SoundKind::SmartLoop,
            DiagnosticCode::DeferredFeatureUnsupported,
        ),
    ] {
        let mut s = SoundConfig::leaf("master", "ping");
        s.kind = kind;
        proj.sounds.insert(id.to_string(), s);
        let report = validate_project(&proj);
        assert!(
            report
                .errors()
                .any(|d| d.code == expected_code && d.entity_id == id),
            "expected {expected_code:?} for {id} in {:?}",
            report.diagnostics
        );
        proj.sounds.remove(id);
    }
}

#[test]
fn safe_rename_updates_container_sources_layered_layers_bus_id_and_undoes_atomically() {
    let mut core = build_clean_composite_core();
    core.upsert_bus_from_input(BusUpsertInput {
        id: "duck_bus".to_string(),
        gain: 1.0,
        send_target: Some("master".to_string()),
        send_gain: Some(1.0),
        filter: None,
        sidechain: Some(BusSidechainConfig { enabled: true }),
    })
    .unwrap();
    core.upsert_container_sound_from_input(ContainerSoundUpsertInput {
        id: "combo_container".to_string(),
        bus_id: Some("sfx".to_string()),
        mode: ContainerMode::RandomNoRepeat,
        sources: vec![
            ContainerSourceItem::SoundId("step_a".to_string()),
            ContainerSourceItem::Weighted {
                id: "step_a".to_string(),
                weight: 3.0,
            },
            ContainerSourceItem::SoundId("step_b".to_string()),
        ],
        volume_range: None,
        pitch_range: None,
        pitch_var: None,
        volume_var: None,
        random_offset: None,
        ducking: Some(SoundDuckingConfig {
            target: Some(DuckingTarget::Single("duck_bus".to_string())),
            intensity: Some(0.5),
        }),
        tail: None,
    })
    .unwrap();
    core.upsert_layered_sound_from_input(LayeredSoundUpsertInput {
        id: "combo_layered".to_string(),
        bus_id: "sfx".to_string(),
        bank_id: Some("core".to_string()),
        layers: vec![
            LayerConfig::new("step_a", 0.0, 1.0, 1.0),
            LayerConfig::new("thud", 5.0, 1.0, 1.0),
        ],
        ducking: Some(SoundDuckingConfig {
            target: Some(DuckingTarget::Single("duck_bus".to_string())),
            intensity: Some(0.5),
        }),
    })
    .unwrap();

    // Renaming step_a -> step_alpha refactors Container.sources[] and Layered.layers[].src.
    let sound_rename = core.rename_sound("step_a", "step_alpha").unwrap();
    assert!(sound_rename.changed);
    assert!(
        sound_rename
            .updated_locations
            .contains(&"sounds.combo_container.container.sources[0]".to_string())
    );
    assert!(
        sound_rename
            .updated_locations
            .contains(&"sounds.combo_container.container.sources[1]".to_string())
    );
    assert!(
        sound_rename
            .updated_locations
            .contains(&"sounds.combo_layered.layered.layers[0].src".to_string())
    );

    // Renaming composite sound itself must NOT set explicit_stem_mapping on composites.
    let comp_rename = core
        .rename_sound("combo_container", "combo_container_v2")
        .unwrap();
    assert!(comp_rename.changed);
    let renamed_comp = &core.project().unwrap().sounds["combo_container_v2"];
    assert!(!renamed_comp.explicit_stem_mapping);
    assert!(renamed_comp.asset_stem.is_empty());

    // Renaming sfx -> combat_sfx updates Leaf, Container (when bus_id set), and Layered.
    // Bus-less footsteps_rnd stays bus-less.
    let bus_rename = core.rename_bus("sfx", "combat_sfx").unwrap();
    assert!(bus_rename.changed);
    assert!(
        bus_rename
            .updated_locations
            .contains(&"sounds.combo_container_v2.bus_id".to_string())
    );
    assert!(
        bus_rename
            .updated_locations
            .contains(&"sounds.combo_layered.bus_id".to_string())
    );
    assert!(
        core.project().unwrap().sounds["footsteps_rnd"]
            .bus_id
            .is_empty()
    );

    // Renaming duck_bus -> duck_target updates composite ducking targets too.
    let duck_rename = core.rename_bus("duck_bus", "duck_target").unwrap();
    assert!(
        duck_rename
            .updated_locations
            .contains(&"sounds.combo_container_v2.ducking.target".to_string())
    );
    assert!(
        duck_rename
            .updated_locations
            .contains(&"sounds.combo_layered.ducking.target".to_string())
    );

    let report = core.preflight_validate().unwrap();
    assert!(report.is_valid(), "errors: {:?}", report.diagnostics);

    // Single-step Undo/Redo restores duck_bus cleanly.
    let undone = core.undo().unwrap();
    assert_eq!(
        undone.action_label,
        "Rename bus 'duck_bus' -> 'duck_target'"
    );
    assert_eq!(
        core.project().unwrap().sounds["combo_layered"]
            .ducking
            .as_ref()
            .and_then(|d| d.target.as_ref()),
        Some(&DuckingTarget::Single("duck_bus".to_string()))
    );
    let redone = core.redo().unwrap();
    assert_eq!(
        redone.action_label,
        "Rename bus 'duck_bus' -> 'duck_target'"
    );
    assert_eq!(
        core.project().unwrap().sounds["combo_layered"]
            .ducking
            .as_ref()
            .and_then(|d| d.target.as_ref()),
        Some(&DuckingTarget::Single("duck_target".to_string()))
    );
}

#[test]
fn exports_emit_container_and_layered_and_exclude_them_from_manifest_sizes_and_aliases() {
    let ws = TempDirGuard::new("export");
    let mut core = StudioCore::new();
    core.create_project("composite-export");
    core.set_project_dir(&ws.path);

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

    for stem in ["step_a", "step_b", "step_c", "thud"] {
        let wav_path = ws.path.join("wavs").join(format!("{stem}.wav"));
        write_pcm_wav(&wav_path, 24_000, 1, 48_000);
        core.upsert_leaf_sound_from_input(LeafSoundUpsertInput {
            id: stem.to_string(),
            bus_id: "sfx".to_string(),
            asset_stem: None,
            source_path: Some(format!("wavs/{stem}.wav")),
            bank_id: Some("core".to_string()),
            manifest_priority_high: false,
            is_loop: false,
            pitch_var: None,
            volume_var: None,
            random_offset: None,
            voice_priority: None,
            voice_virtualization: None,
            chunk_is_looping: false,
            ducking: None,
            tail: None,
            spatial: None,
            has_panner: None,
        })
        .unwrap();
    }

    core.upsert_container_sound_from_input(ContainerSoundUpsertInput {
        id: "footsteps".to_string(),
        bus_id: None,
        mode: ContainerMode::RandomNoRepeat,
        sources: vec![
            ContainerSourceItem::SoundId("step_a".to_string()),
            ContainerSourceItem::Weighted {
                id: "step_b".to_string(),
                weight: 2.0,
            },
            ContainerSourceItem::SoundId("step_c".to_string()),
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
        id: "heavy_hit".to_string(),
        bus_id: "sfx".to_string(),
        bank_id: Some("core".to_string()),
        layers: vec![
            LayerConfig::new("step_a", 0.0, 1.0, 1.0),
            LayerConfig::new("thud", 15.0, 1.0, 0.95),
        ],
        ducking: None,
    })
    .unwrap();

    core.append_event_action(EventActionInput {
        event_id: "play_footsteps".to_string(),
        action_type: "play".to_string(),
        target: "footsteps".to_string(),
        ..EventActionInput::default()
    })
    .unwrap();
    core.append_event_action(EventActionInput {
        event_id: "play_heavy_hit".to_string(),
        action_type: "play".to_string(),
        target: "heavy_hit".to_string(),
        ..EventActionInput::default()
    })
    .unwrap();

    // 1. Combined JSON + CLI aliases.json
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

    let combined_dir = ws.path.join("out-combined");
    core.export_wav_package(&combined_dir).unwrap();
    let combined: Value = serde_json::from_str(
        &fs::read_to_string(combined_dir.join("scenegrid.config.json")).unwrap(),
    )
    .unwrap();
    let aliases: Value =
        serde_json::from_str(&fs::read_to_string(combined_dir.join("aliases.json")).unwrap())
            .unwrap();

    // Zero Container/Layered entries in manifest, precalculatedSizes, and aliases.
    for composite_id in ["footsteps", "heavy_hit"] {
        assert!(combined["manifest"].get(composite_id).is_none());
        assert!(combined["precalculatedSizes"].get(composite_id).is_none());
        assert!(aliases.get(composite_id).is_none());
    }
    assert_eq!(combined["manifest"].as_object().unwrap().len(), 4);
    assert_eq!(combined["precalculatedSizes"].as_object().unwrap().len(), 4);
    assert_eq!(aliases.as_object().unwrap().len(), 4);

    // Container in soundMap + omitted from banks.
    assert_eq!(combined["soundMap"]["footsteps"]["isContainer"], true);
    assert_eq!(
        combined["soundMap"]["footsteps"]["mode"],
        "random_no_repeat"
    );
    assert!(combined["soundMap"]["footsteps"].get("busId").is_none());
    assert_eq!(combined["soundMap"]["footsteps"]["sources"][0], "step_a");
    assert_eq!(
        combined["soundMap"]["footsteps"]["sources"][1]["id"],
        "step_b"
    );
    assert_eq!(
        combined["soundMap"]["footsteps"]["sources"][1]["weight"],
        2.0
    );
    assert!(
        !combined["banks"]["core"]["sounds"]
            .as_array()
            .unwrap()
            .iter()
            .any(|v| v == "footsteps")
    );

    // Layered in soundMap + present in 1 bank.
    assert_eq!(combined["soundMap"]["heavy_hit"]["isLayered"], true);
    assert_eq!(combined["soundMap"]["heavy_hit"]["busId"], "sfx");
    assert_eq!(
        combined["soundMap"]["heavy_hit"]["layers"][1]["src"],
        "thud"
    );
    assert_eq!(
        combined["soundMap"]["heavy_hit"]["layers"][1]["delay"],
        15.0
    );
    assert_eq!(
        combined["soundMap"]["heavy_hit"]["layers"][1]["volume"],
        1.0
    );
    assert_eq!(combined["soundMap"]["heavy_hit"]["layers"][1]["rate"], 0.95);
    assert!(
        combined["banks"]["core"]["sounds"]
            .as_array()
            .unwrap()
            .iter()
            .any(|v| v == "heavy_hit")
    );

    // 2. Split JSON sound-map.json matches combined soundMap identically.
    core.set_export_packaging_mode(ExportPackagingMode::SplitJson)
        .unwrap();
    let split_dir = ws.path.join("out-split");
    core.export_wav_package(&split_dir).unwrap();
    let split_sound_map: Value =
        serde_json::from_str(&fs::read_to_string(split_dir.join("sound-map.json")).unwrap())
            .unwrap();
    let split_manifest: Value =
        serde_json::from_str(&fs::read_to_string(split_dir.join("sound-manifest.json")).unwrap())
            .unwrap();
    assert_eq!(split_sound_map, combined["soundMap"]);
    assert_eq!(split_manifest, combined["manifest"]);

    // 3. TS Barrel SoundMap.ts matches combined soundMap identically.
    core.set_export_packaging_mode(ExportPackagingMode::EsTypeScriptBarrel)
        .unwrap();
    let ts_dir = ws.path.join("out-ts");
    core.export_wav_package(&ts_dir).unwrap();
    let ts_sound_map = fs::read_to_string(ts_dir.join("SoundMap.ts")).unwrap();
    assert!(ts_sound_map.starts_with("export default "));
    assert!(ts_sound_map.ends_with(" as const;\n"));
    let stripped = ts_sound_map
        .strip_prefix("export default ")
        .unwrap()
        .strip_suffix(" as const;\n")
        .unwrap();
    let ts_json: Value = serde_json::from_str(stripped).unwrap();
    assert_eq!(ts_json, combined["soundMap"]);

    // Verify helper OperationError::NoActiveProject contract on upsert methods when closed.
    core.close_project();
    let no_proj = core.upsert_container_sound_from_input(ContainerSoundUpsertInput {
        id: "c".to_string(),
        bus_id: None,
        mode: ContainerMode::Random,
        sources: vec![],
        volume_range: None,
        pitch_range: None,
        pitch_var: None,
        volume_var: None,
        random_offset: None,
        ducking: None,
        tail: None,
    });
    std::assert_matches!(no_proj, Err(OperationError::NoActiveProject));

    let _ = core;
    let _ = BankUpsertInput {
        id: String::new(),
        sounds: vec![],
    };
}
