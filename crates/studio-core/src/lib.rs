//! Pure Rust application core for SceneGrid Studio.
//!
//! This crate is intentionally independent of Slint and MCP transport details so every
//! domain operation can be invoked identically by the desktop UI, a future MCP adapter,
//! and headless unit tests.

use std::fs;
use std::path::{Path, PathBuf};

pub mod operations;
pub mod scenegrid;

use operations::{ApplicationStatus, OperationError};
use scenegrid::export::{
    self, ExportBundle, ValidatedWavAsset, WavAssetPlan, WavPackageExportPlan,
    WavPackageExportResult,
};
use scenegrid::model::{
    BankConfig, BusConfig, EventConfig, ExportPackagingMode, ExportSettings, SnapshotConfig,
    SoundConfig, StudioProject, WavAssetSpec,
};
use scenegrid::validation::{self, EntityType, ValidationReport};

/// Stateful application core shared across UI and MCP adapters.
#[derive(Debug, Default)]
pub struct StudioCore {
    refresh_count: u64,
    active_project: Option<StudioProject>,
    project_file_path: Option<PathBuf>,
    project_dir: Option<PathBuf>,
}

impl StudioCore {
    /// Creates a new `StudioCore` instance with no active project loaded.
    pub fn new() -> Self {
        Self::default()
    }

    /// Returns the current application status snapshot.
    pub fn application_status(&self) -> ApplicationStatus {
        ApplicationStatus {
            name: "SceneGrid Studio",
            version: env!("CARGO_PKG_VERSION"),
            tagline: "Authoring and export workstation for SceneGrid Console (Milestone 1 core)",
            phase_summary: "Milestone 1 compatibility core active: project model, preflight validation, WAV asset planning, and 3 export formats ready; desktop editor UI remains deferred.",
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
        let path_ref = path.as_ref();
        let content =
            fs::read_to_string(path_ref).map_err(|err| OperationError::Io(err.to_string()))?;
        self.open_project_from_str(&content)?;
        self.record_project_paths(path_ref);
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
        let path_ref = path.as_ref();
        let json = self.save_project_to_string()?;
        if let Some(parent) = path_ref.parent()
            && !parent.as_os_str().is_empty()
        {
            fs::create_dir_all(parent).map_err(|err| OperationError::Io(err.to_string()))?;
        }
        fs::write(path_ref, json).map_err(|err| OperationError::Io(err.to_string()))?;
        self.record_project_paths(path_ref);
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

    /// Returns a read-only view of the currently open project, if any.
    pub fn project(&self) -> Option<&StudioProject> {
        self.active_project.as_ref()
    }

    /// Closes the currently open project.
    pub fn close_project(&mut self) {
        self.active_project = None;
        self.project_file_path = None;
        self.project_dir = None;
    }

    /// Adds a new bus to the active project.
    pub fn add_bus(&mut self, id: impl Into<String>, bus: BusConfig) -> Result<(), OperationError> {
        let id = id.into();
        ensure_non_empty_id(EntityType::Bus, &id)?;
        let project = self.project_mut()?;
        if project.buses.contains_key(&id) {
            return Err(OperationError::EntityAlreadyExists {
                entity_type: EntityType::Bus,
                id,
            });
        }
        project.buses.insert(id, bus);
        Ok(())
    }

    /// Updates an existing bus in the active project.
    pub fn update_bus(&mut self, id: &str, bus: BusConfig) -> Result<(), OperationError> {
        let project = self.project_mut()?;
        let slot = project
            .buses
            .get_mut(id)
            .ok_or_else(|| OperationError::EntityNotFound {
                entity_type: EntityType::Bus,
                id: id.to_string(),
            })?;
        *slot = bus;
        Ok(())
    }

    /// Removes an existing bus from the active project.
    pub fn remove_bus(&mut self, id: &str) -> Result<BusConfig, OperationError> {
        let project = self.project_mut()?;
        project
            .buses
            .remove(id)
            .ok_or_else(|| OperationError::EntityNotFound {
                entity_type: EntityType::Bus,
                id: id.to_string(),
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
        let project = self.project_mut()?;
        if project.sounds.contains_key(&id) {
            return Err(OperationError::EntityAlreadyExists {
                entity_type: EntityType::Sound,
                id,
            });
        }
        project.sounds.insert(id, sound);
        Ok(())
    }

    /// Updates an existing sound in the active project.
    pub fn update_sound(&mut self, id: &str, sound: SoundConfig) -> Result<(), OperationError> {
        let project = self.project_mut()?;
        let slot = project
            .sounds
            .get_mut(id)
            .ok_or_else(|| OperationError::EntityNotFound {
                entity_type: EntityType::Sound,
                id: id.to_string(),
            })?;
        *slot = sound;
        Ok(())
    }

    /// Removes an existing sound from the active project.
    pub fn remove_sound(&mut self, id: &str) -> Result<SoundConfig, OperationError> {
        let project = self.project_mut()?;
        project
            .sounds
            .remove(id)
            .ok_or_else(|| OperationError::EntityNotFound {
                entity_type: EntityType::Sound,
                id: id.to_string(),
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
        let project = self.project_mut()?;
        if project.banks.contains_key(&id) {
            return Err(OperationError::EntityAlreadyExists {
                entity_type: EntityType::Bank,
                id,
            });
        }
        project.banks.insert(id, bank);
        Ok(())
    }

    /// Updates an existing bank in the active project.
    pub fn update_bank(&mut self, id: &str, bank: BankConfig) -> Result<(), OperationError> {
        let project = self.project_mut()?;
        let slot = project
            .banks
            .get_mut(id)
            .ok_or_else(|| OperationError::EntityNotFound {
                entity_type: EntityType::Bank,
                id: id.to_string(),
            })?;
        *slot = bank;
        Ok(())
    }

    /// Removes an existing bank from the active project.
    pub fn remove_bank(&mut self, id: &str) -> Result<BankConfig, OperationError> {
        let project = self.project_mut()?;
        project
            .banks
            .remove(id)
            .ok_or_else(|| OperationError::EntityNotFound {
                entity_type: EntityType::Bank,
                id: id.to_string(),
            })
    }

    /// Assigns an existing sound ID to an existing bank if not already listed there.
    pub fn assign_sound_to_bank(
        &mut self,
        bank_id: &str,
        sound_id: &str,
    ) -> Result<(), OperationError> {
        let project = self.project_mut()?;
        if !project.sounds.contains_key(sound_id) {
            return Err(OperationError::EntityNotFound {
                entity_type: EntityType::Sound,
                id: sound_id.to_string(),
            });
        }
        let bank =
            project
                .banks
                .get_mut(bank_id)
                .ok_or_else(|| OperationError::EntityNotFound {
                    entity_type: EntityType::Bank,
                    id: bank_id.to_string(),
                })?;
        if !bank.sounds.iter().any(|existing| existing == sound_id) {
            bank.sounds.push(sound_id.to_string());
        }
        Ok(())
    }

    /// Adds a new snapshot to the active project.
    pub fn add_snapshot(
        &mut self,
        id: impl Into<String>,
        snapshot: SnapshotConfig,
    ) -> Result<(), OperationError> {
        let id = id.into();
        ensure_non_empty_id(EntityType::Snapshot, &id)?;
        let project = self.project_mut()?;
        if project.snapshots.contains_key(&id) {
            return Err(OperationError::EntityAlreadyExists {
                entity_type: EntityType::Snapshot,
                id,
            });
        }
        project.snapshots.insert(id, snapshot);
        Ok(())
    }

    /// Updates an existing snapshot in the active project.
    pub fn update_snapshot(
        &mut self,
        id: &str,
        snapshot: SnapshotConfig,
    ) -> Result<(), OperationError> {
        let project = self.project_mut()?;
        let slot = project
            .snapshots
            .get_mut(id)
            .ok_or_else(|| OperationError::EntityNotFound {
                entity_type: EntityType::Snapshot,
                id: id.to_string(),
            })?;
        *slot = snapshot;
        Ok(())
    }

    /// Removes an existing snapshot from the active project.
    pub fn remove_snapshot(&mut self, id: &str) -> Result<SnapshotConfig, OperationError> {
        let project = self.project_mut()?;
        project
            .snapshots
            .remove(id)
            .ok_or_else(|| OperationError::EntityNotFound {
                entity_type: EntityType::Snapshot,
                id: id.to_string(),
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
        let project = self.project_mut()?;
        if project.events.contains_key(&id) {
            return Err(OperationError::EntityAlreadyExists {
                entity_type: EntityType::Event,
                id,
            });
        }
        project.events.insert(id, event);
        Ok(())
    }

    /// Updates an existing event in the active project.
    pub fn update_event(&mut self, id: &str, event: EventConfig) -> Result<(), OperationError> {
        let project = self.project_mut()?;
        let slot = project
            .events
            .get_mut(id)
            .ok_or_else(|| OperationError::EntityNotFound {
                entity_type: EntityType::Event,
                id: id.to_string(),
            })?;
        *slot = event;
        Ok(())
    }

    /// Removes an existing event from the active project.
    pub fn remove_event(&mut self, id: &str) -> Result<EventConfig, OperationError> {
        let project = self.project_mut()?;
        project
            .events
            .remove(id)
            .ok_or_else(|| OperationError::EntityNotFound {
                entity_type: EntityType::Event,
                id: id.to_string(),
            })
    }

    /// Registers a new WAV asset metadata entry keyed by its `stem`.
    pub fn add_wav_asset(&mut self, spec: WavAssetSpec) -> Result<(), OperationError> {
        ensure_non_empty_id(EntityType::Asset, &spec.stem)?;
        let project = self.project_mut()?;
        if project.assets.contains_key(&spec.stem) {
            return Err(OperationError::EntityAlreadyExists {
                entity_type: EntityType::Asset,
                id: spec.stem,
            });
        }
        project.assets.insert(spec.stem.clone(), spec);
        Ok(())
    }

    /// Updates an existing WAV asset metadata entry.
    pub fn update_wav_asset(
        &mut self,
        stem: &str,
        spec: WavAssetSpec,
    ) -> Result<(), OperationError> {
        let project = self.project_mut()?;
        let slot = project
            .assets
            .get_mut(stem)
            .ok_or_else(|| OperationError::EntityNotFound {
                entity_type: EntityType::Asset,
                id: stem.to_string(),
            })?;
        *slot = spec;
        Ok(())
    }

    /// Removes an existing WAV asset metadata entry.
    pub fn remove_wav_asset(&mut self, stem: &str) -> Result<WavAssetSpec, OperationError> {
        let project = self.project_mut()?;
        project
            .assets
            .remove(stem)
            .ok_or_else(|| OperationError::EntityNotFound {
                entity_type: EntityType::Asset,
                id: stem.to_string(),
            })
    }

    /// Sets the export packaging mode on the active project.
    pub fn set_export_packaging_mode(
        &mut self,
        mode: ExportPackagingMode,
    ) -> Result<(), OperationError> {
        let project = self.project_mut()?;
        project.export_settings.packaging_mode = mode;
        Ok(())
    }

    /// Replaces the export settings on the active project.
    pub fn set_export_settings(&mut self, settings: ExportSettings) -> Result<(), OperationError> {
        let project = self.project_mut()?;
        project.export_settings = settings;
        Ok(())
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

    fn record_project_paths(&mut self, file_path: &Path) {
        self.project_file_path = Some(file_path.to_path_buf());
        self.project_dir = file_path.parent().map(|parent| {
            if parent.as_os_str().is_empty() {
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

    fn project_mut(&mut self) -> Result<&mut StudioProject, OperationError> {
        self.active_project
            .as_mut()
            .ok_or(OperationError::NoActiveProject)
    }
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
