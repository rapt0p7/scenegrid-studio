//! Event action validators and trigger-cycle orchestration.

use crate::scenegrid::model::{
    EventAction, EventActionKind, EventConfig, MusicTransitionOptions, QuantizeType,
    SmartLoopConfig, SoundKind, StudioProject,
};

use super::cycles::detect_event_trigger_cycles;
use super::helpers::validate_quantize;
use super::{DiagnosticCode, EntityType, ValidationReport};

struct ActionCtx<'a> {
    event_id: &'a str,
    idx: usize,
    target_field: &'a str,
}

struct SmartLoopTargetCheck<'a> {
    event_id: &'a str,
    idx: usize,
    target: &'a str,
    field_path: &'a str,
    label: &'a str,
}

pub(super) fn validate_events(project: &StudioProject, report: &mut ValidationReport) {
    for (event_id, event) in &project.events {
        validate_event_entry(project, event_id, event, report);
    }

    detect_event_trigger_cycles(project, report);
}

fn validate_event_entry(
    project: &StudioProject,
    event_id: &str,
    event: &EventConfig,
    report: &mut ValidationReport,
) {
    if event_id.is_empty() {
        report.push_error(
            DiagnosticCode::EmptyIdentifier,
            EntityType::Event,
            event_id,
            "events",
            "Event identifier must not be empty.",
        );
    }

    for (idx, action) in event.actions.iter().enumerate() {
        validate_event_action(project, event_id, idx, action, report);
    }
}

fn validate_event_action(
    project: &StudioProject,
    event_id: &str,
    idx: usize,
    action: &EventAction,
    report: &mut ValidationReport,
) {
    if action.kind.is_deferred() {
        report.push_error(
            DiagnosticCode::DeferredFeatureUnsupported,
            EntityType::Event,
            event_id,
            format!("events.{event_id}.actions[{idx}].type"),
            format!(
                "Event '{event_id}' action[{idx}] uses deferred M8 (Music) action type '{}'.",
                action.kind.action_type()
            ),
        );
        return;
    }

    validate_action_common_fields(project, event_id, idx, action, report);

    let target_field = format!("events.{event_id}.actions[{idx}].target");
    let ctx = ActionCtx {
        event_id,
        idx,
        target_field: &target_field,
    };

    match &action.kind {
        EventActionKind::Play { target }
        | EventActionKind::Pause { target }
        | EventActionKind::Resume { target } => {
            validate_sound_target(project, &ctx, target, report);
        }
        EventActionKind::Stop { target, options } => {
            validate_stop_action(project, &ctx, target, options.as_ref(), report);
        }
        EventActionKind::SetMixerState { snapshot_name } => {
            let snapshot_field = format!("events.{event_id}.actions[{idx}].snapshotName");
            validate_snapshot_target(
                project,
                event_id,
                idx,
                snapshot_name,
                &snapshot_field,
                report,
            );
        }
        EventActionKind::AddMixerModifier {
            snapshot_name,
            modifier_id,
            priority,
        } => {
            validate_add_mixer_modifier_action(
                project,
                event_id,
                idx,
                snapshot_name,
                modifier_id,
                *priority,
                report,
            );
        }
        EventActionKind::RemoveMixerModifier { modifier_id } => {
            if modifier_id.trim().is_empty() {
                report.push_error(
                    DiagnosticCode::EmptyIdentifier,
                    EntityType::Event,
                    event_id,
                    format!("events.{event_id}.actions[{idx}].modifierId"),
                    format!("Event '{event_id}' action[{idx}] modifierId must not be empty."),
                );
            }
        }
        EventActionKind::TriggerEvent { target } => {
            validate_trigger_event_action(project, &ctx, target, report);
        }
        EventActionKind::LoadBank { target } | EventActionKind::UnloadBank { target } => {
            validate_bank_target(project, &ctx, target, report);
        }
        EventActionKind::CancelPending {
            target_tags,
            stop_active_voices,
        } => {
            validate_cancel_pending_action(event_id, idx, target_tags, *stop_active_voices, report);
        }
        EventActionKind::SetRtpc { param, value } => {
            validate_set_rtpc_action(project, event_id, idx, param, *value, report);
        }
        EventActionKind::StartLoop {
            target,
            start_region,
        } => {
            validate_start_loop_action(project, &ctx, target, start_region, &action.tags, report);
        }
        EventActionKind::StopLoop { target } => {
            let _ = validate_music_action_smart_loop_target(
                project,
                &SmartLoopTargetCheck {
                    event_id,
                    idx,
                    target,
                    field_path: &target_field,
                    label: "stop_loop",
                },
                report,
            );
        }
        EventActionKind::MusicTransition {
            target,
            target_region,
            transition_region_name,
            options,
        } => {
            validate_music_transition_action(
                project,
                &ctx,
                target,
                target_region,
                transition_region_name.as_deref(),
                options.as_ref(),
                report,
            );
        }
        EventActionKind::PlayStinger {
            target,
            quantize,
            reference_track_id,
        } => {
            validate_play_stinger_action(
                project,
                &ctx,
                target,
                quantize.as_ref(),
                reference_track_id.as_deref(),
                report,
            );
        }
    }
}

fn validate_action_common_fields(
    project: &StudioProject,
    event_id: &str,
    idx: usize,
    action: &EventAction,
    report: &mut ValidationReport,
) {
    if let Some(ref condition) = action.condition {
        let cond_prefix = format!("events.{event_id}.actions[{idx}].condition");
        if condition.param.trim().is_empty() {
            report.push_error(
                DiagnosticCode::EmptyIdentifier,
                EntityType::Event,
                event_id,
                format!("{cond_prefix}.param"),
                format!("Event '{event_id}' action[{idx}] condition.param must not be empty."),
            );
        } else if !project.rtpc_manifest.is_empty()
            && !project.rtpc_manifest.contains_key(&condition.param)
        {
            report.push_error(
                DiagnosticCode::UnknownRtpcParameter,
                EntityType::Event,
                event_id,
                format!("{cond_prefix}.param"),
                format!(
                    "Event '{event_id}' uses unknown RTPC param '{}' in condition at {cond_prefix}.",
                    condition.param
                ),
            );
        }

        if !condition.value.is_finite() {
            report.push_error(
                DiagnosticCode::InvalidEventActionOption,
                EntityType::Event,
                event_id,
                format!("{cond_prefix}.value"),
                format!(
                    "Event '{event_id}' action[{idx}] condition.value must be finite, got {}.",
                    condition.value
                ),
            );
        }

        if let Some(hysteresis) = condition.hysteresis
            && (!hysteresis.is_finite() || hysteresis < 0.0)
        {
            report.push_error(
                DiagnosticCode::InvalidEventActionOption,
                EntityType::Event,
                event_id,
                format!("{cond_prefix}.hysteresis"),
                format!(
                    "Event '{event_id}' action[{idx}] condition.hysteresis must be finite and >= 0.0, got {hysteresis}."
                ),
            );
        }
    }

    if let Some(delay) = action.delay
        && (!delay.is_finite() || delay < 0.0)
    {
        report.push_error(
            DiagnosticCode::InvalidEventActionOption,
            EntityType::Event,
            event_id,
            format!("events.{event_id}.actions[{idx}].delay"),
            format!(
                "Event '{event_id}' action[{idx}] delay must be finite and >= 0.0, got {delay}."
            ),
        );
    }

    if let Some(probability) = action.probability
        && (!probability.is_finite() || !(0.0..=1.0).contains(&probability))
    {
        report.push_error(
            DiagnosticCode::InvalidEventActionOption,
            EntityType::Event,
            event_id,
            format!("events.{event_id}.actions[{idx}].probability"),
            format!(
                "Event '{event_id}' action[{idx}] probability must be finite and in 0.0..=1.0, got {probability}."
            ),
        );
    }

    for (t_idx, tag) in action.tags.iter().enumerate() {
        if tag.trim().is_empty() {
            report.push_error(
                DiagnosticCode::InvalidEventActionOption,
                EntityType::Event,
                event_id,
                format!("events.{event_id}.actions[{idx}].tags[{t_idx}]"),
                format!(
                    "Event '{event_id}' action[{idx}] tags[{t_idx}] must not be empty or whitespace."
                ),
            );
        }
    }
}

fn validate_stop_action(
    project: &StudioProject,
    ctx: &ActionCtx<'_>,
    target: &str,
    options: Option<&crate::scenegrid::model::StopOptions>,
    report: &mut ValidationReport,
) {
    validate_sound_target(project, ctx, target, report);
    if let Some(opts) = options
        && let Some(fade_out) = opts.fade_out
        && (!fade_out.is_finite() || fade_out < 0.0)
    {
        report.push_error(
            DiagnosticCode::InvalidEventActionOption,
            EntityType::Event,
            ctx.event_id,
            format!(
                "events.{}.actions[{}].options.fade_out",
                ctx.event_id, ctx.idx
            ),
            format!(
                "Event '{}' action[{}] fade_out must be finite and >= 0.0, got {fade_out}.",
                ctx.event_id, ctx.idx
            ),
        );
    }
}

fn validate_add_mixer_modifier_action(
    project: &StudioProject,
    event_id: &str,
    idx: usize,
    snapshot_name: &str,
    modifier_id: &str,
    priority: Option<f64>,
    report: &mut ValidationReport,
) {
    let snapshot_field = format!("events.{event_id}.actions[{idx}].snapshotName");
    validate_snapshot_target(
        project,
        event_id,
        idx,
        snapshot_name,
        &snapshot_field,
        report,
    );
    if modifier_id.trim().is_empty() {
        report.push_error(
            DiagnosticCode::EmptyIdentifier,
            EntityType::Event,
            event_id,
            format!("events.{event_id}.actions[{idx}].modifierId"),
            format!("Event '{event_id}' action[{idx}] modifierId must not be empty."),
        );
    }
    if let Some(prio) = priority
        && !prio.is_finite()
    {
        report.push_error(
            DiagnosticCode::InvalidEventActionOption,
            EntityType::Event,
            event_id,
            format!("events.{event_id}.actions[{idx}].priority"),
            format!("Event '{event_id}' action[{idx}] priority must be finite, got {prio}."),
        );
    }
}

fn validate_trigger_event_action(
    project: &StudioProject,
    ctx: &ActionCtx<'_>,
    target: &str,
    report: &mut ValidationReport,
) {
    if target.trim().is_empty() {
        report.push_error(
            DiagnosticCode::EmptyIdentifier,
            EntityType::Event,
            ctx.event_id,
            ctx.target_field,
            format!(
                "Event '{}' action[{}] trigger_event target must not be empty.",
                ctx.event_id, ctx.idx
            ),
        );
    } else if target == ctx.event_id {
        report.push_error(
            DiagnosticCode::SelfEventTrigger,
            EntityType::Event,
            ctx.event_id,
            ctx.target_field,
            format!(
                "Event '{}' action[{}] triggers itself (self-loop).",
                ctx.event_id, ctx.idx
            ),
        );
    } else if !project.events.contains_key(target) {
        report.push_error(
            DiagnosticCode::UnknownEventReference,
            EntityType::Event,
            ctx.event_id,
            ctx.target_field,
            format!(
                "Event '{}' action[{}] targets unknown event '{target}'.",
                ctx.event_id, ctx.idx
            ),
        );
    }
}

fn validate_cancel_pending_action(
    event_id: &str,
    idx: usize,
    target_tags: &[String],
    stop_active_voices: Option<bool>,
    report: &mut ValidationReport,
) {
    if target_tags.is_empty() {
        report.push_error(
            DiagnosticCode::InvalidEventActionOption,
            EntityType::Event,
            event_id,
            format!("events.{event_id}.actions[{idx}].targetTags"),
            format!(
                "Event '{event_id}' action[{idx}] cancel_pending requires at least one target tag."
            ),
        );
    } else {
        for (t_idx, tag) in target_tags.iter().enumerate() {
            if tag.trim().is_empty() {
                report.push_error(
                    DiagnosticCode::InvalidEventActionOption,
                    EntityType::Event,
                    event_id,
                    format!("events.{event_id}.actions[{idx}].targetTags[{t_idx}]"),
                    format!(
                        "Event '{event_id}' action[{idx}] targetTags[{t_idx}] must not be empty or whitespace."
                    ),
                );
            }
        }
    }

    if stop_active_voices == Some(false) {
        report.push_warning(
            DiagnosticCode::CancelPendingStopActiveVoicesQuirk,
            EntityType::Event,
            event_id,
            format!("events.{event_id}.actions[{idx}].stopActiveVoices"),
            format!(
                "Event '{event_id}' action[{idx}] sets stopActiveVoices=false; SceneGrid Console 0.4.0 (5792402d) AudioEventOrchestrator.handleCancelPendingAction() ignores stopActiveVoices and always stops matching active tagged playbacks."
            ),
        );
    }
}

fn validate_set_rtpc_action(
    project: &StudioProject,
    event_id: &str,
    idx: usize,
    param: &str,
    value: f64,
    report: &mut ValidationReport,
) {
    let param_field = format!("events.{event_id}.actions[{idx}].param");
    if param.trim().is_empty() {
        report.push_error(
            DiagnosticCode::EmptyIdentifier,
            EntityType::Event,
            event_id,
            param_field,
            format!("Event '{event_id}' action[{idx}] set_rtpc param must not be empty."),
        );
    } else if !project.rtpc_manifest.is_empty() && !project.rtpc_manifest.contains_key(param) {
        report.push_error(
            DiagnosticCode::UnknownRtpcParameter,
            EntityType::Event,
            event_id,
            param_field,
            format!(
                "Event '{event_id}' uses unknown RTPC param '{param}' at events.{event_id}.actions[{idx}]."
            ),
        );
    }
    if !value.is_finite() {
        report.push_error(
            DiagnosticCode::InvalidEventActionOption,
            EntityType::Event,
            event_id,
            format!("events.{event_id}.actions[{idx}].value"),
            format!("Event '{event_id}' action[{idx}] set_rtpc value must be finite, got {value}."),
        );
    }
}

fn validate_start_loop_action(
    project: &StudioProject,
    ctx: &ActionCtx<'_>,
    target: &str,
    start_region: &str,
    tags: &[String],
    report: &mut ValidationReport,
) {
    let sl = validate_music_action_smart_loop_target(
        project,
        &SmartLoopTargetCheck {
            event_id: ctx.event_id,
            idx: ctx.idx,
            target,
            field_path: ctx.target_field,
            label: "start_loop",
        },
        report,
    );
    let region_field = format!("events.{}.actions[{}].startRegion", ctx.event_id, ctx.idx);
    if start_region.trim().is_empty() {
        report.push_error(
            DiagnosticCode::EmptyIdentifier,
            EntityType::Event,
            ctx.event_id,
            region_field,
            format!(
                "Event '{}' action[{}] start_loop startRegion must not be empty.",
                ctx.event_id, ctx.idx
            ),
        );
    } else if let Some(sl) = sl {
        if !sl.regions.contains_key(start_region) {
            report.push_error(
                DiagnosticCode::UnknownSmartLoopRegion,
                EntityType::Event,
                ctx.event_id,
                region_field,
                format!(
                    "Event '{}' action[{}] start_loop startRegion '{start_region}' does not exist on SmartLoop '{target}'.",
                    ctx.event_id, ctx.idx
                ),
            );
        } else if sl.transition_regions.contains(start_region) {
            report.push_warning(
                DiagnosticCode::SmartLoopRegionRoleMismatch,
                EntityType::Event,
                ctx.event_id,
                region_field,
                format!(
                    "Event '{}' action[{}] start_loop startRegion '{start_region}' on SmartLoop '{target}' is marked as a transition region (is_transition=true).",
                    ctx.event_id, ctx.idx
                ),
            );
        }
    }
    if !tags.is_empty() {
        report.push_warning(
            DiagnosticCode::StartLoopTaggedCancelPendingQuirk,
            EntityType::Event,
            ctx.event_id,
            format!("events.{}.actions[{}].tags", ctx.event_id, ctx.idx),
            format!(
                "Event '{}' action[{}] sets tags on start_loop; in SceneGrid Console 0.4.0 (5792402d) AudioEventOrchestrator.isTrackedPlaybackStopped() has an inverted check, so cancel_pending cannot stop already-running tagged loops after 1 tick.",
                ctx.event_id, ctx.idx
            ),
        );
    }
}

fn validate_music_transition_action(
    project: &StudioProject,
    ctx: &ActionCtx<'_>,
    target: &str,
    target_region: &str,
    transition_region_name: Option<&str>,
    options: Option<&MusicTransitionOptions>,
    report: &mut ValidationReport,
) {
    let sl = validate_music_action_smart_loop_target(
        project,
        &SmartLoopTargetCheck {
            event_id: ctx.event_id,
            idx: ctx.idx,
            target,
            field_path: ctx.target_field,
            label: "music_transition",
        },
        report,
    );
    validate_music_transition_target_region(ctx, sl, target, target_region, report);

    if let Some(tr) = transition_region_name {
        validate_music_transition_bridge_region(ctx, sl, target, tr, report);
    }
    if let Some(opts) = options {
        validate_music_transition_options(ctx, opts, report);
    }
}

fn validate_music_transition_target_region(
    ctx: &ActionCtx<'_>,
    sl: Option<&SmartLoopConfig>,
    target: &str,
    target_region: &str,
    report: &mut ValidationReport,
) {
    let target_region_field = format!("events.{}.actions[{}].targetRegion", ctx.event_id, ctx.idx);
    if target_region.trim().is_empty() {
        report.push_error(
            DiagnosticCode::EmptyIdentifier,
            EntityType::Event,
            ctx.event_id,
            target_region_field,
            format!(
                "Event '{}' action[{}] music_transition targetRegion must not be empty.",
                ctx.event_id, ctx.idx
            ),
        );
    } else if let Some(sl) = sl {
        if !sl.regions.contains_key(target_region) {
            report.push_error(
                DiagnosticCode::UnknownSmartLoopRegion,
                EntityType::Event,
                ctx.event_id,
                target_region_field,
                format!(
                    "Event '{}' action[{}] music_transition targetRegion '{target_region}' does not exist on SmartLoop '{target}'.",
                    ctx.event_id, ctx.idx
                ),
            );
        } else if sl.transition_regions.contains(target_region) {
            report.push_warning(
                DiagnosticCode::SmartLoopRegionRoleMismatch,
                EntityType::Event,
                ctx.event_id,
                target_region_field,
                format!(
                    "Event '{}' action[{}] music_transition targetRegion '{target_region}' on SmartLoop '{target}' is marked as a transition region (is_transition=true).",
                    ctx.event_id, ctx.idx
                ),
            );
        }
    }
}

fn validate_music_transition_bridge_region(
    ctx: &ActionCtx<'_>,
    sl: Option<&SmartLoopConfig>,
    target: &str,
    tr: &str,
    report: &mut ValidationReport,
) {
    let tr_field = format!(
        "events.{}.actions[{}].transitionRegionName",
        ctx.event_id, ctx.idx
    );
    if tr.trim().is_empty() {
        report.push_error(
            DiagnosticCode::EmptyIdentifier,
            EntityType::Event,
            ctx.event_id,
            tr_field,
            format!(
                "Event '{}' action[{}] music_transition transitionRegionName must not be empty.",
                ctx.event_id, ctx.idx
            ),
        );
    } else if let Some(sl) = sl {
        if !sl.regions.contains_key(tr) {
            report.push_error(
                DiagnosticCode::UnknownSmartLoopRegion,
                EntityType::Event,
                ctx.event_id,
                tr_field,
                format!(
                    "Event '{}' action[{}] music_transition transitionRegionName '{tr}' does not exist on SmartLoop '{target}'.",
                    ctx.event_id, ctx.idx
                ),
            );
        } else if !sl.transition_regions.is_empty() && !sl.transition_regions.contains(tr) {
            report.push_warning(
                DiagnosticCode::SmartLoopRegionRoleMismatch,
                EntityType::Event,
                ctx.event_id,
                tr_field,
                format!(
                    "Event '{}' action[{}] music_transition transitionRegionName '{tr}' on SmartLoop '{target}' is not marked as a transition region (is_transition=false) while this SmartLoop defines transition regions.",
                    ctx.event_id, ctx.idx
                ),
            );
        }
    }
}

fn validate_music_transition_options(
    ctx: &ActionCtx<'_>,
    opts: &MusicTransitionOptions,
    report: &mut ValidationReport,
) {
    let opts_prefix = format!("events.{}.actions[{}].options", ctx.event_id, ctx.idx);
    if let Some(ref quantize) = opts.quantize {
        validate_quantize(
            quantize,
            EntityType::Event,
            ctx.event_id,
            &format!("{opts_prefix}.quantize"),
            report,
        );
    }
    if let Some(interval) = opts.quantize_interval
        && (!interval.is_finite() || interval <= 0.0)
    {
        report.push_error(
            DiagnosticCode::InvalidEventActionOption,
            EntityType::Event,
            ctx.event_id,
            format!("{opts_prefix}.quantizeInterval"),
            format!(
                "Event '{}' action[{}] options.quantizeInterval must be finite and > 0.0, got {interval}.",
                ctx.event_id, ctx.idx
            ),
        );
    }
    if let Some(cf) = opts.crossfade_duration
        && (!cf.is_finite() || cf < 0.0)
    {
        report.push_error(
            DiagnosticCode::InvalidEventActionOption,
            EntityType::Event,
            ctx.event_id,
            format!("{opts_prefix}.crossfadeDuration"),
            format!(
                "Event '{}' action[{}] options.crossfadeDuration must be finite and >= 0.0 ms, got {cf}.",
                ctx.event_id, ctx.idx
            ),
        );
    }
    if let Some(tail) = opts.tail_duration
        && (!tail.is_finite() || tail < 0.0)
    {
        report.push_error(
            DiagnosticCode::InvalidEventActionOption,
            EntityType::Event,
            ctx.event_id,
            format!("{opts_prefix}.tailDuration"),
            format!(
                "Event '{}' action[{}] options.tailDuration must be finite and >= 0.0 ms, got {tail}.",
                ctx.event_id, ctx.idx
            ),
        );
    }
    if opts.blend_mode.is_some() {
        report.push_warning(
            DiagnosticCode::MusicTransitionDeadBlendModeQuirk,
            EntityType::Event,
            ctx.event_id,
            format!("{opts_prefix}.blendMode"),
            format!(
                "Event '{}' action[{}] sets options.blendMode, which is a dead field with zero runtime consumers in SceneGrid Console 0.4.0 (5792402d).",
                ctx.event_id, ctx.idx
            ),
        );
    }
    if opts.interruptable.is_none() {
        report.push_warning(
            DiagnosticCode::MusicTransitionOptionsDefaultInterruptableQuirk,
            EntityType::Event,
            ctx.event_id,
            format!("{opts_prefix}.interruptable"),
            format!(
                "Event '{}' action[{}] provides options without explicit interruptable; SceneGrid Console 0.4.0 (5792402d) defaults missing options.interruptable to false (whereas omitting options entirely defaults to true).",
                ctx.event_id, ctx.idx
            ),
        );
    }
}

fn validate_play_stinger_action(
    project: &StudioProject,
    ctx: &ActionCtx<'_>,
    target: &str,
    quantize: Option<&QuantizeType>,
    reference_track_id: Option<&str>,
    report: &mut ValidationReport,
) {
    validate_sound_target(project, ctx, target, report);
    if let Some(q) = quantize {
        validate_quantize(
            q,
            EntityType::Event,
            ctx.event_id,
            &format!("events.{}.actions[{}].quantize", ctx.event_id, ctx.idx),
            report,
        );
    }
    if let Some(ref_id) = reference_track_id {
        let ref_field = format!(
            "events.{}.actions[{}].referenceTrackId",
            ctx.event_id, ctx.idx
        );
        let _ = validate_music_action_smart_loop_target(
            project,
            &SmartLoopTargetCheck {
                event_id: ctx.event_id,
                idx: ctx.idx,
                target: ref_id,
                field_path: &ref_field,
                label: "play_stinger referenceTrackId",
            },
            report,
        );
    }
    if !matches!(quantize, Some(QuantizeType::Immediate)) {
        report.push_warning(
            DiagnosticCode::PlayStingerQuantizedTimingQuirk,
            EntityType::Event,
            ctx.event_id,
            format!("events.{}.actions[{}].quantize", ctx.event_id, ctx.idx),
            format!(
                "Event '{}' action[{}] play_stinger uses quantized timing (omitted quantize defaults to 'NextBeat'); in SceneGrid Console 0.4.0 (5792402d) Sequencer.playStinger() passes absolute targetTime to AudioRouter.play({{ when }}), which adds currentTime a second time. Set quantize to 'Immediate' to avoid this quirk.",
                ctx.event_id, ctx.idx
            ),
        );
    }
}

fn validate_sound_target(
    project: &StudioProject,
    ctx: &ActionCtx<'_>,
    target: &str,
    report: &mut ValidationReport,
) {
    if target.trim().is_empty() {
        report.push_error(
            DiagnosticCode::EmptyIdentifier,
            EntityType::Event,
            ctx.event_id,
            ctx.target_field,
            format!(
                "Event '{}' action[{}] sound target must not be empty.",
                ctx.event_id, ctx.idx
            ),
        );
    } else if !project.sounds.contains_key(target) {
        report.push_error(
            DiagnosticCode::UnknownSoundReference,
            EntityType::Event,
            ctx.event_id,
            ctx.target_field,
            format!(
                "Event '{}' action[{}] targets unknown sound '{target}'.",
                ctx.event_id, ctx.idx
            ),
        );
    }
}

fn validate_snapshot_target(
    project: &StudioProject,
    event_id: &str,
    idx: usize,
    snapshot_name: &str,
    field_path: &str,
    report: &mut ValidationReport,
) {
    if snapshot_name.trim().is_empty() {
        report.push_error(
            DiagnosticCode::EmptyIdentifier,
            EntityType::Event,
            event_id,
            field_path,
            format!("Event '{event_id}' action[{idx}] snapshotName must not be empty."),
        );
    } else if !project.snapshots.contains_key(snapshot_name) {
        report.push_error(
            DiagnosticCode::UnknownSnapshotReference,
            EntityType::Event,
            event_id,
            field_path,
            format!(
                "Event '{event_id}' action[{idx}] references unknown snapshot '{snapshot_name}'."
            ),
        );
    }
}

fn validate_bank_target(
    project: &StudioProject,
    ctx: &ActionCtx<'_>,
    target: &str,
    report: &mut ValidationReport,
) {
    if target.trim().is_empty() {
        report.push_error(
            DiagnosticCode::EmptyIdentifier,
            EntityType::Event,
            ctx.event_id,
            ctx.target_field,
            format!(
                "Event '{}' action[{}] bank target must not be empty.",
                ctx.event_id, ctx.idx
            ),
        );
    } else if !project.banks.contains_key(target) {
        report.push_error(
            DiagnosticCode::UnknownBankReference,
            EntityType::Event,
            ctx.event_id,
            ctx.target_field,
            format!(
                "Event '{}' action[{}] targets unknown bank '{target}'.",
                ctx.event_id, ctx.idx
            ),
        );
    }
}

fn validate_music_action_smart_loop_target<'a>(
    project: &'a StudioProject,
    check: &SmartLoopTargetCheck<'_>,
    report: &mut ValidationReport,
) -> Option<&'a SmartLoopConfig> {
    if check.target.trim().is_empty() {
        report.push_error(
            DiagnosticCode::EmptyIdentifier,
            EntityType::Event,
            check.event_id,
            check.field_path,
            format!(
                "Event '{}' action[{}] {} must not be empty.",
                check.event_id, check.idx, check.label
            ),
        );
        return None;
    }
    let Some(sound) = project.sounds.get(check.target) else {
        report.push_error(
            DiagnosticCode::UnknownSoundReference,
            EntityType::Event,
            check.event_id,
            check.field_path,
            format!(
                "Event '{}' action[{}] {} references unknown sound '{}'.",
                check.event_id, check.idx, check.label, check.target
            ),
        );
        return None;
    };
    if sound.kind != SoundKind::SmartLoop {
        report.push_error(
            DiagnosticCode::MusicActionNonSmartLoop,
            EntityType::Event,
            check.event_id,
            check.field_path,
            format!(
                "Event '{}' action[{}] {} '{}' is {:?}; expected a SmartLoop sound.",
                check.event_id, check.idx, check.label, check.target, sound.kind
            ),
        );
        return None;
    }
    sound.smart_loop.as_ref()
}
