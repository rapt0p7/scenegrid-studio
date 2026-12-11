//! Integration tests for M3.1 bus `filter` (8 biquad types + `reverb`) and `sidechain`.

use std::path::PathBuf;

use serde_json::Value;
use studio_core::StudioCore;
use studio_core::scenegrid::model::{
    BankConfig, BiquadFilterType, BusConfig, BusFilterConfig, BusSidechainConfig,
    ExportPackagingMode, SoundConfig, WavAssetSpec,
};
use studio_core::scenegrid::validation::{DiagnosticCode, DiagnosticSeverity, EntityType};

const ALL_BIQUAD_TYPES: [(BiquadFilterType, &str); 8] = [
    (BiquadFilterType::Lowpass, "lowpass"),
    (BiquadFilterType::Highpass, "highpass"),
    (BiquadFilterType::Bandpass, "bandpass"),
    (BiquadFilterType::Lowshelf, "lowshelf"),
    (BiquadFilterType::Highshelf, "highshelf"),
    (BiquadFilterType::Peaking, "peaking"),
    (BiquadFilterType::Notch, "notch"),
    (BiquadFilterType::Allpass, "allpass"),
];

fn fixture_path(relative: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join(relative)
}

fn minimal_project_core() -> StudioCore {
    let mut core = StudioCore::new();
    core.create_project("m3-bus-filter-sidechain");
    core.add_bus("master", BusConfig::new(1.0)).unwrap();
    core.add_wav_asset(WavAssetSpec::new("tone", 1.0, 1, 48_000))
        .unwrap();
    core.add_sound("tone", SoundConfig::leaf("master", "tone"))
        .unwrap();
    core.add_bank("core", BankConfig::new(vec!["tone".to_string()]))
        .unwrap();
    core
}

#[test]
fn studio_json_round_trip_preserves_backward_compatibility_and_new_bus_fields() {
    // M1/M2 fixtures load with filter == None, sidechain == None, and omit them on save.
    for fixture in [
        "minimal-valid/project.studio.json",
        "multi-bus-basic/project.studio.json",
    ] {
        let mut core = StudioCore::new();
        core.open_project_file(fixture_path(fixture)).unwrap();
        let project = core.project().unwrap();
        for bus in project.buses.values() {
            assert_eq!(bus.filter, None);
            assert_eq!(bus.sidechain, None);
        }

        let saved_json: Value =
            serde_json::from_str(&core.save_project_to_string().unwrap()).unwrap();
        let buses_obj = saved_json["buses"].as_object().unwrap();
        for bus_val in buses_obj.values() {
            let obj = bus_val.as_object().unwrap();
            assert!(!obj.contains_key("filter"));
            assert!(!obj.contains_key("sidechain"));
        }
    }

    // New project with all 8 biquad types (with/without Q), reverb (with/without params), and sidechain.
    let mut core = minimal_project_core();
    for (idx, (filter_type, expected_name)) in ALL_BIQUAD_TYPES.iter().enumerate() {
        let mut bus = BusConfig::new(0.8);
        bus.sends.insert("master".to_string(), 1.0);
        bus.filter = Some(BusFilterConfig::biquad(
            *filter_type,
            500.0 + (idx as f64) * 250.0,
            if idx.is_multiple_of(2) {
                Some(1.4)
            } else {
                None
            },
        ));
        bus.sidechain = Some(BusSidechainConfig {
            enabled: idx.is_multiple_of(2),
        });
        core.add_bus(format!("bq_{expected_name}"), bus).unwrap();
    }

    let mut reverb_full = BusConfig::new(0.7);
    reverb_full.sends.insert("master".to_string(), 1.0);
    reverb_full.filter = Some(BusFilterConfig::reverb(Some(2.5), Some(3.0)));
    reverb_full.sidechain = Some(BusSidechainConfig { enabled: true });
    core.add_bus("reverb_full", reverb_full).unwrap();

    let mut reverb_defaults = BusConfig::new(0.6);
    reverb_defaults.sends.insert("master".to_string(), 1.0);
    reverb_defaults.filter = Some(BusFilterConfig::reverb(None, None));
    core.add_bus("reverb_defaults", reverb_defaults).unwrap();

    let saved = core.save_project_to_string().unwrap();
    let saved_json: Value = serde_json::from_str(&saved).unwrap();

    // Check serialized .studio.json wire shapes directly.
    assert_eq!(
        saved_json["buses"]["bq_lowpass"]["filter"]["type"],
        "lowpass"
    );
    assert_eq!(saved_json["buses"]["bq_lowpass"]["filter"]["Q"], 1.4);
    assert!(
        !saved_json["buses"]["bq_highpass"]["filter"]
            .as_object()
            .unwrap()
            .contains_key("Q")
    );
    assert_eq!(
        saved_json["buses"]["reverb_full"]["filter"],
        serde_json::json!({
            "type": "reverb",
            "reverbTime": 2.5,
            "reverbDecay": 3.0
        })
    );
    assert_eq!(
        saved_json["buses"]["reverb_defaults"]["filter"],
        serde_json::json!({ "type": "reverb" })
    );
    assert_eq!(
        saved_json["buses"]["bq_highpass"]["sidechain"],
        serde_json::json!({ "enabled": false })
    );

    let mut reopened = StudioCore::new();
    reopened.open_project_from_str(&saved).unwrap();
    assert_eq!(reopened.project(), core.project());
}

#[test]
fn deserialization_rejects_malformed_or_cross_variant_bus_filters() {
    let invalid_filters = [
        r#"{"type":"unknown","frequency":1000}"#,
        r#"{"type":"lowpass"}"#,
        r#"{"type":"lowpass","frequency":1000,"reverbTime":2.0}"#,
        r#"{"type":"highpass","frequency":1000,"reverbDecay":1.5}"#,
        r#"{"type":"reverb","frequency":1000}"#,
        r#"{"type":"reverb","Q":1.0}"#,
    ];

    for raw in invalid_filters {
        let res: Result<BusFilterConfig, _> = serde_json::from_str(raw);
        assert!(
            res.is_err(),
            "expected filter JSON to fail deserialization: {raw}"
        );
    }
}

#[test]
fn preflight_validates_positive_and_negative_bus_filter_bounds() {
    // Positive: all 8 biquad types (with and without Q) + reverb variants + sidechain.
    let mut valid = minimal_project_core();
    for (idx, (filter_type, name)) in ALL_BIQUAD_TYPES.iter().enumerate() {
        let mut bus = BusConfig::new(0.9);
        bus.filter = Some(BusFilterConfig::biquad(
            *filter_type,
            100.0 * ((idx + 1) as f64),
            if idx % 2 == 0 { Some(0.707) } else { None },
        ));
        bus.sidechain = Some(BusSidechainConfig { enabled: true });
        valid.add_bus(format!("b_{name}"), bus).unwrap();
    }

    let mut rev_a = BusConfig::new(0.7);
    rev_a.filter = Some(BusFilterConfig::reverb(Some(1.5), Some(2.0)));
    valid.add_bus("rev_a", rev_a).unwrap();

    let mut rev_b = BusConfig::new(0.7);
    rev_b.filter = Some(BusFilterConfig::reverb(Some(1.5), None));
    valid.add_bus("rev_b", rev_b).unwrap();

    let mut rev_c = BusConfig::new(0.7);
    rev_c.filter = Some(BusFilterConfig::reverb(None, None));
    valid.add_bus("rev_c", rev_c).unwrap();

    let report = valid.preflight_validate().unwrap();
    assert!(report.is_valid(), "unexpected errors: {report:?}");
    assert_eq!(report.warnings().count(), 0);

    // Negative: invalid biquad frequency, biquad Q, reverbTime, and reverbDecay.
    let bad_cases = [
        (
            BusFilterConfig::biquad(BiquadFilterType::Lowpass, 0.0, None),
            "buses.test_bus.filter.frequency",
        ),
        (
            BusFilterConfig::biquad(BiquadFilterType::Lowpass, -200.0, None),
            "buses.test_bus.filter.frequency",
        ),
        (
            BusFilterConfig::biquad(BiquadFilterType::Lowpass, f64::NAN, None),
            "buses.test_bus.filter.frequency",
        ),
        (
            BusFilterConfig::biquad(BiquadFilterType::Lowpass, f64::INFINITY, None),
            "buses.test_bus.filter.frequency",
        ),
        (
            BusFilterConfig::biquad(BiquadFilterType::Peaking, 1000.0, Some(0.0)),
            "buses.test_bus.filter.Q",
        ),
        (
            BusFilterConfig::biquad(BiquadFilterType::Peaking, 1000.0, Some(-1.5)),
            "buses.test_bus.filter.Q",
        ),
        (
            BusFilterConfig::biquad(BiquadFilterType::Peaking, 1000.0, Some(f64::NAN)),
            "buses.test_bus.filter.Q",
        ),
        (
            BusFilterConfig::biquad(BiquadFilterType::Peaking, 1000.0, Some(f64::INFINITY)),
            "buses.test_bus.filter.Q",
        ),
        (
            BusFilterConfig::reverb(Some(0.0), Some(2.0)),
            "buses.test_bus.filter.reverbTime",
        ),
        (
            BusFilterConfig::reverb(Some(-1.0), Some(2.0)),
            "buses.test_bus.filter.reverbTime",
        ),
        (
            BusFilterConfig::reverb(Some(f64::NAN), None),
            "buses.test_bus.filter.reverbTime",
        ),
        (
            BusFilterConfig::reverb(Some(f64::NEG_INFINITY), None),
            "buses.test_bus.filter.reverbTime",
        ),
        (
            BusFilterConfig::reverb(Some(2.0), Some(0.0)),
            "buses.test_bus.filter.reverbDecay",
        ),
        (
            BusFilterConfig::reverb(Some(2.0), Some(-0.5)),
            "buses.test_bus.filter.reverbDecay",
        ),
        (
            BusFilterConfig::reverb(None, Some(f64::NAN)),
            "buses.test_bus.filter.reverbDecay",
        ),
        (
            BusFilterConfig::reverb(None, Some(f64::INFINITY)),
            "buses.test_bus.filter.reverbDecay",
        ),
    ];

    for (bad_filter, expected_field_path) in bad_cases {
        let mut core = minimal_project_core();
        let mut bus = BusConfig::new(0.8);
        bus.filter = Some(bad_filter);
        core.add_bus("test_bus", bus).unwrap();

        let report = core.preflight_validate().unwrap();
        assert!(
            !report.is_valid(),
            "expected preflight failure for {expected_field_path}"
        );
        let errors: Vec<_> = report.errors().collect();
        assert_eq!(errors.len(), 1, "unexpected errors: {errors:?}");
        assert_eq!(errors[0].severity, DiagnosticSeverity::Error);
        assert_eq!(errors[0].code, DiagnosticCode::InvalidBusFilter);
        assert_eq!(errors[0].entity_type, EntityType::Bus);
        assert_eq!(errors[0].entity_id, "test_bus");
        assert_eq!(errors[0].field_path, expected_field_path);
    }

    // Multiple invalid fields on a single filter report both errors.
    let mut multi_err = minimal_project_core();
    let mut bad_bus = BusConfig::new(0.8);
    bad_bus.filter = Some(BusFilterConfig::biquad(
        BiquadFilterType::Bandpass,
        -10.0,
        Some(0.0),
    ));
    multi_err.add_bus("multi_bad", bad_bus).unwrap();
    let multi_report = multi_err.preflight_validate().unwrap();
    assert_eq!(multi_report.errors().count(), 2);
}

#[test]
fn export_emits_filter_and_sidechain_consistently_across_all_three_modes() {
    let mut core = minimal_project_core();

    let mut bq_with_q = BusConfig::new(0.85);
    bq_with_q.sends.insert("master".to_string(), 1.0);
    bq_with_q.filter = Some(BusFilterConfig::biquad(
        BiquadFilterType::Lowpass,
        2400.0,
        Some(1.25),
    ));
    bq_with_q.sidechain = Some(BusSidechainConfig { enabled: true });
    core.add_bus("sfx_biquad", bq_with_q).unwrap();

    let mut bq_no_q = BusConfig::new(0.9);
    bq_no_q.sends.insert("master".to_string(), 1.0);
    bq_no_q.filter = Some(BusFilterConfig::biquad(
        BiquadFilterType::Highpass,
        120.0,
        None,
    ));
    // Explicitly disabled sidechain must be omitted from runtime SceneGrid payloads.
    bq_no_q.sidechain = Some(BusSidechainConfig { enabled: false });
    core.add_bus("vox_biquad", bq_no_q).unwrap();

    let mut reverb = BusConfig::new(0.6);
    reverb.sends.insert("master".to_string(), 1.0);
    reverb.filter = Some(BusFilterConfig::reverb(Some(2.5), Some(3.0)));
    core.add_bus("reverb_aux", reverb).unwrap();

    let mut reverb_minimal = BusConfig::new(0.5);
    reverb_minimal.sends.insert("master".to_string(), 1.0);
    reverb_minimal.filter = Some(BusFilterConfig::reverb(None, None));
    core.add_bus("reverb_min", reverb_minimal).unwrap();

    core.set_export_packaging_mode(ExportPackagingMode::CombinedJson)
        .unwrap();
    let combined_bundle = core.export_project().unwrap();
    let combined_raw = &combined_bundle.files["scenegrid.config.json"];
    let combined: Value = serde_json::from_str(combined_raw).unwrap();

    let buses = &combined["buses"];
    // Master has neither filter nor sidechain.
    assert_eq!(buses["master"], serde_json::json!({ "gain": 1.0 }));

    // Biquad with uppercase Q, no gain field, and enabled sidechain.
    let sfx_filter = buses["sfx_biquad"]["filter"].as_object().unwrap();
    assert_eq!(sfx_filter.get("type"), Some(&serde_json::json!("lowpass")));
    assert_eq!(
        sfx_filter.get("frequency"),
        Some(&serde_json::json!(2400.0))
    );
    assert_eq!(sfx_filter.get("Q"), Some(&serde_json::json!(1.25)));
    assert!(!sfx_filter.contains_key("q"));
    assert!(!sfx_filter.contains_key("gain"));
    assert_eq!(
        buses["sfx_biquad"]["sidechain"],
        serde_json::json!({ "enabled": true })
    );

    // Biquad without Q omits Q and omits disabled sidechain.
    let vox_obj = buses["vox_biquad"].as_object().unwrap();
    assert!(!vox_obj.contains_key("sidechain"));
    let vox_filter = vox_obj["filter"].as_object().unwrap();
    assert_eq!(vox_filter.get("type"), Some(&serde_json::json!("highpass")));
    assert_eq!(vox_filter.get("frequency"), Some(&serde_json::json!(120.0)));
    assert!(!vox_filter.contains_key("Q"));
    assert!(!vox_filter.contains_key("gain"));

    // Reverb never emits frequency, Q, or gain.
    let rev_filter = buses["reverb_aux"]["filter"].as_object().unwrap();
    assert_eq!(rev_filter.get("type"), Some(&serde_json::json!("reverb")));
    assert_eq!(rev_filter.get("reverbTime"), Some(&serde_json::json!(2.5)));
    assert_eq!(rev_filter.get("reverbDecay"), Some(&serde_json::json!(3.0)));
    assert!(!rev_filter.contains_key("frequency"));
    assert!(!rev_filter.contains_key("Q"));
    assert!(!rev_filter.contains_key("gain"));

    assert_eq!(
        buses["reverb_min"]["filter"],
        serde_json::json!({ "type": "reverb" })
    );

    // Split JSON matches Combined JSON buses.
    core.set_export_packaging_mode(ExportPackagingMode::SplitJson)
        .unwrap();
    let split_bundle = core.export_project().unwrap();
    let split_buses: Value = serde_json::from_str(&split_bundle.files["buses.json"]).unwrap();
    assert_eq!(split_buses, combined["buses"]);

    // ES / TypeScript Barrel wraps exact buses.json in `export default ... as const;\n`.
    core.set_export_packaging_mode(ExportPackagingMode::EsTypeScriptBarrel)
        .unwrap();
    let ts_bundle = core.export_project().unwrap();
    let expected_buses_ts = format!(
        "export default {} as const;\n",
        split_bundle.files["buses.json"].trim_end_matches('\n')
    );
    assert_eq!(ts_bundle.files["Buses.ts"], expected_buses_ts);

    // Determinism & zero Studio metadata leakage across all modes.
    for bundle in [&combined_bundle, &split_bundle, &ts_bundle] {
        for content in bundle.files.values() {
            assert!(!content.contains("studio_format_version"));
            assert!(!content.contains("target_console_version"));
            assert!(!content.contains("target_console_commit"));
        }
    }
    let ts_bundle_repeat = core.export_project().unwrap();
    assert_eq!(
        ts_bundle_repeat.files["Buses.ts"],
        ts_bundle.files["Buses.ts"]
    );
}
