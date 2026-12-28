//! Leaf, composite, and SmartLoop sound authoring operations for `StudioCore`.

use std::collections::{BTreeMap, BTreeSet};

use crate::operations::{
    ContainerSoundUpsertInput, LayeredSoundUpsertInput, LeafSoundUpsertInput, OperationError,
    ScattererSoundUpsertInput, SmartLoopSoundInput, SwitchSoundUpsertInput, WavAssetUpsertInput,
};
use crate::scenegrid::model::{
    CliAliasMetadata, ContainerConfig, ContainerSourceItem, DuckingTarget, EventActionCondition,
    LayerConfig, LayeredConfig, ManifestPriority, ScattererConfig, ScattererSyncConfig,
    SmartLoopConfig, SmartLoopMagnetConfig, SoundConfig, SoundDuckingConfig, StudioProject,
    SwitchConfig, VariationConfig, VoiceConfig, VoiceVirtualization,
};
use crate::scenegrid::validation::EntityType;

use super::StudioCore;
use super::helpers::{ensure_non_empty_id, normalize_optional_trimmed};
use super::project_ops::build_wav_asset_spec;

impl StudioCore {
    /// Adds a new sound to the active project (rejects duplicate `SoundId`).
    pub fn add_sound(
        &mut self,
        id: impl Into<String>,
        sound: SoundConfig,
    ) -> Result<(), OperationError> {
        let id = id.into();
        ensure_non_empty_id(EntityType::Sound, &id)?;
        let label = format!("Add sound '{id}'");
        self.mutate_project(label, |project| {
            if project.sounds.contains_key(&id) {
                return Err(OperationError::EntityAlreadyExists {
                    entity_type: EntityType::Sound,
                    id,
                });
            }
            project.sounds.insert(id, sound);
            Ok(())
        })
    }

    /// Updates an existing sound in the active project.
    pub fn update_sound(&mut self, id: &str, sound: SoundConfig) -> Result<(), OperationError> {
        self.mutate_project(format!("Update sound '{id}'"), |project| {
            let slot =
                project
                    .sounds
                    .get_mut(id)
                    .ok_or_else(|| OperationError::EntityNotFound {
                        entity_type: EntityType::Sound,
                        id: id.to_string(),
                    })?;
            *slot = sound;
            Ok(())
        })
    }

    /// Removes an existing sound from the active project.
    pub fn remove_sound(&mut self, id: &str) -> Result<SoundConfig, OperationError> {
        self.mutate_project(format!("Remove sound '{id}'"), |project| {
            project
                .sounds
                .remove(id)
                .ok_or_else(|| OperationError::EntityNotFound {
                    entity_type: EntityType::Sound,
                    id: id.to_string(),
                })
        })
    }

    /// Creates or updates a Milestone 1 leaf sound, optional WAV source, and single-bank membership.
    pub fn upsert_leaf_sound_from_input(
        &mut self,
        input: LeafSoundUpsertInput,
    ) -> Result<(), OperationError> {
        let id = input.id.trim().to_string();
        ensure_non_empty_id(EntityType::Sound, &id)?;
        let _ = self.project_ref()?;
        let bus_id = input.bus_id.trim().to_string();
        let stem = input
            .asset_stem
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToString::to_string)
            .unwrap_or_else(|| id.clone());

        let wav_asset = build_optional_wav_asset(
            self.project_dir.as_deref(),
            &stem,
            input.source_path.as_deref(),
        )?;
        let variation = build_variation(input.pitch_var, input.volume_var, input.random_offset);
        let voice = build_voice_config(input.voice_priority, input.voice_virtualization.as_deref());

        let mut sound = SoundConfig::leaf(bus_id, stem.clone());
        sound.explicit_stem_mapping = stem != id;
        sound.manifest_priority = if input.manifest_priority_high {
            ManifestPriority::High
        } else {
            ManifestPriority::Low
        };
        sound.is_loop = if input.is_loop { Some(true) } else { None };
        sound.variation = variation;
        sound.voice = voice;
        sound.cli_alias = if input.chunk_is_looping {
            Some(CliAliasMetadata {
                chunk_is_looping: Some(true),
                force_structured: false,
            })
        } else {
            None
        };
        sound.ducking = normalize_ducking(input.ducking);
        sound.tail = normalize_optional_trimmed(input.tail);
        sound.spatial = input.spatial;
        sound.has_panner = input.has_panner;

        let bank_id = normalize_optional_trimmed(input.bank_id);

        let label = format!("Upsert sound '{id}'");
        self.mutate_project(label, |project| {
            if let Some(existing) = project.sounds.get(&id) {
                sound.rtpc = existing.rtpc.clone();
            }
            if let Some((asset_stem, spec)) = wav_asset {
                project.assets.insert(asset_stem, spec);
            }
            project.sounds.insert(id.clone(), sound);

            if let Some(bank_id) = bank_id {
                assign_sound_exclusively_to_bank(project, &bank_id, &id);
            }
            Ok(())
        })
    }

    /// Creates or updates a `Container` composite sound (`isContainer: true`, bank-exempt).
    pub fn upsert_container_sound_from_input(
        &mut self,
        input: ContainerSoundUpsertInput,
    ) -> Result<(), OperationError> {
        let id = input.id.trim().to_string();
        ensure_non_empty_id(EntityType::Sound, &id)?;
        let _ = self.project_ref()?;

        let bus_id = normalize_optional_trimmed(input.bus_id);
        let sources = normalize_source_items(input.sources);

        let mut sound = SoundConfig::container(
            bus_id,
            ContainerConfig {
                mode: input.mode,
                sources,
                volume_range: input.volume_range,
                pitch_range: input.pitch_range,
            },
        );
        sound.variation = build_variation(input.pitch_var, input.volume_var, input.random_offset);
        sound.ducking = normalize_ducking(input.ducking);
        sound.tail = normalize_optional_trimmed(input.tail);

        let label = format!("Upsert container sound '{id}'");
        self.mutate_project(label, |project| {
            if let Some(existing) = project.sounds.get(&id) {
                sound.rtpc = existing.rtpc.clone();
            }
            project.sounds.insert(id, sound);
            Ok(())
        })
    }

    /// Creates or updates a `Layered` composite sound (`isLayered: true`) and optional single-bank membership.
    pub fn upsert_layered_sound_from_input(
        &mut self,
        input: LayeredSoundUpsertInput,
    ) -> Result<(), OperationError> {
        let id = input.id.trim().to_string();
        ensure_non_empty_id(EntityType::Sound, &id)?;
        let _ = self.project_ref()?;

        let bus_id = input.bus_id.trim().to_string();
        let layers = input
            .layers
            .into_iter()
            .map(|layer| LayerConfig {
                src: layer.src.trim().to_string(),
                delay: layer.delay,
                volume: layer.volume,
                rate: layer.rate,
            })
            .collect();

        let mut sound = SoundConfig::layered(bus_id, LayeredConfig { layers });
        sound.ducking = normalize_ducking(input.ducking);

        let bank_id = normalize_optional_trimmed(input.bank_id);

        let label = format!("Upsert layered sound '{id}'");
        self.mutate_project(label, |project| {
            project.sounds.insert(id.clone(), sound);
            if let Some(bank_id) = bank_id {
                assign_sound_exclusively_to_bank(project, &bank_id, &id);
            }
            Ok(())
        })
    }

    /// Creates or updates a `Switch` composite sound (`isSwitch: true`, bank-exempt).
    pub fn upsert_switch_sound_from_input(
        &mut self,
        input: SwitchSoundUpsertInput,
    ) -> Result<(), OperationError> {
        let id = input.id.trim().to_string();
        ensure_non_empty_id(EntityType::Sound, &id)?;
        let _ = self.project_ref()?;

        let bus_id = normalize_optional_trimmed(input.bus_id);
        let switch_group = input.switch_group.trim().to_string();
        let switches = input
            .switches
            .into_iter()
            .map(|(k, v)| (k.trim().to_string(), v.trim().to_string()))
            .collect();
        let default_switch = normalize_optional_trimmed(input.default_switch);

        let mut sound = SoundConfig::switch(
            bus_id,
            SwitchConfig {
                switch_group,
                switches,
                default_switch,
                hysteresis: input.hysteresis,
            },
        );
        sound.variation = build_variation(input.pitch_var, input.volume_var, input.random_offset);
        sound.ducking = normalize_ducking(input.ducking);
        sound.tail = normalize_optional_trimmed(input.tail);

        let label = format!("Upsert switch sound '{id}'");
        self.mutate_project(label, |project| {
            if let Some(existing) = project.sounds.get(&id) {
                sound.rtpc = existing.rtpc.clone();
            }
            project.sounds.insert(id, sound);
            Ok(())
        })
    }

    /// Creates or updates a `Scatterer` composite sound (`isScatterer: true`, forbids `bus_id`, bank-exempt).
    pub fn upsert_scatterer_sound_from_input(
        &mut self,
        input: ScattererSoundUpsertInput,
    ) -> Result<(), OperationError> {
        let id = input.id.trim().to_string();
        ensure_non_empty_id(EntityType::Sound, &id)?;
        let _ = self.project_ref()?;

        let sources = normalize_source_items(input.sources);
        let sync = input.sync.map(|s| ScattererSyncConfig {
            quantize: s.quantize,
            reference_track_id: s.reference_track_id.trim().to_string(),
        });
        let mut sound = SoundConfig::scatterer(ScattererConfig {
            sources,
            spawn_rate: input.spawn_rate,
            scatter_distance: input.scatter_distance,
            max_polyphony: input.max_polyphony,
            sync,
        });
        sound.variation = build_variation(input.pitch_var, input.volume_var, input.random_offset);
        sound.ducking = normalize_ducking(input.ducking);
        sound.tail = normalize_optional_trimmed(input.tail);

        let label = format!("Upsert scatterer sound '{id}'");
        self.mutate_project(label, |project| {
            if let Some(existing) = project.sounds.get(&id) {
                sound.rtpc = existing.rtpc.clone();
            }
            project.sounds.insert(id, sound);
            Ok(())
        })
    }

    /// Creates or updates a `SmartLoop` sound (direct 1:1 WAV ownership, required `bus_id`, single-bank membership).
    pub fn upsert_smart_loop_sound_from_input(
        &mut self,
        input: SmartLoopSoundInput,
    ) -> Result<(), OperationError> {
        let id = input.id.trim().to_string();
        ensure_non_empty_id(EntityType::Sound, &id)?;
        let _ = self.project_ref()?;
        let bus_id = input.bus_id.trim().to_string();
        let stem = input
            .asset_stem
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToString::to_string)
            .unwrap_or_else(|| id.clone());

        let wav_asset = build_optional_wav_asset(
            self.project_dir.as_deref(),
            &stem,
            input.source_path.as_deref(),
        )?;

        let mut regions = BTreeMap::new();
        let mut transition_regions = BTreeSet::new();
        for (region_id, region_input) in input.regions {
            let trimmed_id = region_id.trim().to_string();
            if region_input.is_transition {
                transition_regions.insert(trimmed_id.clone());
            }
            regions.insert(trimmed_id, region_input.into());
        }

        let magnets = input
            .magnets
            .into_iter()
            .map(|magnet| SmartLoopMagnetConfig {
                region: magnet.region.trim().to_string(),
                target_region: magnet.target_region.trim().to_string(),
                condition: EventActionCondition::new(
                    magnet.condition.param.trim(),
                    magnet.condition.operator,
                    magnet.condition.value,
                    magnet.condition.hysteresis,
                ),
                quantize: magnet.quantize,
                transition_region_name: normalize_optional_trimmed(magnet.transition_region_name),
                crossfade_duration: magnet.crossfade_duration,
                tail_duration: magnet.tail_duration,
                offset_mode: magnet.offset_mode,
            })
            .collect();

        let mut sound = SoundConfig::smart_loop(
            bus_id,
            stem.clone(),
            SmartLoopConfig {
                regions,
                transition_regions,
                bpm: input.bpm,
                beats_per_bar: input.beats_per_bar,
                crossfade: input.crossfade,
                magnets,
            },
        );
        sound.explicit_stem_mapping = stem != id;
        sound.manifest_priority = if input.manifest_priority_high {
            ManifestPriority::High
        } else {
            ManifestPriority::Low
        };
        sound.cli_alias = if input.chunk_is_looping {
            Some(CliAliasMetadata {
                chunk_is_looping: Some(true),
                force_structured: false,
            })
        } else {
            None
        };

        let bank_id = normalize_optional_trimmed(input.bank_id);
        let label = format!("Upsert smart_loop sound '{id}'");
        self.mutate_project(label, |project| {
            if let Some((asset_stem, spec)) = wav_asset {
                project.assets.insert(asset_stem, spec);
            }
            project.sounds.insert(id.clone(), sound);

            if let Some(bank_id) = bank_id {
                assign_sound_exclusively_to_bank(project, &bank_id, &id);
            }
            Ok(())
        })
    }
}

fn build_optional_wav_asset(
    project_dir: Option<&std::path::Path>,
    stem: &str,
    raw_source: Option<&str>,
) -> Result<Option<(String, crate::scenegrid::model::WavAssetSpec)>, OperationError> {
    let Some(source_path) = raw_source.map(str::trim).filter(|s| !s.is_empty()) else {
        return Ok(None);
    };
    build_wav_asset_spec(
        project_dir,
        WavAssetUpsertInput {
            stem: stem.to_string(),
            source_path: source_path.to_string(),
        },
    )
    .map(Some)
}

fn build_voice_config(
    voice_priority: Option<f64>,
    voice_virtualization: Option<&str>,
) -> Option<VoiceConfig> {
    let virtualization = voice_virtualization
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .and_then(|s| match s {
            "kill" => Some(VoiceVirtualization::Kill),
            "virtualize" => Some(VoiceVirtualization::Virtualize),
            _ => None,
        });
    if voice_priority.is_some() || virtualization.is_some() {
        Some(VoiceConfig {
            priority: voice_priority,
            virtualization,
        })
    } else {
        None
    }
}

fn normalize_ducking(ducking: Option<SoundDuckingConfig>) -> Option<SoundDuckingConfig> {
    ducking.map(|duck| SoundDuckingConfig {
        target: duck.target.map(|t| match t {
            DuckingTarget::Single(s) => DuckingTarget::Single(s.trim().to_string()),
            DuckingTarget::Multiple(list) => {
                DuckingTarget::Multiple(list.into_iter().map(|s| s.trim().to_string()).collect())
            }
        }),
        intensity: duck.intensity,
    })
}

fn normalize_source_items(sources: Vec<ContainerSourceItem>) -> Vec<ContainerSourceItem> {
    sources
        .into_iter()
        .map(|item| match item {
            ContainerSourceItem::SoundId(s) => ContainerSourceItem::SoundId(s.trim().to_string()),
            ContainerSourceItem::Weighted { id: s, weight } => ContainerSourceItem::Weighted {
                id: s.trim().to_string(),
                weight,
            },
        })
        .collect()
}

fn build_variation(
    pitch_var: Option<f64>,
    volume_var: Option<f64>,
    random_offset: Option<f64>,
) -> Option<VariationConfig> {
    if pitch_var.is_some() || volume_var.is_some() || random_offset.is_some() {
        Some(VariationConfig {
            pitch_var,
            volume_var,
            random_offset,
        })
    } else {
        None
    }
}

fn assign_sound_exclusively_to_bank(project: &mut StudioProject, bank_id: &str, sound_id: &str) {
    for (existing_bank_id, bank) in &mut project.banks {
        if existing_bank_id != bank_id {
            bank.sounds.retain(|s| s != sound_id);
        }
    }
    let target_bank = project.banks.entry(bank_id.to_string()).or_default();
    if !target_bank.sounds.iter().any(|s| s == sound_id) {
        target_bank.sounds.push(sound_id.to_string());
    }
}
