//! Interactive Music FSM and Sequencer timing operations for `StudioCore`.

use crate::operations::{MusicFsmInput, OperationError};
use crate::scenegrid::model::{
    EventActionCondition, MusicFsmConfig, MusicStateNode, MusicTransitionEdge, SequencerConfig,
};

use super::StudioCore;
use super::helpers::normalize_optional_trimmed;

impl StudioCore {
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
