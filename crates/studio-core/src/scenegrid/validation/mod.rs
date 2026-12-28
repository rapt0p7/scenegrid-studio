//! Pure-Rust Milestone 1 preflight validator with typed structured diagnostics.

mod banks;
mod buses;
mod composites;
mod cycles;
mod diagnostics;
mod events;
mod helpers;
mod music_fsm;
mod project_assets;
mod rtpc;
mod smart_loop;
mod snapshots;
mod sounds;

use crate::scenegrid::model::StudioProject;

pub use diagnostics::{
    Diagnostic, DiagnosticCode, DiagnosticSeverity, EntityType, ValidationReport,
};
pub(crate) use smart_loop::push_smart_loop_wav_checks;

/// Validates a `StudioProject` against Milestone 1 SceneGrid Console compatibility rules.
pub fn validate_project(project: &StudioProject) -> ValidationReport {
    let mut report = ValidationReport::default();

    project_assets::validate_export_settings(project, &mut report);
    rtpc::validate_rtpc_manifest(project, &mut report);
    buses::validate_buses(project, &mut report);
    project_assets::validate_assets(project, &mut report);
    sounds::validate_sounds(project, &mut report);
    banks::validate_banks(project, &mut report);
    snapshots::validate_snapshots(project, &mut report);
    rtpc::validate_multiplicative_vetoes(project, &mut report);
    buses::validate_ghost_ducking(project, &mut report);
    events::validate_events(project, &mut report);
    music_fsm::validate_music_fsm(project, &mut report);
    project_assets::validate_ram_quota(project, &mut report);
    project_assets::validate_alias_looping(project, &mut report);

    report
}
