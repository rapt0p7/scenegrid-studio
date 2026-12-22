//! Pure Rust application core for SceneGrid Studio.
//!
//! This crate is intentionally independent of Slint and MCP transport details so every
//! domain operation can be invoked identically by the desktop UI, a future MCP adapter,
//! and headless unit tests.

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::fs;
use std::path::{Path, PathBuf};

pub mod operations;
pub mod scenegrid;

use operations::{
    ApplicationStatus, AssetPreviewView, BankUpsertInput, BankView, BusUpsertInput, BusView,
    ContainerSoundUpsertInput, DiagnosticView, EventActionInput, EventActionView, EventView,
    ExportConfigUpdate, ExportOutcomeView, ExportPlanPreview, HistoryActionOutcome,
    HistoryStateView, LayeredSoundUpsertInput, LeafSoundUpsertInput, MusicFsmInput, MusicFsmView,
    OperationError, ProjectMetadataUpdate, ProjectSnapshotView, ProjectSummaryView,
    RenameEntityOutcome, RtpcParamUpsertInput, RtpcParamView, ScattererSoundUpsertInput,
    SequencerConfigView, SmartLoopRegionView, SmartLoopSoundInput, SmartLoopView,
    SnapshotBusGainInput, SnapshotBusOverrideInput, SnapshotBusOverrideView, SnapshotView,
    SoundView, SwitchSoundUpsertInput, WavAssetUpsertInput, diagnostics_to_views,
};
use scenegrid::export::{
    self, ExportBundle, ValidatedWavAsset, WavAssetPlan, WavPackageExportPlan,
    WavPackageExportResult,
};
pub use scenegrid::model::evaluate_rtpc_curve;
use scenegrid::model::{
    BankConfig, BusConfig, CliAliasMetadata, ContainerConfig, ContainerSourceItem, DuckingTarget,
    EventAction, EventActionCondition, EventActionKind, EventConfig, ExportPackagingMode,
    ExportSettings, LayerConfig, LayeredConfig, ManifestPriority, MusicFsmConfig, MusicStateNode,
    MusicTransitionEdge, MusicTransitionOptions, RtpcBinding, RtpcBindings, RtpcParamConfig,
    RtpcTargetProperty, ScattererConfig, ScattererSyncConfig, SequencerConfig, SmartLoopConfig,
    SmartLoopMagnetConfig, SnapshotBusConfig, SnapshotConfig, SnapshotSendOverride, SoundConfig,
    SoundDuckingConfig, SoundKind, StopOptions, StudioProject, SwitchConfig, VariationConfig,
    VoiceConfig, VoiceVirtualization, WavAssetSpec,
};
use scenegrid::pcm;
use scenegrid::validation::{self, DiagnosticCode, EntityType, ValidationReport};
use scenegrid::wav;

/// Default bounded undo history depth retained per open project session.
pub const DEFAULT_MAX_HISTORY_DEPTH: usize = 100;

#[derive(Debug, Clone)]
struct HistoryEntry {
    project: StudioProject,
    revision: u64,
    label: String,
}

/// Stateful application core shared across UI and MCP adapters.
#[derive(Debug)]
pub struct StudioCore {
    refresh_count: u64,
    active_project: Option<StudioProject>,
    project_file_path: Option<PathBuf>,
    project_dir: Option<PathBuf>,
    undo_stack: VecDeque<HistoryEntry>,
    redo_stack: VecDeque<HistoryEntry>,
    max_history_depth: usize,
    current_revision: u64,
    next_revision_id: u64,
    saved_revision: Option<u64>,
}

impl Default for StudioCore {
    fn default() -> Self {
        Self::with_max_history_depth(DEFAULT_MAX_HISTORY_DEPTH)
    }
}

impl StudioCore {
    /// Creates a new `StudioCore` instance with no active project loaded.
    pub fn new() -> Self {
        Self::default()
    }

    /// Creates a new `StudioCore` instance with a custom bounded undo history depth.
    pub fn with_max_history_depth(max_history_depth: usize) -> Self {
        Self {
            refresh_count: 0,
            active_project: None,
            project_file_path: None,
            project_dir: None,
            undo_stack: VecDeque::new(),
            redo_stack: VecDeque::new(),
            max_history_depth,
            current_revision: 0,
            next_revision_id: 0,
            saved_revision: None,
        }
    }

    /// Returns the configured maximum number of undo snapshots retained for the active project.
    pub const fn max_history_depth(&self) -> usize {
        self.max_history_depth
    }

    /// Returns a read-only summary of the current undo/redo stacks and saved-state dirty flag.
    pub fn history_state(&self) -> HistoryStateView {
        HistoryStateView {
            can_undo: !self.undo_stack.is_empty(),
            can_redo: !self.redo_stack.is_empty(),
            undo_label: self.undo_stack.back().map(|entry| entry.label.clone()),
            redo_label: self.redo_stack.back().map(|entry| entry.label.clone()),
            undo_depth: self.undo_stack.len(),
            redo_depth: self.redo_stack.len(),
            max_depth: self.max_history_depth,
            current_revision: self.current_revision,
            is_dirty_from_saved: self.active_project.is_some()
                && self.saved_revision != Some(self.current_revision),
        }
    }

    /// Restores the most recent pre-mutation project snapshot from the undo stack.
    ///
    /// Returns [`OperationError::NoActiveProject`] when no project is open, or
    /// [`OperationError::NothingToUndo`] when the undo stack is empty.
    pub fn undo(&mut self) -> Result<HistoryActionOutcome, OperationError> {
        if self.active_project.is_none() {
            return Err(OperationError::NoActiveProject);
        }
        let Some(previous) = self.undo_stack.pop_back() else {
            return Err(OperationError::NothingToUndo);
        };
        let action_label = previous.label;
        let current_project = self
            .active_project
            .replace(previous.project)
            .expect("active project was verified above");
        self.redo_stack.push_back(HistoryEntry {
            project: current_project,
            revision: self.current_revision,
            label: action_label.clone(),
        });
        self.current_revision = previous.revision;
        Ok(HistoryActionOutcome {
            action_label,
            history: self.history_state(),
        })
    }

    /// Reapplies the most recently undone project snapshot from the redo stack.
    ///
    /// Returns [`OperationError::NoActiveProject`] when no project is open, or
    /// [`OperationError::NothingToRedo`] when the redo stack is empty.
    pub fn redo(&mut self) -> Result<HistoryActionOutcome, OperationError> {
        if self.active_project.is_none() {
            return Err(OperationError::NoActiveProject);
        }
        let Some(next) = self.redo_stack.pop_back() else {
            return Err(OperationError::NothingToRedo);
        };
        let action_label = next.label;
        let current_project = self
            .active_project
            .replace(next.project)
            .expect("active project was verified above");
        self.push_undo_entry_raw(HistoryEntry {
            project: current_project,
            revision: self.current_revision,
            label: action_label.clone(),
        });
        self.current_revision = next.revision;
        Ok(HistoryActionOutcome {
            action_label,
            history: self.history_state(),
        })
    }

    /// Returns the current application status snapshot.
    pub fn application_status(&self) -> ApplicationStatus {
        ApplicationStatus {
            name: "SceneGrid Studio",
            version: env!("CARGO_PKG_VERSION"),
            tagline: "Authoring and export workstation for SceneGrid Console (Milestone 1 MVP)",
            phase_summary: "Milestone 1 MVP active: project persistence, 41-code preflight validation, PCM WAV package export (3 modes), and Slint desktop shell (with snapshot bus-override removal and multi-action event protection); full multi-action authoring and deferred Console domains remain open.",
            refresh_count: self.refresh_count,
            scenegrid: scenegrid::boundary_info(),
            mcp_summary: "UI actions and future MCP tools route through this shared studio-core boundary. No MCP server or transport is active in this phase.",
        }
    }

    /// Refreshes and returns the application status snapshot, incrementing the check counter.
    pub fn refresh_status(&mut self) -> ApplicationStatus {
        self.refresh_count += 1;
        self.application_status()
    }

    /// Creates a new empty Milestone 1 Studio project and sets it active.
    pub fn create_project(&mut self, project_name: impl Into<String>) -> &StudioProject {
        self.active_project = Some(StudioProject::new(project_name));
        self.project_file_path = None;
        self.project_dir = None;
        self.reset_history_clean();
        self.active_project
            .as_ref()
            .expect("active project was just inserted")
    }

    /// Opens a Studio project from a JSON string and sets it active.
    pub fn open_project_from_str(&mut self, json: &str) -> Result<&StudioProject, OperationError> {
        let project: StudioProject = serde_json::from_str(json)
            .map_err(|err| OperationError::Serialization(err.to_string()))?;
        self.active_project = Some(project);
        self.project_file_path = None;
        self.project_dir = None;
        self.reset_history_clean();
        Ok(self
            .active_project
            .as_ref()
            .expect("active project was just inserted"))
    }

    /// Reads and opens a Studio project JSON file from disk.
    pub fn open_project_file(
        &mut self,
        path: impl AsRef<Path>,
    ) -> Result<&StudioProject, OperationError> {
        let normalized = normalize_user_file_path(path.as_ref())?;
        let display_path = resolve_for_display(&normalized);
        if normalized.is_dir() {
            return Err(OperationError::Io(format!(
                "'{}' is a directory; choose a .studio.json file",
                display_path.display()
            )));
        }
        let content = fs::read_to_string(&normalized).map_err(|err| {
            OperationError::Io(format!(
                "failed to read '{}': {err}",
                display_path.display()
            ))
        })?;
        self.open_project_from_str(&content)?;
        self.record_project_paths(&normalized);
        Ok(self
            .active_project
            .as_ref()
            .expect("active project was just inserted"))
    }

    /// Serializes the active Studio project (including Studio-only metadata) to pretty JSON.
    pub fn save_project_to_string(&self) -> Result<String, OperationError> {
        let project = self.project_ref()?;
        let mut json = serde_json::to_string_pretty(project)
            .map_err(|err| OperationError::Serialization(err.to_string()))?;
        json.push('\n');
        Ok(json)
    }

    /// Writes the active Studio project JSON file (including Studio-only metadata) to disk.
    pub fn save_project_file(&mut self, path: impl AsRef<Path>) -> Result<(), OperationError> {
        let normalized = normalize_user_file_path(path.as_ref())?;
        let display_path = resolve_for_display(&normalized);
        if normalized.is_dir() {
            return Err(OperationError::Io(format!(
                "'{}' is a directory; include a .studio.json filename",
                display_path.display()
            )));
        }
        let json = self.save_project_to_string()?;
        if let Some(parent) = normalized.parent()
            && !parent.is_empty()
        {
            fs::create_dir_all(parent).map_err(|err| {
                OperationError::Io(format!(
                    "failed to create directory '{}' for '{}': {err}",
                    resolve_for_display(parent).display(),
                    display_path.display()
                ))
            })?;
        }
        fs::write(&normalized, json).map_err(|err| {
            OperationError::Io(format!(
                "failed to write '{}': {err}",
                display_path.display()
            ))
        })?;
        self.record_project_paths(&normalized);
        self.saved_revision = Some(self.current_revision);
        Ok(())
    }

    /// Overrides the base directory used to resolve relative WAV asset source paths.
    pub fn set_project_dir(&mut self, dir: impl Into<PathBuf>) {
        self.project_dir = Some(dir.into());
    }

    /// Returns the base directory used to resolve relative WAV asset source paths, if any.
    pub fn project_dir(&self) -> Option<&Path> {
        self.project_dir.as_deref()
    }

    /// Returns the currently loaded or saved `.studio.json` file path, if any.
    pub fn project_file_path(&self) -> Option<&Path> {
        self.project_file_path.as_deref()
    }

    /// Saves the active project to its currently associated `.studio.json` file path.
    pub fn save_active_project(&mut self) -> Result<PathBuf, OperationError> {
        let path = self.project_file_path.clone().ok_or_else(|| {
            OperationError::Io(
                "project has not been saved to a file yet; use Save As with a .studio.json path"
                    .to_string(),
            )
        })?;
        self.save_project_file(&path)?;
        Ok(path)
    }

    /// Returns a read-only view of the currently open project, if any.
    pub fn project(&self) -> Option<&StudioProject> {
        self.active_project.as_ref()
    }

    /// Closes the currently open project.
    pub fn close_project(&mut self) {
        self.active_project = None;
        self.project_file_path = None;
        self.project_dir = None;
        self.clear_history_no_project();
    }

    /// Adds a new bus to the active project.
    pub fn add_bus(&mut self, id: impl Into<String>, bus: BusConfig) -> Result<(), OperationError> {
        let id = id.into();
        ensure_non_empty_id(EntityType::Bus, &id)?;
        let label = format!("Add bus '{id}'");
        self.mutate_project(label, |project| {
            if project.buses.contains_key(&id) {
                return Err(OperationError::EntityAlreadyExists {
                    entity_type: EntityType::Bus,
                    id,
                });
            }
            project.buses.insert(id, bus);
            Ok(())
        })
    }

    /// Updates an existing bus in the active project.
    pub fn update_bus(&mut self, id: &str, bus: BusConfig) -> Result<(), OperationError> {
        self.mutate_project(format!("Update bus '{id}'"), |project| {
            let slot = project
                .buses
                .get_mut(id)
                .ok_or_else(|| OperationError::EntityNotFound {
                    entity_type: EntityType::Bus,
                    id: id.to_string(),
                })?;
            *slot = bus;
            Ok(())
        })
    }

    /// Removes an existing bus from the active project.
    pub fn remove_bus(&mut self, id: &str) -> Result<BusConfig, OperationError> {
        self.mutate_project(format!("Remove bus '{id}'"), |project| {
            project
                .buses
                .remove(id)
                .ok_or_else(|| OperationError::EntityNotFound {
                    entity_type: EntityType::Bus,
                    id: id.to_string(),
                })
        })
    }

    /// Atomically renames a bus and updates every bus send, sound, ducking, and snapshot reference.
    pub fn rename_bus(
        &mut self,
        old_id: &str,
        new_id: &str,
    ) -> Result<RenameEntityOutcome, OperationError> {
        let project = self.project_ref()?;
        let (old_id, new_id) = validate_rename_ids(EntityType::Bus, old_id, new_id)?;
        if !project.buses.contains_key(old_id) {
            return Err(OperationError::EntityNotFound {
                entity_type: EntityType::Bus,
                id: old_id.to_string(),
            });
        }
        if old_id == new_id {
            return Ok(noop_rename_outcome(EntityType::Bus, old_id));
        }
        if project.buses.contains_key(new_id) {
            return Err(OperationError::EntityAlreadyExists {
                entity_type: EntityType::Bus,
                id: new_id.to_string(),
            });
        }

        let label = format!("Rename bus '{old_id}' -> '{new_id}'");
        self.mutate_project(label, |project| {
            let bus = project
                .buses
                .remove(old_id)
                .expect("bus existence verified above");
            project.buses.insert(new_id.to_string(), bus);

            let mut updated_locations = Vec::new();

            for (bus_id, bus) in &mut project.buses {
                if let Some(send_gain) = bus.sends.remove(old_id) {
                    bus.sends.insert(new_id.to_string(), send_gain);
                    updated_locations.push(format!("buses.{bus_id}.sends.{new_id}"));
                }
                refactor_rtpc_send_target_bus(
                    &mut bus.rtpc,
                    &format!("buses.{bus_id}.rtpc"),
                    old_id,
                    new_id,
                    &mut updated_locations,
                );
            }

            for (sound_id, sound) in &mut project.sounds {
                if sound.kind != SoundKind::Scatterer && sound.bus_id == old_id {
                    sound.bus_id = new_id.to_string();
                    updated_locations.push(format!("sounds.{sound_id}.bus_id"));
                }
                if let Some(ducking) = sound.ducking.as_mut()
                    && let Some(target) = ducking.target.as_mut()
                {
                    match target {
                        DuckingTarget::Single(bus_ref) => {
                            if bus_ref == old_id {
                                *bus_ref = new_id.to_string();
                                updated_locations.push(format!("sounds.{sound_id}.ducking.target"));
                            }
                        }
                        DuckingTarget::Multiple(bus_refs) => {
                            for (idx, bus_ref) in bus_refs.iter_mut().enumerate() {
                                if bus_ref == old_id {
                                    *bus_ref = new_id.to_string();
                                    updated_locations
                                        .push(format!("sounds.{sound_id}.ducking.target[{idx}]"));
                                }
                            }
                        }
                    }
                }
                refactor_rtpc_send_target_bus(
                    &mut sound.rtpc,
                    &format!("sounds.{sound_id}.rtpc"),
                    old_id,
                    new_id,
                    &mut updated_locations,
                );
            }

            for (snapshot_id, snapshot) in &mut project.snapshots {
                if let Some(bus_override) = snapshot.buses.remove(old_id) {
                    snapshot.buses.insert(new_id.to_string(), bus_override);
                    updated_locations.push(format!("snapshots.{snapshot_id}.buses.{new_id}"));
                }
                for (bus_id, bus_override) in &mut snapshot.buses {
                    if let Some(send_override) = bus_override.sends.remove(old_id) {
                        bus_override.sends.insert(new_id.to_string(), send_override);
                        updated_locations.push(format!(
                            "snapshots.{snapshot_id}.buses.{bus_id}.sends.{new_id}"
                        ));
                    }
                    refactor_rtpc_send_target_bus(
                        &mut bus_override.rtpc,
                        &format!("snapshots.{snapshot_id}.buses.{bus_id}.rtpc"),
                        old_id,
                        new_id,
                        &mut updated_locations,
                    );
                }
            }

            Ok(RenameEntityOutcome {
                entity_type: EntityType::Bus,
                old_id: old_id.to_string(),
                new_id: new_id.to_string(),
                changed: true,
                updated_references: updated_locations.len(),
                updated_locations,
            })
        })
    }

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

    /// Atomically renames a sound and updates every tail, bank membership, and event action reference.
    pub fn rename_sound(
        &mut self,
        old_id: &str,
        new_id: &str,
    ) -> Result<RenameEntityOutcome, OperationError> {
        let project = self.project_ref()?;
        let (old_id, new_id) = validate_rename_ids(EntityType::Sound, old_id, new_id)?;
        if !project.sounds.contains_key(old_id) {
            return Err(OperationError::EntityNotFound {
                entity_type: EntityType::Sound,
                id: old_id.to_string(),
            });
        }
        if old_id == new_id {
            return Ok(noop_rename_outcome(EntityType::Sound, old_id));
        }
        if project.sounds.contains_key(new_id) {
            return Err(OperationError::EntityAlreadyExists {
                entity_type: EntityType::Sound,
                id: new_id.to_string(),
            });
        }

        let label = format!("Rename sound '{old_id}' -> '{new_id}'");
        self.mutate_project(label, |project| {
            let mut sound = project
                .sounds
                .remove(old_id)
                .expect("sound existence verified above");
            if sound.kind.owns_wav_asset() {
                sound.explicit_stem_mapping = sound.asset_stem != new_id;
            }
            project.sounds.insert(new_id.to_string(), sound);

            let mut updated_locations = Vec::new();

            for (sound_id, sound) in &mut project.sounds {
                if sound.tail.as_deref() == Some(old_id) {
                    sound.tail = Some(new_id.to_string());
                    updated_locations.push(format!("sounds.{sound_id}.tail"));
                }
                if let Some(container) = sound.container.as_mut() {
                    for (idx, item) in container.sources.iter_mut().enumerate() {
                        if item.sound_id() == old_id {
                            *item.sound_id_mut() = new_id.to_string();
                            updated_locations
                                .push(format!("sounds.{sound_id}.container.sources[{idx}]"));
                        }
                    }
                }
                if let Some(layered) = sound.layered.as_mut() {
                    for (idx, layer) in layered.layers.iter_mut().enumerate() {
                        if layer.src == old_id {
                            layer.src = new_id.to_string();
                            updated_locations
                                .push(format!("sounds.{sound_id}.layered.layers[{idx}].src"));
                        }
                    }
                }
                if let Some(switch) = sound.switch.as_mut() {
                    for (state_key, target) in &mut switch.switches {
                        if target == old_id {
                            *target = new_id.to_string();
                            updated_locations
                                .push(format!("sounds.{sound_id}.switch.switches.{state_key}"));
                        }
                    }
                    if switch.default_switch.as_deref() == Some(old_id) {
                        switch.default_switch = Some(new_id.to_string());
                        updated_locations.push(format!("sounds.{sound_id}.switch.default_switch"));
                    }
                }
                if let Some(scatterer) = sound.scatterer.as_mut() {
                    for (idx, item) in scatterer.sources.iter_mut().enumerate() {
                        if item.sound_id() == old_id {
                            *item.sound_id_mut() = new_id.to_string();
                            updated_locations
                                .push(format!("sounds.{sound_id}.scatterer.sources[{idx}]"));
                        }
                    }
                    if let Some(sync) = scatterer.sync.as_mut()
                        && sync.reference_track_id == old_id
                    {
                        sync.reference_track_id = new_id.to_string();
                        updated_locations
                            .push(format!("sounds.{sound_id}.scatterer.sync.referenceTrackId"));
                    }
                }
            }

            for (bank_id, bank) in &mut project.banks {
                if bank.sounds.iter().any(|s| s == old_id) {
                    let mut rebuilt = Vec::with_capacity(bank.sounds.len());
                    let mut saw_new_id = false;
                    for (idx, entry) in bank.sounds.iter().enumerate() {
                        if entry == old_id {
                            updated_locations.push(format!("banks.{bank_id}.sounds[{idx}]"));
                            if !saw_new_id {
                                rebuilt.push(new_id.to_string());
                                saw_new_id = true;
                            }
                        } else if entry == new_id {
                            if !saw_new_id {
                                rebuilt.push(entry.clone());
                                saw_new_id = true;
                            }
                        } else {
                            rebuilt.push(entry.clone());
                        }
                    }
                    bank.sounds = rebuilt;
                }
            }

            for (event_id, event) in &mut project.events {
                for (idx, action) in event.actions.iter_mut().enumerate() {
                    match &mut action.kind {
                        EventActionKind::Play { target }
                        | EventActionKind::Stop { target, .. }
                        | EventActionKind::Pause { target }
                        | EventActionKind::Resume { target }
                        | EventActionKind::StartLoop { target, .. }
                        | EventActionKind::StopLoop { target }
                        | EventActionKind::MusicTransition { target, .. } => {
                            if target == old_id {
                                *target = new_id.to_string();
                                updated_locations
                                    .push(format!("events.{event_id}.actions[{idx}].target"));
                            }
                        }
                        EventActionKind::PlayStinger {
                            target,
                            reference_track_id,
                            ..
                        } => {
                            if target == old_id {
                                *target = new_id.to_string();
                                updated_locations
                                    .push(format!("events.{event_id}.actions[{idx}].target"));
                            }
                            if reference_track_id.as_deref() == Some(old_id) {
                                *reference_track_id = Some(new_id.to_string());
                                updated_locations.push(format!(
                                    "events.{event_id}.actions[{idx}].referenceTrackId"
                                ));
                            }
                        }
                        EventActionKind::SetMixerState { .. }
                        | EventActionKind::AddMixerModifier { .. }
                        | EventActionKind::RemoveMixerModifier { .. }
                        | EventActionKind::TriggerEvent { .. }
                        | EventActionKind::LoadBank { .. }
                        | EventActionKind::UnloadBank { .. }
                        | EventActionKind::CancelPending { .. }
                        | EventActionKind::SetRtpc { .. } => {}
                    }
                }
            }

            if let Some(fsm) = project.music_fsm.as_mut() {
                for (state_id, node) in &mut fsm.states {
                    if node.sound_id == old_id {
                        node.sound_id = new_id.to_string();
                        updated_locations.push(format!("music_fsm.states.{state_id}.soundId"));
                    }
                    for (edge_idx, edge) in node.edges.iter_mut().enumerate() {
                        if edge.stinger_id.as_deref() == Some(old_id) {
                            edge.stinger_id = Some(new_id.to_string());
                            updated_locations.push(format!(
                                "music_fsm.states.{state_id}.edges[{edge_idx}].stingerId"
                            ));
                        }
                    }
                }
                for (edge_idx, edge) in fsm.global_edges.iter_mut().enumerate() {
                    if edge.stinger_id.as_deref() == Some(old_id) {
                        edge.stinger_id = Some(new_id.to_string());
                        updated_locations
                            .push(format!("music_fsm.globalEdges[{edge_idx}].stingerId"));
                    }
                }
            }

            Ok(RenameEntityOutcome {
                entity_type: EntityType::Sound,
                old_id: old_id.to_string(),
                new_id: new_id.to_string(),
                changed: true,
                updated_references: updated_locations.len(),
                updated_locations,
            })
        })
    }

    /// Adds a new named bank to the active project.
    pub fn add_bank(
        &mut self,
        id: impl Into<String>,
        bank: BankConfig,
    ) -> Result<(), OperationError> {
        let id = id.into();
        ensure_non_empty_id(EntityType::Bank, &id)?;
        let label = format!("Add bank '{id}'");
        self.mutate_project(label, |project| {
            if project.banks.contains_key(&id) {
                return Err(OperationError::EntityAlreadyExists {
                    entity_type: EntityType::Bank,
                    id,
                });
            }
            project.banks.insert(id, bank);
            Ok(())
        })
    }

    /// Updates an existing bank in the active project.
    pub fn update_bank(&mut self, id: &str, bank: BankConfig) -> Result<(), OperationError> {
        self.mutate_project(format!("Update bank '{id}'"), |project| {
            let slot = project
                .banks
                .get_mut(id)
                .ok_or_else(|| OperationError::EntityNotFound {
                    entity_type: EntityType::Bank,
                    id: id.to_string(),
                })?;
            *slot = bank;
            Ok(())
        })
    }

    /// Removes an existing bank from the active project.
    pub fn remove_bank(&mut self, id: &str) -> Result<BankConfig, OperationError> {
        self.mutate_project(format!("Remove bank '{id}'"), |project| {
            project
                .banks
                .remove(id)
                .ok_or_else(|| OperationError::EntityNotFound {
                    entity_type: EntityType::Bank,
                    id: id.to_string(),
                })
        })
    }

    /// Atomically renames a bank and updates its optional declared `id` plus `load_bank`/`unload_bank` event actions.
    pub fn rename_bank(
        &mut self,
        old_id: &str,
        new_id: &str,
    ) -> Result<RenameEntityOutcome, OperationError> {
        let project = self.project_ref()?;
        let (old_id, new_id) = validate_rename_ids(EntityType::Bank, old_id, new_id)?;
        if !project.banks.contains_key(old_id) {
            return Err(OperationError::EntityNotFound {
                entity_type: EntityType::Bank,
                id: old_id.to_string(),
            });
        }
        if old_id == new_id {
            return Ok(noop_rename_outcome(EntityType::Bank, old_id));
        }
        if project.banks.contains_key(new_id) {
            return Err(OperationError::EntityAlreadyExists {
                entity_type: EntityType::Bank,
                id: new_id.to_string(),
            });
        }

        let label = format!("Rename bank '{old_id}' -> '{new_id}'");
        self.mutate_project(label, |project| {
            let mut bank = project
                .banks
                .remove(old_id)
                .expect("bank existence verified above");
            let mut updated_locations = Vec::new();
            if bank.id.as_deref() == Some(old_id) {
                bank.id = Some(new_id.to_string());
                updated_locations.push(format!("banks.{new_id}.id"));
            }
            project.banks.insert(new_id.to_string(), bank);

            for (event_id, event) in &mut project.events {
                for (idx, action) in event.actions.iter_mut().enumerate() {
                    match &mut action.kind {
                        EventActionKind::LoadBank { target }
                        | EventActionKind::UnloadBank { target } => {
                            if target == old_id {
                                *target = new_id.to_string();
                                updated_locations
                                    .push(format!("events.{event_id}.actions[{idx}].target"));
                            }
                        }
                        EventActionKind::Play { .. }
                        | EventActionKind::Stop { .. }
                        | EventActionKind::Pause { .. }
                        | EventActionKind::Resume { .. }
                        | EventActionKind::SetMixerState { .. }
                        | EventActionKind::AddMixerModifier { .. }
                        | EventActionKind::RemoveMixerModifier { .. }
                        | EventActionKind::TriggerEvent { .. }
                        | EventActionKind::CancelPending { .. }
                        | EventActionKind::SetRtpc { .. }
                        | EventActionKind::StartLoop { .. }
                        | EventActionKind::StopLoop { .. }
                        | EventActionKind::MusicTransition { .. }
                        | EventActionKind::PlayStinger { .. } => {}
                    }
                }
            }

            Ok(RenameEntityOutcome {
                entity_type: EntityType::Bank,
                old_id: old_id.to_string(),
                new_id: new_id.to_string(),
                changed: true,
                updated_references: updated_locations.len(),
                updated_locations,
            })
        })
    }

    /// Assigns an existing sound ID to an existing bank if not already listed there.
    pub fn assign_sound_to_bank(
        &mut self,
        bank_id: &str,
        sound_id: &str,
    ) -> Result<(), OperationError> {
        self.mutate_project(
            format!("Assign sound '{sound_id}' to bank '{bank_id}'"),
            |project| {
                if !project.sounds.contains_key(sound_id) {
                    return Err(OperationError::EntityNotFound {
                        entity_type: EntityType::Sound,
                        id: sound_id.to_string(),
                    });
                }
                let bank = project.banks.get_mut(bank_id).ok_or_else(|| {
                    OperationError::EntityNotFound {
                        entity_type: EntityType::Bank,
                        id: bank_id.to_string(),
                    }
                })?;
                if !bank.sounds.iter().any(|existing| existing == sound_id) {
                    bank.sounds.push(sound_id.to_string());
                }
                Ok(())
            },
        )
    }

    /// Adds a new snapshot to the active project.
    pub fn add_snapshot(
        &mut self,
        id: impl Into<String>,
        snapshot: SnapshotConfig,
    ) -> Result<(), OperationError> {
        let id = id.into();
        ensure_non_empty_id(EntityType::Snapshot, &id)?;
        let label = format!("Add snapshot '{id}'");
        self.mutate_project(label, |project| {
            if project.snapshots.contains_key(&id) {
                return Err(OperationError::EntityAlreadyExists {
                    entity_type: EntityType::Snapshot,
                    id,
                });
            }
            project.snapshots.insert(id, snapshot);
            Ok(())
        })
    }

    /// Updates an existing snapshot in the active project.
    pub fn update_snapshot(
        &mut self,
        id: &str,
        snapshot: SnapshotConfig,
    ) -> Result<(), OperationError> {
        self.mutate_project(format!("Update snapshot '{id}'"), |project| {
            let slot =
                project
                    .snapshots
                    .get_mut(id)
                    .ok_or_else(|| OperationError::EntityNotFound {
                        entity_type: EntityType::Snapshot,
                        id: id.to_string(),
                    })?;
            *slot = snapshot;
            Ok(())
        })
    }

    /// Removes an existing snapshot from the active project.
    pub fn remove_snapshot(&mut self, id: &str) -> Result<SnapshotConfig, OperationError> {
        self.mutate_project(format!("Remove snapshot '{id}'"), |project| {
            project
                .snapshots
                .remove(id)
                .ok_or_else(|| OperationError::EntityNotFound {
                    entity_type: EntityType::Snapshot,
                    id: id.to_string(),
                })
        })
    }

    /// Atomically renames a snapshot and updates `set_mixer_state` / `add_mixer_modifier` event actions.
    pub fn rename_snapshot(
        &mut self,
        old_id: &str,
        new_id: &str,
    ) -> Result<RenameEntityOutcome, OperationError> {
        let project = self.project_ref()?;
        let (old_id, new_id) = validate_rename_ids(EntityType::Snapshot, old_id, new_id)?;
        if !project.snapshots.contains_key(old_id) {
            return Err(OperationError::EntityNotFound {
                entity_type: EntityType::Snapshot,
                id: old_id.to_string(),
            });
        }
        if old_id == new_id {
            return Ok(noop_rename_outcome(EntityType::Snapshot, old_id));
        }
        if project.snapshots.contains_key(new_id) {
            return Err(OperationError::EntityAlreadyExists {
                entity_type: EntityType::Snapshot,
                id: new_id.to_string(),
            });
        }

        let label = format!("Rename snapshot '{old_id}' -> '{new_id}'");
        self.mutate_project(label, |project| {
            let snapshot = project
                .snapshots
                .remove(old_id)
                .expect("snapshot existence verified above");
            project.snapshots.insert(new_id.to_string(), snapshot);

            let mut updated_locations = Vec::new();
            for (event_id, event) in &mut project.events {
                for (idx, action) in event.actions.iter_mut().enumerate() {
                    match &mut action.kind {
                        EventActionKind::SetMixerState { snapshot_name }
                        | EventActionKind::AddMixerModifier { snapshot_name, .. } => {
                            if snapshot_name == old_id {
                                *snapshot_name = new_id.to_string();
                                updated_locations
                                    .push(format!("events.{event_id}.actions[{idx}].snapshotName"));
                            }
                        }
                        EventActionKind::Play { .. }
                        | EventActionKind::Stop { .. }
                        | EventActionKind::Pause { .. }
                        | EventActionKind::Resume { .. }
                        | EventActionKind::RemoveMixerModifier { .. }
                        | EventActionKind::TriggerEvent { .. }
                        | EventActionKind::LoadBank { .. }
                        | EventActionKind::UnloadBank { .. }
                        | EventActionKind::CancelPending { .. }
                        | EventActionKind::SetRtpc { .. }
                        | EventActionKind::StartLoop { .. }
                        | EventActionKind::StopLoop { .. }
                        | EventActionKind::MusicTransition { .. }
                        | EventActionKind::PlayStinger { .. } => {}
                    }
                }
            }

            if let Some(fsm) = project.music_fsm.as_mut() {
                for (state_id, node) in &mut fsm.states {
                    if node.active_snapshot.as_deref() == Some(old_id) {
                        node.active_snapshot = Some(new_id.to_string());
                        updated_locations
                            .push(format!("music_fsm.states.{state_id}.activeSnapshot"));
                    }
                }
            }

            Ok(RenameEntityOutcome {
                entity_type: EntityType::Snapshot,
                old_id: old_id.to_string(),
                new_id: new_id.to_string(),
                changed: true,
                updated_references: updated_locations.len(),
                updated_locations,
            })
        })
    }

    /// Adds a new event to the active project.
    pub fn add_event(
        &mut self,
        id: impl Into<String>,
        event: EventConfig,
    ) -> Result<(), OperationError> {
        let id = id.into();
        ensure_non_empty_id(EntityType::Event, &id)?;
        let label = format!("Add event '{id}'");
        self.mutate_project(label, |project| {
            if project.events.contains_key(&id) {
                return Err(OperationError::EntityAlreadyExists {
                    entity_type: EntityType::Event,
                    id,
                });
            }
            project.events.insert(id, event);
            Ok(())
        })
    }

    /// Updates an existing event in the active project.
    pub fn update_event(&mut self, id: &str, event: EventConfig) -> Result<(), OperationError> {
        self.mutate_project(format!("Update event '{id}'"), |project| {
            let slot =
                project
                    .events
                    .get_mut(id)
                    .ok_or_else(|| OperationError::EntityNotFound {
                        entity_type: EntityType::Event,
                        id: id.to_string(),
                    })?;
            *slot = event;
            Ok(())
        })
    }

    /// Removes an existing event from the active project.
    pub fn remove_event(&mut self, id: &str) -> Result<EventConfig, OperationError> {
        self.mutate_project(format!("Remove event '{id}'"), |project| {
            project
                .events
                .remove(id)
                .ok_or_else(|| OperationError::EntityNotFound {
                    entity_type: EntityType::Event,
                    id: id.to_string(),
                })
        })
    }

    /// Atomically renames an event and updates all `trigger_event` action references across events.
    pub fn rename_event(
        &mut self,
        old_id: &str,
        new_id: &str,
    ) -> Result<RenameEntityOutcome, OperationError> {
        let project = self.project_ref()?;
        let (old_id, new_id) = validate_rename_ids(EntityType::Event, old_id, new_id)?;
        if !project.events.contains_key(old_id) {
            return Err(OperationError::EntityNotFound {
                entity_type: EntityType::Event,
                id: old_id.to_string(),
            });
        }
        if old_id == new_id {
            return Ok(noop_rename_outcome(EntityType::Event, old_id));
        }
        if project.events.contains_key(new_id) {
            return Err(OperationError::EntityAlreadyExists {
                entity_type: EntityType::Event,
                id: new_id.to_string(),
            });
        }

        let label = format!("Rename event '{old_id}' -> '{new_id}'");
        self.mutate_project(label, |project| {
            let event = project
                .events
                .remove(old_id)
                .expect("event existence verified above");
            project.events.insert(new_id.to_string(), event);

            let mut updated_locations = Vec::new();
            for (event_id, event) in &mut project.events {
                for (idx, action) in event.actions.iter_mut().enumerate() {
                    match &mut action.kind {
                        EventActionKind::TriggerEvent { target } => {
                            if target == old_id {
                                *target = new_id.to_string();
                                updated_locations
                                    .push(format!("events.{event_id}.actions[{idx}].target"));
                            }
                        }
                        EventActionKind::Play { .. }
                        | EventActionKind::Stop { .. }
                        | EventActionKind::Pause { .. }
                        | EventActionKind::Resume { .. }
                        | EventActionKind::SetMixerState { .. }
                        | EventActionKind::AddMixerModifier { .. }
                        | EventActionKind::RemoveMixerModifier { .. }
                        | EventActionKind::LoadBank { .. }
                        | EventActionKind::UnloadBank { .. }
                        | EventActionKind::CancelPending { .. }
                        | EventActionKind::SetRtpc { .. }
                        | EventActionKind::StartLoop { .. }
                        | EventActionKind::StopLoop { .. }
                        | EventActionKind::MusicTransition { .. }
                        | EventActionKind::PlayStinger { .. } => {}
                    }
                }
            }

            Ok(RenameEntityOutcome {
                entity_type: EntityType::Event,
                old_id: old_id.to_string(),
                new_id: new_id.to_string(),
                changed: true,
                updated_references: updated_locations.len(),
                updated_locations,
            })
        })
    }

    /// Creates or updates a global RTPC parameter declaration (`IGlobalRTPCParameterConfig`).
    pub fn upsert_rtpc_param_from_input(
        &mut self,
        input: RtpcParamUpsertInput,
    ) -> Result<(), OperationError> {
        let id = input.id.trim().to_string();
        ensure_non_empty_id(EntityType::RtpcParam, &id)?;
        if id.chars().any(char::is_control) {
            return Err(OperationError::InvalidIdentifier {
                entity_type: EntityType::RtpcParam,
                id: input.id,
            });
        }
        let cfg = RtpcParamConfig::new(input.default_value, input.attack, input.release);
        let label = format!("Upsert RTPC param '{id}'");
        self.mutate_project(label, |project| {
            project.rtpc_manifest.insert(id, cfg);
            Ok(())
        })
    }

    /// Removes an existing global RTPC parameter declaration from `rtpc_manifest`.
    pub fn remove_rtpc_param(&mut self, id: &str) -> Result<RtpcParamConfig, OperationError> {
        let id = id.trim();
        ensure_non_empty_id(EntityType::RtpcParam, id)?;
        self.mutate_project(format!("Remove RTPC param '{id}'"), |project| {
            project
                .rtpc_manifest
                .remove(id)
                .ok_or_else(|| OperationError::EntityNotFound {
                    entity_type: EntityType::RtpcParam,
                    id: id.to_string(),
                })
        })
    }

    /// Atomically renames a global RTPC parameter and refactors all 7 M1–M7 `GameParamId` references
    /// (`rtpc_manifest`, bus/snapshot/sound inline `rtpc.<target>.gameParam`, `Switch.switch_group`,
    /// `set_rtpc.param`, and `action.condition.param`).
    pub fn rename_rtpc(
        &mut self,
        old_id: &str,
        new_id: &str,
    ) -> Result<RenameEntityOutcome, OperationError> {
        let project = self.project_ref()?;
        let (old_id, new_id) = validate_rename_ids(EntityType::RtpcParam, old_id, new_id)?;
        if !project.rtpc_manifest.contains_key(old_id) {
            return Err(OperationError::EntityNotFound {
                entity_type: EntityType::RtpcParam,
                id: old_id.to_string(),
            });
        }
        if old_id == new_id {
            return Ok(noop_rename_outcome(EntityType::RtpcParam, old_id));
        }
        if project.rtpc_manifest.contains_key(new_id) {
            return Err(OperationError::EntityAlreadyExists {
                entity_type: EntityType::RtpcParam,
                id: new_id.to_string(),
            });
        }

        let label = format!("Rename RTPC param '{old_id}' -> '{new_id}'");
        self.mutate_project(label, |project| {
            let cfg = project
                .rtpc_manifest
                .remove(old_id)
                .expect("RTPC param existence verified above");
            project.rtpc_manifest.insert(new_id.to_string(), cfg);

            let mut updated_locations = Vec::new();

            for (bus_id, bus) in &mut project.buses {
                refactor_rtpc_game_param(
                    &mut bus.rtpc,
                    &format!("buses.{bus_id}.rtpc"),
                    old_id,
                    new_id,
                    &mut updated_locations,
                );
            }

            for (snapshot_id, snapshot) in &mut project.snapshots {
                for (bus_id, bus_override) in &mut snapshot.buses {
                    refactor_rtpc_game_param(
                        &mut bus_override.rtpc,
                        &format!("snapshots.{snapshot_id}.buses.{bus_id}.rtpc"),
                        old_id,
                        new_id,
                        &mut updated_locations,
                    );
                }
            }

            for (sound_id, sound) in &mut project.sounds {
                refactor_rtpc_game_param(
                    &mut sound.rtpc,
                    &format!("sounds.{sound_id}.rtpc"),
                    old_id,
                    new_id,
                    &mut updated_locations,
                );
                if let Some(switch) = sound.switch.as_mut()
                    && switch.switch_group == old_id
                {
                    switch.switch_group = new_id.to_string();
                    updated_locations.push(format!("sounds.{sound_id}.switch.switch_group"));
                }
                if let Some(smart_loop) = sound.smart_loop.as_mut() {
                    for (idx, magnet) in smart_loop.magnets.iter_mut().enumerate() {
                        if magnet.condition.param == old_id {
                            magnet.condition.param = new_id.to_string();
                            updated_locations.push(format!(
                                "sounds.{sound_id}.smart_loop.magnets[{idx}].condition.param"
                            ));
                        }
                    }
                }
            }

            for (event_id, event) in &mut project.events {
                for (idx, action) in event.actions.iter_mut().enumerate() {
                    if let EventActionKind::SetRtpc { param, .. } = &mut action.kind
                        && param == old_id
                    {
                        *param = new_id.to_string();
                        updated_locations.push(format!("events.{event_id}.actions[{idx}].param"));
                    }
                    if let Some(condition) = action.condition.as_mut()
                        && condition.param == old_id
                    {
                        condition.param = new_id.to_string();
                        updated_locations
                            .push(format!("events.{event_id}.actions[{idx}].condition.param"));
                    }
                }
            }

            if let Some(fsm) = project.music_fsm.as_mut() {
                for (state_id, node) in &mut fsm.states {
                    for (edge_idx, edge) in node.edges.iter_mut().enumerate() {
                        for (c_idx, cond) in edge.conditions.iter_mut().enumerate() {
                            if cond.param == old_id {
                                cond.param = new_id.to_string();
                                updated_locations.push(format!(
                                    "music_fsm.states.{state_id}.edges[{edge_idx}].conditions[{c_idx}].param"
                                ));
                            }
                        }
                    }
                }
                for (edge_idx, edge) in fsm.global_edges.iter_mut().enumerate() {
                    for (c_idx, cond) in edge.conditions.iter_mut().enumerate() {
                        if cond.param == old_id {
                            cond.param = new_id.to_string();
                            updated_locations.push(format!(
                                "music_fsm.globalEdges[{edge_idx}].conditions[{c_idx}].param"
                            ));
                        }
                    }
                }
            }

            Ok(RenameEntityOutcome {
                entity_type: EntityType::RtpcParam,
                old_id: old_id.to_string(),
                new_id: new_id.to_string(),
                changed: true,
                updated_references: updated_locations.len(),
                updated_locations,
            })
        })
    }

    /// Inserts or replaces an inline RTPC binding on an existing base bus (1 atomic Undo/Redo step).
    pub fn upsert_bus_rtpc_binding(
        &mut self,
        bus_id: &str,
        target: RtpcTargetProperty,
        binding: RtpcBinding,
    ) -> Result<(), OperationError> {
        let bus_id = bus_id.trim().to_string();
        ensure_non_empty_id(EntityType::Bus, &bus_id)?;
        let binding = normalize_rtpc_binding(binding);
        let label = format!("Upsert bus '{bus_id}' rtpc.{}", target.as_str());
        self.mutate_project(label, |project| {
            let bus = project
                .buses
                .get_mut(&bus_id)
                .ok_or(OperationError::EntityNotFound {
                    entity_type: EntityType::Bus,
                    id: bus_id,
                })?;
            bus.rtpc.insert(target, binding);
            Ok(())
        })
    }

    /// Removes an inline RTPC binding from an existing base bus (1 atomic Undo/Redo step).
    pub fn remove_bus_rtpc_binding(
        &mut self,
        bus_id: &str,
        target: RtpcTargetProperty,
    ) -> Result<RtpcBinding, OperationError> {
        let bus_id = bus_id.trim().to_string();
        ensure_non_empty_id(EntityType::Bus, &bus_id)?;
        let label = format!("Remove bus '{bus_id}' rtpc.{}", target.as_str());
        self.mutate_project(label, |project| {
            let bus = project
                .buses
                .get_mut(&bus_id)
                .ok_or(OperationError::EntityNotFound {
                    entity_type: EntityType::Bus,
                    id: bus_id,
                })?;
            bus.rtpc
                .remove(&target)
                .ok_or_else(|| OperationError::EntityNotFound {
                    entity_type: EntityType::RtpcParam,
                    id: target.as_str().to_string(),
                })
        })
    }

    /// Inserts or replaces an inline RTPC binding on an existing snapshot bus override
    /// (requires an existing snapshot and bus override so required numeric `gain` is never missing).
    pub fn upsert_snapshot_bus_rtpc_binding(
        &mut self,
        snapshot_id: &str,
        bus_id: &str,
        target: RtpcTargetProperty,
        binding: RtpcBinding,
    ) -> Result<(), OperationError> {
        let snapshot_id = snapshot_id.trim().to_string();
        ensure_non_empty_id(EntityType::Snapshot, &snapshot_id)?;
        let bus_id = bus_id.trim().to_string();
        ensure_non_empty_id(EntityType::Bus, &bus_id)?;
        let binding = normalize_rtpc_binding(binding);
        let label = format!(
            "Upsert snapshot '{snapshot_id}' bus '{bus_id}' rtpc.{}",
            target.as_str()
        );
        self.mutate_project(label, |project| {
            let snap =
                project
                    .snapshots
                    .get_mut(&snapshot_id)
                    .ok_or(OperationError::EntityNotFound {
                        entity_type: EntityType::Snapshot,
                        id: snapshot_id,
                    })?;
            let bus_override =
                snap.buses
                    .get_mut(&bus_id)
                    .ok_or(OperationError::EntityNotFound {
                        entity_type: EntityType::Bus,
                        id: bus_id,
                    })?;
            bus_override.rtpc.insert(target, binding);
            Ok(())
        })
    }

    /// Removes an inline RTPC binding from an existing snapshot bus override.
    pub fn remove_snapshot_bus_rtpc_binding(
        &mut self,
        snapshot_id: &str,
        bus_id: &str,
        target: RtpcTargetProperty,
    ) -> Result<RtpcBinding, OperationError> {
        let snapshot_id = snapshot_id.trim().to_string();
        ensure_non_empty_id(EntityType::Snapshot, &snapshot_id)?;
        let bus_id = bus_id.trim().to_string();
        ensure_non_empty_id(EntityType::Bus, &bus_id)?;
        let label = format!(
            "Remove snapshot '{snapshot_id}' bus '{bus_id}' rtpc.{}",
            target.as_str()
        );
        self.mutate_project(label, |project| {
            let snap =
                project
                    .snapshots
                    .get_mut(&snapshot_id)
                    .ok_or(OperationError::EntityNotFound {
                        entity_type: EntityType::Snapshot,
                        id: snapshot_id,
                    })?;
            let bus_override =
                snap.buses
                    .get_mut(&bus_id)
                    .ok_or(OperationError::EntityNotFound {
                        entity_type: EntityType::Bus,
                        id: bus_id,
                    })?;
            bus_override
                .rtpc
                .remove(&target)
                .ok_or_else(|| OperationError::EntityNotFound {
                    entity_type: EntityType::RtpcParam,
                    id: target.as_str().to_string(),
                })
        })
    }

    /// Inserts or replaces an inline RTPC binding on an existing eligible sound.
    ///
    /// Rejects `Layered` (`UnsupportedRtpcTarget`) and deferred `SmartLoop`
    /// (`DeferredFeatureUnsupported`) before mutating.
    pub fn upsert_sound_rtpc_binding(
        &mut self,
        sound_id: &str,
        target: RtpcTargetProperty,
        binding: RtpcBinding,
    ) -> Result<(), OperationError> {
        let sound_id = sound_id.trim().to_string();
        ensure_non_empty_id(EntityType::Sound, &sound_id)?;
        let kind = self
            .project_ref()?
            .sounds
            .get(&sound_id)
            .ok_or_else(|| OperationError::EntityNotFound {
                entity_type: EntityType::Sound,
                id: sound_id.clone(),
            })?
            .kind;
        match kind {
            SoundKind::Layered => {
                let mut report = ValidationReport::default();
                report.push_error(
                    DiagnosticCode::UnsupportedRtpcTarget,
                    EntityType::Sound,
                    &sound_id,
                    format!("sounds.{sound_id}.rtpc.{}", target.as_str()),
                    format!(
                        "Layered sound '{sound_id}' does not support inline rtpc bindings in SceneGrid Console's TS/schema contract."
                    ),
                );
                return Err(OperationError::ValidationFailed(report));
            }
            SoundKind::SmartLoop => {
                let mut report = ValidationReport::default();
                report.push_error(
                    DiagnosticCode::UnsupportedRtpcTarget,
                    EntityType::Sound,
                    &sound_id,
                    format!("sounds.{sound_id}.rtpc.{}", target.as_str()),
                    format!(
                        "SmartLoop sound '{sound_id}' does not support inline rtpc bindings in SceneGrid Console's TS/schema contract (use smartLoop.magnets[].condition)."
                    ),
                );
                return Err(OperationError::ValidationFailed(report));
            }
            SoundKind::Leaf | SoundKind::Container | SoundKind::Switch | SoundKind::Scatterer => {}
        }

        let binding = normalize_rtpc_binding(binding);
        let label = format!("Upsert sound '{sound_id}' rtpc.{}", target.as_str());
        self.mutate_project(label, |project| {
            let sound =
                project
                    .sounds
                    .get_mut(&sound_id)
                    .ok_or(OperationError::EntityNotFound {
                        entity_type: EntityType::Sound,
                        id: sound_id,
                    })?;
            sound.rtpc.insert(target, binding);
            Ok(())
        })
    }

    /// Removes an inline RTPC binding from an existing sound.
    pub fn remove_sound_rtpc_binding(
        &mut self,
        sound_id: &str,
        target: RtpcTargetProperty,
    ) -> Result<RtpcBinding, OperationError> {
        let sound_id = sound_id.trim().to_string();
        ensure_non_empty_id(EntityType::Sound, &sound_id)?;
        let label = format!("Remove sound '{sound_id}' rtpc.{}", target.as_str());
        self.mutate_project(label, |project| {
            let sound =
                project
                    .sounds
                    .get_mut(&sound_id)
                    .ok_or(OperationError::EntityNotFound {
                        entity_type: EntityType::Sound,
                        id: sound_id,
                    })?;
            sound
                .rtpc
                .remove(&target)
                .ok_or_else(|| OperationError::EntityNotFound {
                    entity_type: EntityType::RtpcParam,
                    id: target.as_str().to_string(),
                })
        })
    }

    /// Registers a new WAV asset metadata entry keyed by its `stem`.
    pub fn add_wav_asset(&mut self, spec: WavAssetSpec) -> Result<(), OperationError> {
        ensure_non_empty_id(EntityType::Asset, &spec.stem)?;
        let label = format!("Add WAV asset '{}'", spec.stem);
        self.mutate_project(label, |project| {
            if project.assets.contains_key(&spec.stem) {
                return Err(OperationError::EntityAlreadyExists {
                    entity_type: EntityType::Asset,
                    id: spec.stem,
                });
            }
            project.assets.insert(spec.stem.clone(), spec);
            Ok(())
        })
    }

    /// Updates an existing WAV asset metadata entry.
    pub fn update_wav_asset(
        &mut self,
        stem: &str,
        spec: WavAssetSpec,
    ) -> Result<(), OperationError> {
        self.mutate_project(format!("Update WAV asset '{stem}'"), |project| {
            let slot =
                project
                    .assets
                    .get_mut(stem)
                    .ok_or_else(|| OperationError::EntityNotFound {
                        entity_type: EntityType::Asset,
                        id: stem.to_string(),
                    })?;
            *slot = spec;
            Ok(())
        })
    }

    /// Removes an existing WAV asset metadata entry.
    pub fn remove_wav_asset(&mut self, stem: &str) -> Result<WavAssetSpec, OperationError> {
        self.mutate_project(format!("Remove WAV asset '{stem}'"), |project| {
            project
                .assets
                .remove(stem)
                .ok_or_else(|| OperationError::EntityNotFound {
                    entity_type: EntityType::Asset,
                    id: stem.to_string(),
                })
        })
    }

    /// Sets the export packaging mode on the active project.
    pub fn set_export_packaging_mode(
        &mut self,
        mode: ExportPackagingMode,
    ) -> Result<(), OperationError> {
        self.mutate_project("Set export packaging mode", |project| {
            project.export_settings.packaging_mode = mode;
            Ok(())
        })
    }

    /// Replaces the export settings on the active project.
    pub fn set_export_settings(&mut self, settings: ExportSettings) -> Result<(), OperationError> {
        self.mutate_project("Update export settings", |project| {
            project.export_settings = settings;
            Ok(())
        })
    }

    /// Runs Milestone 1 preflight validation on the active project.
    pub fn preflight_validate(&self) -> Result<ValidationReport, OperationError> {
        let project = self.project_ref()?;
        Ok(validation::validate_project(project))
    }

    /// Validates the active project and builds a deterministic WAV asset plan.
    pub fn plan_wav_assets(&self) -> Result<WavAssetPlan, OperationError> {
        let project = self.project_ref()?;
        export::plan_wav_assets(project).map_err(OperationError::ValidationFailed)
    }

    /// Validates and exports the active project in its configured packaging mode.
    pub fn export_project(&self) -> Result<ExportBundle, OperationError> {
        let project = self.project_ref()?;
        export::export_project(project).map_err(OperationError::ValidationFailed)
    }

    /// Validates, exports, and writes the generated files (without copying audio bytes) to `output_dir`.
    pub fn export_project_to_dir(
        &self,
        output_dir: impl AsRef<Path>,
    ) -> Result<ExportBundle, OperationError> {
        let bundle = self.export_project()?;
        export::write_export_bundle_to_dir(&bundle, output_dir.as_ref())
            .map_err(|err| OperationError::Io(err.to_string()))?;
        Ok(bundle)
    }

    /// Validates an authored WAV asset on disk (header, PCM format, frames, and PCM MiB).
    pub fn validate_wav_asset(&self, stem: &str) -> Result<ValidatedWavAsset, OperationError> {
        let project = self.project_ref()?;
        export::validate_wav_asset(project, self.project_dir.as_deref(), stem)
            .map_err(OperationError::ValidationFailed)
    }

    /// Builds a deterministic dry-run WAV package export plan without writing files.
    pub fn plan_wav_package_export(
        &self,
        output_dir: impl AsRef<Path>,
    ) -> Result<WavPackageExportPlan, OperationError> {
        let project = self.project_ref()?;
        export::plan_wav_package_export(
            project,
            self.project_dir.as_deref(),
            self.project_file_path.as_deref(),
            output_dir.as_ref(),
        )
        .map_err(OperationError::ValidationFailed)
    }

    /// Executes an atomic/transactional WAV package export into `output_dir`.
    pub fn export_wav_package(
        &self,
        output_dir: impl AsRef<Path>,
    ) -> Result<WavPackageExportResult, OperationError> {
        let project = self.project_ref()?;
        export::export_wav_package(
            project,
            self.project_dir.as_deref(),
            self.project_file_path.as_deref(),
            output_dir.as_ref(),
        )
        .map_err(OperationError::ValidationFailed)
    }

    /// Updates Studio project metadata (never emitted in exported SceneGrid payloads).
    pub fn update_project_metadata(
        &mut self,
        update: ProjectMetadataUpdate,
    ) -> Result<(), OperationError> {
        let _ = self.project_ref()?;
        if update.project_name.trim().is_empty() {
            return Err(OperationError::InvalidIdentifier {
                entity_type: EntityType::Project,
                id: update.project_name,
            });
        }
        let project_dir = self.project_dir.clone();
        let source_wav_dir = normalize_optional_dir_setting(
            update.source_wav_dir,
            "source_wav_dir",
            project_dir.as_deref(),
        )?;
        self.mutate_project("Update project metadata", |project| {
            project.metadata.project_name = update.project_name.trim().to_string();
            project.metadata.target_console_version =
                update.target_console_version.trim().to_string();
            project.metadata.target_console_commit = update
                .target_console_commit
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty());
            project.metadata.project_paths.source_wav_dir = source_wav_dir;
            project.metadata.project_paths.export_output_dir = update
                .export_output_dir
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty());
            Ok(())
        })
    }

    /// Updates Milestone 1 export packaging settings, runtime scalars, and destination directory.
    pub fn update_export_config(
        &mut self,
        update: ExportConfigUpdate,
    ) -> Result<(), OperationError> {
        let _ = self.project_ref()?;

        let mut report = ValidationReport::default();
        if let Some(quota) = update.ram_quota_mb
            && (!quota.is_finite() || quota <= 0.0)
        {
            report.push_error(
                DiagnosticCode::InvalidExportSetting,
                EntityType::Project,
                "project",
                "export_settings.ram_quota_mb",
                format!("ram_quota_mb must be a finite positive number, got {quota}."),
            );
        }
        if let Some(limit) = update.global_voice_limit
            && limit == 0
        {
            report.push_error(
                DiagnosticCode::InvalidExportSetting,
                EntityType::Project,
                "project",
                "export_settings.global_voice_limit",
                "global_voice_limit must be greater than 0 when specified.",
            );
        }
        let export_output_dir = update
            .export_output_dir
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        if let Some(dir) = export_output_dir.as_deref() {
            if dir.chars().any(char::is_control) {
                report.push_error(
                    DiagnosticCode::InvalidExportSetting,
                    EntityType::Project,
                    "project",
                    "export_output_dir",
                    "export_output_dir contains invalid control characters.",
                );
            } else if Path::new(dir).exists() && !Path::new(dir).is_dir() {
                report.push_error(
                    DiagnosticCode::InvalidExportSetting,
                    EntityType::Project,
                    "project",
                    "export_output_dir",
                    format!(
                        "export_output_dir '{dir}' points to a file; specify a directory path."
                    ),
                );
            }
        }
        if !report.is_valid() {
            return Err(OperationError::ValidationFailed(report));
        }

        self.mutate_project("Update export config", |project| {
            project.export_settings.packaging_mode = update.packaging_mode.into();
            project.export_settings.asset_base_url = update.asset_base_url.trim().to_string();
            project.export_settings.emit_bank_id = update.emit_bank_id;
            project.export_settings.emit_cli_handoff = update.emit_cli_handoff;
            project.export_settings.emit_registry_augmentation = update.emit_registry_augmentation;
            project.export_settings.ram_quota_mb = update.ram_quota_mb;
            project.export_settings.global_voice_limit = update.global_voice_limit;
            project.export_settings.seed = update.seed;
            project.metadata.project_paths.export_output_dir = export_output_dir;
            Ok(())
        })
    }

    /// Creates or updates a bus with explicit gain, optional send edge, filter, and sidechain.
    pub fn upsert_bus_from_input(&mut self, input: BusUpsertInput) -> Result<(), OperationError> {
        let id = input.id.trim().to_string();
        ensure_non_empty_id(EntityType::Bus, &id)?;
        let label = format!("Upsert bus '{id}'");
        self.mutate_project(label, |project| {
            let bus = project
                .buses
                .entry(id)
                .or_insert_with(|| BusConfig::new(input.gain));
            bus.gain = Some(input.gain);
            bus.filter = input.filter;
            bus.sidechain = input.sidechain;

            if let Some(target) = input
                .send_target
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                let send_gain = input.send_gain.unwrap_or(1.0);
                bus.sends.insert(target.to_string(), send_gain);
            }
            Ok(())
        })
    }

    /// Removes one send edge from an existing bus.
    pub fn remove_bus_send(
        &mut self,
        bus_id: &str,
        target_bus: &str,
    ) -> Result<(), OperationError> {
        self.mutate_project(
            format!("Remove send '{target_bus}' from bus '{bus_id}'"),
            |project| {
                let bus = project.buses.get_mut(bus_id).ok_or_else(|| {
                    OperationError::EntityNotFound {
                        entity_type: EntityType::Bus,
                        id: bus_id.to_string(),
                    }
                })?;
                if bus.sends.remove(target_bus).is_none() {
                    return Err(OperationError::EntityNotFound {
                        entity_type: EntityType::Bus,
                        id: target_bus.to_string(),
                    });
                }
                Ok(())
            },
        )
    }

    /// Registers or updates an authored WAV source asset reference without UI filesystem logic.
    pub fn upsert_wav_asset_from_input(
        &mut self,
        input: WavAssetUpsertInput,
    ) -> Result<(), OperationError> {
        let (stem, spec) = build_wav_asset_spec(self.project_dir.as_deref(), input)?;
        let label = format!("Upsert WAV asset '{stem}'");
        self.mutate_project(label, |project| {
            project.assets.insert(stem, spec);
            Ok(())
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

        let wav_asset = if let Some(source_path) = input
            .source_path
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            Some(build_wav_asset_spec(
                self.project_dir.as_deref(),
                WavAssetUpsertInput {
                    stem: stem.clone(),
                    source_path: source_path.to_string(),
                },
            )?)
        } else {
            None
        };

        let variation = build_variation(input.pitch_var, input.volume_var, input.random_offset);

        let virtualization = input
            .voice_virtualization
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .and_then(|s| match s {
                "kill" => Some(VoiceVirtualization::Kill),
                "virtualize" => Some(VoiceVirtualization::Virtualize),
                _ => None,
            });

        let voice = if input.voice_priority.is_some() || virtualization.is_some() {
            Some(VoiceConfig {
                priority: input.voice_priority,
                virtualization,
            })
        } else {
            None
        };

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

        let wav_asset = if let Some(source_path) = input
            .source_path
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            Some(build_wav_asset_spec(
                self.project_dir.as_deref(),
                WavAssetUpsertInput {
                    stem: stem.clone(),
                    source_path: source_path.to_string(),
                },
            )?)
        } else {
            None
        };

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

    /// Atomically renames a region inside a `SmartLoop` sound and updates all intra-SmartLoop magnet references
    /// (`regions` key, `magnets[i].region`, `target_region`, and `transition_region_name`).
    pub fn rename_smart_loop_region(
        &mut self,
        sound_id: &str,
        old_region_id: &str,
        new_region_id: &str,
    ) -> Result<RenameEntityOutcome, OperationError> {
        let project = self.project_ref()?;
        let sound_id = sound_id.trim();
        ensure_non_empty_id(EntityType::Sound, sound_id)?;
        let (old_region_id, new_region_id) =
            validate_rename_ids(EntityType::Sound, old_region_id, new_region_id)?;

        let Some(sound) = project.sounds.get(sound_id) else {
            return Err(OperationError::EntityNotFound {
                entity_type: EntityType::Sound,
                id: sound_id.to_string(),
            });
        };
        if sound.kind != SoundKind::SmartLoop {
            let mut report = ValidationReport::default();
            report.push_error(
                DiagnosticCode::InvalidSoundOption,
                EntityType::Sound,
                sound_id,
                format!("sounds.{sound_id}.kind"),
                format!(
                    "Cannot rename SmartLoop region on sound '{sound_id}' of kind {:?}.",
                    sound.kind
                ),
            );
            return Err(OperationError::ValidationFailed(report));
        }
        let Some(ref sl) = sound.smart_loop else {
            return Err(OperationError::EntityNotFound {
                entity_type: EntityType::Sound,
                id: format!("{sound_id}.smart_loop"),
            });
        };
        if !sl.regions.contains_key(old_region_id) {
            return Err(OperationError::EntityNotFound {
                entity_type: EntityType::Sound,
                id: format!("{sound_id}.smart_loop.regions.{old_region_id}"),
            });
        }
        if old_region_id == new_region_id {
            return Ok(noop_rename_outcome(EntityType::Sound, old_region_id));
        }
        if sl.regions.contains_key(new_region_id) {
            return Err(OperationError::EntityAlreadyExists {
                entity_type: EntityType::Sound,
                id: format!("{sound_id}.smart_loop.regions.{new_region_id}"),
            });
        }

        let label =
            format!("Rename smart_loop '{sound_id}' region '{old_region_id}' -> '{new_region_id}'");
        self.mutate_project(label, |project| {
            let sl = project
                .sounds
                .get_mut(sound_id)
                .and_then(|s| s.smart_loop.as_mut())
                .expect("smart_loop existence verified above");
            let region = sl
                .regions
                .remove(old_region_id)
                .expect("region existence verified above");
            sl.regions.insert(new_region_id.to_string(), region);

            let mut updated_locations = Vec::new();
            if sl.transition_regions.remove(old_region_id) {
                sl.transition_regions.insert(new_region_id.to_string());
                updated_locations.push(format!("sounds.{sound_id}.smart_loop.transition_regions"));
            }
            for (idx, magnet) in sl.magnets.iter_mut().enumerate() {
                if magnet.region == old_region_id {
                    magnet.region = new_region_id.to_string();
                    updated_locations.push(format!(
                        "sounds.{sound_id}.smart_loop.magnets[{idx}].region"
                    ));
                }
                if magnet.target_region == old_region_id {
                    magnet.target_region = new_region_id.to_string();
                    updated_locations.push(format!(
                        "sounds.{sound_id}.smart_loop.magnets[{idx}].targetRegion"
                    ));
                }
                if magnet.transition_region_name.as_deref() == Some(old_region_id) {
                    magnet.transition_region_name = Some(new_region_id.to_string());
                    updated_locations.push(format!(
                        "sounds.{sound_id}.smart_loop.magnets[{idx}].transitionRegionName"
                    ));
                }
            }

            for (event_id, event) in &mut project.events {
                for (idx, action) in event.actions.iter_mut().enumerate() {
                    match &mut action.kind {
                        EventActionKind::StartLoop {
                            target,
                            start_region,
                        } if target == sound_id && start_region == old_region_id => {
                            *start_region = new_region_id.to_string();
                            updated_locations
                                .push(format!("events.{event_id}.actions[{idx}].startRegion"));
                        }
                        EventActionKind::MusicTransition {
                            target,
                            target_region,
                            transition_region_name,
                            ..
                        } if target == sound_id => {
                            if target_region == old_region_id {
                                *target_region = new_region_id.to_string();
                                updated_locations
                                    .push(format!("events.{event_id}.actions[{idx}].targetRegion"));
                            }
                            if transition_region_name.as_deref() == Some(old_region_id) {
                                *transition_region_name = Some(new_region_id.to_string());
                                updated_locations.push(format!(
                                    "events.{event_id}.actions[{idx}].transitionRegionName"
                                ));
                            }
                        }
                        _ => {}
                    }
                }
            }

            if let Some(fsm) = project.music_fsm.as_mut() {
                let state_sound_ids: BTreeMap<String, String> = fsm
                    .states
                    .iter()
                    .map(|(k, v)| (k.clone(), v.sound_id.clone()))
                    .collect();
                for (state_id, node) in &mut fsm.states {
                    if node.sound_id == sound_id && node.sequencer_region == old_region_id {
                        node.sequencer_region = new_region_id.to_string();
                        updated_locations
                            .push(format!("music_fsm.states.{state_id}.sequencerRegion"));
                    }
                    for (edge_idx, edge) in node.edges.iter_mut().enumerate() {
                        if edge.transition_region_name.as_deref() == Some(old_region_id)
                            && state_sound_ids
                                .get(&edge.target_state)
                                .is_some_and(|sid| sid == sound_id)
                        {
                            edge.transition_region_name = Some(new_region_id.to_string());
                            updated_locations.push(format!(
                                "music_fsm.states.{state_id}.edges[{edge_idx}].transitionRegionName"
                            ));
                        }
                    }
                }
                for (edge_idx, edge) in fsm.global_edges.iter_mut().enumerate() {
                    if edge.transition_region_name.as_deref() == Some(old_region_id)
                        && state_sound_ids
                            .get(&edge.target_state)
                            .is_some_and(|sid| sid == sound_id)
                    {
                        edge.transition_region_name = Some(new_region_id.to_string());
                        updated_locations.push(format!(
                            "music_fsm.globalEdges[{edge_idx}].transitionRegionName"
                        ));
                    }
                }
            }

            Ok(RenameEntityOutcome {
                entity_type: EntityType::Sound,
                old_id: old_region_id.to_string(),
                new_id: new_region_id.to_string(),
                changed: true,
                updated_references: updated_locations.len(),
                updated_locations,
            })
        })
    }

    /// Sets the optional top-level Interactive Music FSM (`musicFSM`) configuration.
    ///
    /// Trims identifiers and auto-fills empty `node.id` with the state's map key while preserving
    /// any explicit non-empty mismatch so preflight validation reports `MusicStateIdMismatch`.
    pub fn set_music_fsm(&mut self, input: MusicFsmInput) -> Result<(), OperationError> {
        let initial_state = input.initial_state.trim().to_string();
        let global_edges = input
            .global_edges
            .into_iter()
            .map(normalize_music_edge)
            .collect();
        let states = input
            .states
            .into_iter()
            .map(|(state_key, node)| {
                let key = state_key.trim().to_string();
                let trimmed_id = node.id.trim().to_string();
                let id = if trimmed_id.is_empty() {
                    key.clone()
                } else {
                    trimmed_id
                };
                let normalized = MusicStateNode {
                    id,
                    sound_id: node.sound_id.trim().to_string(),
                    sequencer_region: node.sequencer_region.trim().to_string(),
                    active_snapshot: normalize_optional_trimmed(node.active_snapshot),
                    edges: node.edges.into_iter().map(normalize_music_edge).collect(),
                };
                (key, normalized)
            })
            .collect();
        let cfg = MusicFsmConfig {
            initial_state,
            global_edges,
            states,
        };
        self.mutate_project("Set musicFSM config", |project| {
            project.music_fsm = Some(cfg);
            Ok(())
        })
    }

    /// Clears the optional top-level Interactive Music FSM so `"musicFSM"`, `music-fsm.json`,
    /// and `MusicFSM.ts` are omitted on export.
    pub fn clear_music_fsm(&mut self) -> Result<(), OperationError> {
        self.mutate_project("Clear musicFSM config", |project| {
            project.music_fsm = None;
            Ok(())
        })
    }

    /// Atomically renames a state inside `musicFSM` and updates `initialState`, `node.id`,
    /// `globalEdges[].targetState`, and `states[].edges[].targetState` in 1 Undo/Redo step.
    pub fn rename_music_state(
        &mut self,
        old_id: &str,
        new_id: &str,
    ) -> Result<RenameEntityOutcome, OperationError> {
        let project = self.project_ref()?;
        let (old_id, new_id) = validate_rename_ids(EntityType::MusicState, old_id, new_id)?;
        let Some(ref fsm) = project.music_fsm else {
            return Err(OperationError::EntityNotFound {
                entity_type: EntityType::MusicState,
                id: old_id.to_string(),
            });
        };
        if !fsm.states.contains_key(old_id) {
            return Err(OperationError::EntityNotFound {
                entity_type: EntityType::MusicState,
                id: old_id.to_string(),
            });
        }
        if old_id == new_id {
            return Ok(noop_rename_outcome(EntityType::MusicState, old_id));
        }
        if fsm.states.contains_key(new_id) {
            return Err(OperationError::EntityAlreadyExists {
                entity_type: EntityType::MusicState,
                id: new_id.to_string(),
            });
        }

        let label = format!("Rename musicFSM state '{old_id}' -> '{new_id}'");
        self.mutate_project(label, |project| {
            let fsm = project
                .music_fsm
                .as_mut()
                .expect("music_fsm existence verified above");
            let mut node = fsm
                .states
                .remove(old_id)
                .expect("music state existence verified above");
            node.id = new_id.to_string();
            fsm.states.insert(new_id.to_string(), node);

            let mut updated_locations = Vec::new();
            updated_locations.push(format!("music_fsm.states.{new_id}.id"));
            if fsm.initial_state == old_id {
                fsm.initial_state = new_id.to_string();
                updated_locations.push("music_fsm.initialState".to_string());
            }
            for (edge_idx, edge) in fsm.global_edges.iter_mut().enumerate() {
                if edge.target_state == old_id {
                    edge.target_state = new_id.to_string();
                    updated_locations
                        .push(format!("music_fsm.globalEdges[{edge_idx}].targetState"));
                }
            }
            for (state_id, state_node) in &mut fsm.states {
                for (edge_idx, edge) in state_node.edges.iter_mut().enumerate() {
                    if edge.target_state == old_id {
                        edge.target_state = new_id.to_string();
                        updated_locations.push(format!(
                            "music_fsm.states.{state_id}.edges[{edge_idx}].targetState"
                        ));
                    }
                }
            }

            Ok(RenameEntityOutcome {
                entity_type: EntityType::MusicState,
                old_id: old_id.to_string(),
                new_id: new_id.to_string(),
                changed: true,
                updated_references: updated_locations.len(),
                updated_locations,
            })
        })
    }

    /// Sets the optional top-level sequencer timing configuration (`sequencer.ppqn`).
    pub fn set_sequencer_config(&mut self, config: SequencerConfig) -> Result<(), OperationError> {
        let label = format!("Set sequencer ppqn to {}", config.ppqn.as_u16());
        self.mutate_project(label, |project| {
            project.sequencer = Some(config);
            Ok(())
        })
    }

    /// Clears the optional top-level sequencer configuration so `"sequencer"` is omitted on export.
    pub fn clear_sequencer_config(&mut self) -> Result<(), OperationError> {
        self.mutate_project("Clear sequencer config", |project| {
            project.sequencer = None;
            Ok(())
        })
    }

    /// Creates or updates a named bank preserving authoritative map-key identity.
    pub fn upsert_bank_from_input(&mut self, input: BankUpsertInput) -> Result<(), OperationError> {
        let id = input.id.trim().to_string();
        ensure_non_empty_id(EntityType::Bank, &id)?;
        let sounds: Vec<String> = input
            .sounds
            .into_iter()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect();

        let label = format!("Upsert bank '{id}'");
        self.mutate_project(label, |project| {
            let bank = project.banks.entry(id).or_default();
            bank.sounds = sounds;
            Ok(())
        })
    }

    /// Creates or updates a single bus-gain entry inside a snapshot while preserving any existing
    /// `filter` and `sends` overrides on that bus entry.
    pub fn upsert_snapshot_bus_gain(
        &mut self,
        input: SnapshotBusGainInput,
    ) -> Result<(), OperationError> {
        let snapshot_id = input.snapshot_id.trim().to_string();
        ensure_non_empty_id(EntityType::Snapshot, &snapshot_id)?;
        let bus_id = input.bus_id.trim().to_string();
        ensure_non_empty_id(EntityType::Bus, &bus_id)?;

        let label = format!("Upsert snapshot '{snapshot_id}' bus '{bus_id}' gain");
        self.mutate_project(label, |project| {
            let snap = project.snapshots.entry(snapshot_id).or_default();
            let entry = snap
                .buses
                .entry(bus_id)
                .or_insert_with(|| SnapshotBusConfig::new(input.gain));
            entry.gain = Some(input.gain);
            Ok(())
        })
    }

    /// Creates or replaces a full bus override (`gain`, tri-state `filter`, and `sends`) inside a snapshot.
    pub fn upsert_snapshot_bus_override(
        &mut self,
        input: SnapshotBusOverrideInput,
    ) -> Result<(), OperationError> {
        let snapshot_id = input.snapshot_id.trim().to_string();
        ensure_non_empty_id(EntityType::Snapshot, &snapshot_id)?;
        let bus_id = input.bus_id.trim().to_string();
        ensure_non_empty_id(EntityType::Bus, &bus_id)?;

        let mut sends = BTreeMap::<String, SnapshotSendOverride>::new();
        for (raw_target, send_override) in input.sends {
            let trimmed_target = raw_target.trim().to_string();
            ensure_non_empty_id(EntityType::Bus, &trimmed_target)?;
            sends.insert(trimmed_target, send_override);
        }

        let label = format!("Upsert snapshot '{snapshot_id}' bus '{bus_id}' override");
        self.mutate_project(label, |project| {
            let snap = project.snapshots.entry(snapshot_id).or_default();
            let rtpc = snap
                .buses
                .get(&bus_id)
                .map_or_default(|existing| existing.rtpc.clone());
            snap.buses.insert(
                bus_id,
                SnapshotBusConfig {
                    gain: Some(input.gain),
                    filter: input.filter,
                    sends,
                    rtpc,
                },
            );
            Ok(())
        })
    }

    /// Removes a single send override entry from an existing snapshot bus override.
    pub fn remove_snapshot_bus_send(
        &mut self,
        snapshot_id: &str,
        bus_id: &str,
        target_bus: &str,
    ) -> Result<(), OperationError> {
        let snapshot_id = snapshot_id.trim();
        ensure_non_empty_id(EntityType::Snapshot, snapshot_id)?;
        let bus_id = bus_id.trim();
        ensure_non_empty_id(EntityType::Bus, bus_id)?;
        let target_bus = target_bus.trim();
        ensure_non_empty_id(EntityType::Bus, target_bus)?;

        self.mutate_project(
            format!("Remove snapshot '{snapshot_id}' bus '{bus_id}' send '{target_bus}'"),
            |project| {
                let snap = project.snapshots.get_mut(snapshot_id).ok_or_else(|| {
                    OperationError::EntityNotFound {
                        entity_type: EntityType::Snapshot,
                        id: snapshot_id.to_string(),
                    }
                })?;
                let bus_override =
                    snap.buses
                        .get_mut(bus_id)
                        .ok_or_else(|| OperationError::EntityNotFound {
                            entity_type: EntityType::Bus,
                            id: bus_id.to_string(),
                        })?;
                if bus_override.sends.remove(target_bus).is_none() {
                    return Err(OperationError::EntityNotFound {
                        entity_type: EntityType::Bus,
                        id: target_bus.to_string(),
                    });
                }
                Ok(())
            },
        )
    }

    /// Removes one bus-gain override from an existing snapshot without deleting the snapshot.
    ///
    /// Returns [`OperationError::EntityNotFound`] if the snapshot does not exist or does not
    /// contain an override for `bus_id`.
    pub fn remove_snapshot_bus_gain(
        &mut self,
        snapshot_id: &str,
        bus_id: &str,
    ) -> Result<(), OperationError> {
        let snapshot_id = snapshot_id.trim();
        ensure_non_empty_id(EntityType::Snapshot, snapshot_id)?;
        let bus_id = bus_id.trim();
        ensure_non_empty_id(EntityType::Bus, bus_id)?;

        self.mutate_project(
            format!("Remove snapshot '{snapshot_id}' bus '{bus_id}' override"),
            |project| {
                let snap = project.snapshots.get_mut(snapshot_id).ok_or_else(|| {
                    OperationError::EntityNotFound {
                        entity_type: EntityType::Snapshot,
                        id: snapshot_id.to_string(),
                    }
                })?;
                if snap.buses.remove(bus_id).is_none() {
                    return Err(OperationError::EntityNotFound {
                        entity_type: EntityType::Bus,
                        id: bus_id.to_string(),
                    });
                }
                Ok(())
            },
        )
    }

    /// Adds or replaces a `play`/`stop` action on a Milestone 1 event with zero or one existing actions.
    ///
    /// Rejects editing existing events that contain multiple actions when using this unindexed
    /// single-action API; use [`Self::append_event_action`] or [`Self::update_event_action_at`] for
    /// multi-action events.
    pub fn upsert_event_action(&mut self, input: EventActionInput) -> Result<(), OperationError> {
        let event_id = input.event_id.trim().to_string();
        ensure_non_empty_id(EntityType::Event, &event_id)?;

        if let Some(existing) = self.project_ref()?.events.get(&event_id)
            && existing.actions.len() > 1
        {
            let mut report = ValidationReport::default();
            report.push_error(
                DiagnosticCode::UnsupportedMultiActionEventEdit,
                EntityType::Event,
                &event_id,
                format!("events.{event_id}.actions"),
                format!(
                    "Event '{event_id}' has {} actions and cannot be safely edited through the single-action event editor; existing actions were preserved unchanged.",
                    existing.actions.len()
                ),
            );
            return Err(OperationError::ValidationFailed(report));
        }

        let action = build_event_action(&event_id, None, &input)?;
        let label = format!("Upsert event '{event_id}' action");
        self.mutate_project(label, |project| {
            let event = project.events.entry(event_id).or_default();
            event.actions = vec![action];
            Ok(())
        })
    }

    /// Appends a `play` or `stop` action to an existing or newly created Milestone 1 event.
    ///
    /// Returns the zero-based index of the newly appended action.
    pub fn append_event_action(
        &mut self,
        input: EventActionInput,
    ) -> Result<usize, OperationError> {
        let event_id = input.event_id.trim().to_string();
        ensure_non_empty_id(EntityType::Event, &event_id)?;
        let _ = self.project_ref()?;

        let action = build_event_action(&event_id, None, &input)?;
        let label = format!("Append event '{event_id}' action");
        self.mutate_project(label, |project| {
            let event = project.events.entry(event_id).or_default();
            event.actions.push(action);
            Ok(event.actions.len() - 1)
        })
    }

    /// Updates a single `play` or `stop` action at `action_index` inside an existing event without
    /// modifying or reordering any other action in the event.
    pub fn update_event_action_at(
        &mut self,
        action_index: usize,
        input: EventActionInput,
    ) -> Result<(), OperationError> {
        let event_id = input.event_id.trim().to_string();
        ensure_non_empty_id(EntityType::Event, &event_id)?;

        let existing_len = {
            let event = self.project_ref()?.events.get(&event_id).ok_or_else(|| {
                OperationError::EntityNotFound {
                    entity_type: EntityType::Event,
                    id: event_id.clone(),
                }
            })?;
            event.actions.len()
        };

        if action_index >= existing_len {
            return Err(out_of_range_event_action_error(
                &event_id,
                action_index,
                existing_len,
            ));
        }

        let action = build_event_action(&event_id, Some(action_index), &input)?;
        let label = format!("Update event '{event_id}' action #{action_index}");
        self.mutate_project(label, |project| {
            let event = project
                .events
                .get_mut(&event_id)
                .expect("event existence checked above");
            event.actions[action_index] = action;
            Ok(())
        })
    }

    /// Removes the action at `action_index` from an existing event while preserving the event and
    /// the order of all remaining actions.
    pub fn remove_event_action_at(
        &mut self,
        event_id: &str,
        action_index: usize,
    ) -> Result<EventAction, OperationError> {
        let event_id = event_id.trim();
        ensure_non_empty_id(EntityType::Event, event_id)?;

        self.mutate_project(
            format!("Remove event '{event_id}' action #{action_index}"),
            |project| {
                let event = project.events.get_mut(event_id).ok_or_else(|| {
                    OperationError::EntityNotFound {
                        entity_type: EntityType::Event,
                        id: event_id.to_string(),
                    }
                })?;

                if action_index >= event.actions.len() {
                    return Err(out_of_range_event_action_error(
                        event_id,
                        action_index,
                        event.actions.len(),
                    ));
                }

                Ok(event.actions.remove(action_index))
            },
        )
    }

    /// Moves the action at `action_index` one slot earlier (`move_earlier = true`) or later
    /// (`move_earlier = false`).
    ///
    /// Returns `Ok(None)` without mutating when the action is already at the boundary.
    pub fn move_event_action(
        &mut self,
        event_id: &str,
        action_index: usize,
        move_earlier: bool,
    ) -> Result<Option<usize>, OperationError> {
        let event_id = event_id.trim();
        ensure_non_empty_id(EntityType::Event, event_id)?;

        self.mutate_project(format!("Move event '{event_id}' action"), |project| {
            let event =
                project
                    .events
                    .get_mut(event_id)
                    .ok_or_else(|| OperationError::EntityNotFound {
                        entity_type: EntityType::Event,
                        id: event_id.to_string(),
                    })?;

            if action_index >= event.actions.len() {
                return Err(out_of_range_event_action_error(
                    event_id,
                    action_index,
                    event.actions.len(),
                ));
            }

            let new_index = if move_earlier {
                if action_index == 0 {
                    return Ok(None);
                }
                action_index - 1
            } else {
                if action_index + 1 >= event.actions.len() {
                    return Ok(None);
                }
                action_index + 1
            };

            event.actions.swap(action_index, new_index);
            Ok(Some(new_index))
        })
    }

    /// Returns a complete UI/MCP-neutral snapshot of the active project and live preflight diagnostics.
    pub fn project_snapshot_view(&self) -> Result<ProjectSnapshotView, OperationError> {
        let project = self.project_ref()?;
        let report = self.preflight_report_with_source_wav_checks(project);
        let diagnostics = diagnostics_to_views(&report);

        let summary = ProjectSummaryView {
            project_name: project.metadata.project_name.clone(),
            studio_format_version: project.metadata.studio_format_version.clone(),
            target_console_version: project.metadata.target_console_version.clone(),
            target_console_commit: project
                .metadata
                .target_console_commit
                .clone()
                .unwrap_or_default(),
            project_file_path: self
                .project_file_path
                .as_ref()
                .map_or_default(|p| p.to_string_lossy().into_owned()),
            source_wav_dir: project
                .metadata
                .project_paths
                .source_wav_dir
                .clone()
                .unwrap_or_default(),
            export_output_dir: project
                .metadata
                .project_paths
                .export_output_dir
                .clone()
                .unwrap_or_default(),
            packaging_mode: project.export_settings.packaging_mode.into(),
            asset_base_url: project.export_settings.asset_base_url.clone(),
            emit_bank_id: project.export_settings.emit_bank_id,
            emit_cli_handoff: project.export_settings.emit_cli_handoff,
            emit_registry_augmentation: project.export_settings.emit_registry_augmentation,
            ram_quota_mb: project.export_settings.ram_quota_mb,
            global_voice_limit: project.export_settings.global_voice_limit,
            seed: project.export_settings.seed,
            sequencer: project
                .sequencer
                .map(|seq| SequencerConfigView { ppqn: seq.ppqn }),
            has_music_fsm: project.music_fsm.is_some(),
            music_fsm_state_count: project.music_fsm.as_ref().map_or(0, |fsm| fsm.states.len()),
            music_fsm_global_edge_count: project
                .music_fsm
                .as_ref()
                .map_or(0, |fsm| fsm.global_edges.len()),
        };

        let buses = project
            .buses
            .iter()
            .map(|(id, bus)| BusView {
                id: id.clone(),
                gain: bus.gain,
                sends: bus.sends.iter().map(|(k, v)| (k.clone(), *v)).collect(),
                filter: bus.filter.clone(),
                sidechain: bus.sidechain,
                rtpc: bus.rtpc.clone(),
            })
            .collect();

        let mut sound_to_bank = BTreeMap::<&str, &str>::new();
        for (bank_id, bank) in &project.banks {
            for s in &bank.sounds {
                sound_to_bank.entry(s.as_str()).or_insert(bank_id.as_str());
            }
        }

        let sounds = project
            .sounds
            .iter()
            .map(|(id, sound)| {
                let source_path = sound
                    .effective_asset_stem()
                    .and_then(|stem| project.assets.get(stem))
                    .and_then(|spec| spec.source_path.clone())
                    .unwrap_or_default();
                let (pitch_var, volume_var, random_offset) = match sound.variation {
                    Some(ref v) => (v.pitch_var, v.volume_var, v.random_offset),
                    None => (None, None, None),
                };
                let (voice_priority, voice_virtualization) = match sound.voice {
                    Some(ref v) => (
                        v.priority,
                        match v.virtualization {
                            Some(VoiceVirtualization::Kill) => "kill".to_string(),
                            Some(VoiceVirtualization::Virtualize) => "virtualize".to_string(),
                            None => String::new(),
                        },
                    ),
                    None => (None, String::new()),
                };
                let manifest_priority = if sound.kind.owns_wav_asset() {
                    match sound.manifest_priority {
                        ManifestPriority::Low => "low".to_string(),
                        ManifestPriority::High => "high".to_string(),
                    }
                } else {
                    String::new()
                };
                SoundView {
                    id: id.clone(),
                    kind: sound.kind,
                    bus_id: sound.effective_bus_id().map(ToString::to_string),
                    asset_stem: sound.effective_asset_stem().map(ToString::to_string),
                    source_path,
                    bank_id: sound_to_bank
                        .get(id.as_str())
                        .copied()
                        .unwrap_or("")
                        .to_string(),
                    manifest_priority,
                    is_loop: sound.is_loop.unwrap_or(false),
                    pitch_var,
                    volume_var,
                    random_offset,
                    voice_priority,
                    voice_virtualization,
                    chunk_is_looping: sound
                        .cli_alias
                        .as_ref()
                        .and_then(|meta| meta.chunk_is_looping)
                        .unwrap_or(false),
                    ducking: sound.ducking.clone(),
                    tail: sound.tail.clone(),
                    spatial: sound.spatial.clone(),
                    has_panner: sound.has_panner,
                    container: sound.container.clone(),
                    layered: sound.layered.clone(),
                    switch: sound.switch.clone(),
                    scatterer: sound.scatterer.clone(),
                    smart_loop: sound.smart_loop.as_ref().map(|sl| SmartLoopView {
                        regions: sl
                            .regions
                            .iter()
                            .map(|(region_id, region)| {
                                (
                                    region_id.clone(),
                                    SmartLoopRegionView {
                                        start_sample: region.start_sample,
                                        end_sample: region.end_sample,
                                        pre_entry: region.pre_entry,
                                        tail: region.tail,
                                        is_transition: sl.transition_regions.contains(region_id),
                                    },
                                )
                            })
                            .collect(),
                        bpm: sl.bpm,
                        beats_per_bar: sl.beats_per_bar,
                        crossfade: sl.crossfade,
                        magnets: sl.magnets.clone(),
                    }),
                    rtpc: sound.rtpc.clone(),
                }
            })
            .collect();

        let banks = project
            .banks
            .iter()
            .map(|(id, bank)| BankView {
                id: id.clone(),
                declared_id: bank.id.clone(),
                sounds: bank.sounds.clone(),
            })
            .collect();

        let snapshots = project
            .snapshots
            .iter()
            .map(|(id, snap)| SnapshotView {
                id: id.clone(),
                bus_gains: snap
                    .buses
                    .iter()
                    .map(|(b, g)| (b.clone(), g.gain))
                    .collect(),
                bus_overrides: snap
                    .buses
                    .iter()
                    .map(|(b, cfg)| SnapshotBusOverrideView {
                        bus_id: b.clone(),
                        gain: cfg.gain,
                        filter: cfg.filter.clone(),
                        sends: cfg.sends.iter().map(|(t, s)| (t.clone(), *s)).collect(),
                        rtpc: cfg.rtpc.clone(),
                    })
                    .collect(),
            })
            .collect();

        let events = project
            .events
            .iter()
            .map(|(id, evt)| EventView {
                id: id.clone(),
                actions: evt.actions.iter().map(event_action_to_view).collect(),
            })
            .collect();

        let rtpc_params = project
            .rtpc_manifest
            .iter()
            .map(|(id, cfg)| RtpcParamView {
                id: id.clone(),
                default_value: cfg.default_value,
                attack: cfg.attack,
                release: cfg.release,
            })
            .collect();

        let assets = self.build_asset_preview_rows(project);

        Ok(ProjectSnapshotView {
            summary,
            buses,
            sounds,
            banks,
            snapshots,
            events,
            rtpc_params,
            sequencer: project
                .sequencer
                .map(|seq| SequencerConfigView { ppqn: seq.ppqn }),
            music_fsm: project.music_fsm.as_ref().map(|fsm| MusicFsmView {
                initial_state: fsm.initial_state.clone(),
                global_edges: fsm.global_edges.clone(),
                states: fsm.states.clone(),
            }),
            assets,
            diagnostics,
        })
    }

    /// Runs Milestone 1 preflight validation and returns structured `DiagnosticView` records.
    pub fn preflight_diagnostics_view(&self) -> Result<Vec<DiagnosticView>, OperationError> {
        let project = self.project_ref()?;
        let report = self.preflight_report_with_source_wav_checks(project);
        Ok(diagnostics_to_views(&report))
    }

    fn preflight_report_with_source_wav_checks(&self, project: &StudioProject) -> ValidationReport {
        let mut report = validation::validate_project(project);
        let stems_with_sources: BTreeSet<&str> = project
            .assets
            .iter()
            .filter_map(|(stem, spec)| spec.source_path.as_ref().map(|_| stem.as_str()))
            .collect();

        if stems_with_sources.is_empty() {
            return report;
        }

        // Replace generic zero-metadata errors on source-backed WAV assets with live
        // on-disk inspection diagnostics (missing source, bad RIFF header, compressed PCM, etc.).
        report.diagnostics.retain(|diag| {
            !(diag.code == DiagnosticCode::InvalidWavMetadata
                && diag.entity_type == EntityType::Asset
                && stems_with_sources.contains(diag.entity_id.as_str()))
        });

        let mut parsed_by_stem = BTreeMap::<String, ValidatedWavAsset>::new();
        for stem in stems_with_sources {
            if let Some(parsed) = export::inspect_wav_asset_into_report(
                project,
                self.project_dir.as_deref(),
                stem,
                &mut report,
            ) {
                parsed_by_stem.insert(stem.to_string(), parsed);
            }
        }
        export::revalidate_smart_loop_wav_bounds_and_rate(project, &parsed_by_stem, &mut report);

        report
    }

    /// Builds a dry-run WAV package export preview without writing files to disk.
    pub fn plan_wav_package_preview(
        &self,
        output_dir: impl AsRef<Path>,
    ) -> Result<ExportPlanPreview, OperationError> {
        let plan = self.plan_wav_package_export(output_dir)?;
        let emit_cli = self.project_ref()?.export_settings.emit_cli_handoff;

        let assets = plan
            .assets
            .iter()
            .map(|planned| {
                let resolved_path = planned.source_path.to_string_lossy().into_owned();
                let source_path = self
                    .active_project
                    .as_ref()
                    .and_then(|p| p.assets.get(&planned.stem))
                    .and_then(|spec| spec.source_path.clone())
                    .unwrap_or_else(|| resolved_path.clone());
                let priority_str = match planned.priority {
                    ManifestPriority::Low => "low",
                    ManifestPriority::High => "high",
                };
                let manifest_entry = format!(
                    "{{\"url\":\"{}\",\"priority\":\"{}\"}}",
                    planned.manifest_url, priority_str
                );
                let alias_entry = if emit_cli {
                    format_alias_preview(
                        &planned.stem,
                        planned.priority,
                        planned.alias_is_looping == Some(true),
                    )
                } else {
                    "CLI hand-off disabled".to_string()
                };
                let is_loop = self
                    .active_project
                    .as_ref()
                    .and_then(|p| p.sounds.get(&planned.sound_id))
                    .and_then(|s| s.is_loop)
                    .unwrap_or(false);
                AssetPreviewView {
                    sound_id: planned.sound_id.clone(),
                    stem: planned.stem.clone(),
                    source_path,
                    resolved_path,
                    export_asset_path: planned.destination_relative_path.clone(),
                    pcm_mib_display: format!(
                        "{:.6} MiB ({} frames, {}ch, {} Hz)",
                        planned.pcm_size_mib,
                        planned.sample_frames,
                        planned.channels,
                        planned.sample_rate
                    ),
                    manifest_entry,
                    alias_entry,
                    loop_metadata: format!(
                        "sound.isLoop={}, cli.isLooping={}",
                        is_loop,
                        planned.alias_is_looping == Some(true)
                    ),
                }
            })
            .collect();

        Ok(ExportPlanPreview {
            packaging_mode: plan.packaging_mode.into(),
            output_dir: plan.output_dir.to_string_lossy().into_owned(),
            emit_registry_augmentation: plan.emit_registry_augmentation,
            notes: plan.notes,
            planned_files: plan.files.keys().cloned().collect(),
            assets,
            warnings: plan
                .warnings
                .iter()
                .map(operations::diagnostic_to_view)
                .collect(),
        })
    }

    /// Executes preflight validation and transactional WAV package export, returning summary views.
    pub fn export_wav_package_view(
        &self,
        output_dir: impl AsRef<Path>,
    ) -> Result<ExportOutcomeView, OperationError> {
        let res = self.export_wav_package(output_dir)?;
        Ok(ExportOutcomeView {
            packaging_mode: res.plan.packaging_mode.into(),
            output_dir: res.plan.output_dir.to_string_lossy().into_owned(),
            emit_registry_augmentation: res.plan.emit_registry_augmentation,
            notes: res.plan.notes,
            written_files: res
                .written_files
                .iter()
                .map(|p| p.to_string_lossy().into_owned())
                .collect(),
            copied_wavs: res
                .copied_wavs
                .iter()
                .map(|p| p.to_string_lossy().into_owned())
                .collect(),
            warnings: res
                .plan
                .warnings
                .iter()
                .map(operations::diagnostic_to_view)
                .collect(),
        })
    }

    fn build_asset_preview_rows(&self, project: &StudioProject) -> Vec<AssetPreviewView> {
        let clean_base = project.export_settings.asset_base_url.trim_end_matches('/');
        let mut rows = Vec::new();
        let mut referenced_stems = BTreeSet::new();

        for (sound_id, sound) in &project.sounds {
            if !sound.kind.owns_wav_asset() {
                continue;
            }
            referenced_stems.insert(sound.asset_stem.as_str());
            rows.push(
                self.preview_row_for(
                    sound_id,
                    &sound.asset_stem,
                    sound.manifest_priority,
                    sound.is_loop.unwrap_or(false),
                    sound
                        .cli_alias
                        .as_ref()
                        .and_then(|meta| meta.chunk_is_looping)
                        == Some(true),
                    project,
                    clean_base,
                ),
            );
        }

        for stem in project.assets.keys() {
            if !referenced_stems.contains(stem.as_str()) {
                rows.push(self.preview_row_for(
                    "(unassigned)",
                    stem,
                    ManifestPriority::Low,
                    false,
                    false,
                    project,
                    clean_base,
                ));
            }
        }

        rows
    }

    #[allow(clippy::too_many_arguments)]
    fn preview_row_for(
        &self,
        sound_id: &str,
        stem: &str,
        priority: ManifestPriority,
        is_loop: bool,
        chunk_is_looping: bool,
        project: &StudioProject,
        clean_base: &str,
    ) -> AssetPreviewView {
        let spec = project.assets.get(stem);
        let source_path = spec.and_then(|s| s.source_path.clone()).unwrap_or_default();
        let resolved_path = if source_path.is_empty() {
            String::new()
        } else {
            let resolved =
                export::resolve_asset_source_path(&source_path, self.project_dir.as_deref());
            fs::canonicalize(&resolved)
                .unwrap_or(resolved)
                .to_string_lossy()
                .into_owned()
        };

        let pcm_mib_display = if !resolved_path.is_empty()
            && let Ok(parsed) = wav::parse_wav_file(Path::new(&resolved_path))
        {
            format!(
                "{:.6} MiB ({} frames, {}ch, {} Hz)",
                parsed.pcm_size_mib, parsed.sample_frames, parsed.channels, parsed.sample_rate
            )
        } else if let Some(s) = spec
            && s.duration_sec > 0.0
            && s.channels > 0
            && s.sample_rate > 0
        {
            format!(
                "{:.6} MiB (metadata)",
                pcm::calculate_pcm_mib(s.duration_sec, s.channels, s.sample_rate)
            )
        } else {
            "Unvalidated / pending source WAV".to_string()
        };

        let priority_str = match priority {
            ManifestPriority::Low => "low",
            ManifestPriority::High => "high",
        };
        let manifest_url = format!("{clean_base}/{stem}.wav");
        let manifest_entry =
            format!("{{\"url\":\"{manifest_url}\",\"priority\":\"{priority_str}\"}}");
        let alias_entry = if project.export_settings.emit_cli_handoff {
            format_alias_preview(stem, priority, chunk_is_looping)
        } else {
            "CLI hand-off disabled".to_string()
        };

        AssetPreviewView {
            sound_id: sound_id.to_string(),
            stem: stem.to_string(),
            source_path,
            resolved_path,
            export_asset_path: format!("assets/{stem}.wav"),
            pcm_mib_display,
            manifest_entry,
            alias_entry,
            loop_metadata: format!("sound.isLoop={is_loop}, cli.isLooping={chunk_is_looping}"),
        }
    }

    fn push_undo_entry_raw(&mut self, entry: HistoryEntry) {
        if self.max_history_depth == 0 {
            return;
        }
        while self.undo_stack.len() >= self.max_history_depth {
            self.undo_stack.pop_front();
        }
        self.undo_stack.push_back(entry);
    }

    fn mutate_project<T, F>(
        &mut self,
        label: impl Into<String>,
        mutate: F,
    ) -> Result<T, OperationError>
    where
        F: FnOnce(&mut StudioProject) -> Result<T, OperationError>,
    {
        let Some(current) = self.active_project.as_ref() else {
            return Err(OperationError::NoActiveProject);
        };
        let mut next_project = current.clone();
        let output = mutate(&mut next_project)?;
        if current == &next_project {
            return Ok(output);
        }

        let previous_project = self
            .active_project
            .replace(next_project)
            .expect("active project was verified above");
        let previous_revision = self.current_revision;
        self.push_undo_entry_raw(HistoryEntry {
            project: previous_project,
            revision: previous_revision,
            label: label.into(),
        });
        self.redo_stack.clear();
        self.next_revision_id += 1;
        self.current_revision = self.next_revision_id;
        Ok(output)
    }

    fn reset_history_clean(&mut self) {
        self.undo_stack.clear();
        self.redo_stack.clear();
        self.current_revision = 0;
        self.next_revision_id = 0;
        self.saved_revision = Some(0);
    }

    fn clear_history_no_project(&mut self) {
        self.undo_stack.clear();
        self.redo_stack.clear();
        self.current_revision = 0;
        self.next_revision_id = 0;
        self.saved_revision = None;
    }

    fn record_project_paths(&mut self, file_path: &Path) {
        self.project_file_path = Some(file_path.to_path_buf());
        self.project_dir = file_path.parent().map(|parent| {
            if parent.is_empty() {
                PathBuf::from(".")
            } else {
                parent.to_path_buf()
            }
        });
    }

    fn project_ref(&self) -> Result<&StudioProject, OperationError> {
        self.active_project
            .as_ref()
            .ok_or(OperationError::NoActiveProject)
    }
}

fn build_wav_asset_spec(
    project_dir: Option<&Path>,
    input: WavAssetUpsertInput,
) -> Result<(String, WavAssetSpec), OperationError> {
    let stem = input.stem.trim().to_string();
    ensure_non_empty_id(EntityType::Asset, &stem)?;
    let source_path = input.source_path.trim().to_string();
    let resolved = export::resolve_asset_source_path(&source_path, project_dir);

    let (duration_sec, channels, sample_rate) = match wav::parse_wav_file(&resolved) {
        Ok(parsed) => (parsed.duration_sec, parsed.channels, parsed.sample_rate),
        Err(_) => (0.0, 0, 0),
    };

    let spec = if source_path.is_empty() {
        WavAssetSpec::new(stem.clone(), duration_sec, channels, sample_rate)
    } else {
        WavAssetSpec::with_source(
            stem.clone(),
            source_path,
            duration_sec,
            channels,
            sample_rate,
        )
    };
    Ok((stem, spec))
}

fn event_action_to_view(action: &EventAction) -> EventActionView {
    let mut view = EventActionView {
        action_type: action.kind.action_type().to_string(),
        target: String::new(),
        allow_tail: None,
        fade_out: None,
        snapshot_name: None,
        modifier_id: None,
        priority: None,
        target_tags: Vec::new(),
        stop_active_voices: None,
        param: None,
        value: None,
        start_region: None,
        target_region: None,
        transition_region_name: None,
        transition_options: None,
        quantize: None,
        reference_track_id: None,
        delay: action.delay,
        probability: action.probability,
        condition: action.condition.clone(),
        tags: action.tags.clone(),
    };

    match &action.kind {
        EventActionKind::Play { target }
        | EventActionKind::Pause { target }
        | EventActionKind::Resume { target }
        | EventActionKind::TriggerEvent { target }
        | EventActionKind::LoadBank { target }
        | EventActionKind::UnloadBank { target } => {
            view.target = target.clone();
        }
        EventActionKind::Stop { target, options } => {
            view.target = target.clone();
            view.allow_tail = options.as_ref().and_then(|o| o.allow_tail);
            view.fade_out = options.as_ref().and_then(|o| o.fade_out);
        }
        EventActionKind::SetMixerState { snapshot_name } => {
            view.snapshot_name = Some(snapshot_name.clone());
        }
        EventActionKind::AddMixerModifier {
            snapshot_name,
            modifier_id,
            priority,
        } => {
            view.snapshot_name = Some(snapshot_name.clone());
            view.modifier_id = Some(modifier_id.clone());
            view.priority = *priority;
        }
        EventActionKind::RemoveMixerModifier { modifier_id } => {
            view.modifier_id = Some(modifier_id.clone());
        }
        EventActionKind::CancelPending {
            target_tags,
            stop_active_voices,
        } => {
            view.target_tags = target_tags.clone();
            view.stop_active_voices = *stop_active_voices;
        }
        EventActionKind::SetRtpc { param, value } => {
            view.param = Some(param.clone());
            view.value = Some(*value);
        }
        EventActionKind::StartLoop {
            target,
            start_region,
        } => {
            view.target = target.clone();
            view.start_region = Some(start_region.clone());
        }
        EventActionKind::StopLoop { target } => {
            view.target = target.clone();
        }
        EventActionKind::MusicTransition {
            target,
            target_region,
            transition_region_name,
            options,
        } => {
            view.target = target.clone();
            view.target_region = Some(target_region.clone());
            view.transition_region_name = transition_region_name.clone();
            view.transition_options = options.clone();
        }
        EventActionKind::PlayStinger {
            target,
            quantize,
            reference_track_id,
        } => {
            view.target = target.clone();
            view.quantize = *quantize;
            view.reference_track_id = reference_track_id.clone();
        }
    }

    view
}

fn event_action_field_path(event_id: &str, action_index: Option<usize>, field: &str) -> String {
    match action_index {
        Some(idx) => format!("events.{event_id}.actions[{idx}].{field}"),
        None => format!("events.{event_id}.actions.{field}"),
    }
}

fn single_event_action_validation_error(
    code: DiagnosticCode,
    event_id: &str,
    action_index: Option<usize>,
    field: &str,
    message: String,
) -> OperationError {
    let mut report = ValidationReport::default();
    report.push_error(
        code,
        EntityType::Event,
        event_id,
        event_action_field_path(event_id, action_index, field),
        message,
    );
    OperationError::ValidationFailed(report)
}

fn build_event_action(
    event_id: &str,
    action_index: Option<usize>,
    input: &EventActionInput,
) -> Result<EventAction, OperationError> {
    if let Some(delay) = input.delay
        && (!delay.is_finite() || delay < 0.0)
    {
        return Err(single_event_action_validation_error(
            DiagnosticCode::InvalidEventActionOption,
            event_id,
            action_index,
            "delay",
            format!("Event '{event_id}' action delay must be finite and >= 0.0, got {delay}."),
        ));
    }

    if let Some(probability) = input.probability
        && (!probability.is_finite() || !(0.0..=1.0).contains(&probability))
    {
        return Err(single_event_action_validation_error(
            DiagnosticCode::InvalidEventActionOption,
            event_id,
            action_index,
            "probability",
            format!(
                "Event '{event_id}' action probability must be finite and in 0.0..=1.0, got {probability}."
            ),
        ));
    }

    let mut normalized_tags = Vec::with_capacity(input.tags.len());
    for (t_idx, raw_tag) in input.tags.iter().enumerate() {
        let trimmed = raw_tag.trim();
        if trimmed.is_empty() {
            return Err(single_event_action_validation_error(
                DiagnosticCode::InvalidEventActionOption,
                event_id,
                action_index,
                &format!("tags[{t_idx}]"),
                format!("Event '{event_id}' action tags[{t_idx}] must not be empty or whitespace."),
            ));
        }
        normalized_tags.push(trimmed.to_string());
    }

    let action_type = input.action_type.trim().to_ascii_lowercase();
    let kind = match action_type.as_str() {
        "play" => {
            let target = input.target.trim().to_string();
            ensure_non_empty_id(EntityType::Sound, &target)?;
            EventActionKind::Play { target }
        }
        "stop" => {
            let target = input.target.trim().to_string();
            ensure_non_empty_id(EntityType::Sound, &target)?;
            if let Some(fade_out) = input.fade_out
                && (!fade_out.is_finite() || fade_out < 0.0)
            {
                return Err(single_event_action_validation_error(
                    DiagnosticCode::InvalidEventActionOption,
                    event_id,
                    action_index,
                    "options.fade_out",
                    format!(
                        "Event '{event_id}' stop action fade_out must be finite and >= 0.0, got {fade_out}."
                    ),
                ));
            }

            let options = if input.allow_tail || input.fade_out.is_some() {
                Some(StopOptions {
                    allow_tail: if input.allow_tail { Some(true) } else { None },
                    fade_out: input.fade_out,
                })
            } else {
                None
            };
            EventActionKind::Stop { target, options }
        }
        "pause" => {
            let target = input.target.trim().to_string();
            ensure_non_empty_id(EntityType::Sound, &target)?;
            EventActionKind::Pause { target }
        }
        "resume" => {
            let target = input.target.trim().to_string();
            ensure_non_empty_id(EntityType::Sound, &target)?;
            EventActionKind::Resume { target }
        }
        "set_mixer_state" => {
            let snapshot_name = input
                .snapshot_name
                .as_deref()
                .unwrap_or("")
                .trim()
                .to_string();
            ensure_non_empty_id(EntityType::Snapshot, &snapshot_name)?;
            EventActionKind::SetMixerState { snapshot_name }
        }
        "add_mixer_modifier" => {
            let snapshot_name = input
                .snapshot_name
                .as_deref()
                .unwrap_or("")
                .trim()
                .to_string();
            ensure_non_empty_id(EntityType::Snapshot, &snapshot_name)?;
            let modifier_id = input
                .modifier_id
                .as_deref()
                .unwrap_or("")
                .trim()
                .to_string();
            ensure_non_empty_id(EntityType::Event, &modifier_id)?;
            if let Some(priority) = input.priority
                && !priority.is_finite()
            {
                return Err(single_event_action_validation_error(
                    DiagnosticCode::InvalidEventActionOption,
                    event_id,
                    action_index,
                    "priority",
                    format!(
                        "Event '{event_id}' add_mixer_modifier priority must be finite, got {priority}."
                    ),
                ));
            }
            EventActionKind::AddMixerModifier {
                snapshot_name,
                modifier_id,
                priority: input.priority,
            }
        }
        "remove_mixer_modifier" => {
            let modifier_id = input
                .modifier_id
                .as_deref()
                .unwrap_or("")
                .trim()
                .to_string();
            ensure_non_empty_id(EntityType::Event, &modifier_id)?;
            EventActionKind::RemoveMixerModifier { modifier_id }
        }
        "trigger_event" => {
            let target = input.target.trim().to_string();
            ensure_non_empty_id(EntityType::Event, &target)?;
            EventActionKind::TriggerEvent { target }
        }
        "load_bank" => {
            let target = input.target.trim().to_string();
            ensure_non_empty_id(EntityType::Bank, &target)?;
            EventActionKind::LoadBank { target }
        }
        "unload_bank" => {
            let target = input.target.trim().to_string();
            ensure_non_empty_id(EntityType::Bank, &target)?;
            EventActionKind::UnloadBank { target }
        }
        "cancel_pending" => {
            if input.target_tags.is_empty() {
                return Err(single_event_action_validation_error(
                    DiagnosticCode::InvalidEventActionOption,
                    event_id,
                    action_index,
                    "targetTags",
                    format!(
                        "Event '{event_id}' cancel_pending action requires at least one target tag."
                    ),
                ));
            }
            let mut normalized_target_tags = Vec::with_capacity(input.target_tags.len());
            for (t_idx, raw_tag) in input.target_tags.iter().enumerate() {
                let trimmed = raw_tag.trim();
                if trimmed.is_empty() {
                    return Err(single_event_action_validation_error(
                        DiagnosticCode::InvalidEventActionOption,
                        event_id,
                        action_index,
                        &format!("targetTags[{t_idx}]"),
                        format!(
                            "Event '{event_id}' cancel_pending targetTags[{t_idx}] must not be empty or whitespace."
                        ),
                    ));
                }
                normalized_target_tags.push(trimmed.to_string());
            }
            EventActionKind::CancelPending {
                target_tags: normalized_target_tags,
                stop_active_voices: input.stop_active_voices,
            }
        }
        "set_rtpc" => {
            let param = input.param.as_deref().unwrap_or("").trim().to_string();
            ensure_non_empty_id(EntityType::RtpcParam, &param)?;
            let Some(value) = input.value else {
                return Err(single_event_action_validation_error(
                    DiagnosticCode::InvalidEventActionOption,
                    event_id,
                    action_index,
                    "value",
                    format!("Event '{event_id}' set_rtpc action requires a finite numeric value."),
                ));
            };
            if !value.is_finite() {
                return Err(single_event_action_validation_error(
                    DiagnosticCode::InvalidEventActionOption,
                    event_id,
                    action_index,
                    "value",
                    format!(
                        "Event '{event_id}' set_rtpc action value must be finite, got {value}."
                    ),
                ));
            }
            EventActionKind::SetRtpc { param, value }
        }
        "start_loop" => {
            let target = input.target.trim().to_string();
            ensure_non_empty_id(EntityType::Sound, &target)?;
            let start_region = input
                .start_region
                .as_deref()
                .unwrap_or("")
                .trim()
                .to_string();
            if start_region.is_empty() {
                return Err(single_event_action_validation_error(
                    DiagnosticCode::EmptyIdentifier,
                    event_id,
                    action_index,
                    "startRegion",
                    format!(
                        "Event '{event_id}' start_loop action requires a non-empty startRegion."
                    ),
                ));
            }
            EventActionKind::StartLoop {
                target,
                start_region,
            }
        }
        "stop_loop" => {
            let target = input.target.trim().to_string();
            ensure_non_empty_id(EntityType::Sound, &target)?;
            EventActionKind::StopLoop { target }
        }
        "music_transition" => {
            let target = input.target.trim().to_string();
            ensure_non_empty_id(EntityType::Sound, &target)?;
            let target_region = input
                .target_region
                .as_deref()
                .unwrap_or("")
                .trim()
                .to_string();
            if target_region.is_empty() {
                return Err(single_event_action_validation_error(
                    DiagnosticCode::EmptyIdentifier,
                    event_id,
                    action_index,
                    "targetRegion",
                    format!(
                        "Event '{event_id}' music_transition action requires a non-empty targetRegion."
                    ),
                ));
            }
            let transition_region_name =
                normalize_optional_trimmed(input.transition_region_name.clone());
            let options = if let Some(ref raw_opts) = input.transition_options {
                if let Some(scenegrid::model::QuantizeType::ExactPulse { pulse_offset }) =
                    raw_opts.quantize
                    && (!pulse_offset.is_finite()
                        || pulse_offset < 0.0
                        || pulse_offset.fract() != 0.0)
                {
                    return Err(single_event_action_validation_error(
                        DiagnosticCode::InvalidQuantize,
                        event_id,
                        action_index,
                        "options.quantize.pulseOffset",
                        format!(
                            "Event '{event_id}' music_transition options.quantize.pulseOffset must be a finite non-negative integer, got {pulse_offset}."
                        ),
                    ));
                }
                if let Some(interval) = raw_opts.quantize_interval
                    && (!interval.is_finite() || interval <= 0.0)
                {
                    return Err(single_event_action_validation_error(
                        DiagnosticCode::InvalidEventActionOption,
                        event_id,
                        action_index,
                        "options.quantizeInterval",
                        format!(
                            "Event '{event_id}' music_transition options.quantizeInterval must be finite and > 0.0, got {interval}."
                        ),
                    ));
                }
                if let Some(cf) = raw_opts.crossfade_duration
                    && (!cf.is_finite() || cf < 0.0)
                {
                    return Err(single_event_action_validation_error(
                        DiagnosticCode::InvalidEventActionOption,
                        event_id,
                        action_index,
                        "options.crossfadeDuration",
                        format!(
                            "Event '{event_id}' music_transition options.crossfadeDuration must be finite and >= 0.0, got {cf}."
                        ),
                    ));
                }
                if let Some(tail) = raw_opts.tail_duration
                    && (!tail.is_finite() || tail < 0.0)
                {
                    return Err(single_event_action_validation_error(
                        DiagnosticCode::InvalidEventActionOption,
                        event_id,
                        action_index,
                        "options.tailDuration",
                        format!(
                            "Event '{event_id}' music_transition options.tailDuration must be finite and >= 0.0, got {tail}."
                        ),
                    ));
                }
                Some(MusicTransitionOptions {
                    quantize: raw_opts.quantize,
                    quantize_interval: raw_opts.quantize_interval,
                    crossfade_duration: raw_opts.crossfade_duration,
                    tail_duration: raw_opts.tail_duration,
                    interruptable: raw_opts.interruptable,
                    offset_mode: raw_opts.offset_mode,
                    blend_mode: raw_opts.blend_mode,
                })
            } else {
                None
            };
            EventActionKind::MusicTransition {
                target,
                target_region,
                transition_region_name,
                options,
            }
        }
        "play_stinger" => {
            let target = input.target.trim().to_string();
            ensure_non_empty_id(EntityType::Sound, &target)?;
            if let Some(scenegrid::model::QuantizeType::ExactPulse { pulse_offset }) =
                input.quantize
                && (!pulse_offset.is_finite() || pulse_offset < 0.0 || pulse_offset.fract() != 0.0)
            {
                return Err(single_event_action_validation_error(
                    DiagnosticCode::InvalidQuantize,
                    event_id,
                    action_index,
                    "quantize.pulseOffset",
                    format!(
                        "Event '{event_id}' play_stinger quantize.pulseOffset must be a finite non-negative integer, got {pulse_offset}."
                    ),
                ));
            }
            let reference_track_id = normalize_optional_trimmed(input.reference_track_id.clone());
            EventActionKind::PlayStinger {
                target,
                quantize: input.quantize,
                reference_track_id,
            }
        }
        other => {
            return Err(OperationError::InvalidIdentifier {
                entity_type: EntityType::Event,
                id: other.to_string(),
            });
        }
    };

    let condition = if let Some(ref raw_cond) = input.condition {
        let param = raw_cond.param.trim().to_string();
        ensure_non_empty_id(EntityType::RtpcParam, &param)?;
        if !raw_cond.value.is_finite() {
            return Err(single_event_action_validation_error(
                DiagnosticCode::InvalidEventActionOption,
                event_id,
                action_index,
                "condition.value",
                format!(
                    "Event '{event_id}' action condition.value must be finite, got {}.",
                    raw_cond.value
                ),
            ));
        }
        if let Some(hysteresis) = raw_cond.hysteresis
            && (!hysteresis.is_finite() || hysteresis < 0.0)
        {
            return Err(single_event_action_validation_error(
                DiagnosticCode::InvalidEventActionOption,
                event_id,
                action_index,
                "condition.hysteresis",
                format!(
                    "Event '{event_id}' action condition.hysteresis must be finite and >= 0.0, got {hysteresis}."
                ),
            ));
        }
        Some(EventActionCondition::new(
            param,
            raw_cond.operator,
            raw_cond.value,
            raw_cond.hysteresis,
        ))
    } else {
        None
    };

    Ok(EventAction {
        kind,
        delay: input.delay,
        probability: input.probability,
        condition,
        tags: normalized_tags,
    })
}

fn out_of_range_event_action_error(
    event_id: &str,
    action_index: usize,
    len: usize,
) -> OperationError {
    let mut report = ValidationReport::default();
    report.push_error(
        DiagnosticCode::InvalidEventActionOption,
        EntityType::Event,
        event_id,
        format!("events.{event_id}.actions[{action_index}]"),
        format!(
            "Event '{event_id}' has {len} action(s); action index {action_index} is out of range."
        ),
    );
    OperationError::ValidationFailed(report)
}

fn normalize_optional_trimmed(raw: Option<String>) -> Option<String> {
    raw.as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string)
}

fn normalize_music_edge(edge: MusicTransitionEdge) -> MusicTransitionEdge {
    MusicTransitionEdge {
        target_state: edge.target_state.trim().to_string(),
        conditions: edge
            .conditions
            .into_iter()
            .map(|c| EventActionCondition::new(c.param.trim(), c.operator, c.value, c.hysteresis))
            .collect(),
        sync_rule: edge.sync_rule,
        interruptable: edge.interruptable,
        crossfade_duration: edge.crossfade_duration,
        transition_region_name: normalize_optional_trimmed(edge.transition_region_name),
        stinger_id: normalize_optional_trimmed(edge.stinger_id),
    }
}

fn normalize_rtpc_binding(mut binding: RtpcBinding) -> RtpcBinding {
    binding.game_param = binding.game_param.trim().to_string();
    binding.send_target_bus = binding.send_target_bus.map(|s| s.trim().to_string());
    binding
}

fn refactor_rtpc_game_param(
    bindings: &mut RtpcBindings,
    prefix: &str,
    old_id: &str,
    new_id: &str,
    updated_locations: &mut Vec<String>,
) {
    for (target, binding) in bindings {
        if binding.game_param == old_id {
            binding.game_param = new_id.to_string();
            updated_locations.push(format!("{prefix}.{}.gameParam", target.as_str()));
        }
    }
}

fn refactor_rtpc_send_target_bus(
    bindings: &mut RtpcBindings,
    prefix: &str,
    old_id: &str,
    new_id: &str,
    updated_locations: &mut Vec<String>,
) {
    for (target, binding) in bindings {
        if binding.send_target_bus.as_deref() == Some(old_id) {
            binding.send_target_bus = Some(new_id.to_string());
            updated_locations.push(format!("{prefix}.{}.sendTargetBus", target.as_str()));
        }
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

fn normalize_optional_dir_setting(
    raw: Option<String>,
    field_name: &str,
    project_dir: Option<&Path>,
) -> Result<Option<String>, OperationError> {
    let Some(raw_value) = raw else {
        return Ok(None);
    };
    let mut trimmed = raw_value.trim();
    if trimmed.len() >= 2
        && ((trimmed.starts_with('"') && trimmed.ends_with('"'))
            || (trimmed.starts_with('\'') && trimmed.ends_with('\'')))
    {
        trimmed = trimmed[1..trimmed.len() - 1].trim();
    }

    if trimmed.is_empty() {
        return Ok(None);
    }

    if trimmed.chars().any(char::is_control) {
        return Err(OperationError::Io(format!(
            "{field_name} contains invalid control characters"
        )));
    }

    let resolved = export::resolve_asset_source_path(trimmed, project_dir);
    if resolved.exists() && !resolved.is_dir() {
        return Err(OperationError::Io(format!(
            "{field_name} '{trimmed}' points to a file; specify a directory path"
        )));
    }

    Ok(Some(trimmed.to_string()))
}

fn ensure_non_empty_id(entity_type: EntityType, id: &str) -> Result<(), OperationError> {
    if id.trim().is_empty() {
        return Err(OperationError::InvalidIdentifier {
            entity_type,
            id: id.to_string(),
        });
    }
    Ok(())
}

fn validate_rename_ids<'a>(
    entity_type: EntityType,
    raw_old_id: &'a str,
    raw_new_id: &'a str,
) -> Result<(&'a str, &'a str), OperationError> {
    let old_id = raw_old_id.trim();
    if old_id.is_empty() {
        return Err(OperationError::InvalidIdentifier {
            entity_type,
            id: raw_old_id.to_string(),
        });
    }
    let new_id = raw_new_id.trim();
    if new_id.is_empty() || new_id.chars().any(char::is_control) {
        return Err(OperationError::InvalidIdentifier {
            entity_type,
            id: raw_new_id.to_string(),
        });
    }
    Ok((old_id, new_id))
}

fn noop_rename_outcome(entity_type: EntityType, id: &str) -> RenameEntityOutcome {
    RenameEntityOutcome {
        entity_type,
        old_id: id.to_string(),
        new_id: id.to_string(),
        changed: false,
        updated_references: 0,
        updated_locations: Vec::new(),
    }
}

fn normalize_user_file_path(path: &Path) -> Result<PathBuf, OperationError> {
    let raw = path.to_string_lossy();
    let mut trimmed = raw.trim();
    if trimmed.len() >= 2
        && ((trimmed.starts_with('"') && trimmed.ends_with('"'))
            || (trimmed.starts_with('\'') && trimmed.ends_with('\'')))
    {
        trimmed = trimmed[1..trimmed.len() - 1].trim();
    }

    if trimmed.is_empty() {
        return Err(OperationError::Io("project file path is empty".to_string()));
    }

    if trimmed.ends_with('/') || trimmed.ends_with('\\') {
        return Err(OperationError::Io(format!(
            "'{trimmed}' is a directory path; include a .studio.json filename"
        )));
    }

    Ok(PathBuf::from(trimmed))
}

fn resolve_for_display(path: &Path) -> PathBuf {
    if path.is_absolute() {
        path.to_path_buf()
    } else if let Ok(cwd) = std::env::current_dir() {
        cwd.join(path)
    } else {
        path.to_path_buf()
    }
}

fn format_alias_preview(stem: &str, priority: ManifestPriority, chunk_is_looping: bool) -> String {
    let priority_str = match priority {
        ManifestPriority::Low => "low",
        ManifestPriority::High => "high",
    };
    if chunk_is_looping {
        format!("{{\"file\":\"{stem}\",\"priority\":\"{priority_str}\",\"isLooping\":true}}")
    } else if priority == ManifestPriority::High {
        format!("{{\"file\":\"{stem}\",\"priority\":\"high\"}}")
    } else {
        format!("\"{stem}\"")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scenegrid::CompatibilityStatus;

    #[test]
    fn initial_status_reports_local_preflight_boundary() {
        let core = StudioCore::new();
        let status = core.application_status();

        assert_eq!(status.name, "SceneGrid Studio");
        assert_eq!(status.version, env!("CARGO_PKG_VERSION"));
        assert_eq!(status.refresh_count, 0);
        assert!(status.phase_summary.contains("Milestone 1 MVP active"));
        assert!(status.phase_summary.contains("Slint desktop shell"));
        assert!(
            !status
                .phase_summary
                .contains("desktop editor UI remains deferred")
        );
        assert_eq!(
            status.scenegrid.status,
            CompatibilityStatus::LocalPreflightOnly
        );
        assert_eq!(
            status.scenegrid.status.label(),
            "Milestone 1 (local preflight; external check separate)"
        );
    }

    #[test]
    fn refresh_status_increments_counter() {
        let mut core = StudioCore::new();

        let first = core.refresh_status();
        assert_eq!(first.refresh_count, 1);

        let second = core.refresh_status();
        assert_eq!(second.refresh_count, 2);
        assert_eq!(core.application_status().refresh_count, 2);
    }
}
