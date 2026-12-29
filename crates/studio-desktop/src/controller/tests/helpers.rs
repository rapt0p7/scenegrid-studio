//! Shared test helpers and mock dialogs for `DesktopController` unit tests.

use std::cell::RefCell;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::dialogs::{
    DesktopDialogs, FolderDialogResult, MultiFileDialogResult, OpenFileDialogResult,
    SaveFileDialogResult,
};

pub(super) fn make_test_wav(channels: u16, sample_rate: u32, bits: u16, frames: usize) -> Vec<u8> {
    let block_align = channels * (bits / 8);
    let byte_rate = sample_rate * u32::from(block_align);
    let data_size = frames * usize::from(block_align);
    let riff_size = 4 + 24 + 8 + data_size;
    let mut out = Vec::with_capacity(8 + riff_size);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(riff_size as u32).to_le_bytes());
    out.extend_from_slice(b"WAVE");
    out.extend_from_slice(b"fmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&channels.to_le_bytes());
    out.extend_from_slice(&sample_rate.to_le_bytes());
    out.extend_from_slice(&byte_rate.to_le_bytes());
    out.extend_from_slice(&block_align.to_le_bytes());
    out.extend_from_slice(&bits.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&(data_size as u32).to_le_bytes());
    out.resize(out.len() + data_size, 0x1Au8);
    out
}

pub(super) fn temp_dir(tag: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let p = std::env::temp_dir().join(format!(
        "scenegrid-studio-ui-{tag}-{}-{nanos}",
        std::process::id()
    ));
    fs::create_dir_all(&p).unwrap();
    p
}

pub(super) fn make_raw_wav(
    audio_format: u16,
    channels: u16,
    sample_rate: u32,
    bits: u16,
    frames: usize,
) -> Vec<u8> {
    let block_align = channels * (bits / 8);
    let byte_rate = sample_rate * u32::from(block_align);
    let data_size = frames * usize::from(block_align);
    let riff_size = 4 + 24 + 8 + data_size;
    let mut out = Vec::with_capacity(8 + riff_size);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(riff_size as u32).to_le_bytes());
    out.extend_from_slice(b"WAVE");
    out.extend_from_slice(b"fmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&audio_format.to_le_bytes());
    out.extend_from_slice(&channels.to_le_bytes());
    out.extend_from_slice(&sample_rate.to_le_bytes());
    out.extend_from_slice(&byte_rate.to_le_bytes());
    out.extend_from_slice(&block_align.to_le_bytes());
    out.extend_from_slice(&bits.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&(data_size as u32).to_le_bytes());
    out.resize(out.len() + data_size, 0x2Bu8);
    out
}

pub(super) struct MockDialogs {
    pub(super) open_project_result: RefCell<OpenFileDialogResult>,
    pub(super) open_wav_result: RefCell<OpenFileDialogResult>,
    pub(super) open_wavs_result: RefCell<MultiFileDialogResult>,
    pub(super) save_project_result: RefCell<SaveFileDialogResult>,
    pub(super) folder_result: RefCell<FolderDialogResult>,
    pub(super) source_wav_folder_result: RefCell<FolderDialogResult>,
    pub(super) last_open_project_initial_path: RefCell<Option<String>>,
    pub(super) last_open_wav_initial_dir: RefCell<Option<PathBuf>>,
    pub(super) last_open_wavs_initial_dir: RefCell<Option<PathBuf>>,
    pub(super) last_save_initial_path: RefCell<Option<String>>,
    pub(super) last_save_default_name: RefCell<Option<String>>,
    pub(super) last_folder_initial_dir: RefCell<Option<PathBuf>>,
    pub(super) last_source_wav_initial_dir: RefCell<Option<PathBuf>>,
    pub(super) open_calls: std::cell::Cell<usize>,
    pub(super) open_wav_calls: std::cell::Cell<usize>,
    pub(super) open_wavs_calls: std::cell::Cell<usize>,
    pub(super) save_calls: std::cell::Cell<usize>,
    pub(super) folder_calls: std::cell::Cell<usize>,
    pub(super) source_wav_folder_calls: std::cell::Cell<usize>,
}

impl MockDialogs {
    pub(super) fn new() -> Self {
        Self {
            open_project_result: RefCell::new(OpenFileDialogResult::Cancelled),
            open_wav_result: RefCell::new(OpenFileDialogResult::Cancelled),
            open_wavs_result: RefCell::new(MultiFileDialogResult::Cancelled),
            save_project_result: RefCell::new(SaveFileDialogResult::Cancelled),
            folder_result: RefCell::new(FolderDialogResult::Cancelled),
            source_wav_folder_result: RefCell::new(FolderDialogResult::Cancelled),
            last_open_project_initial_path: RefCell::new(None),
            last_open_wav_initial_dir: RefCell::new(None),
            last_open_wavs_initial_dir: RefCell::new(None),
            last_save_initial_path: RefCell::new(None),
            last_save_default_name: RefCell::new(None),
            last_folder_initial_dir: RefCell::new(None),
            last_source_wav_initial_dir: RefCell::new(None),
            open_calls: std::cell::Cell::new(0),
            open_wav_calls: std::cell::Cell::new(0),
            open_wavs_calls: std::cell::Cell::new(0),
            save_calls: std::cell::Cell::new(0),
            folder_calls: std::cell::Cell::new(0),
            source_wav_folder_calls: std::cell::Cell::new(0),
        }
    }
}

impl DesktopDialogs for MockDialogs {
    fn pick_open_studio_project(&self, initial_path: &str) -> OpenFileDialogResult {
        self.open_calls.update(|v| v + 1);
        *self.last_open_project_initial_path.borrow_mut() = Some(initial_path.to_string());
        self.open_project_result.borrow().clone()
    }

    fn pick_open_wav_file(&self, initial_dir_hint: Option<&Path>) -> OpenFileDialogResult {
        self.open_wav_calls.update(|v| v + 1);
        *self.last_open_wav_initial_dir.borrow_mut() = initial_dir_hint.map(Path::to_path_buf);
        self.open_wav_result.borrow().clone()
    }

    fn pick_open_wav_files(&self, initial_dir_hint: Option<&Path>) -> MultiFileDialogResult {
        self.open_wavs_calls.update(|v| v + 1);
        *self.last_open_wavs_initial_dir.borrow_mut() = initial_dir_hint.map(Path::to_path_buf);
        self.open_wavs_result.borrow().clone()
    }

    fn pick_save_studio_project(
        &self,
        initial_path: &str,
        default_project_name: &str,
    ) -> SaveFileDialogResult {
        self.save_calls.update(|v| v + 1);
        *self.last_save_initial_path.borrow_mut() = Some(initial_path.to_string());
        *self.last_save_default_name.borrow_mut() = Some(default_project_name.to_string());
        self.save_project_result.borrow().clone()
    }

    fn pick_export_output_folder(&self, initial_dir: Option<&Path>) -> FolderDialogResult {
        self.folder_calls.update(|v| v + 1);
        *self.last_folder_initial_dir.borrow_mut() = initial_dir.map(Path::to_path_buf);
        self.folder_result.borrow().clone()
    }

    fn pick_source_wav_folder(&self, initial_dir: Option<&Path>) -> FolderDialogResult {
        self.source_wav_folder_calls.update(|v| v + 1);
        *self.last_source_wav_initial_dir.borrow_mut() = initial_dir.map(Path::to_path_buf);
        self.source_wav_folder_result.borrow().clone()
    }
}

pub(super) fn copy_minimal_fixture_project(dest: &Path) {
    let src = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../studio-core/tests/fixtures/minimal-valid/project.studio.json");
    fs::copy(src, dest).unwrap();
}

pub(super) fn write_named_fixture_project(dest: &Path, project_name: &str) {
    let src = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../studio-core/tests/fixtures/minimal-valid/project.studio.json");
    let raw = fs::read_to_string(src).unwrap();
    let updated = raw.replace("\"minimal-valid\"", &format!("\"{project_name}\""));
    assert_ne!(updated, raw);
    fs::write(dest, updated).unwrap();
}

pub(super) fn write_test_pcm16_wav(
    path: &Path,
    sample_rate: u32,
    channels: u16,
    frames: usize,
    value: i16,
) {
    let block_align = channels * 2;
    let byte_rate = sample_rate * u32::from(block_align);
    let data_bytes = frames * usize::from(block_align);
    let mut out = Vec::with_capacity(44 + data_bytes);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&((36 + data_bytes) as u32).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&channels.to_le_bytes());
    out.extend_from_slice(&sample_rate.to_le_bytes());
    out.extend_from_slice(&byte_rate.to_le_bytes());
    out.extend_from_slice(&block_align.to_le_bytes());
    out.extend_from_slice(&16u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&(data_bytes as u32).to_le_bytes());
    for _ in 0..(frames * usize::from(channels)) {
        out.extend_from_slice(&value.to_le_bytes());
    }
    fs::write(path, out).expect("write test wav");
}
