//! Interactive Music FSM state, edge, and condition validators.

use std::collections::BTreeSet;

use crate::scenegrid::model::{
    ConditionConfig, ConditionOperator, MusicFsmConfig, MusicStateNode, MusicTransitionEdge,
    SoundKind, StudioProject,
};

use super::helpers::validate_quantize;
use super::{DiagnosticCode, EntityType, ValidationReport};

struct MusicEdgeScope<'a> {
    source_state: Option<&'a str>,
    edge_path: &'a str,
    entity_id: &'a str,
}

fn evaluate_condition_at_value(cond: &ConditionConfig, actual: f64) -> bool {
    match cond.operator {
        ConditionOperator::Eq => (actual - cond.value).abs() <= f64::EPSILON,
        ConditionOperator::Ne => (actual - cond.value).abs() > f64::EPSILON,
        ConditionOperator::Gt => actual > cond.value,
        ConditionOperator::Gte => actual >= cond.value,
        ConditionOperator::Lt => actual < cond.value,
        ConditionOperator::Lte => actual <= cond.value,
    }
}

pub(super) fn validate_music_fsm(project: &StudioProject, report: &mut ValidationReport) {
    let Some(ref fsm) = project.music_fsm else {
        return;
    };

    if fsm.states.is_empty() {
        report.push_error(
            DiagnosticCode::EmptyMusicFsmStates,
            EntityType::Project,
            "musicFSM",
            "music_fsm.states",
            "musicFSM must define at least one state node.",
        );
    }

    let initial = fsm.initial_state.trim();
    if initial.is_empty() {
        report.push_error(
            DiagnosticCode::EmptyIdentifier,
            EntityType::MusicState,
            &fsm.initial_state,
            "music_fsm.initialState",
            "musicFSM.initialState must not be empty.",
        );
    } else if !fsm.states.contains_key(&fsm.initial_state) {
        report.push_error(
            DiagnosticCode::UnknownMusicStateReference,
            EntityType::MusicState,
            &fsm.initial_state,
            "music_fsm.initialState",
            format!(
                "musicFSM.initialState \"{}\" is missing from states dictionary.",
                fsm.initial_state
            ),
        );
    }

    check_multi_smart_loop_quirk(project, fsm, report);

    for (state_key, node) in &fsm.states {
        validate_music_state_node(project, fsm, state_key, node, report);
    }

    for (edge_idx, edge) in fsm.global_edges.iter().enumerate() {
        validate_music_fsm_edge(
            project,
            fsm,
            &MusicEdgeScope {
                source_state: None,
                edge_path: &format!("music_fsm.globalEdges[{edge_idx}]"),
                entity_id: "musicFSM",
            },
            edge,
            report,
        );
    }
}

fn check_multi_smart_loop_quirk(
    project: &StudioProject,
    fsm: &MusicFsmConfig,
    report: &mut ValidationReport,
) {
    let mut distinct_smart_loop_ids = BTreeSet::<&str>::new();
    for node in fsm.states.values() {
        if let Some(sound) = project.sounds.get(&node.sound_id)
            && sound.kind == SoundKind::SmartLoop
        {
            distinct_smart_loop_ids.insert(node.sound_id.as_str());
        }
    }
    if distinct_smart_loop_ids.len() > 1 {
        let names: Vec<&str> = distinct_smart_loop_ids.into_iter().collect();
        report.push_warning(
            DiagnosticCode::MusicFsmMultiSmartLoopQuirk,
            EntityType::Project,
            "musicFSM",
            "music_fsm.states",
            format!(
                "musicFSM states reference multiple SmartLoop sounds [{}]; in SceneGrid Console 0.4.0 (5792402d) MusicConductor.executeTransition() does not stop the previous track or start an idle target track, so cross-SmartLoop transitions silently fail.",
                names.join(", ")
            ),
        );
    }
}

fn validate_music_state_node(
    project: &StudioProject,
    fsm: &MusicFsmConfig,
    state_key: &str,
    node: &MusicStateNode,
    report: &mut ValidationReport,
) {
    let node_path = format!("music_fsm.states.{state_key}");
    if state_key.trim().is_empty() {
        report.push_error(
            DiagnosticCode::EmptyIdentifier,
            EntityType::MusicState,
            state_key,
            "music_fsm.states",
            "musicFSM state key must not be empty.",
        );
    }

    if node.id != state_key {
        report.push_error(
            DiagnosticCode::MusicStateIdMismatch,
            EntityType::MusicState,
            state_key,
            format!("{node_path}.id"),
            format!(
                "musicFSM state '{state_key}' has node.id '{}' which does not match its map key.",
                node.id
            ),
        );
    }

    let sound_sl = validate_state_sound_ref(project, state_key, &node_path, &node.sound_id, report);
    validate_state_sequencer_region(state_key, &node_path, node, sound_sl, report);
    validate_state_active_snapshot(
        project,
        state_key,
        &node_path,
        node.active_snapshot.as_deref(),
        report,
    );

    for (edge_idx, edge) in node.edges.iter().enumerate() {
        validate_music_fsm_edge(
            project,
            fsm,
            &MusicEdgeScope {
                source_state: Some(state_key),
                edge_path: &format!("{node_path}.edges[{edge_idx}]"),
                entity_id: state_key,
            },
            edge,
            report,
        );
    }
}

fn validate_state_sound_ref<'a>(
    project: &'a StudioProject,
    state_key: &str,
    node_path: &str,
    sound_id: &str,
    report: &mut ValidationReport,
) -> Option<&'a crate::scenegrid::model::SmartLoopConfig> {
    if sound_id.trim().is_empty() {
        report.push_error(
            DiagnosticCode::EmptyIdentifier,
            EntityType::MusicState,
            state_key,
            format!("{node_path}.soundId"),
            format!("musicFSM state '{state_key}' soundId must not be empty."),
        );
        return None;
    }
    let Some(sound) = project.sounds.get(sound_id) else {
        report.push_error(
            DiagnosticCode::UnknownSoundReference,
            EntityType::MusicState,
            state_key,
            format!("{node_path}.soundId"),
            format!("musicFSM state '{state_key}' soundId references unknown sound '{sound_id}'."),
        );
        return None;
    };
    if sound.kind != SoundKind::SmartLoop {
        report.push_error(
            DiagnosticCode::MusicFsmNonSmartLoop,
            EntityType::MusicState,
            state_key,
            format!("{node_path}.soundId"),
            format!(
                "{node_path}.soundId \"{sound_id}\" is linked to MusicFSM, but its config type in soundMap is NOT smartLoop."
            ),
        );
        return None;
    }
    sound.smart_loop.as_ref()
}

fn validate_state_sequencer_region(
    state_key: &str,
    node_path: &str,
    node: &MusicStateNode,
    sound_sl: Option<&crate::scenegrid::model::SmartLoopConfig>,
    report: &mut ValidationReport,
) {
    if node.sequencer_region.trim().is_empty() {
        report.push_error(
            DiagnosticCode::EmptyIdentifier,
            EntityType::MusicState,
            state_key,
            format!("{node_path}.sequencerRegion"),
            format!("musicFSM state '{state_key}' sequencerRegion must not be empty."),
        );
    } else if let Some(sl) = sound_sl {
        if !sl.regions.contains_key(&node.sequencer_region) {
            report.push_error(
                DiagnosticCode::UnknownSmartLoopRegion,
                EntityType::MusicState,
                state_key,
                format!("{node_path}.sequencerRegion"),
                format!(
                    "musicFSM state '{state_key}' sequencerRegion '{}' does not exist on SmartLoop '{}'.",
                    node.sequencer_region, node.sound_id
                ),
            );
        } else if sl.transition_regions.contains(&node.sequencer_region) {
            report.push_warning(
                DiagnosticCode::SmartLoopRegionRoleMismatch,
                EntityType::MusicState,
                state_key,
                format!("{node_path}.sequencerRegion"),
                format!(
                    "musicFSM state '{state_key}' sequencerRegion '{}' on SmartLoop '{}' is marked as a transition region (is_transition=true) but used as a looping state slot.",
                    node.sequencer_region, node.sound_id
                ),
            );
        }
    }
}

fn validate_state_active_snapshot(
    project: &StudioProject,
    state_key: &str,
    node_path: &str,
    active_snapshot: Option<&str>,
    report: &mut ValidationReport,
) {
    let Some(snap) = active_snapshot else {
        return;
    };
    if snap.trim().is_empty() {
        report.push_error(
            DiagnosticCode::EmptyIdentifier,
            EntityType::MusicState,
            state_key,
            format!("{node_path}.activeSnapshot"),
            format!("musicFSM state '{state_key}' activeSnapshot must not be empty."),
        );
    } else if !project.snapshots.contains_key(snap) {
        report.push_error(
            DiagnosticCode::UnknownSnapshotReference,
            EntityType::MusicState,
            state_key,
            format!("{node_path}.activeSnapshot"),
            format!(
                "{node_path}.activeSnapshot \"{snap}\" does not exist in global snapshots configuration."
            ),
        );
    }
}

fn validate_music_fsm_edge(
    project: &StudioProject,
    fsm: &MusicFsmConfig,
    scope: &MusicEdgeScope<'_>,
    edge: &MusicTransitionEdge,
    report: &mut ValidationReport,
) {
    let target_node = validate_edge_target_state(fsm, scope, &edge.target_state, report);

    validate_quantize(
        &edge.sync_rule,
        EntityType::MusicState,
        scope.entity_id,
        &format!("{}.syncRule", scope.edge_path),
        report,
    );

    if let Some(cf) = edge.crossfade_duration
        && (!cf.is_finite() || cf < 0.0)
    {
        report.push_error(
            DiagnosticCode::InvalidMusicFsmEdge,
            EntityType::MusicState,
            scope.entity_id,
            format!("{}.crossfadeDuration", scope.edge_path),
            format!(
                "{}.crossfadeDuration must be finite and >= 0.0 ms, got {cf}.",
                scope.edge_path
            ),
        );
    }

    if let Some(ref tr) = edge.transition_region_name {
        validate_edge_transition_region(project, scope, target_node, tr, report);
    }

    if let Some(ref stinger_id) = edge.stinger_id {
        validate_edge_stinger(project, scope, stinger_id, report);
    }

    validate_edge_conditions(project, scope, &edge.conditions, report);
}

fn validate_edge_target_state<'a>(
    fsm: &'a MusicFsmConfig,
    scope: &MusicEdgeScope<'_>,
    target_state: &str,
    report: &mut ValidationReport,
) -> Option<&'a MusicStateNode> {
    if target_state.trim().is_empty() {
        report.push_error(
            DiagnosticCode::EmptyIdentifier,
            EntityType::MusicState,
            scope.entity_id,
            format!("{}.targetState", scope.edge_path),
            format!("{}.targetState must not be empty.", scope.edge_path),
        );
        return None;
    }
    let Some(node) = fsm.states.get(target_state) else {
        report.push_error(
            DiagnosticCode::UnknownMusicStateReference,
            EntityType::MusicState,
            scope.entity_id,
            format!("{}.targetState", scope.edge_path),
            format!(
                "{}.targetState \"{target_state}\" points to a non-existent state node.",
                scope.edge_path
            ),
        );
        return None;
    };
    if scope.source_state == Some(target_state) {
        report.push_warning(
            DiagnosticCode::MusicFsmGlobalEdgeSelfRetriggerQuirk,
            EntityType::MusicState,
            scope.entity_id,
            format!("{}.targetState", scope.edge_path),
            format!(
                "{} targets its own state '{target_state}' and can self-retrigger on every tick in SceneGrid Console 0.4.0 (5792402d).",
                scope.edge_path
            ),
        );
    }
    Some(node)
}

fn validate_edge_transition_region(
    project: &StudioProject,
    scope: &MusicEdgeScope<'_>,
    target_node: Option<&MusicStateNode>,
    tr: &str,
    report: &mut ValidationReport,
) {
    let tr_path = format!("{}.transitionRegionName", scope.edge_path);
    if tr.trim().is_empty() {
        report.push_error(
            DiagnosticCode::EmptyIdentifier,
            EntityType::MusicState,
            scope.entity_id,
            tr_path,
            format!(
                "{}.transitionRegionName must not be empty.",
                scope.edge_path
            ),
        );
        return;
    }

    let Some(target_node) = target_node else {
        return;
    };
    let Some(target_sound) = project.sounds.get(&target_node.sound_id) else {
        return;
    };
    if target_sound.kind != SoundKind::SmartLoop {
        return;
    }
    let Some(ref sl) = target_sound.smart_loop else {
        return;
    };

    if !sl.regions.contains_key(tr) {
        report.push_error(
            DiagnosticCode::UnknownSmartLoopRegion,
            EntityType::MusicState,
            scope.entity_id,
            tr_path,
            format!(
                "{}.transitionRegionName '{tr}' does not exist on target state SmartLoop '{}'.",
                scope.edge_path, target_node.sound_id
            ),
        );
    } else if !sl.transition_regions.is_empty() && !sl.transition_regions.contains(tr) {
        report.push_warning(
            DiagnosticCode::SmartLoopRegionRoleMismatch,
            EntityType::MusicState,
            scope.entity_id,
            tr_path,
            format!(
                "{}.transitionRegionName '{tr}' on SmartLoop '{}' is not marked as a transition region (is_transition=false) while this SmartLoop defines transition regions.",
                scope.edge_path, target_node.sound_id
            ),
        );
    }
}

fn validate_edge_stinger(
    project: &StudioProject,
    scope: &MusicEdgeScope<'_>,
    stinger_id: &str,
    report: &mut ValidationReport,
) {
    let stinger_path = format!("{}.stingerId", scope.edge_path);
    if stinger_id.trim().is_empty() {
        report.push_error(
            DiagnosticCode::EmptyIdentifier,
            EntityType::MusicState,
            scope.entity_id,
            stinger_path,
            format!("{}.stingerId must not be empty.", scope.edge_path),
        );
    } else if !project.sounds.contains_key(stinger_id) {
        report.push_error(
            DiagnosticCode::UnknownSoundReference,
            EntityType::MusicState,
            scope.entity_id,
            stinger_path,
            format!(
                "{}.stingerId references unknown sound '{stinger_id}'.",
                scope.edge_path
            ),
        );
    }
}

fn validate_edge_conditions(
    project: &StudioProject,
    scope: &MusicEdgeScope<'_>,
    conditions: &[ConditionConfig],
    report: &mut ValidationReport,
) {
    if conditions.is_empty() {
        report.push_warning(
            DiagnosticCode::MusicFsmEmptyConditionsQuirk,
            EntityType::MusicState,
            scope.entity_id,
            format!("{}.conditions", scope.edge_path),
            format!(
                "{}.conditions is empty; MusicFsmEvaluator.evaluateConditions([]) vacuously returns true every tick in SceneGrid Console 0.4.0 (5792402d).",
                scope.edge_path
            ),
        );
    }

    let mut all_valid_and_true_at_default = !conditions.is_empty();
    for (c_idx, cond) in conditions.iter().enumerate() {
        let cond_path = format!("{}.conditions[{c_idx}]", scope.edge_path);
        if cond.param.trim().is_empty() {
            all_valid_and_true_at_default = false;
            report.push_error(
                DiagnosticCode::EmptyIdentifier,
                EntityType::MusicState,
                scope.entity_id,
                format!("{cond_path}.param"),
                format!("{cond_path}.param must not be empty."),
            );
        } else if let Some(param_cfg) = project.rtpc_manifest.get(&cond.param) {
            // Section 13.3: MusicFSMRule checks rtpcManifest[cond.param] unconditionally.
            let default_val = param_cfg.default_value.unwrap_or(0.0);
            if !cond.value.is_finite() || !evaluate_condition_at_value(cond, default_val) {
                all_valid_and_true_at_default = false;
            }
        } else {
            all_valid_and_true_at_default = false;
            report.push_error(
                DiagnosticCode::UnknownRtpcParameter,
                EntityType::MusicState,
                scope.entity_id,
                format!("{cond_path}.param"),
                format!(
                    "{cond_path}.param \"{}\" is missing from global RTPCManifest.",
                    cond.param
                ),
            );
        }

        if !cond.value.is_finite() {
            all_valid_and_true_at_default = false;
            report.push_error(
                DiagnosticCode::InvalidMusicFsmEdge,
                EntityType::MusicState,
                scope.entity_id,
                format!("{cond_path}.value"),
                format!("{cond_path}.value must be finite, got {}.", cond.value),
            );
        }

        if let Some(hysteresis) = cond.hysteresis {
            if !hysteresis.is_finite() || hysteresis < 0.0 {
                report.push_error(
                    DiagnosticCode::InvalidMusicFsmEdge,
                    EntityType::MusicState,
                    scope.entity_id,
                    format!("{cond_path}.hysteresis"),
                    format!("{cond_path}.hysteresis must be finite and >= 0.0, got {hysteresis}."),
                );
            } else {
                report.push_warning(
                    DiagnosticCode::MusicFsmHysteresisIgnoredQuirk,
                    EntityType::MusicState,
                    scope.entity_id,
                    format!("{cond_path}.hysteresis"),
                    format!(
                        "{cond_path}.hysteresis ({hysteresis}) is ignored by MusicConductor.checkCondition() in SceneGrid Console 0.4.0 (5792402d)."
                    ),
                );
            }
        }
    }

    if scope.source_state.is_none() && all_valid_and_true_at_default {
        report.push_warning(
            DiagnosticCode::MusicFsmGlobalEdgeSelfRetriggerQuirk,
            EntityType::MusicState,
            scope.entity_id,
            scope.edge_path,
            format!(
                "{} evaluates true at default RTPC values and MusicConductor does not skip targetState === currentStateId, so this globalEdge can self-retrigger every tick in SceneGrid Console 0.4.0 (5792402d).",
                scope.edge_path
            ),
        );
    }
}
