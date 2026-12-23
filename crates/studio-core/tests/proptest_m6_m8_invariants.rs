//! Property-based tests for M6–M8 invariants:
//! 1. Composite sound graph acyclicity, manifest exclusion, and cycle detection.
//! 2. `evaluate_rtpc_curve` mathematical invariants and invalid-input guards.
//! 3. M7 + M8 multi-site safe rename and exact single-step undo/redo restoration.
//! 4. M8 zero Studio-metadata leak and 4-element `SmartLoop` region tuples.
//! 5. WAV package export determinism, stem collision safety, and stale-artifact handling.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use proptest::prelude::*;
use serde_json::{Value, json};
use studio_core::StudioCore;
use studio_core::operations::{OperationError, SmartLoopRegionInput, SmartLoopSoundInput};
use studio_core::scenegrid::model::{
    BankConfig, BusConfig, ConditionOperator, ContainerConfig, ContainerMode, ContainerSourceItem,
    EventAction, EventActionCondition, EventConfig, ExportPackagingMode, LayerConfig,
    LayeredConfig, MusicFsmConfig, MusicStateNode, MusicTransitionEdge, MusicTransitionOptions,
    QuantizeType, RtpcBinding, RtpcCurve, RtpcCurvePresetType, RtpcPoint2D, RtpcTargetProperty,
    ScattererConfig, SequencerConfig, SequencerPpqn, SmartLoopConfig, SmartLoopMagnetConfig,
    SmartLoopOffsetMode, SmartLoopRegion, SnapshotBusConfig, SnapshotConfig, SoundConfig,
    SoundKind, SwitchConfig, TransitionBlendMode, WavAssetSpec, evaluate_rtpc_curve,
};
use studio_core::scenegrid::validation::DiagnosticCode;

static TEST_SEQ: AtomicU64 = AtomicU64::new(0);

struct TempTestDir {
    dir: PathBuf,
}

impl TempTestDir {
    fn new(tag: &str) -> Self {
        let seq = TEST_SEQ.fetch_add(1, Ordering::Relaxed);
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        let dir = std::env::temp_dir().join(format!(
            "scenegrid-m6-m8-proptest-{tag}-{}-{nanos}-{seq}",
            std::process::id()
        ));
        fs::create_dir_all(&dir).unwrap();
        Self { dir }
    }

    fn path(&self) -> &Path {
        &self.dir
    }
}

impl Drop for TempTestDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.dir);
    }
}

fn build_pcm_wav(channels: u16, sample_rate: u32, bits_per_sample: u16, frames: usize) -> Vec<u8> {
    let bytes_per_sample = usize::from(bits_per_sample / 8);
    let block_align = channels * (bits_per_sample / 8);
    let byte_rate = sample_rate * u32::from(block_align);
    let data_size = frames * usize::from(channels) * bytes_per_sample;
    let riff_size = 4 + (8 + 16) + (8 + data_size);

    let mut out = Vec::with_capacity(8 + riff_size);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(riff_size as u32).to_le_bytes());
    out.extend_from_slice(b"WAVE");
    out.extend_from_slice(b"fmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes()); // WAVE_FORMAT_PCM
    out.extend_from_slice(&channels.to_le_bytes());
    out.extend_from_slice(&sample_rate.to_le_bytes());
    out.extend_from_slice(&byte_rate.to_le_bytes());
    out.extend_from_slice(&block_align.to_le_bytes());
    out.extend_from_slice(&bits_per_sample.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&(data_size as u32).to_le_bytes());
    out.resize(out.len() + data_size, 0u8);
    out
}

fn collect_files_recursive(root: &Path) -> BTreeMap<String, Vec<u8>> {
    fn walk(base: &Path, current: &Path, out: &mut BTreeMap<String, Vec<u8>>) {
        for entry in fs::read_dir(current).unwrap().flatten() {
            let path = entry.path();
            if path.is_dir() {
                walk(base, &path, out);
            } else if path.is_file() {
                let rel = path
                    .strip_prefix(base)
                    .unwrap()
                    .to_string_lossy()
                    .replace('\\', "/");
                out.insert(rel, fs::read(&path).unwrap());
            }
        }
    }

    let mut out = BTreeMap::new();
    if root.is_dir() {
        walk(root, root, &mut out);
    }
    out
}

fn prefixed_id_strategy() -> impl Strategy<Value = String> {
    "[a-z][a-z0-9_]{1,8}".prop_map(|s| format!("p_{s}"))
}

fn curve_preset_strategy() -> impl Strategy<Value = RtpcCurvePresetType> {
    prop_oneof![
        Just(RtpcCurvePresetType::Linear),
        Just(RtpcCurvePresetType::Logarithmic),
        Just(RtpcCurvePresetType::Exponential),
        Just(RtpcCurvePresetType::SCurve),
    ]
}

fn json_object_keys(raw: &str) -> BTreeSet<String> {
    let parsed: Value = serde_json::from_str(raw).unwrap();
    parsed
        .as_object()
        .unwrap()
        .keys()
        .cloned()
        .collect::<BTreeSet<_>>()
}

fn json_nested_object_keys(raw: &str, field: &str) -> BTreeSet<String> {
    let parsed: Value = serde_json::from_str(raw).unwrap();
    parsed[field]
        .as_object()
        .unwrap()
        .keys()
        .cloned()
        .collect::<BTreeSet<_>>()
}

fn assert_no_options_grid_key(value: &Value, context: &str) {
    match value {
        Value::Object(map) => {
            if let Some(kind) = map.get("type").and_then(Value::as_str)
                && kind == "music_transition"
                && let Some(opts) = map.get("options").and_then(Value::as_object)
            {
                assert!(
                    !opts.contains_key("grid"),
                    "{context}: music_transition.options leaked runtime-only 'grid'"
                );
            }
            for (k, v) in map {
                assert_no_options_grid_key(v, &format!("{context}.{k}"));
            }
        }
        Value::Array(items) => {
            for (idx, item) in items.iter().enumerate() {
                assert_no_options_grid_key(item, &format!("{context}[{idx}]"));
            }
        }
        _ => {}
    }
}

fn assert_all_smart_loop_regions_are_4_tuples(sound_map: &Value, context: &str) {
    let sounds = sound_map.as_object().expect("soundMap must be JSON object");
    for (sound_id, entry) in sounds {
        if let Some(regions) = entry
            .get("smartLoop")
            .and_then(|sl| sl.get("regions"))
            .and_then(Value::as_object)
        {
            for (region_id, region_val) in regions {
                let arr = region_val.as_array().unwrap_or_else(|| {
                    panic!("{context}: {sound_id}.{region_id} must be an array")
                });
                assert_eq!(
                    arr.len(),
                    4,
                    "{context}: {sound_id}.{region_id} must be a 4-element tuple, got {arr:?}"
                );
                for (i, item) in arr.iter().enumerate() {
                    assert!(
                        item.is_number(),
                        "{context}: {sound_id}.{region_id}[{i}] must be numeric, got {item:?}"
                    );
                }
            }
        }
    }
}

fn build_valid_m7_m8_core(
    rtpc_id: &str,
    reg_loop_id: &str,
    reg_trans_id: &str,
    state_a_id: &str,
    state_b_id: &str,
) -> StudioCore {
    let mut core = StudioCore::new();
    core.create_project("M7 M8 Rename Property");
    core.add_bus("master", BusConfig::new(1.0)).unwrap();

    let mut music = BusConfig::new(1.0);
    music.sends.insert("master".to_string(), 0.5);
    music.rtpc.insert(
        RtpcTargetProperty::Gain,
        RtpcBinding::new(
            rtpc_id,
            RtpcCurve::preset(RtpcCurvePresetType::Linear, 0.0, 1.0, 0.0, 1.0),
        ),
    );
    core.add_bus("music", music).unwrap();

    core.upsert_rtpc_param_from_input(studio_core::operations::RtpcParamUpsertInput {
        id: rtpc_id.to_string(),
        default_value: Some(0.5),
        attack: Some(10.0),
        release: Some(20.0),
    })
    .unwrap();

    core.add_wav_asset(WavAssetSpec::new("sfx_hit", 0.5, 1, 44_100))
        .unwrap();
    let mut leaf = SoundConfig::leaf("master", "sfx_hit");
    leaf.rtpc.insert(
        RtpcTargetProperty::Pitch,
        RtpcBinding::new(
            rtpc_id,
            RtpcCurve::preset(RtpcCurvePresetType::Linear, 0.0, 1.0, 0.5, 1.5),
        ),
    );
    core.add_sound("sfx_hit", leaf).unwrap();

    core.add_sound(
        "sw_mat",
        SoundConfig::switch(
            None,
            SwitchConfig {
                switch_group: rtpc_id.to_string(),
                switches: BTreeMap::from([("wood".to_string(), "sfx_hit".to_string())]),
                default_switch: Some("sfx_hit".to_string()),
                hysteresis: Some(0.1),
            },
        ),
    )
    .unwrap();

    core.add_wav_asset(WavAssetSpec::new("bgm", 4.0, 2, 44_100))
        .unwrap();
    core.add_sound(
        "bgm",
        SoundConfig::smart_loop(
            "music",
            "bgm",
            SmartLoopConfig {
                regions: BTreeMap::from([
                    (
                        reg_loop_id.to_string(),
                        SmartLoopRegion::from_samples(0, 44_100),
                    ),
                    (
                        "loop_b".to_string(),
                        SmartLoopRegion::from_samples(44_100, 88_200),
                    ),
                    (
                        reg_trans_id.to_string(),
                        SmartLoopRegion::from_samples(88_200, 110_250),
                    ),
                ]),
                transition_regions: BTreeSet::from([reg_trans_id.to_string()]),
                bpm: Some(120.0),
                beats_per_bar: Some(4.0),
                crossfade: Some(25.0),
                magnets: vec![SmartLoopMagnetConfig {
                    region: reg_loop_id.to_string(),
                    target_region: "loop_b".to_string(),
                    condition: EventActionCondition::new(rtpc_id, ConditionOperator::Gt, 0.5, None),
                    quantize: QuantizeType::NextBar,
                    transition_region_name: Some(reg_trans_id.to_string()),
                    crossfade_duration: Some(15.0),
                    tail_duration: None,
                    offset_mode: Some(SmartLoopOffsetMode::Relative),
                }],
            },
        ),
    )
    .unwrap();

    core.add_bank(
        "core",
        BankConfig::new(vec!["sfx_hit".to_string(), "bgm".to_string()]),
    )
    .unwrap();

    let mut snap_music = SnapshotBusConfig::new(0.8);
    snap_music.rtpc.insert(
        RtpcTargetProperty::Gain,
        RtpcBinding::new(
            rtpc_id,
            RtpcCurve::preset(RtpcCurvePresetType::Linear, 0.0, 1.0, 0.2, 1.0),
        ),
    );
    core.add_snapshot(
        "combat_snap",
        SnapshotConfig {
            buses: BTreeMap::from([("music".to_string(), snap_music)]),
        },
    )
    .unwrap();

    core.set_music_fsm(studio_core::operations::MusicFsmInput {
        initial_state: state_a_id.to_string(),
        global_edges: vec![MusicTransitionEdge {
            target_state: state_b_id.to_string(),
            conditions: vec![EventActionCondition::new(
                rtpc_id,
                ConditionOperator::Gte,
                0.7,
                None,
            )],
            sync_rule: QuantizeType::NextBar,
            interruptable: true,
            crossfade_duration: Some(20.0),
            transition_region_name: Some(reg_trans_id.to_string()),
            stinger_id: Some("sfx_hit".to_string()),
        }],
        states: BTreeMap::from([
            (
                state_a_id.to_string(),
                MusicStateNode {
                    id: state_a_id.to_string(),
                    sound_id: "bgm".to_string(),
                    sequencer_region: reg_loop_id.to_string(),
                    active_snapshot: Some("combat_snap".to_string()),
                    edges: vec![MusicTransitionEdge {
                        target_state: state_b_id.to_string(),
                        conditions: vec![EventActionCondition::new(
                            rtpc_id,
                            ConditionOperator::Gt,
                            0.5,
                            None,
                        )],
                        sync_rule: QuantizeType::NextBeat,
                        interruptable: false,
                        crossfade_duration: None,
                        transition_region_name: Some(reg_trans_id.to_string()),
                        stinger_id: None,
                    }],
                },
            ),
            (
                state_b_id.to_string(),
                MusicStateNode {
                    id: state_b_id.to_string(),
                    sound_id: "bgm".to_string(),
                    sequencer_region: "loop_b".to_string(),
                    active_snapshot: None,
                    edges: vec![MusicTransitionEdge {
                        target_state: state_a_id.to_string(),
                        conditions: vec![EventActionCondition::new(
                            rtpc_id,
                            ConditionOperator::Lt,
                            0.4,
                            None,
                        )],
                        sync_rule: QuantizeType::NextBar,
                        interruptable: true,
                        crossfade_duration: Some(10.0),
                        transition_region_name: None,
                        stinger_id: None,
                    }],
                },
            ),
        ]),
    })
    .unwrap();

    core.add_event(
        "ev_music",
        EventConfig {
            actions: vec![
                EventAction::set_rtpc(rtpc_id, 0.5),
                EventAction::start_loop("bgm", reg_loop_id).with_condition(
                    EventActionCondition::new(rtpc_id, ConditionOperator::Gte, 0.0, None),
                ),
                EventAction::music_transition(
                    "bgm",
                    reg_loop_id,
                    Some(reg_trans_id.to_string()),
                    None,
                ),
            ],
        },
    )
    .unwrap();

    core
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(48))]

    #[test]
    fn composite_sound_dag_manifest_exclusion_and_cycle_detection(
        leaf_count in 2usize..=4,
        extra_kind_tags in prop::collection::vec(0u8..4, 0..=2),
        use_weighted in any::<bool>(),
        use_sequence in any::<bool>(),
        cross_cycle_seed in any::<usize>(),
    ) {
        let mut core = StudioCore::new();
        core.create_project("Composite DAG Property");
        core.add_bus("master", BusConfig::new(1.0)).unwrap();
        core.upsert_rtpc_param_from_input(studio_core::operations::RtpcParamUpsertInput {
            id: "surface".to_string(),
            default_value: Some(0.0),
            attack: None,
            release: None,
        })
        .unwrap();

        let mut settings = core.project().unwrap().export_settings.clone();
        settings.emit_cli_handoff = true;
        core.set_export_settings(settings).unwrap();

        let mut leaf_ids = Vec::with_capacity(leaf_count);
        for i in 0..leaf_count {
            let id = format!("leaf_{i}");
            core.add_wav_asset(WavAssetSpec::new(&id, 0.25, 1, 44_100))
                .unwrap();
            core.add_sound(&id, SoundConfig::leaf("master", &id))
                .unwrap();
            leaf_ids.push(id);
        }

        // Always include all 4 composite kinds, plus optional extra nodes in topological order.
        let mut comp_kinds = vec![
            SoundKind::Layered,
            SoundKind::Container,
            SoundKind::Switch,
            SoundKind::Scatterer,
        ];
        for tag in extra_kind_tags {
            let kind = match tag {
                0 => SoundKind::Layered,
                1 => SoundKind::Container,
                2 => SoundKind::Switch,
                _ => SoundKind::Scatterer,
            };
            comp_kinds.push(kind);
        }

        let mut bank_sounds = leaf_ids.clone();
        let mut comp_ids = Vec::with_capacity(comp_kinds.len());
        let mut non_layered_ids = Vec::new();
        let mut layered_ids = Vec::new();

        for (idx, kind) in comp_kinds.iter().copied().enumerate() {
            let id = format!("comp_{idx}");
            let prior_target = non_layered_ids
                .last()
                .cloned()
                .unwrap_or_else(|| leaf_ids[idx % leaf_ids.len()].clone());
            let leaf_target = leaf_ids[idx % leaf_ids.len()].clone();

            match kind {
                SoundKind::Layered => {
                    core.add_sound(
                        &id,
                        SoundConfig::layered(
                            "master",
                            LayeredConfig {
                                layers: vec![
                                    LayerConfig::new(&leaf_target, 0.0, 1.0, 1.0),
                                    LayerConfig::new(
                                        &leaf_ids[(idx + 1) % leaf_ids.len()],
                                        5.0,
                                        1.0,
                                        1.0,
                                    ),
                                ],
                            },
                        ),
                    )
                    .unwrap();
                    bank_sounds.push(id.clone());
                    layered_ids.push(id.clone());
                }
                SoundKind::Container => {
                    let item = if use_weighted {
                        ContainerSourceItem::Weighted {
                            id: prior_target.clone(),
                            weight: 1.5,
                        }
                    } else {
                        ContainerSourceItem::SoundId(prior_target.clone())
                    };
                    core.add_sound(
                        &id,
                        SoundConfig::container(
                            None,
                            ContainerConfig {
                                mode: if use_sequence {
                                    ContainerMode::Sequence
                                } else {
                                    ContainerMode::Random
                                },
                                sources: vec![
                                    item,
                                    ContainerSourceItem::SoundId(leaf_target.clone()),
                                ],
                                volume_range: None,
                                pitch_range: None,
                            },
                        ),
                    )
                    .unwrap();
                    non_layered_ids.push(id.clone());
                }
                SoundKind::Switch => {
                    core.add_sound(
                        &id,
                        SoundConfig::switch(
                            None,
                            SwitchConfig {
                                switch_group: "surface".to_string(),
                                switches: BTreeMap::from([
                                    ("a".to_string(), prior_target.clone()),
                                    ("b".to_string(), leaf_target.clone()),
                                ]),
                                default_switch: Some(leaf_target.clone()),
                                hysteresis: None,
                            },
                        ),
                    )
                    .unwrap();
                    non_layered_ids.push(id.clone());
                }
                SoundKind::Scatterer => {
                    let item = if use_weighted {
                        ContainerSourceItem::Weighted {
                            id: prior_target.clone(),
                            weight: 2.0,
                        }
                    } else {
                        ContainerSourceItem::SoundId(prior_target.clone())
                    };
                    core.add_sound(
                        &id,
                        SoundConfig::scatterer(ScattererConfig {
                            sources: vec![item],
                            spawn_rate: [100.0, 500.0],
                            scatter_distance: None,
                            max_polyphony: Some(4),
                            sync: None,
                        }),
                    )
                    .unwrap();
                    non_layered_ids.push(id.clone());
                }
                SoundKind::Leaf | SoundKind::SmartLoop => unreachable!(),
            }
            comp_ids.push((id, kind));
        }

        core.add_bank("core", BankConfig::new(bank_sounds)).unwrap();

        let dag_report = core.preflight_validate().unwrap();
        prop_assert!(
            dag_report.is_valid(),
            "expected acyclic composite DAG to validate, got errors: {:?}",
            dag_report.errors().collect::<Vec<_>>()
        );
        prop_assert!(!dag_report.has_code(DiagnosticCode::CyclicSoundReference));

        let expected_leaf_set: BTreeSet<String> = leaf_ids.iter().cloned().collect();
        let composite_set: BTreeSet<String> = comp_ids.iter().map(|(id, _)| id.clone()).collect();

        for mode in [
            ExportPackagingMode::CombinedJson,
            ExportPackagingMode::SplitJson,
            ExportPackagingMode::EsTypeScriptBarrel,
        ] {
            core.set_export_packaging_mode(mode).unwrap();
            let bundle = core.export_project().unwrap();

            let (manifest_keys, sizes_keys) = match mode {
                ExportPackagingMode::CombinedJson => {
                    let raw = &bundle.files["scenegrid.config.json"];
                    (
                        json_nested_object_keys(raw, "manifest"),
                        json_nested_object_keys(raw, "precalculatedSizes"),
                    )
                }
                ExportPackagingMode::SplitJson | ExportPackagingMode::EsTypeScriptBarrel => (
                    json_object_keys(&bundle.files["sound-manifest.json"]),
                    json_object_keys(&bundle.files["audio-sizes.json"]),
                ),
            };
            let alias_keys = json_object_keys(&bundle.files["aliases.json"]);

            prop_assert_eq!(&manifest_keys, &expected_leaf_set);
            prop_assert_eq!(&sizes_keys, &expected_leaf_set);
            prop_assert_eq!(&alias_keys, &expected_leaf_set);

            for comp_id in &composite_set {
                prop_assert!(!manifest_keys.contains(comp_id));
                prop_assert!(!sizes_keys.contains(comp_id));
                prop_assert!(!alias_keys.contains(comp_id));
            }
        }

        // Inject a back-edge / self-edge into every composite kind (Container, Layered, Switch, Scatterer)
        // and confirm CyclicSoundReference is reported without panicking or recursing infinitely.
        let baseline_project = core.project().unwrap().clone();
        for (comp_id, kind) in &comp_ids {
            let mut mutated = baseline_project.clone();
            let entry = mutated.sounds.get_mut(comp_id).unwrap();
            match kind {
                SoundKind::Container => {
                    entry
                        .container
                        .as_mut()
                        .unwrap()
                        .sources
                        .push(ContainerSourceItem::SoundId(comp_id.clone()));
                }
                SoundKind::Layered => {
                    entry
                        .layered
                        .as_mut()
                        .unwrap()
                        .layers
                        .push(LayerConfig::new(comp_id.clone(), 0.0, 1.0, 1.0));
                }
                SoundKind::Switch => {
                    entry
                        .switch
                        .as_mut()
                        .unwrap()
                        .switches
                        .insert("cyc".to_string(), comp_id.clone());
                }
                SoundKind::Scatterer => {
                    entry
                        .scatterer
                        .as_mut()
                        .unwrap()
                        .sources
                        .push(ContainerSourceItem::SoundId(comp_id.clone()));
                }
                SoundKind::Leaf | SoundKind::SmartLoop => unreachable!(),
            }

            let mutated_json = serde_json::to_string(&mutated).unwrap();
            let mut check_core = StudioCore::new();
            check_core.open_project_from_str(&mutated_json).unwrap();
            let report = check_core.preflight_validate().unwrap();
            prop_assert!(
                report.has_code(DiagnosticCode::CyclicSoundReference),
                "expected self-edge on {kind:?} '{comp_id}' to trigger CyclicSoundReference, got: {:?}",
                report.diagnostics
            );
        }

        // Also inject a 2-node cross-composite back-edge: Container -> Layered -> Container.
        if !layered_ids.is_empty() && !non_layered_ids.is_empty() {
            let layered_id = &layered_ids[cross_cycle_seed % layered_ids.len()];
            let container_id = &comp_ids
                .iter()
                .find(|(_, k)| *k == SoundKind::Container)
                .unwrap()
                .0;
            let mut mutated = baseline_project;
            mutated
                .sounds
                .get_mut(container_id)
                .unwrap()
                .container
                .as_mut()
                .unwrap()
                .sources
                .push(ContainerSourceItem::SoundId(layered_id.clone()));
            mutated
                .sounds
                .get_mut(layered_id)
                .unwrap()
                .layered
                .as_mut()
                .unwrap()
                .layers
                .push(LayerConfig::new(container_id.clone(), 0.0, 1.0, 1.0));

            let mutated_json = serde_json::to_string(&mutated).unwrap();
            let mut check_core = StudioCore::new();
            check_core.open_project_from_str(&mutated_json).unwrap();
            let report = check_core.preflight_validate().unwrap();
            prop_assert!(
                report.has_code(DiagnosticCode::CyclicSoundReference),
                "expected cross-composite cycle {container_id} <-> {layered_id} to trigger CyclicSoundReference, got: {:?}",
                report.diagnostics
            );
        }
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    #[test]
    fn evaluate_rtpc_curve_mathematical_invariants(
        preset_type in curve_preset_strategy(),
        min_x in -10_000.0f64..=10_000.0,
        span_x in 0.01f64..=10_000.0,
        min_y in -10_000.0f64..=10_000.0,
        max_y_mode in 0u8..3,
        delta_y in 0.01f64..=10_000.0,
        below_offset in 0.0f64..=500.0,
        above_offset in 0.0f64..=500.0,
        u1 in 0.0f64..=1.0,
        u2 in 0.0f64..=1.0,
        x0 in -1_000.0f64..=1_000.0,
        dxs in prop::collection::vec(0.01f64..=500.0, 1..=5),
        ys in prop::collection::vec(-10_000.0f64..=10_000.0, 6),
        seg_ts in prop::collection::vec(0.0f64..=1.0, 5),
        bad_non_finite in prop_oneof![Just(f64::NAN), Just(f64::INFINITY), Just(f64::NEG_INFINITY)],
    ) {
        let max_x = min_x + span_x;
        let max_y = match max_y_mode {
            0 => min_y + delta_y, // normal increasing
            1 => min_y - delta_y, // inverted decreasing
            _ => min_y,           // flat
        };
        let lo_y = min_y.min(max_y);
        let hi_y = min_y.max(max_y);

        let preset = RtpcCurve::preset(preset_type, min_x, max_x, min_y, max_y);

        // Exact clamping at and beyond endpoints.
        prop_assert_eq!(evaluate_rtpc_curve(&preset, min_x), Some(min_y));
        prop_assert_eq!(evaluate_rtpc_curve(&preset, min_x - below_offset), Some(min_y));
        prop_assert_eq!(evaluate_rtpc_curve(&preset, max_x), Some(max_y));
        prop_assert_eq!(evaluate_rtpc_curve(&preset, max_x + above_offset), Some(max_y));

        // Boundedness and monotonicity inside [min_x, max_x].
        let (ta, tb) = if u1 <= u2 { (u1, u2) } else { (u2, u1) };
        let x1 = min_x + ta * (max_x - min_x);
        let x2 = min_x + tb * (max_x - min_x);
        let y1 = evaluate_rtpc_curve(&preset, x1).expect("valid preset must return Some");
        let y2 = evaluate_rtpc_curve(&preset, x2).expect("valid preset must return Some");

        prop_assert!(y1.is_finite() && y2.is_finite());
        prop_assert!(y1 >= lo_y - 1e-9 && y1 <= hi_y + 1e-9);
        prop_assert!(y2 >= lo_y - 1e-9 && y2 <= hi_y + 1e-9);
        if min_y <= max_y {
            prop_assert!(y1 <= y2 + 1e-9, "non-monotonic increasing {preset_type:?}: f({x1})={y1} > f({x2})={y2}");
        }
        if min_y >= max_y {
            prop_assert!(y1 >= y2 - 1e-9, "non-monotonic decreasing {preset_type:?}: f({x1})={y1} < f({x2})={y2}");
        }

        // Piecewise curve with strictly increasing x_i.
        let mut points = Vec::with_capacity(dxs.len() + 1);
        let mut cur_x = x0;
        points.push(RtpcPoint2D::new(cur_x, ys[0]));
        for (idx, dx) in dxs.iter().enumerate() {
            cur_x += dx;
            points.push(RtpcPoint2D::new(cur_x, ys[idx + 1]));
        }
        let pw = RtpcCurve::points(points.clone());

        prop_assert_eq!(evaluate_rtpc_curve(&pw, points[0].x - below_offset), Some(points[0].y));
        prop_assert_eq!(
            evaluate_rtpc_curve(&pw, points[points.len() - 1].x + above_offset),
            Some(points[points.len() - 1].y)
        );
        for pt in &points {
            let val = evaluate_rtpc_curve(&pw, pt.x).expect("knot must evaluate");
            prop_assert!(val.is_finite());
            prop_assert!((val - pt.y).abs() <= 1e-9);
        }
        for (seg_idx, &[p1, p2]) in points.array_windows::<2>().enumerate() {
            let t = seg_ts[seg_idx];
            let x = p1.x + t * (p2.x - p1.x);
            let y = evaluate_rtpc_curve(&pw, x).expect("segment interior must evaluate");
            let seg_lo = p1.y.min(p2.y);
            let seg_hi = p1.y.max(p2.y);
            prop_assert!(y.is_finite());
            prop_assert!(y >= seg_lo - 1e-9 && y <= seg_hi + 1e-9);
        }

        // Invalid curves always return None (never panic, never Some(NaN)).
        prop_assert_eq!(evaluate_rtpc_curve(&RtpcCurve::points(vec![]), 0.0), None);
        prop_assert_eq!(evaluate_rtpc_curve(&RtpcCurve::points(vec![points[0]]), points[0].x), None);
        let dup_x = RtpcCurve::points(vec![
            RtpcPoint2D::new(min_x, 0.0),
            RtpcPoint2D::new(min_x, 1.0),
        ]);
        prop_assert_eq!(evaluate_rtpc_curve(&dup_x, min_x), None);
        prop_assert_eq!(
            evaluate_rtpc_curve(&RtpcCurve::preset(preset_type, max_x, min_x, min_y, max_y), min_x),
            None
        );
        prop_assert_eq!(
            evaluate_rtpc_curve(&RtpcCurve::preset(preset_type, min_x, min_x, min_y, max_y), min_x),
            None
        );
        prop_assert_eq!(evaluate_rtpc_curve(&preset, bad_non_finite), None);
        prop_assert_eq!(evaluate_rtpc_curve(&pw, bad_non_finite), None);
        prop_assert_eq!(
            evaluate_rtpc_curve(&RtpcCurve::preset(preset_type, bad_non_finite, max_x, min_y, max_y), min_x),
            None
        );
        prop_assert_eq!(
            evaluate_rtpc_curve(&RtpcCurve::preset(preset_type, min_x, bad_non_finite, min_y, max_y), min_x),
            None
        );
        prop_assert_eq!(
            evaluate_rtpc_curve(&RtpcCurve::preset(preset_type, min_x, max_x, bad_non_finite, max_y), min_x),
            None
        );
        prop_assert_eq!(
            evaluate_rtpc_curve(&RtpcCurve::preset(preset_type, min_x, max_x, min_y, bad_non_finite), min_x),
            None
        );
        prop_assert_eq!(
            evaluate_rtpc_curve(
                &RtpcCurve::points(vec![
                    RtpcPoint2D::new(bad_non_finite, 0.0),
                    RtpcPoint2D::new(1.0, 1.0),
                ]),
                0.5
            ),
            None
        );
        prop_assert_eq!(
            evaluate_rtpc_curve(
                &RtpcCurve::points(vec![
                    RtpcPoint2D::new(0.0, bad_non_finite),
                    RtpcPoint2D::new(1.0, 1.0),
                ]),
                0.5
            ),
            None
        );

        // Preflight rejects non-strictly-increasing x (both duplicate and decreasing).
        for bad_curve in [
            dup_x,
            RtpcCurve::points(vec![
                RtpcPoint2D::new(max_x, 0.0),
                RtpcPoint2D::new(min_x, 1.0),
            ]),
        ] {
            let mut core = StudioCore::new();
            core.create_project("Invalid RTPC Order");
            let mut bus = BusConfig::new(1.0);
            bus.rtpc.insert(RtpcTargetProperty::Gain, RtpcBinding::new("p", bad_curve));
            core.add_bus("master", bus).unwrap();
            core.add_wav_asset(WavAssetSpec::new("s", 0.25, 1, 44_100)).unwrap();
            core.add_sound("s", SoundConfig::leaf("master", "s")).unwrap();
            core.add_bank("b", BankConfig::new(vec!["s".to_string()])).unwrap();
            core.upsert_rtpc_param_from_input(studio_core::operations::RtpcParamUpsertInput {
                id: "p".to_string(),
                default_value: Some(0.0),
                attack: None,
                release: None,
            })
            .unwrap();
            let report = core.preflight_validate().unwrap();
            prop_assert!(report.has_code(DiagnosticCode::InvalidRtpcBinding));
        }
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(48))]

    #[test]
    fn m7_m8_multi_site_safe_rename_and_undo_redo_invariants(
        ids in prop::collection::hash_set(prefixed_id_strategy(), 10),
    ) {
        let mut iter = ids.into_iter();
        let rtpc_old = iter.next().unwrap();
        let rtpc_new = iter.next().unwrap();
        let reg_loop_old = iter.next().unwrap();
        let reg_loop_new = iter.next().unwrap();
        let reg_trans_old = iter.next().unwrap();
        let reg_trans_new = iter.next().unwrap();
        let state_a_old = iter.next().unwrap();
        let state_a_new = iter.next().unwrap();
        let state_b_old = iter.next().unwrap();
        let state_b_new = iter.next().unwrap();

        let mut core = build_valid_m7_m8_core(
            &rtpc_old,
            &reg_loop_old,
            &reg_trans_old,
            &state_a_old,
            &state_b_old,
        );
        let initial_report = core.preflight_validate().unwrap();
        prop_assert!(
            initial_report.is_valid(),
            "expected valid baseline M7+M8 project, got: {:?}",
            initial_report.errors().collect::<Vec<_>>()
        );
        let baseline = core.project().unwrap().clone();

        core.rename_rtpc(&rtpc_old, &rtpc_new).unwrap();
        core.rename_smart_loop_region("bgm", &reg_loop_old, &reg_loop_new)
            .unwrap();
        core.rename_smart_loop_region("bgm", &reg_trans_old, &reg_trans_new)
            .unwrap();
        core.rename_music_state(&state_a_old, &state_a_new).unwrap();
        core.rename_music_state(&state_b_old, &state_b_new).unwrap();

        let post_report = core.preflight_validate().unwrap();
        prop_assert!(
            post_report.is_valid(),
            "expected valid project after M7+M8 renames, got: {:?}",
            post_report.errors().collect::<Vec<_>>()
        );

        let after_renames = core.project().unwrap().clone();
        // Verify zero dangling references to any old ID as an exact key or value.
        let serialized = core.save_project_to_string().unwrap();
        for old_id in [
            &rtpc_old,
            &reg_loop_old,
            &reg_trans_old,
            &state_a_old,
            &state_b_old,
        ] {
            let quoted = format!("\"{old_id}\"");
            prop_assert!(
                !serialized.contains(&quoted),
                "post-rename project JSON still contains dangling reference {quoted}"
            );
        }

        // Exact 5-step Undo restores baseline identically.
        for _ in 0..5 {
            core.undo().unwrap();
        }
        prop_assert_eq!(core.project().unwrap(), &baseline);

        // Exact 5-step Redo restores post-rename state identically.
        for _ in 0..5 {
            core.redo().unwrap();
        }
        prop_assert_eq!(core.project().unwrap(), &after_renames);
    }

    #[test]
    fn m8_zero_studio_metadata_leak_and_four_element_region_tuples(
        ppqn_choice in 0u8..5,
        has_music_fsm in any::<bool>(),
        pre_entry_ms in 0u32..=250,
        tail_ms in 0u32..=500,
    ) {
        let ppqn_opt = match ppqn_choice {
            0 => None,
            1 => Some(SequencerPpqn::Ppqn96),
            2 => Some(SequencerPpqn::Ppqn192),
            3 => Some(SequencerPpqn::Ppqn480),
            _ => Some(SequencerPpqn::Ppqn960),
        };

        // Verify 2-, 3-, and 4-element region arrays deserialize cleanly and serialize as 4-tuples.
        let r2: SmartLoopRegion = serde_json::from_value(json!([0, 44_100])).unwrap();
        let r3: SmartLoopRegion =
            serde_json::from_value(json!([44_100, 88_200, f64::from(pre_entry_ms)])).unwrap();
        let r4: SmartLoopRegion = serde_json::from_value(json!([
            88_200,
            132_300,
            f64::from(pre_entry_ms),
            f64::from(tail_ms)
        ]))
        .unwrap();

        let mut core = StudioCore::new();
        core.create_project("M8 Export Leak Property");
        core.add_bus("master", BusConfig::new(1.0)).unwrap();
        core.upsert_rtpc_param_from_input(studio_core::operations::RtpcParamUpsertInput {
            id: "intensity".to_string(),
            default_value: Some(0.0),
            attack: None,
            release: None,
        })
        .unwrap();
        core.add_wav_asset(WavAssetSpec::new("theme", 5.0, 2, 44_100))
            .unwrap();

        core.upsert_smart_loop_sound_from_input(SmartLoopSoundInput {
            id: "theme".to_string(),
            bus_id: "master".to_string(),
            asset_stem: Some("theme".to_string()),
            source_path: None,
            bank_id: Some("music_bank".to_string()),
            manifest_priority_high: false,
            chunk_is_looping: false,
            regions: BTreeMap::from([
                (
                    "loop_2".to_string(),
                    SmartLoopRegionInput {
                        start_sample: r2.start_sample,
                        end_sample: r2.end_sample,
                        pre_entry: r2.pre_entry,
                        tail: r2.tail,
                        is_transition: false,
                    },
                ),
                (
                    "loop_3".to_string(),
                    SmartLoopRegionInput {
                        start_sample: r3.start_sample,
                        end_sample: r3.end_sample,
                        pre_entry: r3.pre_entry,
                        tail: r3.tail,
                        is_transition: false,
                    },
                ),
                (
                    "bridge_4".to_string(),
                    SmartLoopRegionInput {
                        start_sample: r4.start_sample,
                        end_sample: r4.end_sample,
                        pre_entry: r4.pre_entry,
                        tail: r4.tail,
                        is_transition: true,
                    },
                ),
            ]),
            bpm: Some(120.0),
            beats_per_bar: Some(4.0),
            crossfade: Some(20.0),
            magnets: Vec::new(),
        })
        .unwrap();

        if let Some(ppqn) = ppqn_opt {
            core.set_sequencer_config(SequencerConfig::new(ppqn)).unwrap();
        }

        if has_music_fsm {
            let mut mutated = core.project().unwrap().clone();
            mutated.music_fsm = Some(MusicFsmConfig {
                initial_state: "calm".to_string(),
                global_edges: Vec::new(),
                states: BTreeMap::from([(
                    "calm".to_string(),
                    MusicStateNode {
                        id: "calm".to_string(),
                        sound_id: "theme".to_string(),
                        sequencer_region: "loop_2".to_string(),
                        active_snapshot: None,
                        edges: Vec::new(),
                    },
                )]),
            });
            let json = serde_json::to_string(&mutated).unwrap();
            core.open_project_from_str(&json).unwrap();
        }

        core.add_event(
            "ev_music",
            EventConfig {
                actions: vec![
                    EventAction::start_loop("theme", "loop_2"),
                    EventAction::stop_loop("theme"),
                    EventAction::music_transition(
                        "theme",
                        "loop_3",
                        Some("bridge_4".to_string()),
                        Some(MusicTransitionOptions {
                            quantize: Some(QuantizeType::NextBar),
                            quantize_interval: Some(1.0),
                            crossfade_duration: Some(30.0),
                            tail_duration: Some(10.0),
                            interruptable: Some(true),
                            offset_mode: Some(SmartLoopOffsetMode::Relative),
                            blend_mode: Some(TransitionBlendMode::Crossfade),
                        }),
                    ),
                    EventAction::play_stinger("theme", Some(QuantizeType::Immediate), Some("theme".to_string())),
                ],
            },
        )
        .unwrap();

        for mode in [
            ExportPackagingMode::CombinedJson,
            ExportPackagingMode::SplitJson,
            ExportPackagingMode::EsTypeScriptBarrel,
        ] {
            core.set_export_packaging_mode(mode).unwrap();
            let bundle = core.export_project().unwrap();

            for (name, content) in &bundle.files {
                prop_assert!(
                    !content.contains("transition_regions"),
                    "{mode:?} file '{name}' leaked transition_regions"
                );
                prop_assert!(
                    !content.contains("is_transition"),
                    "{mode:?} file '{name}' leaked is_transition"
                );
                if name.ends_with(".json") {
                    let parsed: Value = serde_json::from_str(content).unwrap();
                    assert_no_options_grid_key(&parsed, name);
                }
            }

            match mode {
                ExportPackagingMode::CombinedJson => {
                    let parsed: Value =
                        serde_json::from_str(&bundle.files["scenegrid.config.json"]).unwrap();
                    assert_all_smart_loop_regions_are_4_tuples(&parsed["soundMap"], "combined");
                    prop_assert_eq!(parsed.get("musicFSM").is_some(), has_music_fsm);
                    prop_assert_eq!(parsed.get("sequencer").is_some(), ppqn_opt.is_some());
                }
                ExportPackagingMode::SplitJson => {
                    let sound_map: Value =
                        serde_json::from_str(&bundle.files["sound-map.json"]).unwrap();
                    assert_all_smart_loop_regions_are_4_tuples(&sound_map, "split");
                    prop_assert_eq!(bundle.files.contains_key("music-fsm.json"), has_music_fsm);
                    prop_assert!(!bundle.files.contains_key("sequencer.json"));
                }
                ExportPackagingMode::EsTypeScriptBarrel => {
                    prop_assert_eq!(bundle.files.contains_key("MusicFSM.ts"), has_music_fsm);
                    prop_assert!(!bundle.files.contains_key("Sequencer.ts"));
                    let index_ts = &bundle.files["index.ts"];
                    prop_assert_eq!(index_ts.contains("MusicFSM"), has_music_fsm);
                }
            }
        }
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(32))]

    #[test]
    fn wav_package_export_determinism_collision_and_stale_artifact_safety(
        stems in prop::collection::hash_set("[a-z][a-z0-9_]{2,8}", 3..=4),
        emit_cli_handoff in any::<bool>(),
        use_split_json in any::<bool>(),
        remove_instead_of_rename in any::<bool>(),
    ) {
        let tmp = TempTestDir::new("export-safety");
        let raw_dir = tmp.path().join("raw");
        fs::create_dir_all(&raw_dir).unwrap();

        let stem_vec: Vec<String> = stems.into_iter().collect();
        let leaf_stems = &stem_vec[..stem_vec.len() - 1];
        let loop_stem = &stem_vec[stem_vec.len() - 1];

        let mut core = StudioCore::new();
        core.create_project("Export Determinism Property");
        core.set_project_dir(tmp.path());
        core.add_bus("master", BusConfig::new(1.0)).unwrap();

        let mut settings = core.project().unwrap().export_settings.clone();
        settings.emit_cli_handoff = emit_cli_handoff;
        settings.packaging_mode = if use_split_json {
            ExportPackagingMode::SplitJson
        } else {
            ExportPackagingMode::CombinedJson
        };
        core.set_export_settings(settings).unwrap();

        let mut bank_sounds = Vec::new();
        for (idx, stem) in leaf_stems.iter().enumerate() {
            let wav_bytes = build_pcm_wav(1, 44_100, 16, 1_024 + idx * 512);
            let rel_path = format!("raw/{stem}.wav");
            fs::write(tmp.path().join(&rel_path), &wav_bytes).unwrap();
            let duration = (1_024 + idx * 512) as f64 / 44_100.0;
            core.add_wav_asset(WavAssetSpec::with_source(stem, &rel_path, duration, 1, 44_100))
                .unwrap();
            core.add_sound(stem, SoundConfig::leaf("master", stem))
                .unwrap();
            bank_sounds.push(stem.clone());
        }

        let loop_frames = 44_100usize;
        let loop_rel = format!("raw/{loop_stem}.wav");
        fs::write(
            tmp.path().join(&loop_rel),
            build_pcm_wav(2, 44_100, 16, loop_frames),
        )
        .unwrap();
        core.add_wav_asset(WavAssetSpec::with_source(
            loop_stem,
            &loop_rel,
            1.0,
            2,
            44_100,
        ))
        .unwrap();
        core.add_sound(
            loop_stem,
            SoundConfig::smart_loop(
                "master",
                loop_stem,
                SmartLoopConfig {
                    regions: BTreeMap::from([(
                        "main".to_string(),
                        SmartLoopRegion::from_samples(0, loop_frames as u64),
                    )]),
                    bpm: Some(120.0),
                    ..Default::default()
                },
            ),
        )
        .unwrap();
        bank_sounds.push(loop_stem.clone());
        core.add_bank("core", BankConfig::new(bank_sounds)).unwrap();

        // 1. Determinism: two fresh exports are byte-for-byte identical.
        let out_a = tmp.path().join("out_a");
        let out_b = tmp.path().join("out_b");
        core.export_wav_package(&out_a).unwrap();
        core.export_wav_package(&out_b).unwrap();

        let files_a = collect_files_recursive(&out_a);
        let files_b = collect_files_recursive(&out_b);
        prop_assert_eq!(files_a, files_b);

        // 2. Remove or rename one leaf sound and re-export to the SAME directory.
        fs::write(out_a.join("user-note.txt"), "keep").unwrap();
        let victim = leaf_stems[0].clone();
        let mut expected_sound_ids: BTreeSet<String> = core.project().unwrap().sounds.keys().cloned().collect();
        let mut expected_stems: BTreeSet<String> = core.project().unwrap().assets.keys().cloned().collect();

        if remove_instead_of_rename {
            let mut bank = core.project().unwrap().banks["core"].clone();
            bank.sounds.retain(|s| s != &victim);
            core.update_bank("core", bank).unwrap();
            core.remove_sound(&victim).unwrap();
            core.remove_wav_asset(&victim).unwrap();
            expected_sound_ids.remove(&victim);
            expected_stems.remove(&victim);
        } else {
            let new_stem = format!("{victim}_rn");
            let new_rel = format!("raw/{new_stem}.wav");
            fs::write(
                tmp.path().join(&new_rel),
                build_pcm_wav(1, 44_100, 16, 2_048),
            )
            .unwrap();
            core.add_wav_asset(WavAssetSpec::with_source(
                &new_stem,
                &new_rel,
                2_048.0 / 44_100.0,
                1,
                44_100,
            ))
            .unwrap();
            let mut updated_sound = SoundConfig::leaf("master", &new_stem);
            updated_sound.explicit_stem_mapping = true;
            core.update_sound(&victim, updated_sound).unwrap();
            core.remove_wav_asset(&victim).unwrap();
            expected_stems.remove(&victim);
            expected_stems.insert(new_stem);
        }

        let res_same = core.export_wav_package(&out_a).unwrap();
        prop_assert_eq!(fs::read_to_string(out_a.join("user-note.txt")).unwrap(), "keep");
        prop_assert!(
            res_same
                .plan
                .warnings
                .iter()
                .any(|w| w.code == DiagnosticCode::StaleExportArtifact),
            "expected StaleExportArtifact warning for lingering '{victim}.wav' in out_a"
        );

        let manifest_raw = fs::read_to_string(out_a.join("sound-manifest.json")).unwrap();
        let manifest_val: Value = serde_json::from_str(&manifest_raw).unwrap();
        let manifest_keys: BTreeSet<String> = manifest_val.as_object().unwrap().keys().cloned().collect();
        let sizes_keys = json_object_keys(&fs::read_to_string(out_a.join("audio-sizes.json")).unwrap());
        prop_assert_eq!(&manifest_keys, &expected_sound_ids);
        prop_assert_eq!(&sizes_keys, &expected_stems);
        for entry in manifest_val.as_object().unwrap().values() {
            let url = entry["url"].as_str().unwrap();
            prop_assert!(out_a.join(url).is_file(), "manifest url '{url}' missing on disk");
        }
        if emit_cli_handoff {
            let alias_keys = json_object_keys(&fs::read_to_string(out_a.join("aliases.json")).unwrap());
            prop_assert_eq!(&alias_keys, &expected_sound_ids);
        }

        // Fresh export has zero stale WAVs and exact 1:1 parity on disk.
        let out_fresh = tmp.path().join("out_fresh");
        let res_fresh = core.export_wav_package(&out_fresh).unwrap();
        prop_assert!(
            !res_fresh
                .plan
                .warnings
                .iter()
                .any(|w| w.code == DiagnosticCode::StaleExportArtifact)
        );
        let disk_wavs: BTreeSet<String> = fs::read_dir(out_fresh.join("assets"))
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        let expected_wav_files: BTreeSet<String> =
            expected_stems.iter().map(|s| format!("{s}.wav")).collect();
        prop_assert_eq!(disk_wavs, expected_wav_files);

        // 3. Case-insensitive stem collision fails cleanly with zero output directory created.
        let mut coll_core = StudioCore::new();
        coll_core.create_project("Collision Property");
        coll_core.set_project_dir(tmp.path());
        coll_core.add_bus("master", BusConfig::new(1.0)).unwrap();
        let lower_stem = "clash_a".to_string();
        let upper_stem = lower_stem.to_ascii_uppercase();
        fs::write(tmp.path().join("raw/src_lo.wav"), build_pcm_wav(1, 44_100, 16, 512)).unwrap();
        fs::write(tmp.path().join("raw/src_hi.wav"), build_pcm_wav(1, 44_100, 16, 768)).unwrap();
        coll_core
            .add_wav_asset(WavAssetSpec::with_source(&lower_stem, "raw/src_lo.wav", 0.01, 1, 44_100))
            .unwrap();
        coll_core
            .add_wav_asset(WavAssetSpec::with_source(&upper_stem, "raw/src_hi.wav", 0.02, 1, 44_100))
            .unwrap();
        coll_core
            .add_sound(&lower_stem, SoundConfig::leaf("master", &lower_stem))
            .unwrap();
        coll_core
            .add_sound(&upper_stem, SoundConfig::leaf("master", &upper_stem))
            .unwrap();
        coll_core
            .add_bank("core", BankConfig::new(vec![lower_stem, upper_stem]))
            .unwrap();

        let out_collision = tmp.path().join("out_collision");
        let Err(OperationError::ValidationFailed(report)) =
            coll_core.export_wav_package(&out_collision)
        else {
            prop_assert!(false, "expected DuplicateDestinationStem error");
            return Ok(());
        };
        prop_assert!(report.has_code(DiagnosticCode::DuplicateDestinationStem));
        prop_assert!(!out_collision.exists());
    }
}
