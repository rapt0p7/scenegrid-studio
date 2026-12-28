//! Sequencer timing and Interactive Music FSM (`musicFSM`) tool dispatch handlers.

use std::collections::BTreeMap;

use serde::Deserialize;
use serde_json::{Value, json};

use studio_core::operations::{
    MusicFsmInput, MusicStateNode, MusicTransitionEdge, SequencerConfig, SequencerPpqn,
};

use super::args::{EmptyArgs, RenameEntityArgs, parse_args, rename_outcome_json};
use super::{DispatchOutcome, McpToolDispatcher};
use crate::error::McpToolError;

impl McpToolDispatcher {
    pub(super) fn dispatch_music(&mut self, name: &str, arguments: Value) -> DispatchOutcome {
        let res = match name {
            "set_sequencer_config" => self.handle_set_sequencer_config(name, arguments),
            "clear_sequencer_config" => self.handle_clear_sequencer_config(name, arguments),
            "set_music_fsm" => self.handle_set_music_fsm(name, arguments),
            "clear_music_fsm" => self.handle_clear_music_fsm(name, arguments),
            "rename_music_state" => self.handle_rename_music_state(name, arguments),
            _ => return DispatchOutcome::NotHandled(arguments),
        };
        DispatchOutcome::Handled(res)
    }

    fn handle_set_sequencer_config(
        &mut self,
        name: &str,
        arguments: Value,
    ) -> Result<Value, McpToolError> {
        let args: SetSequencerConfigArgs = parse_args(name, arguments)?;
        self.core
            .set_sequencer_config(SequencerConfig::new(args.ppqn))?;
        Ok(json!({
            "sequencer": { "ppqn": args.ppqn },
            "history": self.core.history_state(),
        }))
    }

    fn handle_clear_sequencer_config(
        &mut self,
        name: &str,
        arguments: Value,
    ) -> Result<Value, McpToolError> {
        let _: EmptyArgs = parse_args(name, arguments)?;
        self.core.clear_sequencer_config()?;
        Ok(json!({
            "sequencer": null,
            "history": self.core.history_state(),
        }))
    }

    fn handle_set_music_fsm(
        &mut self,
        name: &str,
        arguments: Value,
    ) -> Result<Value, McpToolError> {
        let args: SetMusicFsmArgs = parse_args(name, arguments)?;
        let state_count = args.states.len();
        let global_edge_count = args.global_edges.len();
        let initial_state = args.initial_state.trim().to_string();
        self.core.set_music_fsm(MusicFsmInput {
            initial_state: args.initial_state,
            global_edges: args.global_edges,
            states: args.states,
        })?;
        Ok(json!({
            "initial_state": initial_state,
            "state_count": state_count,
            "global_edge_count": global_edge_count,
            "history": self.core.history_state(),
        }))
    }

    fn handle_clear_music_fsm(
        &mut self,
        name: &str,
        arguments: Value,
    ) -> Result<Value, McpToolError> {
        let _: EmptyArgs = parse_args(name, arguments)?;
        self.core.clear_music_fsm()?;
        Ok(json!({
            "music_fsm": null,
            "history": self.core.history_state(),
        }))
    }

    fn handle_rename_music_state(
        &mut self,
        name: &str,
        arguments: Value,
    ) -> Result<Value, McpToolError> {
        let args: RenameEntityArgs = parse_args(name, arguments)?;
        let outcome = self.core.rename_music_state(&args.old_id, &args.new_id)?;
        Ok(rename_outcome_json(outcome, self.core.history_state()))
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SetSequencerConfigArgs {
    ppqn: SequencerPpqn,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SetMusicFsmArgs {
    #[serde(alias = "initialState")]
    initial_state: String,
    #[serde(default, alias = "globalEdges")]
    global_edges: Vec<MusicTransitionEdge>,
    #[serde(default)]
    states: BTreeMap<String, MusicStateNode>,
}
