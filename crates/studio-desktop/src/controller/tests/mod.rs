//! Domain-grouped unit tests for `DesktopController`.

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use super::*;
use crate::audio::{AuditionQuantizeMode, NoopAudioBackend};
use crate::canvas::{linear_to_srgb_u8, srgb_u8_to_linear};
use crate::dialogs::{
    FolderDialogResult, MultiFileDialogResult, OpenFileDialogResult, SaveFileDialogResult,
};
use studio_core::operations::*;

mod audition;
mod buses_mixer;
mod diagnostics_history;
mod events;
mod helpers;
mod music_fsm;
mod project_export;
mod rtpc;
mod smart_loop;
mod sounds;
