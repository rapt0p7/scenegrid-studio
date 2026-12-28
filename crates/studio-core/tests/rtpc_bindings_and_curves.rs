//! Integration tests for M7.2: inline `rtpc` bindings, `Point2D[]` & preset curves,
//! `evaluate_rtpc_curve`, `RTPCRule`, `MultiplicativeVetoesRule`, Console `0.4.0` (`5792402d`) runtime
//! quirk warnings, preservation across upserts, 7-site `rename_rtpc`, `rename_bus` refactoring
//! `sendTargetBus`, and cross-format exports.

use std::assert_matches;
use std::collections::BTreeMap;

use serde_json::{Value, json};
use studio_core::StudioCore;
use studio_core::operations::{
    BusUpsertInput, ConditionOperator, ContainerMode, ContainerSoundUpsertInput,
    ContainerSourceItem, EventActionCondition, EventActionInput, ExportConfigUpdate, LayerConfig,
    LayeredSoundUpsertInput, LeafSoundUpsertInput, OperationError, PackagingModeOption,
    RtpcBinding, RtpcCurve, RtpcCurvePresetType, RtpcParamUpsertInput, RtpcPoint2D,
    RtpcTargetProperty, ScattererSoundUpsertInput, SnapshotBusGainInput, SnapshotBusOverrideInput,
    SnapshotFilterOverride, SnapshotSendOverride, SpatialSetting, SwitchSoundUpsertInput,
};
use studio_core::scenegrid::model::{
    BankConfig, BusConfig, SoundConfig, WavAssetSpec, evaluate_rtpc_curve,
};
use studio_core::scenegrid::validation::{DiagnosticCode, DiagnosticSeverity, EntityType};

fn base_m7_2_core() -> StudioCore {
    let mut core = StudioCore::new();
    core.create_project("m7-2-test");

    core.upsert_rtpc_param_from_input(RtpcParamUpsertInput {
        id: "intensity".to_string(),
        default_value: Some(0.5),
        attack: Some(10.0),
        release: Some(25.0),
    })
    .unwrap();
    core.upsert_rtpc_param_from_input(RtpcParamUpsertInput {
        id: "wet_mix".to_string(),
        default_value: Some(0.0),
        attack: None,
        release: None,
    })
    .unwrap();

    core.add_bus("master", BusConfig::new(1.0)).unwrap();
    let mut sfx = BusConfig::new(1.0);
    sfx.sends.insert("reverb_aux".to_string(), 0.5);
    core.add_bus("sfx", sfx).unwrap();
    core.add_bus("reverb_aux", BusConfig::new(1.0)).unwrap();

    core.add_wav_asset(WavAssetSpec::new("step_a", 0.5, 1, 48_000))
        .unwrap();
    core.add_wav_asset(WavAssetSpec::new("step_b", 0.5, 1, 48_000))
        .unwrap();

    let mut leaf_a = SoundConfig::leaf("sfx", "step_a");
    leaf_a.has_panner = Some(true);
    core.add_sound("step_a", leaf_a).unwrap();
    core.add_sound("step_b", SoundConfig::leaf("sfx", "step_b"))
        .unwrap();

    core.add_bank(
        "core",
        BankConfig::new(vec!["step_a".to_string(), "step_b".to_string()]),
    )
    .unwrap();

    core.upsert_container_sound_from_input(ContainerSoundUpsertInput {
        id: "steps_cnt".to_string(),
        bus_id: None,
        mode: ContainerMode::Random,
        sources: vec![
            ContainerSourceItem::SoundId("step_a".to_string()),
            ContainerSourceItem::SoundId("step_b".to_string()),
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

    core.upsert_switch_sound_from_input(SwitchSoundUpsertInput {
        id: "steps_sw".to_string(),
        bus_id: None,
        switch_group: "intensity".to_string(),
        switches: BTreeMap::from([
            ("low".to_string(), "step_a".to_string()),
            ("high".to_string(), "step_b".to_string()),
        ]),
        default_switch: None,
        hysteresis: None,
        pitch_var: None,
        volume_var: None,
        random_offset: None,
        ducking: None,
        tail: None,
    })
    .unwrap();

    core.upsert_layered_sound_from_input(LayeredSoundUpsertInput {
        id: "steps_lyr".to_string(),
        bus_id: "sfx".to_string(),
        bank_id: Some("core".to_string()),
        layers: vec![LayerConfig::new("step_a", 0.0, 1.0, 1.0)],
        ducking: None,
    })
    .unwrap();

    core.upsert_scatterer_sound_from_input(ScattererSoundUpsertInput {
        id: "steps_sct".to_string(),
        sources: vec![ContainerSourceItem::SoundId("step_a".to_string())],
        spawn_rate: [200.0, 600.0],
        scatter_distance: None,
        max_polyphony: None,
        sync: None,
        pitch_var: None,
        volume_var: None,
        random_offset: None,
        ducking: None,
        tail: None,
    })
    .unwrap();

    core.upsert_snapshot_bus_gain(SnapshotBusGainInput {
        snapshot_id: "combat".to_string(),
        bus_id: "sfx".to_string(),
        gain: 1.0,
    })
    .unwrap();

    core
}

fn assert_approx(actual: Option<f64>, expected: f64, eps: f64) {
    let val = actual.expect("expected Some(f64)");
    assert!(
        (val - expected).abs() <= eps,
        "expected {expected} ± {eps}, got {val}"
    );
}

#[test]
fn studio_json_roundtrip_all_curve_variants_and_backward_compat() {
    // Empty inline rtpc is omitted in .studio.json.
    let empty_core = base_m7_2_core();
    let empty_json: Value =
        serde_json::from_str(&empty_core.save_project_to_string().unwrap()).unwrap();
    assert!(
        !empty_json["buses"]["sfx"]
            .as_object()
            .unwrap()
            .contains_key("rtpc")
    );
    assert!(
        !empty_json["snapshots"]["combat"]["buses"]["sfx"]
            .as_object()
            .unwrap()
            .contains_key("rtpc")
    );
    assert!(
        !empty_json["sounds"]["step_a"]
            .as_object()
            .unwrap()
            .contains_key("rtpc")
    );

    let mut core = base_m7_2_core();
    core.upsert_bus_rtpc_binding(
        "sfx",
        RtpcTargetProperty::Gain,
        RtpcBinding::new(
            "intensity",
            RtpcCurve::preset(RtpcCurvePresetType::Linear, 0.0, 1.0, 0.2, 1.0),
        )
        .with_smoothing(40.0),
    )
    .unwrap();
    core.upsert_bus_rtpc_binding(
        "sfx",
        RtpcTargetProperty::SendLevel,
        RtpcBinding::new(
            "wet_mix",
            RtpcCurve::preset(RtpcCurvePresetType::Exponential, 0.0, 1.0, 0.0, 1.0),
        )
        .with_send_target_bus("reverb_aux"),
    )
    .unwrap();
    core.upsert_snapshot_bus_rtpc_binding(
        "combat",
        "sfx",
        RtpcTargetProperty::FilterFrequency,
        RtpcBinding::new(
            "intensity",
            RtpcCurve::points(vec![
                RtpcPoint2D::new(0.0, 400.0),
                RtpcPoint2D::new(0.5, 1200.0),
                RtpcPoint2D::new(1.0, 4000.0),
            ]),
        ),
    )
    .unwrap();
    core.upsert_sound_rtpc_binding(
        "step_a",
        RtpcTargetProperty::Pan,
        RtpcBinding::new(
            "intensity",
            RtpcCurve::preset(RtpcCurvePresetType::SCurve, 0.0, 1.0, -0.5, 0.5),
        ),
    )
    .unwrap();
    core.upsert_sound_rtpc_binding(
        "steps_cnt",
        RtpcTargetProperty::Pitch,
        RtpcBinding::new(
            "intensity",
            RtpcCurve::preset(RtpcCurvePresetType::Logarithmic, 0.0, 100.0, 0.8, 1.2),
        ),
    )
    .unwrap();
    core.upsert_sound_rtpc_binding(
        "steps_sw",
        RtpcTargetProperty::Gain,
        RtpcBinding::new(
            "intensity",
            RtpcCurve::points(vec![RtpcPoint2D::new(0.0, 0.5), RtpcPoint2D::new(1.0, 1.0)]),
        ),
    )
    .unwrap();

    let saved = core.save_project_to_string().unwrap();
    let parsed: Value = serde_json::from_str(&saved).unwrap();
    assert_eq!(
        parsed["buses"]["sfx"]["rtpc"]["gain"]["gameParam"],
        json!("intensity")
    );
    assert_eq!(
        parsed["buses"]["sfx"]["rtpc"]["sendLevel"]["sendTargetBus"],
        json!("reverb_aux")
    );
    assert_eq!(
        parsed["buses"]["sfx"]["rtpc"]["gain"]["smoothing"],
        json!(40.0)
    );
    assert_eq!(
        parsed["sounds"]["steps_cnt"]["rtpc"]["pitch"]["curve"]["type"],
        json!("logarithmic")
    );
    assert_eq!(
        parsed["sounds"]["step_a"]["rtpc"]["pan"]["curve"]["type"],
        json!("s-curve")
    );

    let mut reopened = StudioCore::new();
    reopened.open_project_from_str(&saved).unwrap();
    assert_eq!(reopened.project(), core.project());
}

#[test]
fn evaluate_rtpc_curve_matches_console_formulas_and_guards() {
    let pw = RtpcCurve::points(vec![
        RtpcPoint2D::new(10.0, 100.0),
        RtpcPoint2D::new(0.0, 0.0),
        RtpcPoint2D::new(20.0, 0.0),
    ]);
    // Unsorted distinct points are sorted safely for evaluation.
    assert_approx(evaluate_rtpc_curve(&pw, -5.0), 0.0, 1e-12);
    assert_approx(evaluate_rtpc_curve(&pw, 0.0), 0.0, 1e-12);
    assert_approx(evaluate_rtpc_curve(&pw, 5.0), 50.0, 1e-12);
    assert_approx(evaluate_rtpc_curve(&pw, 15.0), 50.0, 1e-12);
    assert_approx(evaluate_rtpc_curve(&pw, 25.0), 0.0, 1e-12);

    // Invalid piecewise curves return None instead of NaN.
    assert_eq!(
        evaluate_rtpc_curve(&RtpcCurve::points(vec![RtpcPoint2D::new(0.0, 1.0)]), 0.0),
        None
    );
    assert_eq!(
        evaluate_rtpc_curve(
            &RtpcCurve::points(vec![
                RtpcPoint2D::new(0.0, 0.0),
                RtpcPoint2D::new(1.0, 0.5),
                RtpcPoint2D::new(1.0, 1.0),
                RtpcPoint2D::new(2.0, 2.0),
            ]),
            1.0
        ),
        None
    );
    assert_eq!(evaluate_rtpc_curve(&pw, f64::NAN), None);

    // Linear preset + clamping.
    let linear = RtpcCurve::preset(RtpcCurvePresetType::Linear, 0.0, 10.0, 2.0, 12.0);
    assert_approx(evaluate_rtpc_curve(&linear, -1.0), 2.0, 1e-12);
    assert_approx(evaluate_rtpc_curve(&linear, 2.5), 4.5, 1e-12);
    assert_approx(evaluate_rtpc_curve(&linear, 11.0), 12.0, 1e-12);

    // Logarithmic preset: log10(1 + 9 * t).
    let log_curve = RtpcCurve::preset(RtpcCurvePresetType::Logarithmic, 0.0, 1.0, 0.0, 1.0);
    assert_approx(evaluate_rtpc_curve(&log_curve, 0.5), 5.5_f64.log10(), 1e-12);

    // Exponential preset: t^2.
    let exp_curve = RtpcCurve::preset(RtpcCurvePresetType::Exponential, 0.0, 1.0, 0.0, 10.0);
    assert_approx(evaluate_rtpc_curve(&exp_curve, 0.5), 2.5, 1e-12);

    // S-curve preset: t^2 * (3 - 2t).
    let s_curve = RtpcCurve::preset(RtpcCurvePresetType::SCurve, 0.0, 1.0, 0.0, 1.0);
    assert_approx(evaluate_rtpc_curve(&s_curve, 0.25), 0.15625, 1e-12);
    assert_approx(evaluate_rtpc_curve(&s_curve, 0.5), 0.5, 1e-12);
    assert_approx(evaluate_rtpc_curve(&s_curve, 0.75), 0.84375, 1e-12);

    // Inverted preset (minY > maxY) is valid.
    let inverted = RtpcCurve::preset(RtpcCurvePresetType::Linear, 0.0, 1.0, 1.0, 0.0);
    assert_approx(evaluate_rtpc_curve(&inverted, 0.25), 0.75, 1e-12);

    // Degenerate preset minX >= maxX or non-finite returns None.
    assert_eq!(
        evaluate_rtpc_curve(
            &RtpcCurve::preset(RtpcCurvePresetType::Linear, 5.0, 5.0, 0.0, 1.0),
            5.0
        ),
        None
    );
    assert_eq!(
        evaluate_rtpc_curve(
            &RtpcCurve::preset(RtpcCurvePresetType::Linear, 10.0, 5.0, 0.0, 1.0),
            7.0
        ),
        None
    );
    assert_eq!(
        evaluate_rtpc_curve(
            &RtpcCurve::preset(RtpcCurvePresetType::Linear, 0.0, 1.0, f64::INFINITY, 1.0),
            0.5
        ),
        None
    );
}

#[test]
fn preflight_validates_rtpc_rule_errors_and_layered_rejection() {
    // 1. Clean valid setup emits zero errors and zero warnings.
    let mut clean = base_m7_2_core();
    clean
        .upsert_bus_rtpc_binding(
            "sfx",
            RtpcTargetProperty::Gain,
            RtpcBinding::new(
                "intensity",
                RtpcCurve::preset(RtpcCurvePresetType::Linear, 0.0, 1.0, 0.0, 1.0),
            ),
        )
        .unwrap();
    clean
        .upsert_bus_rtpc_binding(
            "sfx",
            RtpcTargetProperty::SendLevel,
            RtpcBinding::new(
                "wet_mix",
                RtpcCurve::preset(RtpcCurvePresetType::Linear, 0.0, 1.0, 0.0, 1.0),
            )
            .with_send_target_bus("reverb_aux"),
        )
        .unwrap();
    clean
        .upsert_snapshot_bus_rtpc_binding(
            "combat",
            "sfx",
            RtpcTargetProperty::FilterFrequency,
            RtpcBinding::new(
                "intensity",
                RtpcCurve::points(vec![
                    RtpcPoint2D::new(0.0, 400.0),
                    RtpcPoint2D::new(1.0, 2000.0),
                ]),
            ),
        )
        .unwrap();
    clean
        .upsert_sound_rtpc_binding(
            "step_a",
            RtpcTargetProperty::Pan,
            RtpcBinding::new(
                "intensity",
                RtpcCurve::preset(RtpcCurvePresetType::SCurve, 0.0, 1.0, -0.5, 0.5),
            ),
        )
        .unwrap();
    let clean_report = clean.preflight_validate().unwrap();
    assert!(
        clean_report.is_valid(),
        "errors: {:?}",
        clean_report.errors().collect::<Vec<_>>()
    );
    assert_eq!(
        clean_report.warnings().count(),
        0,
        "warnings: {:?}",
        clean_report.warnings().collect::<Vec<_>>()
    );

    // 2. Negative RTPCRule cases.
    let mut bad = base_m7_2_core();
    bad.upsert_bus_rtpc_binding(
        "sfx",
        RtpcTargetProperty::Gain,
        RtpcBinding::new(
            "missing_param",
            RtpcCurve::points(vec![RtpcPoint2D::new(0.0, 0.0)]),
        )
        .with_smoothing(-5.0)
        .with_send_target_bus("reverb_aux"),
    )
    .unwrap();
    bad.upsert_bus_rtpc_binding(
        "sfx",
        RtpcTargetProperty::SendLevel,
        RtpcBinding::new(
            "intensity",
            RtpcCurve::points(vec![
                RtpcPoint2D::new(0.0, 0.0),
                RtpcPoint2D::new(0.5, 0.5),
                RtpcPoint2D::new(0.5, 1.0),
            ]),
        )
        .with_send_target_bus("sfx"),
    )
    .unwrap();
    bad.upsert_bus_rtpc_binding(
        "master",
        RtpcTargetProperty::SendLevel,
        RtpcBinding::new(
            "intensity",
            RtpcCurve::points(vec![RtpcPoint2D::new(1.0, 0.0), RtpcPoint2D::new(0.5, 1.0)]),
        )
        .with_send_target_bus("ghost_bus"),
    )
    .unwrap();
    bad.upsert_bus_rtpc_binding(
        "reverb_aux",
        RtpcTargetProperty::SendLevel,
        RtpcBinding::new(
            "intensity",
            RtpcCurve::preset(RtpcCurvePresetType::Linear, 2.0, 1.0, 0.0, 1.0),
        ),
    )
    .unwrap();

    let bad_report = bad.preflight_validate().unwrap();
    assert!(!bad_report.is_valid());
    assert!(bad_report.has_code(DiagnosticCode::UnknownRtpcParameter));
    assert!(bad_report.has_code(DiagnosticCode::InvalidRtpcBinding));
    assert!(bad_report.has_code(DiagnosticCode::SelfBusSend));
    assert!(bad_report.has_code(DiagnosticCode::UnknownBusReference));

    // Empty gameParam.
    let mut empty_param = base_m7_2_core();
    empty_param
        .upsert_bus_rtpc_binding(
            "sfx",
            RtpcTargetProperty::Gain,
            RtpcBinding::new(
                "   ",
                RtpcCurve::preset(RtpcCurvePresetType::Linear, 0.0, 1.0, 0.0, 1.0),
            ),
        )
        .unwrap();
    assert!(
        empty_param
            .preflight_validate()
            .unwrap()
            .has_code(DiagnosticCode::EmptyIdentifier)
    );

    // 3. Layered sound rejected both in upsert_sound_rtpc_binding and in validate_project.
    let mut layered = base_m7_2_core();
    let err = layered
        .upsert_sound_rtpc_binding(
            "steps_lyr",
            RtpcTargetProperty::Gain,
            RtpcBinding::new(
                "intensity",
                RtpcCurve::preset(RtpcCurvePresetType::Linear, 0.0, 1.0, 0.0, 1.0),
            ),
        )
        .unwrap_err();
    assert_matches!(err, OperationError::ValidationFailed(report) if report.has_code(DiagnosticCode::UnsupportedRtpcTarget));
    assert!(
        layered.project().unwrap().sounds["steps_lyr"]
            .rtpc
            .is_empty()
    );

    // Direct model injection still rejected by preflight validator.
    let mut raw_layered: StudioCore = StudioCore::new();
    let saved = layered.save_project_to_string().unwrap();
    let mut raw_json: Value = serde_json::from_str(&saved).unwrap();
    raw_json["sounds"]["steps_lyr"]["rtpc"] = json!({
        "gain": {
            "gameParam": "intensity",
            "curve": { "type": "linear", "minX": 0.0, "maxX": 1.0, "minY": 0.0, "maxY": 1.0 }
        }
    });
    raw_layered
        .open_project_from_str(&serde_json::to_string(&raw_json).unwrap())
        .unwrap();
    let layered_report = raw_layered.preflight_validate().unwrap();
    assert!(
        layered_report
            .has_code_for_entity(DiagnosticCode::UnsupportedRtpcTarget, EntityType::Sound)
    );
}

#[test]
fn multiplicative_vetoes_rule_and_runtime_quirk_warnings_match_console() {
    // MultiplicativeVetoesRule triggers only on base bus rtpc.gain.
    let mut veto_core = base_m7_2_core();
    veto_core
        .upsert_bus_from_input(BusUpsertInput {
            id: "sfx".to_string(),
            gain: 0.8,
            send_target: None,
            send_gain: None,
            filter: None,
            sidechain: None,
        })
        .unwrap();
    veto_core
        .upsert_bus_rtpc_binding(
            "sfx",
            RtpcTargetProperty::Gain,
            RtpcBinding::new(
                "intensity",
                RtpcCurve::preset(RtpcCurvePresetType::Linear, 0.0, 1.0, 0.0, 1.0),
            ),
        )
        .unwrap();
    veto_core
        .upsert_snapshot_bus_gain(SnapshotBusGainInput {
            snapshot_id: "mute_snap".to_string(),
            bus_id: "sfx".to_string(),
            gain: 0.0,
        })
        .unwrap();
    veto_core
        .upsert_snapshot_bus_gain(SnapshotBusGainInput {
            snapshot_id: "scale_snap".to_string(),
            bus_id: "sfx".to_string(),
            gain: 0.5,
        })
        .unwrap();
    veto_core
        .upsert_snapshot_bus_gain(SnapshotBusGainInput {
            snapshot_id: "boost_snap".to_string(),
            bus_id: "sfx".to_string(),
            gain: 1.5,
        })
        .unwrap();
    // "combat" has gain 1.0 -> silent!
    let report = veto_core.preflight_validate().unwrap();
    assert!(report.is_valid());
    let orch: Vec<_> = report
        .warnings()
        .filter(|d| d.code == DiagnosticCode::RtpcBusBaseGainBelowUnity)
        .collect();
    assert_eq!(orch.len(), 1);
    assert!(orch[0].message.contains("[Orchestration Rule]"));

    let vetoes: Vec<_> = report
        .warnings()
        .filter(|d| d.code == DiagnosticCode::RtpcMultiplicativeVeto)
        .collect();
    assert_eq!(vetoes.len(), 3);
    assert!(
        vetoes
            .iter()
            .any(|w| w.entity_id == "mute_snap" && w.message.contains("MUTES"))
    );
    assert!(
        vetoes
            .iter()
            .any(|w| w.entity_id == "scale_snap" && w.message.contains("SCALES"))
    );
    assert!(
        vetoes
            .iter()
            .any(|w| w.entity_id == "boost_snap" && w.message.contains("SCALES"))
    );

    // Snapshot-only rtpc.gain does NOT trigger MultiplicativeVetoesRule.
    let mut snap_only = base_m7_2_core();
    snap_only
        .upsert_snapshot_bus_gain(SnapshotBusGainInput {
            snapshot_id: "combat".to_string(),
            bus_id: "sfx".to_string(),
            gain: 0.5,
        })
        .unwrap();
    snap_only
        .upsert_snapshot_bus_rtpc_binding(
            "combat",
            "sfx",
            RtpcTargetProperty::Gain,
            RtpcBinding::new(
                "intensity",
                RtpcCurve::preset(RtpcCurvePresetType::Linear, 0.0, 1.0, 0.0, 1.0),
            ),
        )
        .unwrap();
    let snap_only_report = snap_only.preflight_validate().unwrap();
    assert!(!snap_only_report.has_code(DiagnosticCode::RtpcBusBaseGainBelowUnity));
    assert!(!snap_only_report.has_code(DiagnosticCode::RtpcMultiplicativeVeto));

    // Console 0.4.0 (5792402d) runtime quirk warnings.
    let mut quirks = base_m7_2_core();
    let unit_curve = RtpcCurve::preset(RtpcCurvePresetType::Linear, 0.0, 1.0, 0.0, 1.0);
    quirks
        .upsert_bus_rtpc_binding(
            "sfx",
            RtpcTargetProperty::Pan,
            RtpcBinding::new("intensity", unit_curve.clone()),
        )
        .unwrap();
    quirks
        .upsert_bus_rtpc_binding(
            "master",
            RtpcTargetProperty::SendLevel,
            RtpcBinding::new("wet_mix", unit_curve.clone()).with_send_target_bus("reverb_aux"),
        )
        .unwrap();
    quirks
        .upsert_sound_rtpc_binding(
            "steps_sct",
            RtpcTargetProperty::Gain,
            RtpcBinding::new("intensity", unit_curve.clone()),
        )
        .unwrap();
    quirks
        .upsert_sound_rtpc_binding(
            "step_b",
            RtpcTargetProperty::FilterFrequency,
            RtpcBinding::new("intensity", unit_curve.clone()),
        )
        .unwrap();
    quirks
        .upsert_sound_rtpc_binding(
            "step_b",
            RtpcTargetProperty::SendLevel,
            RtpcBinding::new("wet_mix", unit_curve.clone()).with_send_target_bus("reverb_aux"),
        )
        .unwrap();
    quirks
        .upsert_sound_rtpc_binding(
            "step_b",
            RtpcTargetProperty::Pan,
            RtpcBinding::new("intensity", unit_curve.clone()),
        )
        .unwrap();
    let q_report = quirks.preflight_validate().unwrap();
    assert!(q_report.is_valid(), "quirks should be warnings only");
    assert!(
        q_report
            .warnings()
            .all(|d| d.severity == DiagnosticSeverity::Warning)
    );
    assert!(q_report.has_code(DiagnosticCode::BusRtpcNoopTargetQuirk));
    assert!(q_report.has_code(DiagnosticCode::BusRtpcSendLevelWithoutStaticSendQuirk));
    assert!(q_report.has_code(DiagnosticCode::ScattererUnusedRtpcQuirk));
    assert!(q_report.has_code(DiagnosticCode::SoundRtpcUnsupportedTargetQuirk));
    assert!(q_report.has_code(DiagnosticCode::SoundRtpcPanWithoutPannerQuirk));

    // Truthy spatial on a Leaf sound with hasPanner=true still triggers SoundRtpcPanWithoutPannerQuirk.
    quirks
        .upsert_leaf_sound_from_input(LeafSoundUpsertInput {
            id: "step_a".to_string(),
            bus_id: "sfx".to_string(),
            asset_stem: Some("step_a".to_string()),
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
            tail: None,
            spatial: Some(SpatialSetting::Bool(true)),
            has_panner: Some(true),
        })
        .unwrap();
    quirks
        .upsert_sound_rtpc_binding(
            "step_a",
            RtpcTargetProperty::Pan,
            RtpcBinding::new("intensity", unit_curve),
        )
        .unwrap();
    let spatial_report = quirks.preflight_validate().unwrap();
    assert!(spatial_report.warnings().any(|d| d.code
        == DiagnosticCode::SoundRtpcPanWithoutPannerQuirk
        && d.entity_id == "step_a"));
}

#[test]
fn atomic_rename_all_7_sites_rename_bus_send_target_preservation_and_exports() {
    let mut core = base_m7_2_core();
    let curve = RtpcCurve::preset(RtpcCurvePresetType::Linear, 0.0, 1.0, 0.0, 1.0);

    // Site 2: bus rtpc.gain + sendLevel.
    core.upsert_bus_rtpc_binding(
        "sfx",
        RtpcTargetProperty::Gain,
        RtpcBinding::new("intensity", curve.clone()),
    )
    .unwrap();
    core.upsert_bus_rtpc_binding(
        "sfx",
        RtpcTargetProperty::SendLevel,
        RtpcBinding::new("intensity", curve.clone()).with_send_target_bus("reverb_aux"),
    )
    .unwrap();
    // Site 3: snapshot bus rtpc.filterFrequency.
    core.upsert_snapshot_bus_rtpc_binding(
        "combat",
        "sfx",
        RtpcTargetProperty::FilterFrequency,
        RtpcBinding::new(
            "intensity",
            RtpcCurve::points(vec![
                RtpcPoint2D::new(0.0, 300.0),
                RtpcPoint2D::new(1.0, 3000.0),
            ]),
        ),
    )
    .unwrap();
    // Site 4: sound rtpc.pan.
    core.upsert_sound_rtpc_binding(
        "step_a",
        RtpcTargetProperty::Pan,
        RtpcBinding::new("intensity", curve.clone()),
    )
    .unwrap();
    // Site 5: Switch.switch_group is already "intensity".
    // Site 6 & 7: event set_rtpc + action condition.
    core.append_event_action(EventActionInput {
        event_id: "evt".to_string(),
        action_type: "set_rtpc".to_string(),
        param: Some("intensity".to_string()),
        value: Some(0.9),
        condition: Some(EventActionCondition::new(
            "intensity",
            ConditionOperator::Lt,
            0.9,
            None,
        )),
        ..EventActionInput::default()
    })
    .unwrap();

    // Upserting bus/snapshot/sound preserves inline RTPC bindings.
    core.upsert_bus_from_input(BusUpsertInput {
        id: "sfx".to_string(),
        gain: 1.0,
        send_target: Some("reverb_aux".to_string()),
        send_gain: Some(0.6),
        filter: None,
        sidechain: None,
    })
    .unwrap();
    core.upsert_snapshot_bus_override(SnapshotBusOverrideInput {
        snapshot_id: "combat".to_string(),
        bus_id: "sfx".to_string(),
        gain: 1.0,
        filter: SnapshotFilterOverride::Inherit,
        sends: BTreeMap::from([("reverb_aux".to_string(), SnapshotSendOverride::Set(0.8))]),
    })
    .unwrap();
    core.upsert_leaf_sound_from_input(LeafSoundUpsertInput {
        id: "step_a".to_string(),
        bus_id: "sfx".to_string(),
        asset_stem: Some("step_a".to_string()),
        source_path: None,
        bank_id: Some("core".to_string()),
        manifest_priority_high: false,
        is_loop: false,
        pitch_var: Some(0.05),
        volume_var: None,
        random_offset: None,
        voice_priority: None,
        voice_virtualization: None,
        chunk_is_looping: false,
        ducking: None,
        tail: None,
        spatial: None,
        has_panner: Some(true),
    })
    .unwrap();
    assert_eq!(core.project().unwrap().buses["sfx"].rtpc.len(), 2);
    assert_eq!(
        core.project().unwrap().snapshots["combat"].buses["sfx"]
            .rtpc
            .len(),
        1
    );
    assert_eq!(core.project().unwrap().sounds["step_a"].rtpc.len(), 1);

    // Atomic rename_rtpc across all 7 M1–M7 sites.
    let outcome = core.rename_rtpc("intensity", "heat").unwrap();
    assert_eq!(outcome.updated_references, 7);
    assert!(core.project().unwrap().rtpc_manifest.contains_key("heat"));
    assert_eq!(
        core.project().unwrap().buses["sfx"].rtpc[&RtpcTargetProperty::Gain].game_param,
        "heat"
    );
    assert_eq!(
        core.project().unwrap().buses["sfx"].rtpc[&RtpcTargetProperty::SendLevel].game_param,
        "heat"
    );
    assert_eq!(
        core.project().unwrap().snapshots["combat"].buses["sfx"].rtpc
            [&RtpcTargetProperty::FilterFrequency]
            .game_param,
        "heat"
    );
    assert_eq!(
        core.project().unwrap().sounds["step_a"].rtpc[&RtpcTargetProperty::Pan].game_param,
        "heat"
    );
    assert_eq!(
        core.project().unwrap().sounds["steps_sw"]
            .switch
            .as_ref()
            .unwrap()
            .switch_group,
        "heat"
    );

    // 1-step Undo / Redo restores all 7 sites.
    core.undo().unwrap();
    assert!(
        core.project()
            .unwrap()
            .rtpc_manifest
            .contains_key("intensity")
    );
    assert_eq!(
        core.project().unwrap().buses["sfx"].rtpc[&RtpcTargetProperty::Gain].game_param,
        "intensity"
    );
    core.redo().unwrap();
    assert_eq!(
        core.project().unwrap().buses["sfx"].rtpc[&RtpcTargetProperty::Gain].game_param,
        "heat"
    );

    // rename_bus updates rtpc.sendLevel.sendTargetBus.
    let bus_outcome = core.rename_bus("reverb_aux", "verb").unwrap();
    assert!(
        bus_outcome
            .updated_locations
            .iter()
            .any(|loc| loc == "buses.sfx.rtpc.sendLevel.sendTargetBus")
    );
    assert_eq!(
        core.project().unwrap().buses["sfx"].rtpc[&RtpcTargetProperty::SendLevel]
            .send_target_bus
            .as_deref(),
        Some("verb")
    );

    // Snapshot bus RTPC upsert requires existing override.
    assert_matches!(
        core.upsert_snapshot_bus_rtpc_binding(
            "combat",
            "master",
            RtpcTargetProperty::Gain,
            RtpcBinding::new("heat", curve),
        ),
        Err(OperationError::EntityNotFound {
            entity_type: EntityType::Bus,
            ..
        })
    );

    // Export Combined JSON, Split JSON, and TS Barrel.
    let combined = core.export_project().unwrap();
    let combined_json: Value =
        serde_json::from_str(&combined.files["scenegrid.config.json"]).unwrap();
    assert_eq!(
        combined_json["buses"]["sfx"]["rtpc"]["gain"]["gameParam"],
        json!("heat")
    );
    assert_eq!(
        combined_json["buses"]["sfx"]["rtpc"]["sendLevel"]["sendTargetBus"],
        json!("verb")
    );
    assert!(!combined_json["snapshots"]["combat"]["buses"]["sfx"]["rtpc"].is_null());
    assert!(
        !combined_json["soundMap"]["steps_lyr"]
            .as_object()
            .unwrap()
            .contains_key("rtpc")
    );

    core.update_export_config(ExportConfigUpdate {
        packaging_mode: PackagingModeOption::SplitJson,
        asset_base_url: "assets".to_string(),
        emit_bank_id: false,
        emit_cli_handoff: false,
        emit_registry_augmentation: false,
        export_output_dir: None,
        ram_quota_mb: None,
        global_voice_limit: None,
        seed: None,
    })
    .unwrap();
    let split = core.export_project().unwrap();
    let snap_split: Value = serde_json::from_str(&split.files["snapshots.json"]).unwrap();
    assert_eq!(
        snap_split["combat"]["buses"]["sfx"]["rtpc"]["filterFrequency"]["gameParam"],
        json!("heat")
    );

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
    let ts = core.export_project().unwrap();
    assert!(ts.files["Buses.ts"].contains("\"gameParam\": \"heat\""));
    assert!(ts.files["Snapshots.ts"].contains("\"filterFrequency\""));
    assert!(ts.files["SoundMap.ts"].contains("\"pan\""));
}
