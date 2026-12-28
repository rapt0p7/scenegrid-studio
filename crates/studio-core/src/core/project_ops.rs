//! Project lifecycle, file persistence, metadata, export settings, and WAV asset operations.

use std::fs;
use std::path::{Path, PathBuf};

use crate::operations::{
    ApplicationStatus, ExportConfigUpdate, OperationError, ProjectMetadataUpdate,
    WavAssetUpsertInput,
};
use crate::scenegrid;
use crate::scenegrid::export::{
    self, ExportBundle, ValidatedWavAsset, WavAssetPlan, WavPackageExportPlan,
    WavPackageExportResult,
};
use crate::scenegrid::model::{ExportPackagingMode, ExportSettings, StudioProject, WavAssetSpec};
use crate::scenegrid::validation::{self, DiagnosticCode, EntityType, ValidationReport};
use crate::scenegrid::wav;

use super::StudioCore;
use super::helpers::ensure_non_empty_id;

impl StudioCore {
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
        self.project_file_path = None;
        self.project_dir = None;
        self.reset_history_clean();
        self.active_project.insert(StudioProject::new(project_name))
    }

    /// Opens a Studio project from a JSON string and sets it active.
    pub fn open_project_from_str(&mut self, json: &str) -> Result<&StudioProject, OperationError> {
        let project: StudioProject = serde_json::from_str(json)
            .map_err(|err| OperationError::Serialization(err.to_string()))?;
        self.project_file_path = None;
        self.project_dir = None;
        self.reset_history_clean();
        Ok(self.active_project.insert(project))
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
        self.project_ref()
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
        let export_output_dir = validate_export_config_update(&update)?;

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

    pub(super) fn record_project_paths(&mut self, file_path: &Path) {
        self.project_file_path = Some(file_path.to_path_buf());
        self.project_dir = file_path.parent().map(|parent| {
            if parent.is_empty() {
                PathBuf::from(".")
            } else {
                parent.to_path_buf()
            }
        });
    }

    pub(super) fn project_ref(&self) -> Result<&StudioProject, OperationError> {
        self.active_project
            .as_ref()
            .ok_or(OperationError::NoActiveProject)
    }
}

fn validate_export_config_update(
    update: &ExportConfigUpdate,
) -> Result<Option<String>, OperationError> {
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
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string);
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
                format!("export_output_dir '{dir}' points to a file; specify a directory path."),
            );
        }
    }
    if !report.is_valid() {
        return Err(OperationError::ValidationFailed(report));
    }
    Ok(export_output_dir)
}

pub(super) fn build_wav_asset_spec(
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

fn normalize_optional_dir_setting(
    raw: Option<String>,
    field_name: &str,
    project_dir: Option<&Path>,
) -> Result<Option<String>, OperationError> {
    let Some(raw_value) = raw else {
        return Ok(None);
    };
    let trimmed = strip_surrounding_quotes(raw_value.trim());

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

fn normalize_user_file_path(path: &Path) -> Result<PathBuf, OperationError> {
    let raw = path.to_string_lossy();
    let trimmed = strip_surrounding_quotes(raw.trim());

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

fn strip_surrounding_quotes(raw: &str) -> &str {
    if raw.len() >= 2
        && ((raw.starts_with('"') && raw.ends_with('"'))
            || (raw.starts_with('\'') && raw.ends_with('\'')))
    {
        raw[1..raw.len() - 1].trim()
    } else {
        raw
    }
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
