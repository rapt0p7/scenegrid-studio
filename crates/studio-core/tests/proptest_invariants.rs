//! Property-based tests for `StudioCore` graph, serialization, export-separation,
//! safe-rename, and undo/redo invariants.

use std::collections::{BTreeMap, BTreeSet};

use proptest::prelude::*;
use studio_core::StudioCore;
use studio_core::scenegrid::model::{
    BankConfig, BusConfig, EventAction, EventConfig, ExportPackagingMode, SmartLoopConfig,
    SmartLoopRegion, SnapshotBusConfig, SnapshotConfig, SoundConfig, WavAssetSpec,
};
use studio_core::scenegrid::validation::DiagnosticCode;

const STUDIO_ONLY_KEYS: &[&str] = &[
    "studio_format_version",
    "target_console_version",
    "target_console_commit",
    "source_wav_dir",
    "export_output_dir",
    "transition_regions",
    "is_transition",
];

fn valid_id_strategy() -> impl Strategy<Value = String> {
    "[a-z][a-z0-9_-]{1,10}".prop_filter("avoid reserved master bus", |s| s != "master")
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    #[test]
    fn bus_send_dag_never_cycles_and_back_edge_always_cycles(
        node_count in 2usize..=6,
        gain_tenths in 1u32..=15,
        extra_forward_edges in prop::collection::vec((0usize..6, 0usize..6), 0..=6),
        back_hi_seed in any::<usize>(),
        back_lo_seed in any::<usize>(),
    ) {
        let gain = f64::from(gain_tenths) / 10.0;
        let mut core = StudioCore::new();
        core.create_project("Bus DAG Property");

        let mut buses = Vec::with_capacity(node_count);
        for i in 0..node_count {
            let mut bus = BusConfig::new(gain);
            if i + 1 < node_count {
                bus.sends.insert(format!("b{}", i + 1), 0.5);
            }
            buses.push(bus);
        }
        for (a, b) in extra_forward_edges {
            let src = a % node_count;
            let dst = b % node_count;
            if src < dst {
                buses[src].sends.insert(format!("b{dst}"), 0.25);
            }
        }
        for (i, bus) in buses.into_iter().enumerate() {
            core.add_bus(format!("b{i}"), bus).unwrap();
        }

        core.add_wav_asset(WavAssetSpec::new("stem0", 0.5, 1, 48_000))
            .unwrap();
        core.add_sound("snd0", SoundConfig::leaf("b0", "stem0"))
            .unwrap();
        core.add_bank("core", BankConfig::new(vec!["snd0".to_string()]))
            .unwrap();

        let dag_report = core.preflight_validate().unwrap();
        prop_assert!(
            dag_report.is_valid(),
            "expected acyclic bus DAG to validate, got errors: {:?}",
            dag_report.errors().collect::<Vec<_>>()
        );
        prop_assert!(
            !dag_report
                .errors()
                .any(|d| d.code == DiagnosticCode::CyclicBusSend)
        );

        let hi = 1 + (back_hi_seed % (node_count - 1));
        let lo = back_lo_seed % hi;
        let mut cyclic_bus = core.project().unwrap().buses[&format!("b{hi}")].clone();
        cyclic_bus.sends.insert(format!("b{lo}"), 0.5);
        core.update_bus(&format!("b{hi}"), cyclic_bus).unwrap();

        let cyclic_report = core.preflight_validate().unwrap();
        prop_assert!(
            cyclic_report
                .errors()
                .any(|d| d.code == DiagnosticCode::CyclicBusSend),
            "expected back-edge b{hi} -> b{lo} to trigger CyclicBusSend, got: {:?}",
            cyclic_report.errors().collect::<Vec<_>>()
        );
    }

    #[test]
    fn studio_json_round_trip_and_no_studio_metadata_leak_in_exports(
        project_name in "[A-Za-z0-9 _-]{1,24}".prop_filter("non-blank name", |s| !s.trim().is_empty()),
        bus_id in valid_id_strategy(),
        sound_id in valid_id_strategy(),
        gain_tenths in 1u32..=20,
    ) {
        let gain = f64::from(gain_tenths) / 10.0;
        let mut core = StudioCore::new();
        core.create_project(&project_name);
        core.add_bus("master", BusConfig::new(1.0)).unwrap();

        let mut bus = BusConfig::new(gain);
        bus.sends.insert("master".to_string(), 0.75);
        core.add_bus(&bus_id, bus).unwrap();

        core.add_wav_asset(WavAssetSpec::new(&sound_id, 0.5, 1, 48_000))
            .unwrap();
        core.add_sound(&sound_id, SoundConfig::leaf(&bus_id, &sound_id))
            .unwrap();
        let loop_stem = format!("{sound_id}_sl");
        core.add_wav_asset(WavAssetSpec::new(&loop_stem, 2.0, 2, 44_100))
            .unwrap();
        core.add_sound(
            &loop_stem,
            SoundConfig::smart_loop(
                &bus_id,
                &loop_stem,
                SmartLoopConfig {
                    regions: BTreeMap::from([
                        ("main".to_string(), SmartLoopRegion::from_samples(0, 44_100)),
                        (
                            "bridge".to_string(),
                            SmartLoopRegion::from_samples(44_100, 66_150),
                        ),
                    ]),
                    transition_regions: BTreeSet::from(["bridge".to_string()]),
                    bpm: Some(120.0),
                    ..Default::default()
                },
            ),
        )
        .unwrap();
        core.add_bank("core", BankConfig::new(vec![sound_id.clone(), loop_stem]))
            .unwrap();

        let original = core.project().unwrap().clone();
        let json = core.save_project_to_string().unwrap();

        let mut reopened = StudioCore::new();
        reopened.open_project_from_str(&json).unwrap();
        prop_assert_eq!(reopened.project().unwrap(), &original);

        for mode in [
            ExportPackagingMode::CombinedJson,
            ExportPackagingMode::SplitJson,
            ExportPackagingMode::EsTypeScriptBarrel,
        ] {
            core.set_export_packaging_mode(mode).unwrap();
            let bundle = core.export_project().unwrap();
            for (file_name, content) in &bundle.files {
                for key in STUDIO_ONLY_KEYS {
                    prop_assert!(
                        !content.contains(key),
                        "mode {mode:?} file '{file_name}' leaked Studio-only key '{key}'"
                    );
                }
            }
        }
    }

    #[test]
    fn safe_rename_and_undo_redo_round_trip_preserves_exact_state(
        ids in prop::collection::hash_set(valid_id_strategy(), 4),
    ) {
        let mut iter = ids.into_iter();
        let bus_old = iter.next().unwrap();
        let bus_new = iter.next().unwrap();
        let sound_old = iter.next().unwrap();
        let sound_new = iter.next().unwrap();

        let mut core = StudioCore::new();
        core.create_project("Rename & History Property");
        core.add_bus("master", BusConfig::new(1.0)).unwrap();

        let mut bus = BusConfig::new(0.8);
        bus.sends.insert("master".to_string(), 0.5);
        core.add_bus(&bus_old, bus).unwrap();

        core.add_wav_asset(WavAssetSpec::new(&sound_old, 0.5, 1, 48_000))
            .unwrap();
        core.add_sound(&sound_old, SoundConfig::leaf(&bus_old, &sound_old))
            .unwrap();
        core.add_bank("core", BankConfig::new(vec![sound_old.clone()]))
            .unwrap();
        core.add_snapshot(
            "snap",
            SnapshotConfig {
                buses: BTreeMap::from([(bus_old.clone(), SnapshotBusConfig::new(0.5))]),
            },
        )
        .unwrap();
        core.add_event(
            "ev",
            EventConfig {
                actions: vec![EventAction::play(sound_old.clone())],
            },
        )
        .unwrap();

        let baseline = core.project().unwrap().clone();
        core.rename_bus(&bus_old, &bus_new).unwrap();
        core.rename_sound(&sound_old, &sound_new).unwrap();

        let report = core.preflight_validate().unwrap();
        prop_assert!(
            report.is_valid(),
            "expected valid project after safe renames, got: {:?}",
            report.errors().collect::<Vec<_>>()
        );
        let after_renames = core.project().unwrap().clone();

        core.undo().unwrap();
        core.undo().unwrap();
        prop_assert_eq!(core.project().unwrap(), &baseline);

        core.redo().unwrap();
        core.redo().unwrap();
        prop_assert_eq!(core.project().unwrap(), &after_renames);
    }
}
