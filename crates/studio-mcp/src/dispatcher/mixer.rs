//! Mixer bus, bank, and snapshot tool dispatch handlers.

use std::collections::BTreeMap;

use serde::Deserialize;
use serde_json::{Value, json};

use studio_core::operations::{
    BankUpsertInput, BusFilterConfig, BusSidechainConfig, BusUpsertInput, SnapshotBusGainInput,
    SnapshotBusOverrideInput, SnapshotFilterOverride, SnapshotSendOverride,
};

use super::args::{IdArg, RenameEntityArgs, parse_args, rename_outcome_json};
use super::{DispatchOutcome, McpToolDispatcher};
use crate::error::McpToolError;

impl McpToolDispatcher {
    pub(super) fn dispatch_mixer(&mut self, name: &str, arguments: Value) -> DispatchOutcome {
        let pending = match self.dispatch_buses(name, arguments) {
            DispatchOutcome::Handled(res) => return DispatchOutcome::Handled(res),
            DispatchOutcome::NotHandled(val) => val,
        };
        let pending = match self.dispatch_banks(name, pending) {
            DispatchOutcome::Handled(res) => return DispatchOutcome::Handled(res),
            DispatchOutcome::NotHandled(val) => val,
        };
        self.dispatch_snapshots(name, pending)
    }

    fn dispatch_buses(&mut self, name: &str, arguments: Value) -> DispatchOutcome {
        let res = match name {
            "upsert_bus" => self.handle_upsert_bus(name, arguments),
            "rename_bus" => self.handle_rename_bus(name, arguments),
            "remove_bus" => self.handle_remove_bus(name, arguments),
            "remove_bus_send" => self.handle_remove_bus_send(name, arguments),
            _ => return DispatchOutcome::NotHandled(arguments),
        };
        DispatchOutcome::Handled(res)
    }

    fn dispatch_banks(&mut self, name: &str, arguments: Value) -> DispatchOutcome {
        let res = match name {
            "upsert_bank" => self.handle_upsert_bank(name, arguments),
            "rename_bank" => self.handle_rename_bank(name, arguments),
            "remove_bank" => self.handle_remove_bank(name, arguments),
            "assign_sound_to_bank" => self.handle_assign_sound_to_bank(name, arguments),
            _ => return DispatchOutcome::NotHandled(arguments),
        };
        DispatchOutcome::Handled(res)
    }

    fn dispatch_snapshots(&mut self, name: &str, arguments: Value) -> DispatchOutcome {
        let res = match name {
            "upsert_snapshot_bus_override" => {
                self.handle_upsert_snapshot_bus_override(name, arguments)
            }
            "upsert_snapshot_bus_gain" => self.handle_upsert_snapshot_bus_gain(name, arguments),
            "remove_snapshot_bus_send" => self.handle_remove_snapshot_bus_send(name, arguments),
            "remove_snapshot_bus_gain" => self.handle_remove_snapshot_bus_gain(name, arguments),
            "rename_snapshot" => self.handle_rename_snapshot(name, arguments),
            "remove_snapshot" => self.handle_remove_snapshot(name, arguments),
            _ => return DispatchOutcome::NotHandled(arguments),
        };
        DispatchOutcome::Handled(res)
    }

    fn handle_upsert_bus(&mut self, name: &str, arguments: Value) -> Result<Value, McpToolError> {
        let args: BusUpsertInputArgs = parse_args(name, arguments)?;
        let id = args.id.trim().to_string();
        self.core.upsert_bus_from_input(BusUpsertInput {
            id: args.id,
            gain: args.gain,
            send_target: args.send_target,
            send_gain: args.send_gain,
            filter: args.filter,
            sidechain: args.sidechain,
        })?;
        Ok(json!({
            "id": id,
            "history": self.core.history_state(),
        }))
    }

    fn handle_rename_bus(&mut self, name: &str, arguments: Value) -> Result<Value, McpToolError> {
        let args: RenameEntityArgs = parse_args(name, arguments)?;
        let outcome = self.core.rename_bus(&args.old_id, &args.new_id)?;
        Ok(rename_outcome_json(outcome, self.core.history_state()))
    }

    fn handle_remove_bus(&mut self, name: &str, arguments: Value) -> Result<Value, McpToolError> {
        let args: IdArg = parse_args(name, arguments)?;
        let removed = self.core.remove_bus(&args.id)?;
        Ok(json!({
            "id": args.id,
            "removed": removed,
            "history": self.core.history_state(),
        }))
    }

    fn handle_remove_bus_send(
        &mut self,
        name: &str,
        arguments: Value,
    ) -> Result<Value, McpToolError> {
        let args: RemoveBusSendArgs = parse_args(name, arguments)?;
        self.core.remove_bus_send(&args.bus_id, &args.target_bus)?;
        Ok(json!({
            "bus_id": args.bus_id,
            "target_bus": args.target_bus,
            "history": self.core.history_state(),
        }))
    }

    fn handle_upsert_bank(&mut self, name: &str, arguments: Value) -> Result<Value, McpToolError> {
        let args: UpsertBankArgs = parse_args(name, arguments)?;
        let id = args.id.trim().to_string();
        self.core.upsert_bank_from_input(BankUpsertInput {
            id: args.id,
            sounds: args.sounds,
        })?;
        Ok(json!({
            "id": id,
            "history": self.core.history_state(),
        }))
    }

    fn handle_rename_bank(&mut self, name: &str, arguments: Value) -> Result<Value, McpToolError> {
        let args: RenameEntityArgs = parse_args(name, arguments)?;
        let outcome = self.core.rename_bank(&args.old_id, &args.new_id)?;
        Ok(rename_outcome_json(outcome, self.core.history_state()))
    }

    fn handle_remove_bank(&mut self, name: &str, arguments: Value) -> Result<Value, McpToolError> {
        let args: IdArg = parse_args(name, arguments)?;
        let removed = self.core.remove_bank(&args.id)?;
        Ok(json!({
            "id": args.id,
            "removed": removed,
            "history": self.core.history_state(),
        }))
    }

    fn handle_assign_sound_to_bank(
        &mut self,
        name: &str,
        arguments: Value,
    ) -> Result<Value, McpToolError> {
        let args: AssignSoundToBankArgs = parse_args(name, arguments)?;
        self.core
            .assign_sound_to_bank(&args.bank_id, &args.sound_id)?;
        Ok(json!({
            "bank_id": args.bank_id,
            "sound_id": args.sound_id,
            "history": self.core.history_state(),
        }))
    }

    fn handle_upsert_snapshot_bus_override(
        &mut self,
        name: &str,
        arguments: Value,
    ) -> Result<Value, McpToolError> {
        let args: UpsertSnapshotBusOverrideArgs = parse_args(name, arguments)?;
        let snapshot_id = args.snapshot_id.trim().to_string();
        let bus_id = args.bus_id.trim().to_string();
        self.core
            .upsert_snapshot_bus_override(SnapshotBusOverrideInput {
                snapshot_id: args.snapshot_id,
                bus_id: args.bus_id,
                gain: args.gain,
                filter: args.filter,
                sends: args.sends,
            })?;
        Ok(json!({
            "snapshot_id": snapshot_id,
            "bus_id": bus_id,
            "history": self.core.history_state(),
        }))
    }

    fn handle_upsert_snapshot_bus_gain(
        &mut self,
        name: &str,
        arguments: Value,
    ) -> Result<Value, McpToolError> {
        let args: UpsertSnapshotBusGainArgs = parse_args(name, arguments)?;
        let snapshot_id = args.snapshot_id.trim().to_string();
        let bus_id = args.bus_id.trim().to_string();
        self.core.upsert_snapshot_bus_gain(SnapshotBusGainInput {
            snapshot_id: args.snapshot_id,
            bus_id: args.bus_id,
            gain: args.gain,
        })?;
        Ok(json!({
            "snapshot_id": snapshot_id,
            "bus_id": bus_id,
            "history": self.core.history_state(),
        }))
    }

    fn handle_remove_snapshot_bus_send(
        &mut self,
        name: &str,
        arguments: Value,
    ) -> Result<Value, McpToolError> {
        let args: RemoveSnapshotBusSendArgs = parse_args(name, arguments)?;
        self.core
            .remove_snapshot_bus_send(&args.snapshot_id, &args.bus_id, &args.target_bus)?;
        Ok(json!({
            "snapshot_id": args.snapshot_id.trim(),
            "bus_id": args.bus_id.trim(),
            "target_bus": args.target_bus.trim(),
            "history": self.core.history_state(),
        }))
    }

    fn handle_remove_snapshot_bus_gain(
        &mut self,
        name: &str,
        arguments: Value,
    ) -> Result<Value, McpToolError> {
        let args: RemoveSnapshotBusGainArgs = parse_args(name, arguments)?;
        self.core
            .remove_snapshot_bus_gain(&args.snapshot_id, &args.bus_id)?;
        Ok(json!({
            "snapshot_id": args.snapshot_id.trim(),
            "bus_id": args.bus_id.trim(),
            "history": self.core.history_state(),
        }))
    }

    fn handle_rename_snapshot(
        &mut self,
        name: &str,
        arguments: Value,
    ) -> Result<Value, McpToolError> {
        let args: RenameEntityArgs = parse_args(name, arguments)?;
        let outcome = self.core.rename_snapshot(&args.old_id, &args.new_id)?;
        Ok(rename_outcome_json(outcome, self.core.history_state()))
    }

    fn handle_remove_snapshot(
        &mut self,
        name: &str,
        arguments: Value,
    ) -> Result<Value, McpToolError> {
        let args: IdArg = parse_args(name, arguments)?;
        let removed = self.core.remove_snapshot(&args.id)?;
        Ok(json!({
            "id": args.id,
            "removed": removed,
            "history": self.core.history_state(),
        }))
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct BusUpsertInputArgs {
    id: String,
    gain: f64,
    #[serde(default)]
    send_target: Option<String>,
    #[serde(default)]
    send_gain: Option<f64>,
    #[serde(default)]
    filter: Option<BusFilterConfig>,
    #[serde(default)]
    sidechain: Option<BusSidechainConfig>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RemoveBusSendArgs {
    bus_id: String,
    target_bus: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct UpsertBankArgs {
    id: String,
    #[serde(default)]
    sounds: Vec<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct AssignSoundToBankArgs {
    bank_id: String,
    sound_id: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct UpsertSnapshotBusOverrideArgs {
    snapshot_id: String,
    bus_id: String,
    gain: f64,
    #[serde(default)]
    filter: SnapshotFilterOverride,
    #[serde(default)]
    sends: BTreeMap<String, SnapshotSendOverride>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct UpsertSnapshotBusGainArgs {
    snapshot_id: String,
    bus_id: String,
    gain: f64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RemoveSnapshotBusSendArgs {
    snapshot_id: String,
    bus_id: String,
    target_bus: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RemoveSnapshotBusGainArgs {
    snapshot_id: String,
    bus_id: String,
}
