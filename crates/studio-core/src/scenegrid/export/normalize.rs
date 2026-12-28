//! Normalization from `StudioProject` domain models into SceneGrid wire-format DTOs.

use std::collections::BTreeMap;

use crate::scenegrid::model::{
    BusFilterConfig, EventAction, EventActionKind, ManifestPriority, MusicTransitionEdge,
    SnapshotFilterOverride, SnapshotSendOverride, SoundConfig, SoundKind, SpatialSetting,
    StudioProject,
};

use super::WavAssetPlan;
use super::dtos::{
    AliasEntryDto, BankDto, BusDto, BusFilterDto, BusSidechainDto, ContainerSoundDto,
    EventActionConditionDto, EventActionDto, EventActionKindDto, EventDto, LayerDto,
    LayeredSoundDto, LeafSoundDto, ManifestEntryDto, MusicFsmDto, MusicStateNodeDto,
    MusicTransitionEdgeDto, MusicTransitionOptionsDto, RtpcParamDto, ScattererSoundDto,
    ScattererSyncDto, SceneGridCombinedConfig, SequencerDto, SmartLoopConfigDto,
    SmartLoopMagnetDto, SmartLoopSoundDto, SnapshotBusDto, SnapshotDto, SoundDuckingDto,
    SoundMapEntryDto, SpatialConfigDto, SpatialSettingDto, StopOptionsDto, SwitchSoundDto,
    VariationDto, VoiceDto,
};

pub(super) fn normalize_project_config(
    project: &StudioProject,
    wav_plan: &WavAssetPlan,
) -> SceneGridCombinedConfig {
    let (manifest, precalculated_sizes) = normalize_manifest_and_sizes(wav_plan);
    let buses = normalize_buses(project);
    let snapshots = normalize_snapshots(project);
    let sound_map = normalize_sound_map(project);
    let events = normalize_events(project);
    let banks = normalize_banks(project);
    let rtpc_manifest = normalize_rtpc_manifest(project);
    let music_fsm = normalize_music_fsm(project);

    SceneGridCombinedConfig {
        manifest,
        buses,
        snapshots,
        sound_map,
        events,
        banks,
        rtpc_manifest,
        music_fsm,
        precalculated_sizes,
        sequencer: project.sequencer.map(|seq| SequencerDto { ppqn: seq.ppqn }),
        ram_quota_mb: project.export_settings.ram_quota_mb,
        global_voice_limit: project.export_settings.global_voice_limit,
        seed: project.export_settings.seed,
    }
}

pub(super) fn build_aliases(project: &StudioProject) -> BTreeMap<String, AliasEntryDto> {
    let mut aliases = BTreeMap::new();

    for (sound_id, sound) in &project.sounds {
        if !sound.kind.owns_wav_asset() {
            continue;
        }
        let force_structured = sound
            .cli_alias
            .as_ref()
            .is_some_and(|meta| meta.force_structured);
        let is_looping_true = sound
            .cli_alias
            .as_ref()
            .and_then(|meta| meta.chunk_is_looping)
            == Some(true);
        let has_non_default_priority = sound.manifest_priority == ManifestPriority::High;

        let entry = if is_looping_true || has_non_default_priority || force_structured {
            AliasEntryDto::Structured {
                file: sound.asset_stem.clone(),
                priority: Some(sound.manifest_priority),
                is_looping: if is_looping_true { Some(true) } else { None },
            }
        } else {
            AliasEntryDto::Shorthand(sound.asset_stem.clone())
        };

        aliases.insert(sound_id.clone(), entry);
    }

    aliases
}

fn normalize_manifest_and_sizes(
    wav_plan: &WavAssetPlan,
) -> (BTreeMap<String, ManifestEntryDto>, BTreeMap<String, f64>) {
    let mut manifest = BTreeMap::new();
    let mut precalculated_sizes = BTreeMap::new();

    for planned in &wav_plan.assets {
        manifest.insert(
            planned.sound_id.clone(),
            ManifestEntryDto {
                url: planned.manifest_url.clone(),
                priority: planned.priority,
            },
        );
        precalculated_sizes.insert(planned.stem.clone(), planned.pcm_size_mib);
    }

    (manifest, precalculated_sizes)
}

fn bus_filter_to_dto(cfg: &BusFilterConfig) -> BusFilterDto {
    match cfg {
        BusFilterConfig::Biquad {
            filter_type,
            frequency,
            q,
        } => BusFilterDto::Biquad {
            filter_type: *filter_type,
            frequency: *frequency,
            q: *q,
        },
        BusFilterConfig::Reverb {
            reverb_time,
            reverb_decay,
        } => BusFilterDto::Reverb {
            filter_type: "reverb",
            reverb_time: *reverb_time,
            reverb_decay: *reverb_decay,
        },
    }
}

fn normalize_buses(project: &StudioProject) -> BTreeMap<String, BusDto> {
    project
        .buses
        .iter()
        .map(|(bus_id, bus)| {
            let filter = bus.filter.as_ref().map(bus_filter_to_dto);
            let sidechain = bus
                .sidechain
                .filter(|sc| sc.enabled)
                .map(|_| BusSidechainDto { enabled: true });
            (
                bus_id.clone(),
                BusDto {
                    gain: bus.gain.unwrap_or(1.0),
                    filter,
                    sends: bus.sends.clone(),
                    sidechain,
                    rtpc: bus.rtpc.clone(),
                },
            )
        })
        .collect()
}

fn normalize_snapshots(project: &StudioProject) -> BTreeMap<String, SnapshotDto> {
    project
        .snapshots
        .iter()
        .map(|(snapshot_id, snapshot)| {
            let snap_buses = snapshot
                .buses
                .iter()
                .map(|(bus_id, bus_cfg)| {
                    let filter = match &bus_cfg.filter {
                        SnapshotFilterOverride::Inherit => None,
                        SnapshotFilterOverride::Clear => Some(None),
                        SnapshotFilterOverride::Set(cfg) => Some(Some(bus_filter_to_dto(cfg))),
                    };
                    let sends = bus_cfg
                        .sends
                        .iter()
                        .map(|(target_bus, send_override)| {
                            let wire_val = match send_override {
                                SnapshotSendOverride::Set(multiplier) => Some(*multiplier),
                                SnapshotSendOverride::Remove => None,
                            };
                            (target_bus.clone(), wire_val)
                        })
                        .collect();
                    (
                        bus_id.clone(),
                        SnapshotBusDto {
                            gain: bus_cfg.gain.unwrap_or(1.0),
                            filter,
                            sends,
                            rtpc: bus_cfg.rtpc.clone(),
                        },
                    )
                })
                .collect();
            (snapshot_id.clone(), SnapshotDto { buses: snap_buses })
        })
        .collect()
}

fn normalize_sound_map(project: &StudioProject) -> BTreeMap<String, SoundMapEntryDto> {
    project
        .sounds
        .iter()
        .map(|(sound_id, sound)| {
            let variation = sound.variation.as_ref().map(|v| VariationDto {
                pitch_var: v.pitch_var,
                volume_var: v.volume_var,
                random_offset: v.random_offset,
            });
            let ducking = sound.ducking.as_ref().map(|d| SoundDuckingDto {
                target: d.target.clone(),
                intensity: d.intensity,
            });
            let entry = match sound.kind {
                SoundKind::Leaf => normalize_leaf_sound(sound, variation, ducking),
                SoundKind::Container => normalize_container_sound(sound, variation, ducking),
                SoundKind::Layered => normalize_layered_sound(sound, ducking),
                SoundKind::Switch => normalize_switch_sound(sound, variation, ducking),
                SoundKind::Scatterer => normalize_scatterer_sound(sound, variation, ducking),
                SoundKind::SmartLoop => normalize_smart_loop_sound(sound),
            };
            (sound_id.clone(), entry)
        })
        .collect()
}

fn normalize_leaf_sound(
    sound: &SoundConfig,
    variation: Option<VariationDto>,
    ducking: Option<SoundDuckingDto>,
) -> SoundMapEntryDto {
    let voice = sound.voice.as_ref().map(|v| VoiceDto {
        priority: v.priority,
        virtualization: v.virtualization,
    });
    let spatial = sound.spatial.as_ref().map(|s| match s {
        SpatialSetting::Bool(flag) => SpatialSettingDto::Bool(*flag),
        SpatialSetting::Config(cfg) => SpatialSettingDto::Config(SpatialConfigDto {
            distance_model: cfg.distance_model,
            panning_model: cfg.panning_model,
            ref_distance: cfg.ref_distance,
            max_distance: cfg.max_distance,
            rolloff_factor: cfg.rolloff_factor,
        }),
    });
    let has_panner = sound.has_panner.filter(|enabled| *enabled);
    SoundMapEntryDto::Leaf(LeafSoundDto {
        bus_id: sound.bus_id.clone(),
        is_loop: sound.is_loop,
        variation,
        voice,
        ducking,
        tail: sound.tail.clone(),
        spatial,
        has_panner,
        rtpc: sound.rtpc.clone(),
    })
}

fn normalize_container_sound(
    sound: &SoundConfig,
    variation: Option<VariationDto>,
    ducking: Option<SoundDuckingDto>,
) -> SoundMapEntryDto {
    let cfg = sound
        .container
        .as_ref()
        .expect("validated container sound has container config");
    SoundMapEntryDto::Container(ContainerSoundDto {
        is_container: true,
        bus_id: sound.effective_bus_id().map(ToString::to_string),
        mode: cfg.mode,
        sources: cfg.sources.clone(),
        volume_range: cfg.volume_range,
        pitch_range: cfg.pitch_range,
        variation,
        ducking,
        tail: sound.tail.clone(),
        rtpc: sound.rtpc.clone(),
    })
}

fn normalize_layered_sound(
    sound: &SoundConfig,
    ducking: Option<SoundDuckingDto>,
) -> SoundMapEntryDto {
    let cfg = sound
        .layered
        .as_ref()
        .expect("validated layered sound has layered config");
    SoundMapEntryDto::Layered(LayeredSoundDto {
        is_layered: true,
        bus_id: sound.bus_id.clone(),
        layers: cfg
            .layers
            .iter()
            .map(|layer| LayerDto {
                src: layer.src.clone(),
                delay: layer.delay,
                volume: layer.volume,
                rate: layer.rate,
            })
            .collect(),
        ducking,
    })
}

fn normalize_switch_sound(
    sound: &SoundConfig,
    variation: Option<VariationDto>,
    ducking: Option<SoundDuckingDto>,
) -> SoundMapEntryDto {
    let cfg = sound
        .switch
        .as_ref()
        .expect("validated switch sound has switch config");
    SoundMapEntryDto::Switch(SwitchSoundDto {
        is_switch: true,
        bus_id: sound.effective_bus_id().map(ToString::to_string),
        switch_group: cfg.switch_group.clone(),
        switches: cfg.switches.clone(),
        default_switch: cfg.default_switch.clone(),
        hysteresis: cfg.hysteresis,
        variation,
        ducking,
        tail: sound.tail.clone(),
        rtpc: sound.rtpc.clone(),
    })
}

fn normalize_scatterer_sound(
    sound: &SoundConfig,
    variation: Option<VariationDto>,
    ducking: Option<SoundDuckingDto>,
) -> SoundMapEntryDto {
    let cfg = sound
        .scatterer
        .as_ref()
        .expect("validated scatterer sound has scatterer config");
    SoundMapEntryDto::Scatterer(ScattererSoundDto {
        is_scatterer: true,
        sources: cfg.sources.clone(),
        spawn_rate: cfg.spawn_rate,
        scatter_distance: cfg.scatter_distance,
        max_polyphony: cfg.max_polyphony,
        sync: cfg.sync.as_ref().map(|sync| ScattererSyncDto {
            quantize: sync.quantize,
            reference_track_id: sync.reference_track_id.clone(),
        }),
        variation,
        ducking,
        tail: sound.tail.clone(),
        rtpc: sound.rtpc.clone(),
    })
}

fn normalize_smart_loop_sound(sound: &SoundConfig) -> SoundMapEntryDto {
    let cfg = sound
        .smart_loop
        .as_ref()
        .expect("validated smart_loop sound has smart_loop config");
    SoundMapEntryDto::SmartLoop(SmartLoopSoundDto {
        bus_id: sound.bus_id.clone(),
        smart_loop: SmartLoopConfigDto {
            regions: cfg.regions.clone(),
            bpm: cfg.bpm,
            beats_per_bar: cfg.beats_per_bar,
            crossfade: cfg.crossfade,
            magnets: cfg
                .magnets
                .iter()
                .map(|magnet| SmartLoopMagnetDto {
                    region: magnet.region.clone(),
                    target_region: magnet.target_region.clone(),
                    condition: EventActionConditionDto {
                        param: magnet.condition.param.clone(),
                        operator: magnet.condition.operator,
                        value: magnet.condition.value,
                        hysteresis: magnet.condition.hysteresis,
                    },
                    quantize: magnet.quantize,
                    transition_region_name: magnet.transition_region_name.clone(),
                    crossfade_duration: magnet.crossfade_duration,
                    tail_duration: magnet.tail_duration,
                    offset_mode: magnet.offset_mode,
                })
                .collect(),
        },
    })
}

fn normalize_events(project: &StudioProject) -> BTreeMap<String, EventDto> {
    project
        .events
        .iter()
        .map(|(event_id, event)| {
            let actions = event.actions.iter().map(normalize_event_action).collect();
            (event_id.clone(), EventDto { actions })
        })
        .collect()
}

fn normalize_event_action(action: &EventAction) -> EventActionDto {
    let kind = match &action.kind {
        EventActionKind::Play { target } => EventActionKindDto::Play {
            target: target.clone(),
        },
        EventActionKind::Stop { target, options } => EventActionKindDto::Stop {
            target: target.clone(),
            options: options.as_ref().map(|opts| StopOptionsDto {
                allow_tail: opts.allow_tail,
                fade_out: opts.fade_out,
            }),
        },
        EventActionKind::Pause { target } => EventActionKindDto::Pause {
            target: target.clone(),
        },
        EventActionKind::Resume { target } => EventActionKindDto::Resume {
            target: target.clone(),
        },
        EventActionKind::SetMixerState { snapshot_name } => EventActionKindDto::SetMixerState {
            snapshot_name: snapshot_name.clone(),
        },
        EventActionKind::AddMixerModifier {
            snapshot_name,
            modifier_id,
            priority,
        } => EventActionKindDto::AddMixerModifier {
            snapshot_name: snapshot_name.clone(),
            modifier_id: modifier_id.clone(),
            priority: *priority,
        },
        EventActionKind::RemoveMixerModifier { modifier_id } => {
            EventActionKindDto::RemoveMixerModifier {
                modifier_id: modifier_id.clone(),
            }
        }
        EventActionKind::TriggerEvent { target } => EventActionKindDto::TriggerEvent {
            target: target.clone(),
        },
        EventActionKind::LoadBank { target } => EventActionKindDto::LoadBank {
            target: target.clone(),
        },
        EventActionKind::UnloadBank { target } => EventActionKindDto::UnloadBank {
            target: target.clone(),
        },
        EventActionKind::CancelPending {
            target_tags,
            stop_active_voices,
        } => EventActionKindDto::CancelPending {
            target_tags: target_tags.clone(),
            stop_active_voices: *stop_active_voices,
        },
        EventActionKind::SetRtpc { param, value } => EventActionKindDto::SetRtpc {
            param: param.clone(),
            value: *value,
        },
        EventActionKind::StartLoop {
            target,
            start_region,
        } => EventActionKindDto::StartLoop {
            target: target.clone(),
            start_region: start_region.clone(),
        },
        EventActionKind::StopLoop { target } => EventActionKindDto::StopLoop {
            target: target.clone(),
        },
        EventActionKind::MusicTransition {
            target,
            target_region,
            transition_region_name,
            options,
        } => EventActionKindDto::MusicTransition {
            target: target.clone(),
            target_region: target_region.clone(),
            transition_region_name: transition_region_name.clone(),
            options: options.as_ref().map(|opts| MusicTransitionOptionsDto {
                quantize: opts.quantize,
                quantize_interval: opts.quantize_interval,
                crossfade_duration: opts.crossfade_duration,
                tail_duration: opts.tail_duration,
                interruptable: opts.interruptable,
                offset_mode: opts.offset_mode,
                blend_mode: opts.blend_mode,
            }),
        },
        EventActionKind::PlayStinger {
            target,
            quantize,
            reference_track_id,
        } => EventActionKindDto::PlayStinger {
            target: target.clone(),
            quantize: *quantize,
            reference_track_id: reference_track_id.clone(),
        },
    };
    let condition = action
        .condition
        .as_ref()
        .map(|cond| EventActionConditionDto {
            param: cond.param.clone(),
            operator: cond.operator,
            value: cond.value,
            hysteresis: cond.hysteresis,
        });
    EventActionDto {
        kind,
        delay: action.delay,
        probability: action.probability,
        condition,
        tags: action.tags.clone(),
    }
}

fn normalize_banks(project: &StudioProject) -> BTreeMap<String, BankDto> {
    project
        .banks
        .iter()
        .map(|(bank_id, bank)| {
            let emitted_id = if project.export_settings.emit_bank_id {
                Some(bank_id.clone())
            } else {
                None
            };
            (
                bank_id.clone(),
                BankDto {
                    id: emitted_id,
                    sounds: bank.sounds.clone(),
                },
            )
        })
        .collect()
}

fn normalize_rtpc_manifest(project: &StudioProject) -> BTreeMap<String, RtpcParamDto> {
    project
        .rtpc_manifest
        .iter()
        .map(|(param_id, cfg)| {
            (
                param_id.clone(),
                RtpcParamDto {
                    attack: cfg.attack,
                    release: cfg.release,
                    default_value: cfg.default_value,
                },
            )
        })
        .collect()
}

fn normalize_music_fsm(project: &StudioProject) -> Option<MusicFsmDto> {
    project.music_fsm.as_ref().map(|fsm| MusicFsmDto {
        initial_state: fsm.initial_state.clone(),
        global_edges: fsm.global_edges.iter().map(music_edge_to_dto).collect(),
        states: fsm
            .states
            .iter()
            .map(|(state_id, node)| {
                (
                    state_id.clone(),
                    MusicStateNodeDto {
                        id: node.id.clone(),
                        sound_id: node.sound_id.clone(),
                        sequencer_region: node.sequencer_region.clone(),
                        active_snapshot: node.active_snapshot.clone(),
                        edges: node.edges.iter().map(music_edge_to_dto).collect(),
                    },
                )
            })
            .collect(),
    })
}

fn music_edge_to_dto(edge: &MusicTransitionEdge) -> MusicTransitionEdgeDto {
    MusicTransitionEdgeDto {
        target_state: edge.target_state.clone(),
        conditions: edge
            .conditions
            .iter()
            .map(|cond| EventActionConditionDto {
                param: cond.param.clone(),
                operator: cond.operator,
                value: cond.value,
                hysteresis: cond.hysteresis,
            })
            .collect(),
        sync_rule: edge.sync_rule,
        interruptable: edge.interruptable,
        crossfade_duration: edge.crossfade_duration,
        transition_region_name: edge.transition_region_name.clone(),
        stinger_id: edge.stinger_id.clone(),
    }
}
