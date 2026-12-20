//! Integration tests for M3.3a snapshot `filter` (`Inherit`/`Clear`/`Set`) and `sends` overrides.

use std::collections::BTreeMap;
use std::path::PathBuf;

use serde_json::Value;
use studio_core::StudioCore;
use studio_core::operations::{
    OperationError, SnapshotBusGainInput, SnapshotBusOverrideInput, SnapshotBusOverrideView,
};
use studio_core::scenegrid::model::{
    BankConfig, BiquadFilterType, BusConfig, BusFilterConfig, ExportPackagingMode,
    SnapshotBusConfig, SnapshotConfig, SnapshotFilterOverride, SnapshotSendOverride, SoundConfig,
    WavAssetSpec,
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
    core.create_project("m3-snapshot-overrides");

    let mut master = BusConfig::new(1.0);
    master.filter = Some(BusFilterConfig::biquad(
        BiquadFilterType::Lowpass,
        14_000.0,
        None,
    ));
    core.add_bus("master", master).unwrap();

    let mut reverb_aux = BusConfig::new(0.9);
    reverb_aux.sends.insert("master".to_string(), 1.0);
    core.add_bus("reverb_aux", reverb_aux).unwrap();

    let mut sfx = BusConfig::new(0.85);
    sfx.sends.insert("master".to_string(), 0.5);
    sfx.sends.insert("reverb_aux".to_string(), 0.25);
    core.add_bus("sfx", sfx).unwrap();

    core.add_wav_asset(WavAssetSpec::new("tone", 1.0, 1, 48_000))
        .unwrap();
    core.add_sound("tone", SoundConfig::leaf("sfx", "tone"))
        .unwrap();
    core.add_bank("core", BankConfig::new(vec!["tone".to_string()]))
        .unwrap();
    core
}

#[test]
fn studio_json_round_trip_preserves_m1_m2_compat_and_new_snapshot_overrides() {
    // M1/M2 fixtures load with Inherit filter + empty sends, and omit them on save.
    for fixture in [
        "minimal-valid/project.studio.json",
        "multi-bus-basic/project.studio.json",
    ] {
        let mut core = StudioCore::new();
        core.open_project_file(fixture_path(fixture)).unwrap();
        let project = core.project().unwrap();
        for snapshot in project.snapshots.values() {
            for bus_cfg in snapshot.buses.values() {
                assert_eq!(bus_cfg.filter, SnapshotFilterOverride::Inherit);
                assert!(bus_cfg.sends.is_empty());
            }
        }

        let saved_json: Value =
            serde_json::from_str(&core.save_project_to_string().unwrap()).unwrap();
        let snaps_obj = saved_json["snapshots"].as_object().unwrap();
        for snap_val in snaps_obj.values() {
            let buses_obj = snap_val["buses"].as_object().unwrap();
            for bus_val in buses_obj.values() {
                let obj = bus_val.as_object().unwrap();
                assert!(!obj.contains_key("filter"));
                assert!(!obj.contains_key("sends"));
            }
        }
    }

    // New snapshots with Inherit, Clear, Set(Biquad with/without Q), Set(Reverb with/without params),
    // numeric sends, and null send removals round-trip cleanly.
    let mut core = base_project_core();
    let mut snap = SnapshotConfig::default();

    snap.buses.insert(
        "master".to_string(),
        SnapshotBusConfig {
            gain: Some(0.9),
            filter: SnapshotFilterOverride::Inherit,
            sends: BTreeMap::new(),
            rtpc: BTreeMap::new(),
        },
    );
    snap.buses.insert(
        "reverb_aux".to_string(),
        SnapshotBusConfig {
            gain: Some(1.0),
            filter: SnapshotFilterOverride::Clear,
            sends: BTreeMap::from([("master".to_string(), SnapshotSendOverride::Set(0.75))]),
            rtpc: BTreeMap::new(),
        },
    );
    snap.buses.insert(
        "sfx".to_string(),
        SnapshotBusConfig {
            gain: Some(0.6),
            filter: SnapshotFilterOverride::Set(BusFilterConfig::biquad(
                BiquadFilterType::Bandpass,
                900.0,
                Some(1.8),
            )),
            sends: BTreeMap::from([
                ("master".to_string(), SnapshotSendOverride::Remove),
                ("reverb_aux".to_string(), SnapshotSendOverride::Set(2.0)),
            ]),
            rtpc: BTreeMap::new(),
        },
    );
    core.add_snapshot("mixed", snap).unwrap();

    let mut snap_reverb = SnapshotConfig::default();
    snap_reverb.buses.insert(
        "master".to_string(),
        SnapshotBusConfig {
            gain: Some(1.0),
            filter: SnapshotFilterOverride::Set(BusFilterConfig::biquad(
                BiquadFilterType::Highpass,
                150.0,
                None,
            )),
            sends: BTreeMap::new(),
            rtpc: BTreeMap::new(),
        },
    );
    snap_reverb.buses.insert(
        "reverb_aux".to_string(),
        SnapshotBusConfig {
            gain: Some(0.8),
            filter: SnapshotFilterOverride::Set(BusFilterConfig::reverb(Some(3.0), Some(2.5))),
            sends: BTreeMap::new(),
            rtpc: BTreeMap::new(),
        },
    );
    snap_reverb.buses.insert(
        "sfx".to_string(),
        SnapshotBusConfig {
            gain: Some(0.7),
            filter: SnapshotFilterOverride::Set(BusFilterConfig::reverb(None, None)),
            sends: BTreeMap::new(),
            rtpc: BTreeMap::new(),
        },
    );
    core.add_snapshot("reverb_variants", snap_reverb).unwrap();

    let saved = core.save_project_to_string().unwrap();
    let saved_json: Value = serde_json::from_str(&saved).unwrap();

    // Inherit omits filter; empty sends omits sends.
    let mixed_master = saved_json["snapshots"]["mixed"]["buses"]["master"]
        .as_object()
        .unwrap();
    assert_eq!(mixed_master.get("gain"), Some(&serde_json::json!(0.9)));
    assert!(!mixed_master.contains_key("filter"));
    assert!(!mixed_master.contains_key("sends"));

    // Clear emits "filter": null; numeric send emits JSON number.
    assert_eq!(
        saved_json["snapshots"]["mixed"]["buses"]["reverb_aux"],
        serde_json::json!({
            "gain": 1.0,
            "filter": null,
            "sends": {
                "master": 0.75
            }
        })
    );

    // Set(Biquad) emits uppercase "Q"; Remove send emits null.
    assert_eq!(
        saved_json["snapshots"]["mixed"]["buses"]["sfx"],
        serde_json::json!({
            "gain": 0.6,
            "filter": {
                "type": "bandpass",
                "frequency": 900.0,
                "Q": 1.8
            },
            "sends": {
                "master": null,
                "reverb_aux": 2.0
            }
        })
    );

    assert_eq!(
        saved_json["snapshots"]["reverb_variants"]["buses"]["reverb_aux"]["filter"],
        serde_json::json!({
            "type": "reverb",
            "reverbTime": 3.0,
            "reverbDecay": 2.5
        })
    );
    assert_eq!(
        saved_json["snapshots"]["reverb_variants"]["buses"]["sfx"]["filter"],
        serde_json::json!({ "type": "reverb" })
    );

    let mut reopened = StudioCore::new();
    reopened.open_project_from_str(&saved).unwrap();
    assert_eq!(reopened.project(), core.project());
}

#[test]
fn deserialization_rejects_malformed_snapshot_filter_json() {
    let invalid_entries = [
        r#"{"gain":0.5,"filter":{"type":"unknown","frequency":1000}}"#,
        r#"{"gain":0.5,"filter":{"type":"lowpass"}}"#,
        r#"{"gain":0.5,"filter":{"type":"reverb","frequency":1000}}"#,
        r#"{"gain":0.5,"filter":{"type":"lowpass","frequency":1000,"reverbTime":2.0}}"#,
    ];

    for raw in invalid_entries {
        let res: Result<SnapshotBusConfig, _> = serde_json::from_str(raw);
        assert!(
            res.is_err(),
            "expected malformed snapshot bus filter to fail deserialization: {raw}"
        );
    }
}

#[test]
fn service_operations_manage_and_preserve_snapshot_overrides() {
    let mut core = base_project_core();

    core.upsert_snapshot_bus_override(SnapshotBusOverrideInput {
        snapshot_id: " combat ".to_string(),
        bus_id: " sfx ".to_string(),
        gain: 0.7,
        filter: SnapshotFilterOverride::Set(BusFilterConfig::biquad(
            BiquadFilterType::Highpass,
            220.0,
            Some(0.9),
        )),
        sends: BTreeMap::from([
            (" master ".to_string(), SnapshotSendOverride::Remove),
            (" reverb_aux ".to_string(), SnapshotSendOverride::Set(1.5)),
        ]),
    })
    .unwrap();

    // Updating only gain via upsert_snapshot_bus_gain preserves existing filter and sends.
    core.upsert_snapshot_bus_gain(SnapshotBusGainInput {
        snapshot_id: "combat".to_string(),
        bus_id: "sfx".to_string(),
        gain: 0.45,
    })
    .unwrap();

    let view = core.project_snapshot_view().unwrap();
    assert_eq!(view.snapshots.len(), 1);
    assert_eq!(
        view.snapshots[0].bus_gains,
        vec![("sfx".to_string(), Some(0.45))]
    );
    assert_eq!(
        view.snapshots[0].bus_overrides,
        vec![SnapshotBusOverrideView {
            bus_id: "sfx".to_string(),
            gain: Some(0.45),
            filter: SnapshotFilterOverride::Set(BusFilterConfig::biquad(
                BiquadFilterType::Highpass,
                220.0,
                Some(0.9),
            )),
            sends: vec![
                ("master".to_string(), SnapshotSendOverride::Remove),
                ("reverb_aux".to_string(), SnapshotSendOverride::Set(1.5)),
            ],
            rtpc: BTreeMap::new(),
        }]
    );

    // Removing a single send override updates only that entry; missing targets return EntityNotFound.
    assert_eq!(
        core.remove_snapshot_bus_send("missing", "sfx", "master"),
        Err(OperationError::EntityNotFound {
            entity_type: EntityType::Snapshot,
            id: "missing".to_string(),
        })
    );
    assert_eq!(
        core.remove_snapshot_bus_send("combat", "master", "reverb_aux"),
        Err(OperationError::EntityNotFound {
            entity_type: EntityType::Bus,
            id: "master".to_string(),
        })
    );
    assert_eq!(
        core.remove_snapshot_bus_send("combat", "sfx", "missing_target"),
        Err(OperationError::EntityNotFound {
            entity_type: EntityType::Bus,
            id: "missing_target".to_string(),
        })
    );

    core.remove_snapshot_bus_send(" combat ", " sfx ", " master ")
        .unwrap();
    let after_send_remove = &core.project().unwrap().snapshots["combat"].buses["sfx"];
    assert_eq!(after_send_remove.gain, Some(0.45));
    assert_eq!(
        after_send_remove.sends,
        BTreeMap::from([("reverb_aux".to_string(), SnapshotSendOverride::Set(1.5))])
    );

    // remove_snapshot_bus_gain removes the entire bus override entry cleanly.
    core.remove_snapshot_bus_gain("combat", "sfx").unwrap();
    assert!(core.project().unwrap().snapshots["combat"].buses.is_empty());
}

#[test]
fn preflight_validates_positive_and_negative_snapshot_filter_and_sends_rules() {
    // Positive: Inherit, Clear, valid biquad & reverb filters, boundary sends 0.0 / 4.0, null removal,
    // and breaking a base send with null while adding the reverse edge (acyclic).
    let mut valid = base_project_core();
    let mut snap = SnapshotConfig::default();
    snap.buses.insert(
        "master".to_string(),
        SnapshotBusConfig {
            gain: Some(1.0),
            filter: SnapshotFilterOverride::Clear,
            sends: BTreeMap::new(),
            rtpc: BTreeMap::new(),
        },
    );
    snap.buses.insert(
        "reverb_aux".to_string(),
        SnapshotBusConfig {
            gain: Some(0.8),
            filter: SnapshotFilterOverride::Set(BusFilterConfig::reverb(Some(1.5), Some(2.0))),
            sends: BTreeMap::from([
                ("master".to_string(), SnapshotSendOverride::Remove),
                ("sfx".to_string(), SnapshotSendOverride::Set(4.0)),
            ]),
            rtpc: BTreeMap::new(),
        },
    );
    snap.buses.insert(
        "sfx".to_string(),
        SnapshotBusConfig {
            gain: Some(0.75),
            filter: SnapshotFilterOverride::Set(BusFilterConfig::biquad(
                BiquadFilterType::Lowpass,
                1200.0,
                Some(0.707),
            )),
            sends: BTreeMap::from([
                ("master".to_string(), SnapshotSendOverride::Set(0.0)),
                ("reverb_aux".to_string(), SnapshotSendOverride::Remove),
            ]),
            rtpc: BTreeMap::new(),
        },
    );
    valid.add_snapshot("valid_swap", snap).unwrap();

    let valid_report = valid.preflight_validate().unwrap();
    assert!(
        valid_report.is_valid(),
        "unexpected errors: {valid_report:?}"
    );
    assert_eq!(valid_report.warnings().count(), 0);

    // Negative 1: invalid biquad/reverb filter inside snapshot.
    let bad_filters = [
        (
            BusFilterConfig::biquad(BiquadFilterType::Lowpass, 0.0, None),
            "snapshots.bad.buses.master.filter.frequency",
        ),
        (
            BusFilterConfig::biquad(BiquadFilterType::Lowpass, f64::NAN, None),
            "snapshots.bad.buses.master.filter.frequency",
        ),
        (
            BusFilterConfig::biquad(BiquadFilterType::Peaking, 1000.0, Some(-0.5)),
            "snapshots.bad.buses.master.filter.Q",
        ),
        (
            BusFilterConfig::biquad(BiquadFilterType::Peaking, 1000.0, Some(f64::INFINITY)),
            "snapshots.bad.buses.master.filter.Q",
        ),
        (
            BusFilterConfig::reverb(Some(0.0), Some(2.0)),
            "snapshots.bad.buses.master.filter.reverbTime",
        ),
        (
            BusFilterConfig::reverb(Some(2.0), Some(f64::NEG_INFINITY)),
            "snapshots.bad.buses.master.filter.reverbDecay",
        ),
    ];

    for (bad_filter, expected_path) in bad_filters {
        let mut core = base_project_core();
        let mut s = SnapshotConfig::default();
        s.buses.insert(
            "master".to_string(),
            SnapshotBusConfig {
                gain: Some(1.0),
                filter: SnapshotFilterOverride::Set(bad_filter),
                sends: BTreeMap::new(),
                rtpc: BTreeMap::new(),
            },
        );
        core.add_snapshot("bad", s).unwrap();

        let report = core.preflight_validate().unwrap();
        let errors: Vec<_> = report.errors().collect();
        assert_eq!(errors.len(), 1, "unexpected errors: {errors:?}");
        assert_eq!(errors[0].severity, DiagnosticSeverity::Error);
        assert_eq!(errors[0].code, DiagnosticCode::InvalidSnapshotBusFilter);
        assert_eq!(errors[0].entity_type, EntityType::Snapshot);
        assert_eq!(errors[0].entity_id, "bad");
        assert_eq!(errors[0].field_path, expected_path);
    }

    // Negative 2: unknown send target bus (both Set and Remove).
    for bad_send in [SnapshotSendOverride::Set(0.5), SnapshotSendOverride::Remove] {
        let mut core = base_project_core();
        let mut s = SnapshotConfig::default();
        s.buses.insert(
            "sfx".to_string(),
            SnapshotBusConfig {
                gain: Some(0.5),
                filter: SnapshotFilterOverride::Inherit,
                sends: BTreeMap::from([("ghost_bus".to_string(), bad_send)]),
                rtpc: BTreeMap::new(),
            },
        );
        core.add_snapshot("bad_target", s).unwrap();

        let report = core.preflight_validate().unwrap();
        let errors: Vec<_> = report.errors().collect();
        assert_eq!(errors.len(), 1, "unexpected errors: {errors:?}");
        assert_eq!(errors[0].code, DiagnosticCode::UnknownBusReference);
        assert_eq!(errors[0].entity_type, EntityType::Snapshot);
        assert_eq!(errors[0].entity_id, "bad_target");
        assert_eq!(
            errors[0].field_path,
            "snapshots.bad_target.buses.sfx.sends.ghost_bus"
        );
    }

    // Negative 3: out-of-bounds or non-finite numeric send multiplier (Section 10.2 [0, 4]).
    for bad_mult in [-0.01, 4.01, f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        let mut core = base_project_core();
        let mut s = SnapshotConfig::default();
        s.buses.insert(
            "sfx".to_string(),
            SnapshotBusConfig {
                gain: Some(0.5),
                filter: SnapshotFilterOverride::Inherit,
                sends: BTreeMap::from([(
                    "master".to_string(),
                    SnapshotSendOverride::Set(bad_mult),
                )]),
                rtpc: BTreeMap::new(),
            },
        );
        core.add_snapshot("bad_send_gain", s).unwrap();

        let report = core.preflight_validate().unwrap();
        let errors: Vec<_> = report.errors().collect();
        assert_eq!(
            errors.len(),
            1,
            "unexpected errors for {bad_mult}: {errors:?}"
        );
        assert_eq!(errors[0].code, DiagnosticCode::InvalidSnapshotSendGain);
        assert_eq!(errors[0].entity_type, EntityType::Snapshot);
        assert_eq!(errors[0].entity_id, "bad_send_gain");
        assert_eq!(
            errors[0].field_path,
            "snapshots.bad_send_gain.buses.sfx.sends.master"
        );
    }

    // Negative 4: self-send in snapshot.
    let mut self_send_core = base_project_core();
    let mut self_snap = SnapshotConfig::default();
    self_snap.buses.insert(
        "master".to_string(),
        SnapshotBusConfig {
            gain: Some(0.9),
            filter: SnapshotFilterOverride::Inherit,
            sends: BTreeMap::from([("master".to_string(), SnapshotSendOverride::Set(0.5))]),
            rtpc: BTreeMap::new(),
        },
    );
    self_send_core.add_snapshot("self_loop", self_snap).unwrap();
    let self_report = self_send_core.preflight_validate().unwrap();
    let self_errors: Vec<_> = self_report.errors().collect();
    assert_eq!(self_errors.len(), 1, "unexpected errors: {self_errors:?}");
    assert_eq!(self_errors[0].code, DiagnosticCode::SelfBusSend);
    assert_eq!(self_errors[0].entity_type, EntityType::Snapshot);
    assert_eq!(self_errors[0].entity_id, "self_loop");
    assert_eq!(
        self_errors[0].field_path,
        "snapshots.self_loop.buses.master.sends.master"
    );

    // Negative 5a: hybrid routing cycle (base sfx -> master + snapshot master -> sfx).
    let mut hybrid_cycle_core = base_project_core();
    let mut hybrid_snap = SnapshotConfig::default();
    hybrid_snap.buses.insert(
        "master".to_string(),
        SnapshotBusConfig {
            gain: Some(1.0),
            filter: SnapshotFilterOverride::Inherit,
            sends: BTreeMap::from([("sfx".to_string(), SnapshotSendOverride::Set(0.5))]),
            rtpc: BTreeMap::new(),
        },
    );
    hybrid_cycle_core
        .add_snapshot("hybrid_cycle", hybrid_snap)
        .unwrap();
    let hybrid_report = hybrid_cycle_core.preflight_validate().unwrap();
    let hybrid_errors: Vec<_> = hybrid_report.errors().collect();
    assert!(!hybrid_errors.is_empty(), "expected cycle diagnostic");
    assert!(hybrid_errors.iter().all(|err| {
        err.code == DiagnosticCode::CyclicBusSend
            && err.entity_type == EntityType::Snapshot
            && err.entity_id == "hybrid_cycle"
            && err.field_path == "snapshots.hybrid_cycle.buses.master.sends.sfx"
    }));

    // Negative 5b: pure-snapshot cycle between isolated buses a <-> b.
    let mut pure_cycle_core = base_project_core();
    pure_cycle_core
        .add_bus("bus_a", BusConfig::new(1.0))
        .unwrap();
    pure_cycle_core
        .add_bus("bus_b", BusConfig::new(1.0))
        .unwrap();
    let mut pure_snap = SnapshotConfig::default();
    pure_snap.buses.insert(
        "bus_a".to_string(),
        SnapshotBusConfig {
            gain: Some(1.0),
            filter: SnapshotFilterOverride::Inherit,
            sends: BTreeMap::from([("bus_b".to_string(), SnapshotSendOverride::Set(1.0))]),
            rtpc: BTreeMap::new(),
        },
    );
    pure_snap.buses.insert(
        "bus_b".to_string(),
        SnapshotBusConfig {
            gain: Some(1.0),
            filter: SnapshotFilterOverride::Inherit,
            sends: BTreeMap::from([("bus_a".to_string(), SnapshotSendOverride::Set(1.0))]),
            rtpc: BTreeMap::new(),
        },
    );
    pure_cycle_core
        .add_snapshot("pure_cycle", pure_snap)
        .unwrap();
    let pure_report = pure_cycle_core.preflight_validate().unwrap();
    assert!(pure_report.has_code_for_entity(DiagnosticCode::CyclicBusSend, EntityType::Snapshot));

    // Guard: pre-existing base bus cycle does NOT cause an unrelated snapshot to emit a duplicate Snapshot CyclicBusSend.
    let mut base_cycle_core = StudioCore::new();
    base_cycle_core.create_project("base-cycle-guard");
    let mut a = BusConfig::new(1.0);
    a.sends.insert("b".to_string(), 1.0);
    let mut b = BusConfig::new(1.0);
    b.sends.insert("a".to_string(), 1.0);
    base_cycle_core.add_bus("a", a).unwrap();
    base_cycle_core.add_bus("b", b).unwrap();
    base_cycle_core
        .add_wav_asset(WavAssetSpec::new("tone", 1.0, 1, 48_000))
        .unwrap();
    base_cycle_core
        .add_sound("tone", SoundConfig::leaf("a", "tone"))
        .unwrap();
    base_cycle_core
        .add_bank("core", BankConfig::new(vec!["tone".to_string()]))
        .unwrap();
    let mut unrelated_snap = SnapshotConfig::default();
    unrelated_snap.buses.insert(
        "a".to_string(),
        SnapshotBusConfig {
            gain: Some(0.5),
            filter: SnapshotFilterOverride::Inherit,
            sends: BTreeMap::from([("b".to_string(), SnapshotSendOverride::Set(0.5))]),
            rtpc: BTreeMap::new(),
        },
    );
    base_cycle_core
        .add_snapshot("unrelated", unrelated_snap)
        .unwrap();
    let base_cycle_report = base_cycle_core.preflight_validate().unwrap();
    assert!(base_cycle_report.has_code_for_entity(DiagnosticCode::CyclicBusSend, EntityType::Bus));
    assert!(
        !base_cycle_report.has_code_for_entity(DiagnosticCode::CyclicBusSend, EntityType::Snapshot)
    );
}

#[test]
fn export_emits_snapshot_filter_and_sends_consistently_across_all_three_modes() {
    let mut core = base_project_core();

    let mut snap = SnapshotConfig::default();
    snap.buses.insert(
        "master".to_string(),
        SnapshotBusConfig {
            gain: Some(0.85),
            filter: SnapshotFilterOverride::Clear,
            sends: BTreeMap::new(),
            rtpc: BTreeMap::new(),
        },
    );
    snap.buses.insert(
        "reverb_aux".to_string(),
        SnapshotBusConfig {
            gain: Some(1.0),
            filter: SnapshotFilterOverride::Set(BusFilterConfig::reverb(Some(2.4), Some(1.8))),
            sends: BTreeMap::from([("master".to_string(), SnapshotSendOverride::Set(1.2))]),
            rtpc: BTreeMap::new(),
        },
    );
    snap.buses.insert(
        "sfx".to_string(),
        SnapshotBusConfig {
            gain: Some(0.5),
            filter: SnapshotFilterOverride::Set(BusFilterConfig::biquad(
                BiquadFilterType::Lowpass,
                520.0,
                Some(1.4),
            )),
            sends: BTreeMap::from([
                ("master".to_string(), SnapshotSendOverride::Remove),
                ("reverb_aux".to_string(), SnapshotSendOverride::Set(1.75)),
            ]),
            rtpc: BTreeMap::new(),
        },
    );
    core.add_snapshot("underwater", snap).unwrap();

    let mut inherit_snap = SnapshotConfig::default();
    inherit_snap
        .buses
        .insert("master".to_string(), SnapshotBusConfig::new(0.4));
    core.add_snapshot("quiet", inherit_snap).unwrap();

    core.set_export_packaging_mode(ExportPackagingMode::CombinedJson)
        .unwrap();
    let combined_bundle = core.export_project().unwrap();
    let combined: Value =
        serde_json::from_str(&combined_bundle.files["scenegrid.config.json"]).unwrap();

    let snaps = &combined["snapshots"];

    // Inherit omits filter; empty sends omits sends; gain is always numeric.
    let quiet_master = snaps["quiet"]["buses"]["master"].as_object().unwrap();
    assert_eq!(quiet_master.get("gain"), Some(&serde_json::json!(0.4)));
    assert!(!quiet_master.contains_key("filter"));
    assert!(!quiet_master.contains_key("sends"));

    // Clear emits explicit "filter": null.
    let underwater_master = snaps["underwater"]["buses"]["master"].as_object().unwrap();
    assert_eq!(
        underwater_master.get("gain"),
        Some(&serde_json::json!(0.85))
    );
    assert_eq!(underwater_master.get("filter"), Some(&Value::Null));
    assert!(!underwater_master.contains_key("sends"));

    // Set(Biquad) emits uppercase "Q", no "gain" inside filter; sends emits both null and number.
    let sfx = snaps["underwater"]["buses"]["sfx"].as_object().unwrap();
    assert_eq!(sfx.get("gain"), Some(&serde_json::json!(0.5)));
    let sfx_filter = sfx["filter"].as_object().unwrap();
    assert_eq!(sfx_filter.get("type"), Some(&serde_json::json!("lowpass")));
    assert_eq!(sfx_filter.get("frequency"), Some(&serde_json::json!(520.0)));
    assert_eq!(sfx_filter.get("Q"), Some(&serde_json::json!(1.4)));
    assert!(!sfx_filter.contains_key("q"));
    assert!(!sfx_filter.contains_key("gain"));
    assert_eq!(
        sfx["sends"],
        serde_json::json!({
            "master": null,
            "reverb_aux": 1.75
        })
    );

    // Set(Reverb) never emits frequency, Q, or gain inside filter.
    let rev_filter = snaps["underwater"]["buses"]["reverb_aux"]["filter"]
        .as_object()
        .unwrap();
    assert_eq!(rev_filter.get("type"), Some(&serde_json::json!("reverb")));
    assert_eq!(rev_filter.get("reverbTime"), Some(&serde_json::json!(2.4)));
    assert_eq!(rev_filter.get("reverbDecay"), Some(&serde_json::json!(1.8)));
    assert!(!rev_filter.contains_key("frequency"));
    assert!(!rev_filter.contains_key("Q"));
    assert!(!rev_filter.contains_key("gain"));

    // Split JSON matches Combined JSON snapshots.
    core.set_export_packaging_mode(ExportPackagingMode::SplitJson)
        .unwrap();
    let split_bundle = core.export_project().unwrap();
    let split_snaps: Value = serde_json::from_str(&split_bundle.files["snapshots.json"]).unwrap();
    assert_eq!(split_snaps, combined["snapshots"]);

    // ES / TypeScript Barrel wraps exact snapshots.json in `export default ... as const;\n`.
    core.set_export_packaging_mode(ExportPackagingMode::EsTypeScriptBarrel)
        .unwrap();
    let ts_bundle = core.export_project().unwrap();
    let expected_snaps_ts = format!(
        "export default {} as const;\n",
        split_bundle.files["snapshots.json"].trim_end_matches('\n')
    );
    assert_eq!(ts_bundle.files["Snapshots.ts"], expected_snaps_ts);

    // Deterministic key order for sends inside serialized snapshots.json.
    let master_pos = split_bundle.files["snapshots.json"]
        .find("\"master\": null")
        .unwrap();
    let reverb_pos = split_bundle.files["snapshots.json"]
        .find("\"reverb_aux\": 1.75")
        .unwrap();
    assert!(master_pos < reverb_pos);

    // Zero Studio metadata leakage and byte-identical repeated export.
    for bundle in [&combined_bundle, &split_bundle, &ts_bundle] {
        for content in bundle.files.values() {
            assert!(!content.contains("studio_format_version"));
            assert!(!content.contains("target_console_version"));
            assert!(!content.contains("target_console_commit"));
        }
    }
    let ts_bundle_repeat = core.export_project().unwrap();
    assert_eq!(
        ts_bundle_repeat.files["Snapshots.ts"],
        ts_bundle.files["Snapshots.ts"]
    );
}
