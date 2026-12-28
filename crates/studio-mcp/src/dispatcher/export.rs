//! Preflight validation, export configuration, dry-run planning, and package export handlers.

use std::path::PathBuf;

use serde::Deserialize;
use serde_json::{Value, json};

use studio_core::operations::{ExportConfigUpdate, OperationError, PackagingModeOption};

use super::args::{EmptyArgs, parse_args, to_json_value};
use super::{DispatchOutcome, McpToolDispatcher};
use crate::error::McpToolError;

impl McpToolDispatcher {
    pub(super) fn dispatch_export(&mut self, name: &str, arguments: Value) -> DispatchOutcome {
        let res = match name {
            "preflight_diagnostics" => self.handle_preflight_diagnostics(name, arguments),
            "update_export_config" => self.handle_update_export_config(name, arguments),
            "plan_wav_package_export" => self.handle_plan_wav_package_export(name, arguments),
            "export_wav_package" => self.handle_export_wav_package(name, arguments),
            _ => return DispatchOutcome::NotHandled(arguments),
        };
        DispatchOutcome::Handled(res)
    }

    fn handle_preflight_diagnostics(
        &self,
        name: &str,
        arguments: Value,
    ) -> Result<Value, McpToolError> {
        let _: EmptyArgs = parse_args(name, arguments)?;
        let diagnostics = self.core.preflight_diagnostics_view()?;
        let error_count = diagnostics.iter().filter(|d| d.severity == "error").count();
        let warning_count = diagnostics
            .iter()
            .filter(|d| d.severity == "warning")
            .count();
        Ok(json!({
            "is_valid": error_count == 0,
            "error_count": error_count,
            "warning_count": warning_count,
            "diagnostics": diagnostics,
        }))
    }

    fn handle_update_export_config(
        &mut self,
        name: &str,
        arguments: Value,
    ) -> Result<Value, McpToolError> {
        let args: UpdateExportConfigArgs = parse_args(name, arguments)?;
        self.verify_optional_workspace_path(args.export_output_dir.as_deref())?;
        self.core.update_export_config(ExportConfigUpdate {
            packaging_mode: args.packaging_mode,
            asset_base_url: args.asset_base_url,
            emit_bank_id: args.emit_bank_id,
            emit_cli_handoff: args.emit_cli_handoff,
            emit_registry_augmentation: args.emit_registry_augmentation,
            export_output_dir: args.export_output_dir,
            ram_quota_mb: args.ram_quota_mb,
            global_voice_limit: args.global_voice_limit,
            seed: args.seed,
        })?;
        to_json_value(self.core.project_snapshot_view()?.summary)
    }

    fn handle_plan_wav_package_export(
        &self,
        name: &str,
        arguments: Value,
    ) -> Result<Value, McpToolError> {
        let args: ExportDirArg = parse_args(name, arguments)?;
        let resolved_out = self.resolve_package_export_dir(name, args.output_dir)?;
        self.verify_project_asset_sources_in_workspace()?;
        to_json_value(self.core.plan_wav_package_preview(&resolved_out)?)
    }

    fn handle_export_wav_package(
        &self,
        name: &str,
        arguments: Value,
    ) -> Result<Value, McpToolError> {
        let args: ExportDirArg = parse_args(name, arguments)?;
        let resolved_out = self.resolve_package_export_dir(name, args.output_dir)?;
        self.verify_project_asset_sources_in_workspace()?;
        to_json_value(self.core.export_wav_package_view(&resolved_out)?)
    }

    fn resolve_package_export_dir(
        &self,
        tool: &str,
        explicit_output_dir: Option<String>,
    ) -> Result<PathBuf, McpToolError> {
        if let Some(raw) = explicit_output_dir
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            let resolved = self.boundary.resolve_export_dir(raw)?;
            if self.core.project().is_none() {
                return Err(OperationError::NoActiveProject.into());
            }
            return Ok(resolved);
        }

        let project = self.core.project().ok_or(OperationError::NoActiveProject)?;
        let configured = project
            .metadata
            .project_paths
            .export_output_dir
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| McpToolError::InvalidArguments {
                tool: tool.to_string(),
                message: "output_dir is required when project export_output_dir is not configured"
                    .to_string(),
            })?;
        self.boundary.resolve_export_dir(configured)
    }

    fn verify_project_asset_sources_in_workspace(&self) -> Result<(), McpToolError> {
        let project = self.core.project().ok_or(OperationError::NoActiveProject)?;
        let base_dir = self.active_base_dir();
        for spec in project.assets.values() {
            if let Some(source_path) = spec
                .source_path
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                self.boundary
                    .resolve_target_path_from(&base_dir, source_path)?;
            }
        }
        Ok(())
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct UpdateExportConfigArgs {
    packaging_mode: PackagingModeOption,
    asset_base_url: String,
    #[serde(default)]
    emit_bank_id: bool,
    #[serde(default)]
    emit_cli_handoff: bool,
    #[serde(default)]
    emit_registry_augmentation: bool,
    #[serde(default)]
    export_output_dir: Option<String>,
    #[serde(default)]
    ram_quota_mb: Option<f64>,
    #[serde(default)]
    global_voice_limit: Option<u32>,
    #[serde(default)]
    seed: Option<u64>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ExportDirArg {
    #[serde(default)]
    output_dir: Option<String>,
}
