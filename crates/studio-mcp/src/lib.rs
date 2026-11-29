//! Boundary crate for future Model Context Protocol (MCP) integration.
//!
//! No MCP server, protocol framing, or network transport is implemented in this phase.
//! This crate depends only on `studio-core` (never on Slint or `scenegrid-studio`) so
//! future MCP tool handlers invoke the exact same application operations as the desktop UI.

use std::path::Path;

use studio_core::StudioCore;
use studio_core::operations::{ApplicationStatus, OperationError};
use studio_core::scenegrid::export::{
    ExportBundle, ValidatedWavAsset, WavAssetPlan, WavPackageExportPlan, WavPackageExportResult,
};
use studio_core::scenegrid::model::{ExportPackagingMode, StudioProject};
use studio_core::scenegrid::validation::ValidationReport;

/// Adapter boundary through which future MCP tool handlers will call `StudioCore`.
pub struct McpAdapter<'a> {
    core: &'a mut StudioCore,
}

impl<'a> McpAdapter<'a> {
    /// Wraps a mutable reference to `StudioCore`.
    pub fn new(core: &'a mut StudioCore) -> Self {
        Self { core }
    }

    /// Reads the current application status via `StudioCore`.
    pub fn application_status(&self) -> ApplicationStatus {
        self.core.application_status()
    }

    /// Invokes `StudioCore::refresh_status` on behalf of a future MCP tool call.
    pub fn refresh_status(&mut self) -> ApplicationStatus {
        self.core.refresh_status()
    }

    /// Creates a new active Studio project via `StudioCore`.
    pub fn create_project(&mut self, project_name: impl Into<String>) -> &StudioProject {
        self.core.create_project(project_name)
    }

    /// Opens a Studio project from JSON via `StudioCore`.
    pub fn open_project_from_str(&mut self, json: &str) -> Result<&StudioProject, OperationError> {
        self.core.open_project_from_str(json)
    }

    /// Saves the active Studio project JSON via `StudioCore`.
    pub fn save_project_to_string(&self) -> Result<String, OperationError> {
        self.core.save_project_to_string()
    }

    /// Sets the export packaging mode via `StudioCore`.
    pub fn set_export_packaging_mode(
        &mut self,
        mode: ExportPackagingMode,
    ) -> Result<(), OperationError> {
        self.core.set_export_packaging_mode(mode)
    }

    /// Runs Milestone 1 preflight validation via `StudioCore`.
    pub fn preflight_validate(&self) -> Result<ValidationReport, OperationError> {
        self.core.preflight_validate()
    }

    /// Plans deterministic WAV assets via `StudioCore`.
    pub fn plan_wav_assets(&self) -> Result<WavAssetPlan, OperationError> {
        self.core.plan_wav_assets()
    }

    /// Exports the active project via `StudioCore`.
    pub fn export_project(&self) -> Result<ExportBundle, OperationError> {
        self.core.export_project()
    }

    /// Validates an authored WAV asset on disk via `StudioCore`.
    pub fn validate_wav_asset(&self, stem: &str) -> Result<ValidatedWavAsset, OperationError> {
        self.core.validate_wav_asset(stem)
    }

    /// Builds a dry-run WAV package export plan via `StudioCore`.
    pub fn plan_wav_package_export(
        &self,
        output_dir: impl AsRef<Path>,
    ) -> Result<WavPackageExportPlan, OperationError> {
        self.core.plan_wav_package_export(output_dir)
    }

    /// Executes an atomic WAV package export via `StudioCore`.
    pub fn export_wav_package(
        &self,
        output_dir: impl AsRef<Path>,
    ) -> Result<WavPackageExportResult, OperationError> {
        self.core.export_wav_package(output_dir)
    }

    /// Reports the current MCP transport state.
    pub const fn transport_status() -> &'static str {
        "Not implemented (adapter boundary only)"
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use studio_core::scenegrid::model::{BankConfig, BusConfig, SoundConfig, WavAssetSpec};

    #[test]
    fn mcp_adapter_delegates_to_same_core_operations() {
        let mut core = StudioCore::new();
        let expected_initial = core.application_status();

        {
            let mut adapter = McpAdapter::new(&mut core);
            assert_eq!(adapter.application_status(), expected_initial);

            let refreshed = adapter.refresh_status();
            assert_eq!(refreshed.refresh_count, 1);
        }

        assert_eq!(core.application_status().refresh_count, 1);
        assert_eq!(
            McpAdapter::transport_status(),
            "Not implemented (adapter boundary only)"
        );
    }

    #[test]
    fn mcp_adapter_delegates_project_validation_and_export() {
        let mut core = StudioCore::new();
        core.create_project("mcp-roundtrip");
        core.add_bus("master", BusConfig::new(1.0)).unwrap();
        core.add_wav_asset(WavAssetSpec::new("ping", 1.0, 1, 48_000))
            .unwrap();
        core.add_sound("ping", SoundConfig::leaf("master", "ping"))
            .unwrap();
        core.add_bank("core", BankConfig::new(vec!["ping".to_string()]))
            .unwrap();

        let direct_export = core.export_project().unwrap();

        let adapter = McpAdapter::new(&mut core);
        let report = adapter.preflight_validate().unwrap();
        assert!(report.is_valid());

        let plan = adapter.plan_wav_assets().unwrap();
        assert_eq!(plan.assets.len(), 1);
        assert_eq!(plan.assets[0].relative_path, "assets/ping.wav");

        let mcp_export = adapter.export_project().unwrap();
        assert_eq!(mcp_export, direct_export);
    }

    #[test]
    fn mcp_adapter_delegates_wav_package_validation_and_planning() {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let tmp_dir = std::env::temp_dir().join(format!(
            "scenegrid-studio-mcp-wav-{}-{nanos}",
            std::process::id()
        ));
        std::fs::create_dir_all(&tmp_dir).unwrap();

        let mut wav = Vec::new();
        let data_bytes = 48_000u32 * 2;
        wav.extend_from_slice(b"RIFF");
        wav.extend_from_slice(&(4 + 24 + 8 + data_bytes).to_le_bytes());
        wav.extend_from_slice(b"WAVE");
        wav.extend_from_slice(b"fmt ");
        wav.extend_from_slice(&16u32.to_le_bytes());
        wav.extend_from_slice(&1u16.to_le_bytes());
        wav.extend_from_slice(&1u16.to_le_bytes());
        wav.extend_from_slice(&48_000u32.to_le_bytes());
        wav.extend_from_slice(&96_000u32.to_le_bytes());
        wav.extend_from_slice(&2u16.to_le_bytes());
        wav.extend_from_slice(&16u16.to_le_bytes());
        wav.extend_from_slice(b"data");
        wav.extend_from_slice(&data_bytes.to_le_bytes());
        wav.resize(wav.len() + data_bytes as usize, 0u8);
        std::fs::write(tmp_dir.join("ping.wav"), wav).unwrap();

        let mut core = StudioCore::new();
        core.create_project("mcp-wav");
        core.set_project_dir(&tmp_dir);
        core.add_bus("master", BusConfig::new(1.0)).unwrap();
        core.add_wav_asset(WavAssetSpec::with_source(
            "ping", "ping.wav", 1.0, 1, 48_000,
        ))
        .unwrap();
        core.add_sound("ping", SoundConfig::leaf("master", "ping"))
            .unwrap();
        core.add_bank("core", BankConfig::new(vec!["ping".to_string()]))
            .unwrap();

        let export_out = tmp_dir.join("out");
        let direct_plan = core.plan_wav_package_export(&export_out).unwrap();
        let adapter = McpAdapter::new(&mut core);
        assert_eq!(
            adapter.validate_wav_asset("ping").unwrap().sample_frames,
            48_000
        );
        assert_eq!(
            adapter.plan_wav_package_export(&export_out).unwrap(),
            direct_plan
        );
        let result = adapter.export_wav_package(&export_out).unwrap();
        assert!(export_out.join("assets/ping.wav").is_file());
        assert_eq!(result.copied_wavs.len(), 1);

        let _ = std::fs::remove_dir_all(&tmp_dir);
    }
}
