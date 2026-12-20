//! Integration tests for M7.1a: global `rtpcManifest`, `set_rtpc`, action `condition`,
//! `Switch.switchGroup` enforcement, atomic `rename_rtpc`, and empty-omitted cross-format exports.

use std::assert_matches;
use std::collections::BTreeMap;

use serde_json::Value;
use studio_core::StudioCore;
use studio_core::operations::{
    ConditionOperator, EventActionCondition, EventActionInput, ExportConfigUpdate, OperationError,
    PackagingModeOption, RtpcParamUpsertInput,
};
use studio_core::scenegrid::model::{
    BankConfig, BusConfig, EventAction, EventActionKind, EventConfig, RtpcParamConfig, SoundConfig,
    SwitchConfig, WavAssetSpec,
};
use studio_core::scenegrid::validation::{DiagnosticCode, EntityType};

fn base_rtpc_core() -> StudioCore {
    let mut core = StudioCore::new();
    core.create_project("m7-1a-test");
    core.add_bus("master", BusConfig::new(1.0)).unwrap();
    core.add_wav_asset(WavAssetSpec::new("wood", 0.5, 1, 48_000))
        .unwrap();
    core.add_wav_asset(WavAssetSpec::new("stone", 0.5, 1, 48_000))
        .unwrap();
    core.add_sound("wood", SoundConfig::leaf("master", "wood"))
        .unwrap();
    core.add_sound("stone", SoundConfig::leaf("master", "stone"))
        .unwrap();
    core.add_bank(
        "core",
        BankConfig::new(vec!["wood".to_string(), "stone".to_string()]),
    )
    .unwrap();
    core.add_sound(
        "footstep_sw",
        SoundConfig::switch(
            None,
            SwitchConfig {
                switch_group: "surface".to_string(),
                switches: BTreeMap::from([
                    ("0".to_string(), "wood".to_string()),
                    ("1".to_string(), "stone".to_string()),
                ]),
                default_switch: None,
                hysteresis: Some(0.05),
            },
        ),
    )
    .unwrap();
    core
}

#[test]
fn studio_json_roundtrip_backward_compat_and_all_condition_operators() {
    // 1. Empty rtpc_manifest is omitted in .studio.json.
    let empty_core = base_rtpc_core();
    let empty_json_str = empty_core.save_project_to_string().unwrap();
    let empty_json: Value = serde_json::from_str(&empty_json_str).unwrap();
    assert!(
        !empty_json
            .as_object()
            .unwrap()
            .contains_key("rtpc_manifest"),
        "empty rtpc_manifest must be omitted"
    );

    // 2. Populated rtpc_manifest, set_rtpc, and all 6 condition operators round-trip cleanly.
    let mut core = base_rtpc_core();
    core.upsert_rtpc_param_from_input(RtpcParamUpsertInput {
        id: "surface".to_string(),
        default_value: Some(0.0),
        attack: Some(12.5),
        release: Some(25.0),
    })
    .unwrap();
    core.upsert_rtpc_param_from_input(RtpcParamUpsertInput {
        id: "intensity".to_string(),
        default_value: None,
        attack: None,
        release: None,
    })
    .unwrap();

    let operators = [
        (ConditionOperator::Eq, "=="),
        (ConditionOperator::Ne, "!="),
        (ConditionOperator::Gt, ">"),
        (ConditionOperator::Gte, ">="),
        (ConditionOperator::Lt, "<"),
        (ConditionOperator::Lte, "<="),
    ];
    for (idx, (op, wire)) in operators.iter().enumerate() {
        let mut action = EventAction::play("footstep_sw");
        action.condition = Some(EventActionCondition::new(
            "intensity",
            *op,
            idx as f64 * 0.2,
            (idx % 2 == 0).then_some(0.05),
        ));
        let serialized = serde_json::to_value(&action).unwrap();
        assert_eq!(serialized["condition"]["operator"], *wire);
        let reparsed: EventAction = serde_json::from_value(serialized).unwrap();
        assert_eq!(reparsed, action);

        core.append_event_action(EventActionInput {
            event_id: "ops_evt".to_string(),
            action_type: "play".to_string(),
            target: "footstep_sw".to_string(),
            condition: action.condition,
            ..EventActionInput::default()
        })
        .unwrap();
    }

    core.append_event_action(EventActionInput {
        event_id: "ops_evt".to_string(),
        action_type: "set_rtpc".to_string(),
        param: Some("intensity".to_string()),
        value: Some(0.85),
        ..EventActionInput::default()
    })
    .unwrap();

    let saved = core.save_project_to_string().unwrap();
    let mut reopened = StudioCore::new();
    reopened.open_project_from_str(&saved).unwrap();
    assert_eq!(reopened.project(), core.project());
    assert_eq!(reopened.save_project_to_string().unwrap(), saved);
}

#[test]
fn rtpc_manifest_validation_switch_group_and_event_rules() {
    // 1. When rtpc_manifest is EMPTY, Switch.switchGroup, set_rtpc.param, and condition.param
    // emit 0 errors and 0 warnings (matches Section 12.3 & 12.4).
    let mut empty_manifest = base_rtpc_core();
    empty_manifest
        .append_event_action(EventActionInput {
            event_id: "e".to_string(),
            action_type: "set_rtpc".to_string(),
            param: Some("undeclared".to_string()),
            value: Some(0.5),
            condition: Some(EventActionCondition::new(
                "other_undeclared",
                ConditionOperator::Gt,
                0.0,
                Some(0.0),
            )),
            ..EventActionInput::default()
        })
        .unwrap();
    let rep = empty_manifest.preflight_validate().unwrap();
    assert!(
        rep.is_valid(),
        "errors: {:?}",
        rep.errors().collect::<Vec<_>>()
    );
    assert_eq!(rep.warnings().count(), 0);

    // 2. Empty {} param config is valid.
    let mut valid = base_rtpc_core();
    valid
        .upsert_rtpc_param_from_input(RtpcParamUpsertInput {
            id: "surface".to_string(),
            ..Default::default()
        })
        .unwrap();
    let rep = valid.preflight_validate().unwrap();
    assert!(
        rep.is_valid(),
        "errors: {:?}",
        rep.errors().collect::<Vec<_>>()
    );
    assert_eq!(rep.warnings().count(), 0);

    // 3. Non-empty rtpc_manifest enforces Switch.switchGroup, set_rtpc.param, and condition.param as Errors.
    let mut mismatch = base_rtpc_core();
    mismatch
        .upsert_rtpc_param_from_input(RtpcParamUpsertInput {
            id: "other".to_string(),
            default_value: Some(0.0),
            attack: Some(0.0),
            release: Some(0.0),
        })
        .unwrap();
    mismatch
        .add_event(
            "bad_evt",
            EventConfig {
                actions: vec![EventAction::set_rtpc("missing_set", 1.0).with_condition(
                    EventActionCondition::new("missing_cond", ConditionOperator::Eq, 1.0, None),
                )],
            },
        )
        .unwrap();
    let rep = mismatch.preflight_validate().unwrap();
    assert!(!rep.is_valid());
    let unknown_params: Vec<_> = rep
        .errors()
        .filter(|d| d.code == DiagnosticCode::UnknownRtpcParameter)
        .map(|d| d.field_path.as_str())
        .collect();
    assert_eq!(
        unknown_params,
        vec![
            "sounds.footstep_sw.switch.switch_group",
            "events.bad_evt.actions[0].condition.param",
            "events.bad_evt.actions[0].param",
        ]
    );

    // 4. RTPCManifestRule checks empty key, non-finite default, negative/non-finite attack & release, and MAX_PARAMS=1024.
    let mut bad_cfg = StudioCore::new();
    bad_cfg.create_project("bad-rtpc");
    bad_cfg.add_bus("master", BusConfig::new(1.0)).unwrap();
    bad_cfg.add_bank("core", BankConfig::new(vec![])).unwrap();
    let proj_bad_rtpc = {
        let mut p = bad_cfg.project().unwrap().clone();
        p.rtpc_manifest
            .insert("  ".to_string(), RtpcParamConfig::default());
        p.rtpc_manifest.insert(
            "bad_vals".to_string(),
            RtpcParamConfig::new(Some(f64::NAN), Some(-1.0), Some(f64::INFINITY)),
        );
        p
    };
    let rep = studio_core::scenegrid::validation::validate_project(&proj_bad_rtpc);
    assert!(rep.has_code_for_entity(DiagnosticCode::EmptyIdentifier, EntityType::RtpcParam));
    assert_eq!(
        rep.errors()
            .filter(|d| d.code == DiagnosticCode::InvalidRtpcParamConfig)
            .count(),
        3
    );

    let mut over_limit = base_rtpc_core();
    let mut p_limit = over_limit.project().unwrap().clone();
    for i in 0..1025 {
        p_limit
            .rtpc_manifest
            .insert(format!("p_{i}"), RtpcParamConfig::default());
    }
    let rep_limit = studio_core::scenegrid::validation::validate_project(&p_limit);
    assert!(rep_limit.has_code(DiagnosticCode::RtpcParamLimitExceeded));
    over_limit
        .upsert_rtpc_param_from_input(RtpcParamUpsertInput {
            id: "surface".to_string(),
            ..Default::default()
        })
        .unwrap();

    // 5. Invalid event set_rtpc value / condition value / condition hysteresis rejected both at input and preflight.
    let mut bad_evt = base_rtpc_core();
    assert_matches!(
        bad_evt.append_event_action(EventActionInput {
            event_id: "e".to_string(),
            action_type: "set_rtpc".to_string(),
            param: Some("surface".to_string()),
            value: Some(f64::NAN),
            ..EventActionInput::default()
        }),
        Err(OperationError::ValidationFailed(_))
    );
    assert_matches!(
        bad_evt.append_event_action(EventActionInput {
            event_id: "e".to_string(),
            action_type: "play".to_string(),
            target: "wood".to_string(),
            condition: Some(EventActionCondition::new(
                "surface",
                ConditionOperator::Gt,
                1.0,
                Some(-0.1),
            )),
            ..EventActionInput::default()
        }),
        Err(OperationError::ValidationFailed(_))
    );
    bad_evt
        .add_event(
            "direct_bad",
            EventConfig {
                actions: vec![EventAction::set_rtpc(" ", f64::INFINITY).with_condition(
                    EventActionCondition::new(
                        "",
                        ConditionOperator::Lt,
                        f64::NEG_INFINITY,
                        Some(-1.0),
                    ),
                )],
            },
        )
        .unwrap();
    let rep = bad_evt.preflight_validate().unwrap();
    assert_eq!(
        rep.errors()
            .filter(|d| d.code == DiagnosticCode::EmptyIdentifier)
            .count(),
        2
    );
    assert_eq!(
        rep.errors()
            .filter(|d| d.code == DiagnosticCode::InvalidEventActionOption)
            .count(),
        3
    );
}

#[test]
fn rename_rtpc_refactors_all_m7_1a_sites_with_atomic_undo_redo_and_guards() {
    let mut core = base_rtpc_core();
    core.upsert_rtpc_param_from_input(RtpcParamUpsertInput {
        id: "surface".to_string(),
        default_value: Some(0.0),
        attack: Some(10.0),
        release: Some(20.0),
    })
    .unwrap();
    core.upsert_rtpc_param_from_input(RtpcParamUpsertInput {
        id: "existing".to_string(),
        ..Default::default()
    })
    .unwrap();
    core.append_event_action(EventActionInput {
        event_id: "ev".to_string(),
        action_type: "set_rtpc".to_string(),
        param: Some("surface".to_string()),
        value: Some(1.0),
        condition: Some(EventActionCondition::new(
            "surface",
            ConditionOperator::Ne,
            1.0,
            None,
        )),
        ..EventActionInput::default()
    })
    .unwrap();
    core.append_event_action(EventActionInput {
        event_id: "ev".to_string(),
        action_type: "play".to_string(),
        target: "footstep_sw".to_string(),
        condition: Some(EventActionCondition::new(
            "surface",
            ConditionOperator::Gte,
            0.5,
            Some(0.05),
        )),
        ..EventActionInput::default()
    })
    .unwrap();

    // Error & no-op guards
    assert_matches!(
        core.rename_rtpc("missing", "x"),
        Err(OperationError::EntityNotFound {
            entity_type: EntityType::RtpcParam,
            ..
        })
    );
    assert_matches!(
        core.rename_rtpc("surface", "existing"),
        Err(OperationError::EntityAlreadyExists {
            entity_type: EntityType::RtpcParam,
            ..
        })
    );
    assert_matches!(
        core.rename_rtpc("surface", "  "),
        Err(OperationError::InvalidIdentifier {
            entity_type: EntityType::RtpcParam,
            ..
        })
    );
    assert_matches!(
        core.rename_rtpc("surface", "bad\nid"),
        Err(OperationError::InvalidIdentifier {
            entity_type: EntityType::RtpcParam,
            ..
        })
    );
    let depth_before = core.history_state().undo_depth;
    let noop = core.rename_rtpc("surface", "surface").unwrap();
    assert!(!noop.changed);
    assert_eq!(noop.updated_references, 0);
    assert_eq!(core.history_state().undo_depth, depth_before);

    let before_json = core.save_project_to_string().unwrap();
    let outcome = core.rename_rtpc("surface", "material").unwrap();
    assert!(outcome.changed);
    assert_eq!(outcome.entity_type, EntityType::RtpcParam);
    assert_eq!(outcome.updated_references, 4);
    assert_eq!(
        outcome.updated_locations,
        vec![
            "sounds.footstep_sw.switch.switch_group",
            "events.ev.actions[0].param",
            "events.ev.actions[0].condition.param",
            "events.ev.actions[1].condition.param",
        ]
    );
    assert_eq!(core.history_state().undo_depth, depth_before + 1);
    let after_json = core.save_project_to_string().unwrap();
    assert_eq!(
        core.project().unwrap().sounds["footstep_sw"]
            .switch
            .as_ref()
            .unwrap()
            .switch_group,
        "material"
    );
    assert_eq!(
        core.project().unwrap().events["ev"].actions[0].kind,
        EventActionKind::SetRtpc {
            param: "material".to_string(),
            value: 1.0,
        }
    );

    // 1-step Undo/Redo restores exact byte-for-byte project state.
    core.undo().unwrap();
    assert_eq!(core.save_project_to_string().unwrap(), before_json);
    core.redo().unwrap();
    assert_eq!(core.save_project_to_string().unwrap(), after_json);
}

#[test]
fn cross_format_exports_emit_rtpc_manifest_and_omit_when_empty() {
    // 1. Empty rtpc_manifest: omitted in Combined, Split (7 files), TS Barrel (no RTPCManifest.ts / GameParamIds).
    let mut empty_core = base_rtpc_core();
    empty_core
        .update_export_config(ExportConfigUpdate {
            packaging_mode: PackagingModeOption::CombinedJson,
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
    let comb_empty: Value =
        serde_json::from_str(&empty_core.export_project().unwrap().files["scenegrid.config.json"])
            .unwrap();
    assert!(!comb_empty.as_object().unwrap().contains_key("rtpcManifest"));

    empty_core
        .update_export_config(ExportConfigUpdate {
            packaging_mode: PackagingModeOption::SplitJson,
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
    let split_empty = empty_core.export_project().unwrap();
    assert_eq!(split_empty.files.len(), 7);
    assert!(!split_empty.files.contains_key("rtpc-manifest.json"));

    empty_core
        .update_export_config(ExportConfigUpdate {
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
    let ts_empty = empty_core.export_project().unwrap();
    assert!(!ts_empty.files.contains_key("RTPCManifest.ts"));
    assert!(!ts_empty.files["index.ts"].contains("GameParamIds"));
    assert!(!ts_empty.files["index.ts"].contains("RTPCManifest"));

    // 2. Populated rtpc_manifest + set_rtpc + condition across all 3 modes.
    let mut core = base_rtpc_core();
    core.upsert_rtpc_param_from_input(RtpcParamUpsertInput {
        id: "surface".to_string(),
        default_value: Some(0.0),
        attack: Some(10.0),
        release: Some(25.0),
    })
    .unwrap();
    core.append_event_action(EventActionInput {
        event_id: "step".to_string(),
        action_type: "set_rtpc".to_string(),
        param: Some("surface".to_string()),
        value: Some(1.0),
        condition: Some(EventActionCondition::new(
            "surface",
            ConditionOperator::Lte,
            0.5,
            Some(0.05),
        )),
        ..EventActionInput::default()
    })
    .unwrap();

    // Combined
    let comb_bundle = core.export_project().unwrap();
    let comb_json: Value =
        serde_json::from_str(&comb_bundle.files["scenegrid.config.json"]).unwrap();
    assert_eq!(
        comb_json["rtpcManifest"]["surface"],
        serde_json::json!({
            "attack": 10.0,
            "release": 25.0,
            "defaultValue": 0.0
        })
    );
    assert_eq!(
        comb_json["events"]["step"]["actions"][0],
        serde_json::json!({
            "type": "set_rtpc",
            "param": "surface",
            "value": 1.0,
            "condition": {
                "param": "surface",
                "operator": "<=",
                "value": 0.5,
                "hysteresis": 0.05
            }
        })
    );

    // Split (8 files)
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
    let split_bundle = core.export_project().unwrap();
    assert_eq!(split_bundle.files.len(), 8);
    let split_rtpc: Value =
        serde_json::from_str(&split_bundle.files["rtpc-manifest.json"]).unwrap();
    assert_eq!(split_rtpc, comb_json["rtpcManifest"]);
    let split_events: Value = serde_json::from_str(&split_bundle.files["events.json"]).unwrap();
    assert_eq!(split_events, comb_json["events"]);

    // TS Barrel (standalone vs opt-in SceneGridRegistry)
    core.update_export_config(ExportConfigUpdate {
        packaging_mode: PackagingModeOption::EsTypeScriptBarrel,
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
    let ts_plain = core.export_project().unwrap();
    assert!(ts_plain.files.contains_key("RTPCManifest.ts"));
    assert!(
        ts_plain.files["index.ts"]
            .contains("export { default as RTPCManifest } from './RTPCManifest.js';")
    );
    assert!(!ts_plain.files["index.ts"].contains("GameParamIds"));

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
    let ts_aug = core.export_project().unwrap();
    assert!(
        ts_aug.files["index.ts"].contains("import type RTPCManifest from './RTPCManifest.js';")
    );
    assert!(ts_aug.files["index.ts"].contains("GameParamIds: keyof typeof RTPCManifest;"));
}
