//! Lifecycle, metadata, and undo/redo history tool dispatch handlers.

use serde::Deserialize;
use serde_json::{Value, json};

use studio_core::operations::ProjectMetadataUpdate;

use super::args::{ApplicationStatusView, EmptyArgs, PathArg, parse_args, to_json_value};
use super::{DispatchOutcome, McpToolDispatcher};
use crate::error::McpToolError;

impl McpToolDispatcher {
    pub(super) fn dispatch_project(&mut self, name: &str, arguments: Value) -> DispatchOutcome {
        let res = match name {
            "get_application_status" => self.handle_get_application_status(name, arguments),
            "create_project" => self.handle_create_project(name, arguments),
            "open_project_file" => self.handle_open_project_file(name, arguments),
            "save_project_file" => self.handle_save_project_file(name, arguments),
            "save_active_project" => self.handle_save_active_project(name, arguments),
            "close_project" => self.handle_close_project(name, arguments),
            "get_project_snapshot" => self.handle_get_project_snapshot(name, arguments),
            "update_project_metadata" => self.handle_update_project_metadata(name, arguments),
            "get_history_state" => self.handle_get_history_state(name, arguments),
            "undo" => self.handle_undo(name, arguments),
            "redo" => self.handle_redo(name, arguments),
            _ => return DispatchOutcome::NotHandled(arguments),
        };
        DispatchOutcome::Handled(res)
    }

    fn handle_get_application_status(
        &mut self,
        name: &str,
        arguments: Value,
    ) -> Result<Value, McpToolError> {
        let args: GetApplicationStatusArgs = parse_args(name, arguments)?;
        let status = if args.refresh {
            self.core.refresh_status()
        } else {
            self.core.application_status()
        };
        to_json_value(ApplicationStatusView::from_core(status))
    }

    fn handle_create_project(
        &mut self,
        name: &str,
        arguments: Value,
    ) -> Result<Value, McpToolError> {
        let args: CreateProjectArgs = parse_args(name, arguments)?;
        self.core.create_project(&args.project_name);
        self.core.set_project_dir(self.boundary.display_root());
        to_json_value(self.core.project_snapshot_view()?)
    }

    fn handle_open_project_file(
        &mut self,
        name: &str,
        arguments: Value,
    ) -> Result<Value, McpToolError> {
        let args: PathArg = parse_args(name, arguments)?;
        let resolved = self.boundary.resolve_existing_path(&args.path)?;
        self.core.open_project_file(&resolved)?;
        to_json_value(self.core.project_snapshot_view()?)
    }

    fn handle_save_project_file(
        &mut self,
        name: &str,
        arguments: Value,
    ) -> Result<Value, McpToolError> {
        let args: PathArg = parse_args(name, arguments)?;
        let resolved = self.boundary.resolve_target_path(&args.path)?;
        self.core.save_project_file(&resolved)?;
        Ok(json!({
            "saved_path": resolved.to_string_lossy(),
            "history": self.core.history_state(),
        }))
    }

    fn handle_save_active_project(
        &mut self,
        name: &str,
        arguments: Value,
    ) -> Result<Value, McpToolError> {
        let _: EmptyArgs = parse_args(name, arguments)?;
        if let Some(existing) = self.core.project_file_path() {
            self.boundary.resolve_target_path(existing)?;
        }
        let saved = self.core.save_active_project()?;
        Ok(json!({
            "saved_path": saved.to_string_lossy(),
            "history": self.core.history_state(),
        }))
    }

    fn handle_close_project(
        &mut self,
        name: &str,
        arguments: Value,
    ) -> Result<Value, McpToolError> {
        let _: EmptyArgs = parse_args(name, arguments)?;
        let had_active_project = self.core.project().is_some();
        self.core.close_project();
        Ok(json!({
            "closed": true,
            "had_active_project": had_active_project,
        }))
    }

    fn handle_get_project_snapshot(
        &self,
        name: &str,
        arguments: Value,
    ) -> Result<Value, McpToolError> {
        let _: EmptyArgs = parse_args(name, arguments)?;
        to_json_value(self.core.project_snapshot_view()?)
    }

    fn handle_update_project_metadata(
        &mut self,
        name: &str,
        arguments: Value,
    ) -> Result<Value, McpToolError> {
        let args: UpdateProjectMetadataArgs = parse_args(name, arguments)?;
        self.verify_optional_workspace_path(args.source_wav_dir.as_deref())?;
        self.verify_optional_workspace_path(args.export_output_dir.as_deref())?;
        self.core.update_project_metadata(ProjectMetadataUpdate {
            project_name: args.project_name,
            target_console_version: args.target_console_version,
            target_console_commit: args.target_console_commit,
            source_wav_dir: args.source_wav_dir,
            export_output_dir: args.export_output_dir,
        })?;
        to_json_value(self.core.project_snapshot_view()?.summary)
    }

    fn handle_get_history_state(
        &self,
        name: &str,
        arguments: Value,
    ) -> Result<Value, McpToolError> {
        let _: EmptyArgs = parse_args(name, arguments)?;
        to_json_value(self.core.history_state())
    }

    fn handle_undo(&mut self, name: &str, arguments: Value) -> Result<Value, McpToolError> {
        let _: EmptyArgs = parse_args(name, arguments)?;
        to_json_value(self.core.undo()?)
    }

    fn handle_redo(&mut self, name: &str, arguments: Value) -> Result<Value, McpToolError> {
        let _: EmptyArgs = parse_args(name, arguments)?;
        to_json_value(self.core.redo()?)
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct GetApplicationStatusArgs {
    #[serde(default)]
    refresh: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CreateProjectArgs {
    project_name: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct UpdateProjectMetadataArgs {
    project_name: String,
    target_console_version: String,
    #[serde(default)]
    target_console_commit: Option<String>,
    #[serde(default)]
    source_wav_dir: Option<String>,
    #[serde(default)]
    export_output_dir: Option<String>,
}
