//! Global RTPC parameter and inline binding tool dispatch handlers.

use serde::Deserialize;
use serde_json::{Value, json};

use studio_core::operations::{RtpcBinding, RtpcParamUpsertInput, RtpcTargetProperty};

use super::args::{IdArg, RenameEntityArgs, parse_args, rename_outcome_json};
use super::{DispatchOutcome, McpToolDispatcher};
use crate::error::McpToolError;

impl McpToolDispatcher {
    pub(super) fn dispatch_rtpc(&mut self, name: &str, arguments: Value) -> DispatchOutcome {
        let pending = match self.dispatch_rtpc_params(name, arguments) {
            DispatchOutcome::Handled(res) => return DispatchOutcome::Handled(res),
            DispatchOutcome::NotHandled(val) => val,
        };
        self.dispatch_rtpc_bindings(name, pending)
    }

    fn dispatch_rtpc_params(&mut self, name: &str, arguments: Value) -> DispatchOutcome {
        let res = match name {
            "upsert_rtpc_param" => self.handle_upsert_rtpc_param(name, arguments),
            "rename_rtpc" => self.handle_rename_rtpc(name, arguments),
            "remove_rtpc_param" => self.handle_remove_rtpc_param(name, arguments),
            _ => return DispatchOutcome::NotHandled(arguments),
        };
        DispatchOutcome::Handled(res)
    }

    fn dispatch_rtpc_bindings(&mut self, name: &str, arguments: Value) -> DispatchOutcome {
        let res = match name {
            "upsert_bus_rtpc_binding" => self.handle_upsert_bus_rtpc_binding(name, arguments),
            "remove_bus_rtpc_binding" => self.handle_remove_bus_rtpc_binding(name, arguments),
            "upsert_snapshot_bus_rtpc_binding" => {
                self.handle_upsert_snapshot_bus_rtpc_binding(name, arguments)
            }
            "remove_snapshot_bus_rtpc_binding" => {
                self.handle_remove_snapshot_bus_rtpc_binding(name, arguments)
            }
            "upsert_sound_rtpc_binding" => self.handle_upsert_sound_rtpc_binding(name, arguments),
            "remove_sound_rtpc_binding" => self.handle_remove_sound_rtpc_binding(name, arguments),
            _ => return DispatchOutcome::NotHandled(arguments),
        };
        DispatchOutcome::Handled(res)
    }

    fn handle_upsert_rtpc_param(
        &mut self,
        name: &str,
        arguments: Value,
    ) -> Result<Value, McpToolError> {
        let args: UpsertRtpcParamArgs = parse_args(name, arguments)?;
        let id = args.id.trim().to_string();
        self.core
            .upsert_rtpc_param_from_input(RtpcParamUpsertInput {
                id: args.id,
                default_value: args.default_value,
                attack: args.attack,
                release: args.release,
            })?;
        Ok(json!({
            "id": id,
            "history": self.core.history_state(),
        }))
    }

    fn handle_rename_rtpc(&mut self, name: &str, arguments: Value) -> Result<Value, McpToolError> {
        let args: RenameEntityArgs = parse_args(name, arguments)?;
        let outcome = self.core.rename_rtpc(&args.old_id, &args.new_id)?;
        Ok(rename_outcome_json(outcome, self.core.history_state()))
    }

    fn handle_remove_rtpc_param(
        &mut self,
        name: &str,
        arguments: Value,
    ) -> Result<Value, McpToolError> {
        let args: IdArg = parse_args(name, arguments)?;
        let id = args.id.trim().to_string();
        let removed = self.core.remove_rtpc_param(&args.id)?;
        Ok(json!({
            "id": id,
            "removed": removed,
            "history": self.core.history_state(),
        }))
    }

    fn handle_upsert_bus_rtpc_binding(
        &mut self,
        name: &str,
        arguments: Value,
    ) -> Result<Value, McpToolError> {
        let args: UpsertBusRtpcBindingArgs = parse_args(name, arguments)?;
        let bus_id = args.bus_id.trim().to_string();
        self.core
            .upsert_bus_rtpc_binding(&args.bus_id, args.target, args.binding)?;
        Ok(json!({
            "bus_id": bus_id,
            "target": args.target.as_str(),
            "history": self.core.history_state(),
        }))
    }

    fn handle_remove_bus_rtpc_binding(
        &mut self,
        name: &str,
        arguments: Value,
    ) -> Result<Value, McpToolError> {
        let args: RemoveBusRtpcBindingArgs = parse_args(name, arguments)?;
        let removed = self
            .core
            .remove_bus_rtpc_binding(&args.bus_id, args.target)?;
        Ok(json!({
            "bus_id": args.bus_id.trim(),
            "target": args.target.as_str(),
            "removed": removed,
            "history": self.core.history_state(),
        }))
    }

    fn handle_upsert_snapshot_bus_rtpc_binding(
        &mut self,
        name: &str,
        arguments: Value,
    ) -> Result<Value, McpToolError> {
        let args: UpsertSnapshotBusRtpcBindingArgs = parse_args(name, arguments)?;
        let snapshot_id = args.snapshot_id.trim().to_string();
        let bus_id = args.bus_id.trim().to_string();
        self.core.upsert_snapshot_bus_rtpc_binding(
            &args.snapshot_id,
            &args.bus_id,
            args.target,
            args.binding,
        )?;
        Ok(json!({
            "snapshot_id": snapshot_id,
            "bus_id": bus_id,
            "target": args.target.as_str(),
            "history": self.core.history_state(),
        }))
    }

    fn handle_remove_snapshot_bus_rtpc_binding(
        &mut self,
        name: &str,
        arguments: Value,
    ) -> Result<Value, McpToolError> {
        let args: RemoveSnapshotBusRtpcBindingArgs = parse_args(name, arguments)?;
        let removed = self.core.remove_snapshot_bus_rtpc_binding(
            &args.snapshot_id,
            &args.bus_id,
            args.target,
        )?;
        Ok(json!({
            "snapshot_id": args.snapshot_id.trim(),
            "bus_id": args.bus_id.trim(),
            "target": args.target.as_str(),
            "removed": removed,
            "history": self.core.history_state(),
        }))
    }

    fn handle_upsert_sound_rtpc_binding(
        &mut self,
        name: &str,
        arguments: Value,
    ) -> Result<Value, McpToolError> {
        let args: UpsertSoundRtpcBindingArgs = parse_args(name, arguments)?;
        let sound_id = args.sound_id.trim().to_string();
        self.core
            .upsert_sound_rtpc_binding(&args.sound_id, args.target, args.binding)?;
        Ok(json!({
            "sound_id": sound_id,
            "target": args.target.as_str(),
            "history": self.core.history_state(),
        }))
    }

    fn handle_remove_sound_rtpc_binding(
        &mut self,
        name: &str,
        arguments: Value,
    ) -> Result<Value, McpToolError> {
        let args: RemoveSoundRtpcBindingArgs = parse_args(name, arguments)?;
        let removed = self
            .core
            .remove_sound_rtpc_binding(&args.sound_id, args.target)?;
        Ok(json!({
            "sound_id": args.sound_id.trim(),
            "target": args.target.as_str(),
            "removed": removed,
            "history": self.core.history_state(),
        }))
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct UpsertRtpcParamArgs {
    id: String,
    #[serde(default)]
    default_value: Option<f64>,
    #[serde(default)]
    attack: Option<f64>,
    #[serde(default)]
    release: Option<f64>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct UpsertBusRtpcBindingArgs {
    bus_id: String,
    target: RtpcTargetProperty,
    binding: RtpcBinding,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RemoveBusRtpcBindingArgs {
    bus_id: String,
    target: RtpcTargetProperty,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct UpsertSnapshotBusRtpcBindingArgs {
    snapshot_id: String,
    bus_id: String,
    target: RtpcTargetProperty,
    binding: RtpcBinding,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RemoveSnapshotBusRtpcBindingArgs {
    snapshot_id: String,
    bus_id: String,
    target: RtpcTargetProperty,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct UpsertSoundRtpcBindingArgs {
    sound_id: String,
    target: RtpcTargetProperty,
    binding: RtpcBinding,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RemoveSoundRtpcBindingArgs {
    sound_id: String,
    target: RtpcTargetProperty,
}
