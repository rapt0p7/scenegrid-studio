//! Integration tests for M3.4a leaf sound `ducking`, `tail`, `spatial`, and `hasPanner`
//! (+ `DuckingTargetRule`, `GhostDuckingRule`, `SpatialSettingsRule`, and `tail` validation).

use std::path::PathBuf;

use serde_json::Value;
use studio_core::StudioCore;
use studio_core::operations::LeafSoundUpsertInput;
use studio_core::scenegrid::model::{
    BankConfig, BusConfig, BusSidechainConfig, DuckingTarget, ExportPackagingMode,
    SnapshotBusConfig, SnapshotConfig, SoundConfig, SoundDuckingConfig, SpatialConfig,
    SpatialDistanceModel, SpatialPanningModel, SpatialSetting, WavAssetSpec,
};
use studio_core::scenegrid::validation::{DiagnosticCode, DiagnosticSeverity, EntityType};

fn fixture_path(relative: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join(relative)
}

fn base_project_core() -> StudioCore {
    let mut core = StudioCore::new();
    core.create_project("m3-leaf-sound-features");

    core.add_bus("master", BusConfig::new(1.0)).unwrap();

    let mut music = BusConfig::new(0.8);
    music.sends.insert("master".to_string(), 1.0);
    music.sidechain = Some(BusSidechainConfig { enabled: true });
    core.add_bus("music", music).unwrap();

    let mut ambience = BusConfig::new(0.7);
    ambience.sends.insert("master".to_string(), 1.0);
    ambience.sidechain = Some(BusSidechainConfig { enabled: true });
    core.add_bus("ambience", ambience).unwrap();

    let mut sfx = BusConfig::new(0.9);
    sfx.sends.insert("master".to_string(), 1.0);
    core.add_bus("sfx", sfx).unwrap();

    for stem in ["impact", "impact_tail", "vo_line", "amb_bed", "ui_click"] {
        core.add_wav_asset(WavAssetSpec::new(stem, 1.0, 1, 48_000))
            .unwrap();
    }

    core.add_sound("impact_tail", SoundConfig::leaf("sfx", "impact_tail"))
        .unwrap();
    core.add_sound("impact", SoundConfig::leaf("sfx", "impact"))
        .unwrap();
    core.add_bank(
        "core",
        BankConfig::new(vec!["impact".to_string(), "impact_tail".to_string()]),
    )
    .unwrap();
    core
}

#[test]
fn studio_json_round_trip_preserves_m1_m2_compat_and_new_leaf_sound_fields() {
    for fixture in [
        "minimal-valid/project.studio.json",
        "multi-bus-basic/project.studio.json",
    ] {
        let mut core = StudioCore::new();
        core.open_project_file(fixture_path(fixture)).unwrap();
        let project = core.project().unwrap();
        for sound in project.sounds.values() {
            assert_eq!(sound.ducking, None);
            assert_eq!(sound.tail, None);
            assert_eq!(sound.spatial, None);
            assert_eq!(sound.has_panner, None);
        }

        let saved_json: Value =
            serde_json::from_str(&core.save_project_to_string().unwrap()).unwrap();
        let sounds_obj = saved_json["sounds"].as_object().unwrap();
        for sound_val in sounds_obj.values() {
            let obj = sound_val.as_object().unwrap();
            assert!(!obj.contains_key("ducking"));
            assert!(!obj.contains_key("tail"));
            assert!(!obj.contains_key("spatial"));
            assert!(!obj.contains_key("has_panner"));
        }
    }

    let mut core = base_project_core();

    // Sound 1: single ducking target + intensity + tail + structured spatial + has_panner: Some(false)
    let mut impact = SoundConfig::leaf("sfx", "impact");
    impact.ducking = Some(SoundDuckingConfig {
        target: Some(DuckingTarget::Single("music".to_string())),
        intensity: Some(0.65),
    });
    impact.tail = Some("impact_tail".to_string());
    impact.spatial = Some(SpatialSetting::Config(SpatialConfig {
        distance_model: Some(SpatialDistanceModel::Exponential),
        panning_model: Some(SpatialPanningModel::Hrtf),
        ref_distance: Some(1.5),
        max_distance: Some(120.0),
        rolloff_factor: Some(1.2),
    }));
    impact.has_panner = Some(false);
    core.update_sound("impact", impact).unwrap();

    // Sound 2: multi-target ducking + omitted intensity + spatial: Bool(true) + has_panner: None
    let mut vo_line = SoundConfig::leaf("sfx", "vo_line");
    vo_line.ducking = Some(SoundDuckingConfig {
        target: Some(DuckingTarget::Multiple(vec![
            "music".to_string(),
            "ambience".to_string(),
        ])),
        intensity: None,
    });
    vo_line.spatial = Some(SpatialSetting::Bool(true));
    core.add_sound("vo_line", vo_line).unwrap();
    core.assign_sound_to_bank("core", "vo_line").unwrap();

    // Sound 3: omitted ducking.target + spatial: Bool(false) + has_panner: Some(true)
    let mut ui_click = SoundConfig::leaf("sfx", "ui_click");
    ui_click.ducking = Some(SoundDuckingConfig {
        target: None,
        intensity: Some(0.5),
    });
    ui_click.spatial = Some(SpatialSetting::Bool(false));
    ui_click.has_panner = Some(true);
    core.add_sound("ui_click", ui_click).unwrap();
    core.assign_sound_to_bank("core", "ui_click").unwrap();

    // Sound 4: partial SpatialConfig
    let mut amb_bed = SoundConfig::leaf("ambience", "amb_bed");
    amb_bed.spatial = Some(SpatialSetting::Config(SpatialConfig {
        distance_model: Some(SpatialDistanceModel::Linear),
        panning_model: Some(SpatialPanningModel::Equalpower),
        ref_distance: None,
        max_distance: None,
        rolloff_factor: None,
    }));
    core.add_sound("amb_bed", amb_bed).unwrap();
    core.assign_sound_to_bank("core", "amb_bed").unwrap();

    let saved = core.save_project_to_string().unwrap();
    let saved_json: Value = serde_json::from_str(&saved).unwrap();
    assert_eq!(
        saved_json["sounds"]["impact"]["spatial"]["panning_model"],
        "HRTF"
    );
    assert_eq!(
        saved_json["sounds"]["amb_bed"]["spatial"]["panning_model"],
        "equalpower"
    );
    assert_eq!(saved_json["sounds"]["vo_line"]["spatial"], true);
    assert_eq!(saved_json["sounds"]["ui_click"]["spatial"], false);
    assert_eq!(saved_json["sounds"]["ui_click"]["has_panner"], true);

    let mut reopened = StudioCore::new();
    reopened.open_project_from_str(&saved).unwrap();
    assert_eq!(reopened.project(), core.project());
}

#[test]
fn deserialization_rejects_malformed_spatial_and_ducking_json() {
    let invalid_sounds = [
        r#"{"bus_id":"sfx","asset_stem":"tone","spatial":["bad"]}"#,
        r#"{"bus_id":"sfx","asset_stem":"tone","spatial":"true"}"#,
        r#"{"bus_id":"sfx","asset_stem":"tone","spatial":{"distance_model":"cubic"}}"#,
        r#"{"bus_id":"sfx","asset_stem":"tone","spatial":{"panning_model":"hrtf"}}"#,
        r#"{"bus_id":"sfx","asset_stem":"tone","ducking":{"target":123}}"#,
        r#"{"bus_id":"sfx","asset_stem":"tone","ducking":{"target":[123]}}"#,
    ];

    for raw in invalid_sounds {
        let res: Result<SoundConfig, _> = serde_json::from_str(raw);
        assert!(
            res.is_err(),
            "expected malformed sound JSON to fail deserialization: {raw}"
        );
    }
}

#[test]
fn service_operations_expose_and_normalize_leaf_sound_fields() {
    let mut core = base_project_core();

    core.upsert_leaf_sound_from_input(LeafSoundUpsertInput {
        id: "vo_line".to_string(),
        bus_id: "sfx".to_string(),
        asset_stem: Some("vo_line".to_string()),
        source_path: None,
        bank_id: Some("core".to_string()),
        manifest_priority_high: false,
        is_loop: false,
        pitch_var: None,
        volume_var: None,
        random_offset: None,
        voice_priority: None,
        voice_virtualization: None,
        chunk_is_looping: false,
        ducking: Some(SoundDuckingConfig {
            target: Some(DuckingTarget::Multiple(vec![
                " music ".to_string(),
                " ambience ".to_string(),
            ])),
            intensity: Some(0.5),
        }),
        tail: Some("  impact_tail  ".to_string()),
        spatial: Some(SpatialSetting::Config(SpatialConfig {
            distance_model: Some(SpatialDistanceModel::Inverse),
            panning_model: Some(SpatialPanningModel::Hrtf),
            ref_distance: Some(2.0),
            max_distance: Some(200.0),
            rolloff_factor: Some(1.0),
        })),
        has_panner: Some(true),
    })
    .unwrap();

    // Blank tail normalizes to None.
    core.upsert_leaf_sound_from_input(LeafSoundUpsertInput {
        id: "ui_click".to_string(),
        bus_id: "sfx".to_string(),
        asset_stem: Some("ui_click".to_string()),
        source_path: None,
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
        tail: Some("   ".to_string()),
        spatial: Some(SpatialSetting::Bool(false)),
        has_panner: Some(true),
    })
    .unwrap();

    let view = core.project_snapshot_view().unwrap();
    let vo_view = view.sounds.iter().find(|s| s.id == "vo_line").unwrap();
    assert_eq!(
        vo_view.ducking,
        Some(SoundDuckingConfig {
            target: Some(DuckingTarget::Multiple(vec![
                "music".to_string(),
                "ambience".to_string(),
            ])),
            intensity: Some(0.5),
        })
    );
    assert_eq!(vo_view.tail.as_deref(), Some("impact_tail"));
    assert_eq!(
        vo_view.spatial,
        Some(SpatialSetting::Config(SpatialConfig {
            distance_model: Some(SpatialDistanceModel::Inverse),
            panning_model: Some(SpatialPanningModel::Hrtf),
            ref_distance: Some(2.0),
            max_distance: Some(200.0),
            rolloff_factor: Some(1.0),
        }))
    );
    assert_eq!(vo_view.has_panner, Some(true));

    let ui_view = view.sounds.iter().find(|s| s.id == "ui_click").unwrap();
    assert_eq!(ui_view.tail, None);
    assert_eq!(ui_view.spatial, Some(SpatialSetting::Bool(false)));
    assert_eq!(ui_view.has_panner, Some(true));
}

#[test]
fn preflight_validates_ducking_target_rule() {
    // Positive: valid single target, valid multi-target with intensity=1.0 or None,
    // self-ducking on sidechain-enabled bus, empty Multiple(vec![]), omitted target.
    let mut valid = base_project_core();
    let mut impact = SoundConfig::leaf("sfx", "impact");
    impact.ducking = Some(SoundDuckingConfig {
        target: Some(DuckingTarget::Single("music".to_string())),
        intensity: Some(0.4),
    });
    valid.update_sound("impact", impact).unwrap();

    let mut self_duck = SoundConfig::leaf("music", "vo_line");
    self_duck.ducking = Some(SoundDuckingConfig {
        target: Some(DuckingTarget::Single("music".to_string())),
        intensity: Some(0.8),
    });
    valid.add_sound("vo_line", self_duck).unwrap();
    valid.assign_sound_to_bank("core", "vo_line").unwrap();

    let mut multi_default = SoundConfig::leaf("sfx", "amb_bed");
    multi_default.ducking = Some(SoundDuckingConfig {
        target: Some(DuckingTarget::Multiple(vec![
            "music".to_string(),
            "ambience".to_string(),
        ])),
        intensity: None,
    });
    valid.add_sound("amb_bed", multi_default).unwrap();
    valid.assign_sound_to_bank("core", "amb_bed").unwrap();

    let mut empty_target = SoundConfig::leaf("sfx", "ui_click");
    empty_target.ducking = Some(SoundDuckingConfig {
        target: Some(DuckingTarget::Multiple(vec![])),
        intensity: Some(1.0),
    });
    valid.add_sound("ui_click", empty_target).unwrap();
    valid.assign_sound_to_bank("core", "ui_click").unwrap();

    let valid_report = valid.preflight_validate().unwrap();
    assert!(
        valid_report.is_valid(),
        "unexpected errors: {valid_report:?}"
    );
    assert_eq!(valid_report.warnings().count(), 0);

    // Negative 1: unknown bus (Single)
    let mut unknown_single = base_project_core();
    let mut s = SoundConfig::leaf("sfx", "impact");
    s.ducking = Some(SoundDuckingConfig {
        target: Some(DuckingTarget::Single("missing_bus".to_string())),
        intensity: None,
    });
    unknown_single.update_sound("impact", s).unwrap();
    let report = unknown_single.preflight_validate().unwrap();
    assert!(!report.is_valid());
    let errs: Vec<_> = report.errors().collect();
    assert_eq!(errs.len(), 1);
    assert_eq!(errs[0].code, DiagnosticCode::UnknownBusReference);
    assert_eq!(errs[0].entity_type, EntityType::Sound);
    assert_eq!(errs[0].entity_id, "impact");
    assert_eq!(errs[0].field_path, "sounds.impact.ducking.target");

    // Negative 2: bus without sidechain.enabled (None and Some(enabled: false)) in Multiple
    let mut sidechain_off = base_project_core();
    let mut disabled_bus = BusConfig::new(0.75);
    disabled_bus.sidechain = Some(BusSidechainConfig { enabled: false });
    sidechain_off.add_bus("disabled_sc", disabled_bus).unwrap();

    let mut s = SoundConfig::leaf("sfx", "impact");
    s.ducking = Some(SoundDuckingConfig {
        target: Some(DuckingTarget::Multiple(vec![
            "music".to_string(),
            "master".to_string(),
            "disabled_sc".to_string(),
        ])),
        intensity: None,
    });
    sidechain_off.update_sound("impact", s).unwrap();
    let report = sidechain_off.preflight_validate().unwrap();
    assert!(!report.is_valid());
    let errs: Vec<_> = report.errors().collect();
    assert_eq!(errs.len(), 2);
    assert_eq!(errs[0].code, DiagnosticCode::DuckingTargetSidechainDisabled);
    assert_eq!(errs[0].field_path, "sounds.impact.ducking.target[1]");
    assert_eq!(errs[1].code, DiagnosticCode::DuckingTargetSidechainDisabled);
    assert_eq!(errs[1].field_path, "sounds.impact.ducking.target[2]");

    // Negative 3: invalid intensity (negative, NaN, Infinity)
    for bad_intensity in [-0.1, f64::NAN, f64::INFINITY] {
        let mut core = base_project_core();
        let mut s = SoundConfig::leaf("sfx", "impact");
        s.ducking = Some(SoundDuckingConfig {
            target: Some(DuckingTarget::Single("music".to_string())),
            intensity: Some(bad_intensity),
        });
        core.update_sound("impact", s).unwrap();
        let report = core.preflight_validate().unwrap();
        assert!(!report.is_valid());
        assert!(
            report.has_code_for_entity(DiagnosticCode::InvalidDuckingConfig, EntityType::Sound)
        );
    }

    // Studio Warning: multi-target ducking with non-1.0 intensity (valid export, non-blocking warning)
    let mut multi_quirk = base_project_core();
    let mut s = SoundConfig::leaf("sfx", "impact");
    s.ducking = Some(SoundDuckingConfig {
        target: Some(DuckingTarget::Multiple(vec![
            "music".to_string(),
            "ambience".to_string(),
        ])),
        intensity: Some(0.5),
    });
    multi_quirk.update_sound("impact", s).unwrap();
    let quirk_report = multi_quirk.preflight_validate().unwrap();
    assert!(quirk_report.is_valid());
    let warnings: Vec<_> = quirk_report.warnings().collect();
    assert_eq!(warnings.len(), 1);
    assert_eq!(
        warnings[0].code,
        DiagnosticCode::DuckingMultiTargetIntensityQuirk
    );
}

#[test]
fn preflight_validates_ghost_ducking_rule_warnings() {
    // 1. Explicit target + snapshot bus gain == 0 -> Warning (NOT Error)
    let mut core = base_project_core();
    let mut s = SoundConfig::leaf("sfx", "impact");
    s.ducking = Some(SoundDuckingConfig {
        target: Some(DuckingTarget::Single("music".to_string())),
        intensity: Some(0.8),
    });
    core.update_sound("impact", s).unwrap();

    let mut snap = SnapshotConfig::default();
    snap.buses
        .insert("sfx".to_string(), SnapshotBusConfig::new(0.0));
    core.add_snapshot("muted_sfx", snap).unwrap();

    let report = core.preflight_validate().unwrap();
    assert!(report.is_valid(), "GhostDuckingRule must be Warning only");
    let warnings: Vec<_> = report.warnings().collect();
    assert_eq!(warnings.len(), 1);
    assert_eq!(warnings[0].severity, DiagnosticSeverity::Warning);
    assert_eq!(warnings[0].code, DiagnosticCode::GhostDuckingRisk);
    assert_eq!(warnings[0].entity_type, EntityType::Sound);
    assert_eq!(warnings[0].entity_id, "impact");
    assert_eq!(warnings[0].field_path, "sounds.impact.ducking");

    // 2. Omitted ducking.target (ducking: {}) still triggers GhostDuckingRule
    let mut omitted_target = base_project_core();
    let mut s = SoundConfig::leaf("sfx", "impact");
    s.ducking = Some(SoundDuckingConfig::default());
    omitted_target.update_sound("impact", s).unwrap();
    let mut snap = SnapshotConfig::default();
    snap.buses
        .insert("sfx".to_string(), SnapshotBusConfig::new(0.0));
    omitted_target.add_snapshot("muted_sfx", snap).unwrap();
    let report = omitted_target.preflight_validate().unwrap();
    assert!(report.is_valid());
    assert!(report.has_code_for_entity(DiagnosticCode::GhostDuckingRisk, EntityType::Sound));

    // 3. Base bus gain == 0.0 and snapshot has empty buses: {} -> falls back to base bus gain 0.0 -> Warning
    let mut base_zero = base_project_core();
    let mut zero_sfx = BusConfig::new(0.0);
    zero_sfx.sends.insert("master".to_string(), 1.0);
    base_zero.update_bus("sfx", zero_sfx).unwrap();
    let mut s = SoundConfig::leaf("sfx", "impact");
    s.ducking = Some(SoundDuckingConfig {
        target: Some(DuckingTarget::Single("music".to_string())),
        intensity: None,
    });
    base_zero.update_sound("impact", s).unwrap();
    base_zero
        .add_snapshot("empty_snap", SnapshotConfig::default())
        .unwrap();
    let report = base_zero.preflight_validate().unwrap();
    assert!(report.is_valid());
    assert!(report.has_code_for_entity(DiagnosticCode::GhostDuckingRisk, EntityType::Sound));

    // 4. Snapshot overrides base gain 0.0 to > 0.0 -> NO warning
    let mut unmuted_snap = SnapshotConfig::default();
    unmuted_snap
        .buses
        .insert("sfx".to_string(), SnapshotBusConfig::new(0.5));
    base_zero
        .update_snapshot("empty_snap", unmuted_snap)
        .unwrap();
    let report = base_zero.preflight_validate().unwrap();
    assert!(report.is_valid());
    assert_eq!(report.warnings().count(), 0);

    // 5. Sound without ducking -> NO warning even when bus gain == 0.0
    let mut no_duck = base_project_core();
    let mut snap = SnapshotConfig::default();
    snap.buses
        .insert("sfx".to_string(), SnapshotBusConfig::new(0.0));
    no_duck.add_snapshot("muted_sfx", snap).unwrap();
    let report = no_duck.preflight_validate().unwrap();
    assert!(report.is_valid());
    assert_eq!(report.warnings().count(), 0);

    // 6. Base bus gain == 0.0 with NO snapshots -> NO warning (matches GhostDuckingRule early return)
    let mut no_snaps = base_project_core();
    let mut zero_sfx = BusConfig::new(0.0);
    zero_sfx.sends.insert("master".to_string(), 1.0);
    no_snaps.update_bus("sfx", zero_sfx).unwrap();
    let mut s = SoundConfig::leaf("sfx", "impact");
    s.ducking = Some(SoundDuckingConfig {
        target: Some(DuckingTarget::Single("music".to_string())),
        intensity: None,
    });
    no_snaps.update_sound("impact", s).unwrap();
    let report = no_snaps.preflight_validate().unwrap();
    assert!(report.is_valid());
    assert_eq!(report.warnings().count(), 0);
}

#[test]
fn preflight_validates_sound_tail_references() {
    // Valid chain: impact -> impact_tail -> tail_echo
    let mut valid = base_project_core();
    valid
        .add_sound("tail_echo", SoundConfig::leaf("sfx", "ui_click"))
        .unwrap();
    valid.assign_sound_to_bank("core", "tail_echo").unwrap();

    let mut impact_tail = SoundConfig::leaf("sfx", "impact_tail");
    impact_tail.tail = Some("tail_echo".to_string());
    valid.update_sound("impact_tail", impact_tail).unwrap();

    let mut impact = SoundConfig::leaf("sfx", "impact");
    impact.tail = Some("impact_tail".to_string());
    valid.update_sound("impact", impact).unwrap();

    let report = valid.preflight_validate().unwrap();
    assert!(report.is_valid(), "unexpected errors: {report:?}");
    assert_eq!(report.warnings().count(), 0);

    // Unknown tail target -> Error
    let mut unknown = base_project_core();
    let mut s = SoundConfig::leaf("sfx", "impact");
    s.tail = Some("missing_tail".to_string());
    unknown.update_sound("impact", s).unwrap();
    let report = unknown.preflight_validate().unwrap();
    assert!(!report.is_valid());
    assert!(report.has_code_for_entity(DiagnosticCode::UnknownSoundReference, EntityType::Sound));

    // Self-tail -> Error
    let mut self_tail = base_project_core();
    let mut s = SoundConfig::leaf("sfx", "impact");
    s.tail = Some("impact".to_string());
    self_tail.update_sound("impact", s).unwrap();
    let report = self_tail.preflight_validate().unwrap();
    assert!(!report.is_valid());
    assert!(report.has_code_for_entity(DiagnosticCode::SelfSoundTail, EntityType::Sound));

    // Empty tail string -> Error
    let mut empty_tail = base_project_core();
    let mut s = SoundConfig::leaf("sfx", "impact");
    s.tail = Some(String::new());
    empty_tail.update_sound("impact", s).unwrap();
    let report = empty_tail.preflight_validate().unwrap();
    assert!(!report.is_valid());
    assert!(report.has_code_for_entity(DiagnosticCode::EmptyIdentifier, EntityType::Sound));
}

#[test]
fn preflight_validates_spatial_settings_rule_and_has_panner() {
    // Positive boundary cases + hasPanner alone + spatial(false) with hasPanner(true)
    let mut valid = base_project_core();

    let mut min_bounds = SoundConfig::leaf("sfx", "impact");
    min_bounds.spatial = Some(SpatialSetting::Config(SpatialConfig {
        distance_model: Some(SpatialDistanceModel::Linear),
        panning_model: Some(SpatialPanningModel::Equalpower),
        ref_distance: Some(0.1),
        max_distance: Some(0.1),
        rolloff_factor: Some(0.0),
    }));
    valid.update_sound("impact", min_bounds).unwrap();

    let mut max_bounds = SoundConfig::leaf("sfx", "impact_tail");
    max_bounds.spatial = Some(SpatialSetting::Config(SpatialConfig {
        distance_model: Some(SpatialDistanceModel::Exponential),
        panning_model: Some(SpatialPanningModel::Hrtf),
        ref_distance: Some(10_000.0),
        max_distance: Some(100_000.0),
        rolloff_factor: Some(10.0),
    }));
    valid.update_sound("impact_tail", max_bounds).unwrap();

    let mut panner_only = SoundConfig::leaf("sfx", "ui_click");
    panner_only.has_panner = Some(true);
    valid.add_sound("ui_click", panner_only).unwrap();
    valid.assign_sound_to_bank("core", "ui_click").unwrap();

    let mut false_spatial_panner = SoundConfig::leaf("sfx", "vo_line");
    false_spatial_panner.spatial = Some(SpatialSetting::Bool(false));
    false_spatial_panner.has_panner = Some(true);
    valid.add_sound("vo_line", false_spatial_panner).unwrap();
    valid.assign_sound_to_bank("core", "vo_line").unwrap();

    let mut sub_unit_max = SoundConfig::leaf("sfx", "amb_bed");
    sub_unit_max.spatial = Some(SpatialSetting::Config(SpatialConfig {
        distance_model: None,
        panning_model: None,
        ref_distance: Some(0.5),
        max_distance: Some(0.8),
        rolloff_factor: None,
    }));
    valid.add_sound("amb_bed", sub_unit_max).unwrap();
    valid.assign_sound_to_bank("core", "amb_bed").unwrap();

    let report = valid.preflight_validate().unwrap();
    assert!(report.is_valid(), "unexpected errors: {report:?}");
    assert_eq!(report.warnings().count(), 0);

    // Negative spatial numeric bounds
    let bad_configs = [
        (
            SpatialConfig {
                ref_distance: Some(0.0),
                ..SpatialConfig::default()
            },
            "sounds.impact.spatial.refDistance",
        ),
        (
            SpatialConfig {
                ref_distance: Some(0.05),
                ..SpatialConfig::default()
            },
            "sounds.impact.spatial.refDistance",
        ),
        (
            SpatialConfig {
                ref_distance: Some(10_000.1),
                ..SpatialConfig::default()
            },
            "sounds.impact.spatial.refDistance",
        ),
        (
            SpatialConfig {
                ref_distance: Some(f64::NAN),
                ..SpatialConfig::default()
            },
            "sounds.impact.spatial.refDistance",
        ),
        (
            SpatialConfig {
                max_distance: Some(0.0),
                ..SpatialConfig::default()
            },
            "sounds.impact.spatial.maxDistance",
        ),
        (
            SpatialConfig {
                max_distance: Some(100_000.1),
                ..SpatialConfig::default()
            },
            "sounds.impact.spatial.maxDistance",
        ),
        (
            SpatialConfig {
                ref_distance: Some(10.0),
                max_distance: Some(5.0),
                ..SpatialConfig::default()
            },
            "sounds.impact.spatial.maxDistance",
        ),
        (
            SpatialConfig {
                ref_distance: None,
                max_distance: Some(0.5),
                ..SpatialConfig::default()
            },
            "sounds.impact.spatial.maxDistance",
        ),
        (
            SpatialConfig {
                max_distance: Some(f64::INFINITY),
                ..SpatialConfig::default()
            },
            "sounds.impact.spatial.maxDistance",
        ),
        (
            SpatialConfig {
                rolloff_factor: Some(-0.1),
                ..SpatialConfig::default()
            },
            "sounds.impact.spatial.rolloffFactor",
        ),
        (
            SpatialConfig {
                rolloff_factor: Some(10.1),
                ..SpatialConfig::default()
            },
            "sounds.impact.spatial.rolloffFactor",
        ),
        (
            SpatialConfig {
                rolloff_factor: Some(f64::NAN),
                ..SpatialConfig::default()
            },
            "sounds.impact.spatial.rolloffFactor",
        ),
    ];

    for (bad_cfg, expected_path) in bad_configs {
        let mut core = base_project_core();
        let mut s = SoundConfig::leaf("sfx", "impact");
        s.spatial = Some(SpatialSetting::Config(bad_cfg));
        core.update_sound("impact", s).unwrap();
        let report = core.preflight_validate().unwrap();
        assert!(!report.is_valid(), "expected error for {expected_path}");
        let errs: Vec<_> = report.errors().collect();
        assert_eq!(errs.len(), 1);
        assert_eq!(errs[0].code, DiagnosticCode::InvalidSpatialConfig);
        assert_eq!(errs[0].field_path, expected_path);
    }

    // Studio Warning: spatial(true) or spatial(Config) + hasPanner(true) -> non-blocking Warning
    for spatial in [
        SpatialSetting::Bool(true),
        SpatialSetting::Config(SpatialConfig::default()),
    ] {
        let mut core = base_project_core();
        let mut s = SoundConfig::leaf("sfx", "impact");
        s.spatial = Some(spatial);
        s.has_panner = Some(true);
        core.update_sound("impact", s).unwrap();
        let report = core.preflight_validate().unwrap();
        assert!(report.is_valid());
        let warnings: Vec<_> = report.warnings().collect();
        assert_eq!(warnings.len(), 1);
        assert_eq!(warnings[0].code, DiagnosticCode::ShadowedHasPanner);
        assert_eq!(warnings[0].field_path, "sounds.impact.hasPanner");
    }
}

#[test]
fn export_emits_ducking_tail_spatial_and_has_panner_consistently_across_all_three_modes() {
    let mut core = base_project_core();

    let mut impact = SoundConfig::leaf("sfx", "impact");
    impact.ducking = Some(SoundDuckingConfig {
        target: Some(DuckingTarget::Single("music".to_string())),
        intensity: Some(0.6),
    });
    impact.tail = Some("impact_tail".to_string());
    impact.spatial = Some(SpatialSetting::Config(SpatialConfig {
        distance_model: Some(SpatialDistanceModel::Exponential),
        panning_model: Some(SpatialPanningModel::Hrtf),
        ref_distance: Some(1.0),
        max_distance: Some(50.0),
        rolloff_factor: Some(1.5),
    }));
    // Explicitly false has_panner is omitted in wire output.
    impact.has_panner = Some(false);
    core.update_sound("impact", impact).unwrap();

    let mut vo_line = SoundConfig::leaf("sfx", "vo_line");
    vo_line.ducking = Some(SoundDuckingConfig {
        target: Some(DuckingTarget::Multiple(vec![
            "music".to_string(),
            "ambience".to_string(),
        ])),
        intensity: None,
    });
    vo_line.spatial = Some(SpatialSetting::Bool(true));
    core.add_sound("vo_line", vo_line).unwrap();
    core.assign_sound_to_bank("core", "vo_line").unwrap();

    let mut ui_click = SoundConfig::leaf("sfx", "ui_click");
    ui_click.has_panner = Some(true);
    core.add_sound("ui_click", ui_click).unwrap();
    core.assign_sound_to_bank("core", "ui_click").unwrap();

    core.set_export_packaging_mode(ExportPackagingMode::CombinedJson)
        .unwrap();
    let combined_bundle = core.export_project().unwrap();
    let combined: Value =
        serde_json::from_str(&combined_bundle.files["scenegrid.config.json"]).unwrap();

    let sound_map = &combined["soundMap"];
    assert_eq!(
        sound_map["impact"],
        serde_json::json!({
            "busId": "sfx",
            "ducking": {
                "target": "music",
                "intensity": 0.6
            },
            "tail": "impact_tail",
            "spatial": {
                "distanceModel": "exponential",
                "panningModel": "HRTF",
                "refDistance": 1.0,
                "maxDistance": 50.0,
                "rolloffFactor": 1.5
            }
        })
    );
    assert!(
        !sound_map["impact"]
            .as_object()
            .unwrap()
            .contains_key("hasPanner")
    );
    assert_eq!(
        sound_map["vo_line"],
        serde_json::json!({
            "busId": "sfx",
            "ducking": {
                "target": ["music", "ambience"]
            },
            "spatial": true
        })
    );
    assert_eq!(
        sound_map["ui_click"],
        serde_json::json!({
            "busId": "sfx",
            "hasPanner": true
        })
    );
    assert_eq!(
        sound_map["impact_tail"],
        serde_json::json!({
            "busId": "sfx"
        })
    );

    // Split JSON matches Combined JSON soundMap.
    core.set_export_packaging_mode(ExportPackagingMode::SplitJson)
        .unwrap();
    let split_bundle = core.export_project().unwrap();
    let split_sound_map: Value =
        serde_json::from_str(&split_bundle.files["sound-map.json"]).unwrap();
    assert_eq!(split_sound_map, combined["soundMap"]);

    // ES / TypeScript Barrel wraps exact sound-map.json in `export default ... as const;\n`.
    core.set_export_packaging_mode(ExportPackagingMode::EsTypeScriptBarrel)
        .unwrap();
    let ts_bundle = core.export_project().unwrap();
    let expected_ts = format!(
        "export default {} as const;\n",
        split_bundle.files["sound-map.json"].trim_end_matches('\n')
    );
    assert_eq!(ts_bundle.files["SoundMap.ts"], expected_ts);

    // Determinism & zero Studio metadata leakage across all modes.
    for bundle in [&combined_bundle, &split_bundle, &ts_bundle] {
        for content in bundle.files.values() {
            assert!(!content.contains("studio_format_version"));
            assert!(!content.contains("target_console_version"));
            assert!(!content.contains("target_console_commit"));
        }
    }
    let ts_repeat = core.export_project().unwrap();
    assert_eq!(
        ts_repeat.files["SoundMap.ts"],
        ts_bundle.files["SoundMap.ts"]
    );
}
