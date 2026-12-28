//! Native OS file and folder dialogs for `.studio.json` / `.wav` files and
//! directories across Windows, Linux, and macOS.

#[cfg(any(target_os = "macos", target_os = "linux", test))]
use std::ffi::OsString;
use std::path::{Path, PathBuf};

/// Outcome of requesting a native folder chooser dialog.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum FolderDialogResult {
    Selected(String),
    Cancelled,
    Error(String),
}

/// Outcome of requesting a native open-file dialog.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum OpenFileDialogResult {
    Selected(String),
    Cancelled,
    Error(String),
}

/// Outcome of requesting a native save-file dialog.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum SaveFileDialogResult {
    Selected(String),
    Cancelled,
    Error(String),
}

/// Outcome of requesting a native multi-file open dialog.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum MultiFileDialogResult {
    Selected(Vec<String>),
    Cancelled,
    Error(String),
}

/// Injectable dialog abstraction allowing headless controller tests without OS GUIs.
pub(crate) trait DesktopDialogs {
    fn pick_open_studio_project(&self, initial_path: &str) -> OpenFileDialogResult;
    fn pick_open_wav_file(&self, initial_dir_hint: Option<&Path>) -> OpenFileDialogResult;
    fn pick_open_wav_files(&self, initial_dir_hint: Option<&Path>) -> MultiFileDialogResult;
    #[cfg(test)]
    fn pick_save_studio_project(
        &self,
        initial_path: &str,
        default_project_name: &str,
    ) -> SaveFileDialogResult;
    fn pick_export_output_folder(&self, initial_dir: Option<&Path>) -> FolderDialogResult;
    fn pick_source_wav_folder(&self, initial_dir: Option<&Path>) -> FolderDialogResult;
}

/// Production desktop dialog implementation backed by native platform dialogs.
#[derive(Debug, Default, Clone, Copy)]
pub(crate) struct SystemDialogs;

impl DesktopDialogs for SystemDialogs {
    fn pick_open_studio_project(&self, initial_path: &str) -> OpenFileDialogResult {
        pick_open_studio_project(initial_path)
    }

    fn pick_open_wav_file(&self, initial_dir_hint: Option<&Path>) -> OpenFileDialogResult {
        pick_open_wav_file(initial_dir_hint)
    }

    fn pick_open_wav_files(&self, initial_dir_hint: Option<&Path>) -> MultiFileDialogResult {
        pick_open_wav_files(initial_dir_hint)
    }

    #[cfg(test)]
    fn pick_save_studio_project(
        &self,
        initial_path: &str,
        default_project_name: &str,
    ) -> SaveFileDialogResult {
        pick_save_studio_project(initial_path, default_project_name)
    }

    fn pick_export_output_folder(&self, initial_dir: Option<&Path>) -> FolderDialogResult {
        pick_export_output_folder(initial_dir)
    }

    fn pick_source_wav_folder(&self, initial_dir: Option<&Path>) -> FolderDialogResult {
        pick_source_wav_folder(initial_dir)
    }
}

fn strip_matching_quotes(raw: &str) -> &str {
    let mut trimmed = raw.trim();
    if trimmed.len() >= 2
        && ((trimmed.starts_with('"') && trimmed.ends_with('"'))
            || (trimmed.starts_with('\'') && trimmed.ends_with('\'')))
    {
        trimmed = trimmed[1..trimmed.len() - 1].trim();
    }
    trimmed
}

/// Normalizes a raw directory path string returned by a user or native dialog.
pub(crate) fn normalize_selected_folder_path(raw: &str) -> String {
    let mut trimmed = strip_matching_quotes(raw);
    while trimmed.len() > 1 && (trimmed.ends_with('/') || trimmed.ends_with('\\')) {
        let bytes = trimmed.as_bytes();
        // Preserve Windows drive root (`C:\`, `C:/`) and bare UNC prefix (`\\`).
        if (bytes.len() == 3 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':')
            || trimmed == r"\\"
        {
            break;
        }
        trimmed = &trimmed[..trimmed.len() - 1];
    }
    trimmed.to_string()
}

/// Validates and normalizes a folder path returned by a folder chooser.
pub(crate) fn validate_selected_folder_for(raw: &str, label: &str) -> Result<String, String> {
    let cleaned = normalize_selected_folder_path(raw);
    if cleaned.is_empty() {
        return Err(format!("Selected {label} path is empty."));
    }
    if cleaned.chars().any(char::is_control) {
        return Err(format!(
            "Selected {label} contains invalid control characters."
        ));
    }
    let path = Path::new(&cleaned);
    if path.is_file() {
        return Err(format!(
            "Selected {label} '{cleaned}' points to a file; choose a directory."
        ));
    }
    if !path.is_dir() {
        return Err(format!(
            "Selected {label} '{cleaned}' is not a usable directory."
        ));
    }
    Ok(cleaned)
}

/// Validates and normalizes a folder path returned by the export-output folder chooser.
pub(crate) fn validate_selected_folder(raw: &str) -> Result<String, String> {
    validate_selected_folder_for(raw, "export destination")
}

/// Returns `true` when `selected` refers to the same directory as `configured`.
pub(crate) fn paths_refer_to_same_dir(selected: &str, configured: &str) -> bool {
    let configured = configured.trim();
    if configured.is_empty() {
        return false;
    }
    if selected == configured || Path::new(selected) == Path::new(configured) {
        return true;
    }
    if let Ok(sel_canon) = std::fs::canonicalize(selected)
        && let Ok(cfg_canon) = std::fs::canonicalize(configured)
    {
        return sel_canon == cfg_canon;
    }
    false
}

/// Returns `true` when two paths refer to the same filesystem entry.
pub(crate) fn paths_refer_to_same_file(a: &Path, b: &Path) -> bool {
    if a == b {
        return true;
    }
    if let Ok(a_canon) = std::fs::canonicalize(a)
        && let Ok(b_canon) = std::fs::canonicalize(b)
    {
        return a_canon == b_canon;
    }
    false
}

/// Resolves the initial directory for the export-output folder chooser.
///
/// Uses `current_dir_input` when it is an existing directory (or has an existing
/// parent directory), then falls back to `project_dir`, and finally the current
/// working directory.
pub(crate) fn resolve_folder_initial_dir(
    current_dir_input: &str,
    project_dir: Option<&Path>,
) -> Option<PathBuf> {
    let cleaned = normalize_selected_folder_path(current_dir_input);
    if !cleaned.is_empty() {
        let candidate = Path::new(&cleaned);
        if candidate.is_dir() {
            return Some(absolutize_dir(candidate));
        }
        if let Some(parent) = candidate.parent()
            && !parent.is_empty()
            && parent.is_dir()
        {
            return Some(absolutize_dir(parent));
        }
    }

    if let Some(proj_dir) = project_dir
        && proj_dir.is_dir()
    {
        return Some(absolutize_dir(proj_dir));
    }

    std::env::current_dir().ok().filter(|p| p.is_dir())
}

/// Returns `true` when `selected` refers to the same directory as a stored
/// `source_wav_dir` setting (including relative paths resolved against `project_dir`).
pub(crate) fn source_wav_paths_refer_to_same_dir(
    selected: &str,
    configured: &str,
    project_dir: Option<&Path>,
) -> bool {
    let cleaned_cfg = normalize_selected_folder_path(configured);
    if cleaned_cfg.is_empty() {
        return false;
    }
    if paths_refer_to_same_dir(selected, &cleaned_cfg) {
        return true;
    }
    let cfg_path = Path::new(&cleaned_cfg);
    if cfg_path.is_relative()
        && let Some(proj_dir) = project_dir
    {
        let resolved = proj_dir.join(cfg_path);
        return paths_refer_to_same_dir(selected, &resolved.to_string_lossy());
    }
    false
}

/// Resolves the initial directory for the `source_wav_dir` folder chooser under
/// existing project path semantics (absolute or relative to `project_dir`).
pub(crate) fn resolve_source_wav_initial_dir(
    current_dir_input: &str,
    project_dir: Option<&Path>,
) -> Option<PathBuf> {
    let cleaned = normalize_selected_folder_path(current_dir_input);
    if !cleaned.is_empty() {
        let candidate = Path::new(&cleaned);
        if candidate.is_absolute() {
            if candidate.is_dir() {
                return Some(candidate.to_path_buf());
            }
        } else if let Some(proj_dir) = project_dir {
            let resolved = proj_dir.join(candidate);
            if resolved.is_dir() {
                return Some(absolutize_dir(&resolved));
            }
        }
    }

    if let Some(proj_dir) = project_dir
        && proj_dir.is_dir()
    {
        return Some(absolutize_dir(proj_dir));
    }

    std::env::current_dir().ok().filter(|p| p.is_dir())
}

fn absolutize_dir(path: &Path) -> PathBuf {
    if path.is_absolute() {
        path.to_path_buf()
    } else if let Ok(cwd) = std::env::current_dir() {
        cwd.join(path)
    } else {
        path.to_path_buf()
    }
}

#[cfg(any(target_os = "macos", target_os = "linux", test))]
fn resolve_open_file_initial_dir(path_hint: Option<&Path>) -> Option<PathBuf> {
    if let Some(hint) = path_hint.filter(|p| !p.is_empty()) {
        if hint.is_dir() {
            return Some(absolutize_dir(hint));
        }
        if let Some(parent) = hint.parent()
            && !parent.is_empty()
            && parent.is_dir()
        {
            return Some(absolutize_dir(parent));
        }
    }

    std::env::current_dir().ok().filter(|p| p.is_dir())
}

#[cfg(any(target_os = "macos", target_os = "linux", test))]
fn resolve_open_project_initial_dir(initial_path: &str) -> Option<PathBuf> {
    let trimmed = strip_matching_quotes(initial_path);
    resolve_open_file_initial_dir((!trimmed.is_empty()).then(|| Path::new(trimmed)))
}

#[cfg(any(target_os = "windows", target_os = "macos", target_os = "linux", test))]
fn resolve_save_dialog_defaults(
    initial_path: &str,
    default_project_name: &str,
) -> (Option<PathBuf>, String) {
    let trimmed = strip_matching_quotes(initial_path);
    let hint_path = (!trimmed.is_empty()).then(|| PathBuf::from(trimmed));
    let initial_dir = hint_path
        .as_deref()
        .and_then(|hint| {
            if hint.is_dir() {
                Some(hint.to_path_buf())
            } else {
                hint.parent()
                    .filter(|p| !p.is_empty() && p.is_dir())
                    .map(Path::to_path_buf)
            }
        })
        .or_else(|| std::env::current_dir().ok().filter(|p| p.is_dir()))
        .map(|p| absolutize_dir(&p));

    let default_stem: String = default_project_name
        .trim()
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' || c == '-' {
                c
            } else {
                '_'
            }
        })
        .collect();
    let fallback_name = if default_stem.is_empty() {
        "project.studio.json".to_string()
    } else {
        format!("{default_stem}.studio.json")
    };

    let suggested_name = hint_path
        .as_ref()
        .filter(|p| !p.is_dir())
        .and_then(|p| p.file_name())
        .and_then(|n| n.to_str())
        .filter(|s| !s.is_empty())
        .map(ToString::to_string)
        .unwrap_or(fallback_name);

    (initial_dir, suggested_name)
}

#[cfg(any(target_os = "windows", test))]
const WIN32_FNERR_BUFFERTOOSMALL: u32 = 0x3003;

#[cfg(any(target_os = "windows", test))]
fn parse_win32_multi_open_buffer(buf: &[u16]) -> Vec<String> {
    let mut segments = Vec::new();
    let mut start = 0usize;
    while start < buf.len() {
        let end = match buf[start..].iter().position(|&c| c == 0) {
            Some(0) => break,
            Some(len) => start + len,
            None => buf.len(),
        };
        segments.push(String::from_utf16_lossy(&buf[start..end]));
        start = end + 1;
    }

    match segments.as_slice() {
        [] => Vec::new(),
        [single] => vec![single.clone()],
        [dir, files @ ..] => {
            let needs_sep = !dir.ends_with(['\\', '/']);
            files
                .iter()
                .filter(|file| !file.is_empty())
                .map(|file| {
                    if needs_sep {
                        format!("{dir}\\{file}")
                    } else {
                        format!("{dir}{file}")
                    }
                })
                .collect()
        }
    }
}

#[cfg(any(target_os = "windows", test))]
fn win32_multi_open_dialog_outcome(
    ok: i32,
    extended_error: u32,
    buf: &[u16],
) -> MultiFileDialogResult {
    if ok != 0 {
        let paths = parse_win32_multi_open_buffer(buf);
        if paths.is_empty() {
            MultiFileDialogResult::Error(
                "Windows multi-WAV open dialog returned no file paths.".to_string(),
            )
        } else {
            MultiFileDialogResult::Selected(paths)
        }
    } else if extended_error == 0 {
        MultiFileDialogResult::Cancelled
    } else if extended_error == WIN32_FNERR_BUFFERTOOSMALL {
        MultiFileDialogResult::Error(
            "Too many WAV files were selected at once for the Windows dialog buffer (FNERR_BUFFERTOOSMALL); select fewer files per batch."
                .to_string(),
        )
    } else {
        MultiFileDialogResult::Error(format!(
            "Windows multi-WAV open dialog failed (CommDlgExtendedError {extended_error:#010x})."
        ))
    }
}

#[cfg(target_os = "windows")]
mod imp {
    use std::ffi::OsString;
    use std::os::windows::ffi::{OsStrExt, OsStringExt};
    use std::path::Path;

    use windows_sys::Win32::UI::Controls::Dialogs::{
        CommDlgExtendedError, FNERR_BUFFERTOOSMALL, GetOpenFileNameW, OFN_ALLOWMULTISELECT,
        OFN_EXPLORER, OFN_FILEMUSTEXIST, OFN_NOCHANGEDIR, OFN_PATHMUSTEXIST, OPENFILENAMEW,
    };

    use super::{MultiFileDialogResult, OpenFileDialogResult};

    const BUFFER_CHARS: usize = 32_768;
    const MULTI_BUFFER_CHARS: usize = 65_536;

    fn to_wide_null(s: &str) -> Vec<u16> {
        OsString::from(s)
            .encode_wide()
            .chain(std::iter::once(0))
            .collect()
    }

    fn wide_filter(pairs: &[(&str, &str)]) -> Vec<u16> {
        let mut buf = Vec::new();
        for (label, pattern) in pairs {
            buf.extend(OsString::from(label).encode_wide());
            buf.push(0);
            buf.extend(OsString::from(pattern).encode_wide());
            buf.push(0);
        }
        buf.push(0);
        buf
    }

    fn resolve_initial_dir(path_hint: Option<&Path>) -> Option<Vec<u16>> {
        let hint = path_hint?;
        let candidate = if hint.is_dir() {
            Some(hint.to_path_buf())
        } else {
            hint.parent()
                .filter(|p| !p.is_empty() && p.is_dir())
                .map(Path::to_path_buf)
        }
        .or_else(|| std::env::current_dir().ok());

        candidate.map(|p| {
            p.as_os_str()
                .encode_wide()
                .chain(std::iter::once(0))
                .collect()
        })
    }

    fn from_wide_buffer(buf: &[u16]) -> Option<String> {
        let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        if len == 0 {
            return None;
        }
        Some(
            OsString::from_wide(&buf[..len])
                .to_string_lossy()
                .into_owned(),
        )
    }

    pub(super) fn win32_open_dialog_outcome(
        ok: i32,
        extended_error: u32,
        buf: &[u16],
    ) -> OpenFileDialogResult {
        if ok != 0 {
            match from_wide_buffer(buf) {
                Some(path) => OpenFileDialogResult::Selected(path),
                None => OpenFileDialogResult::Error(
                    "Windows open file dialog returned an empty file path.".to_string(),
                ),
            }
        } else if extended_error == 0 {
            OpenFileDialogResult::Cancelled
        } else {
            OpenFileDialogResult::Error(format!(
                "Windows open file dialog failed (CommDlgExtendedError {extended_error:#010x})."
            ))
        }
    }

    pub(super) fn pick_open_studio_project(initial_path: &str) -> OpenFileDialogResult {
        let trimmed = super::strip_matching_quotes(initial_path);
        let hint = if trimmed.is_empty() {
            None
        } else {
            Some(Path::new(trimmed))
        };
        let initial_dir = resolve_initial_dir(hint);
        let filter = wide_filter(&[
            ("SceneGrid Studio Project (*.studio.json)", "*.studio.json"),
            ("JSON Files (*.json)", "*.json"),
            ("All Files (*.*)", "*.*"),
        ]);
        let title = to_wide_null("Open SceneGrid Studio Project");
        let mut file_buf = vec![0u16; BUFFER_CHARS];

        // SAFETY: `OPENFILENAMEW` is a plain Win32 C struct of integers, raw pointers,
        // and nullable callbacks; all-zero bits is valid and required for unused fields.
        let mut ofn: OPENFILENAMEW = unsafe { std::mem::zeroed() };
        ofn.lStructSize = size_of::<OPENFILENAMEW>() as u32;
        ofn.lpstrFilter = filter.as_ptr();
        ofn.nFilterIndex = 1;
        ofn.lpstrFile = file_buf.as_mut_ptr();
        ofn.nMaxFile = file_buf.len() as u32;
        ofn.lpstrInitialDir = initial_dir
            .as_ref()
            .map_or(std::ptr::null(), |v| v.as_ptr());
        ofn.lpstrTitle = title.as_ptr();
        ofn.Flags = OFN_EXPLORER | OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR;

        // SAFETY: `ofn.lStructSize` matches `OPENFILENAMEW`; `filter` is double-NUL-terminated,
        // `title` and optional `initial_dir` are NUL-terminated, and `file_buf` is zero-initialized
        // writable storage of `nMaxFile` UTF-16 units; all buffers outlive this synchronous call.
        let ok = unsafe { GetOpenFileNameW(&mut ofn) };
        let extended_error = if ok == 0 {
            // SAFETY: Takes no pointers and reads the thread-local error code recorded by the
            // immediately preceding failed `GetOpenFileNameW` call.
            unsafe { CommDlgExtendedError() }
        } else {
            0
        };
        win32_open_dialog_outcome(ok, extended_error, &file_buf)
    }

    pub(super) fn pick_open_wav_file(initial_dir_hint: Option<&Path>) -> OpenFileDialogResult {
        let initial_dir = resolve_initial_dir(initial_dir_hint);
        let filter = wide_filter(&[("WAV Audio (*.wav)", "*.wav"), ("All Files (*.*)", "*.*")]);
        let title = to_wide_null("Select WAV Audio Source");
        let mut file_buf = vec![0u16; BUFFER_CHARS];

        // SAFETY: `OPENFILENAMEW` is a plain Win32 C struct of integers, raw pointers,
        // and nullable callbacks; all-zero bits is valid and required for unused fields.
        let mut ofn: OPENFILENAMEW = unsafe { std::mem::zeroed() };
        ofn.lStructSize = size_of::<OPENFILENAMEW>() as u32;
        ofn.lpstrFilter = filter.as_ptr();
        ofn.nFilterIndex = 1;
        ofn.lpstrFile = file_buf.as_mut_ptr();
        ofn.nMaxFile = file_buf.len() as u32;
        ofn.lpstrInitialDir = initial_dir
            .as_ref()
            .map_or(std::ptr::null(), |v| v.as_ptr());
        ofn.lpstrTitle = title.as_ptr();
        ofn.Flags = OFN_EXPLORER | OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR;

        // SAFETY: `ofn.lStructSize` matches `OPENFILENAMEW`; `filter` is double-NUL-terminated,
        // `title` and optional `initial_dir` are NUL-terminated, and `file_buf` is zero-initialized
        // writable storage of `nMaxFile` UTF-16 units; all buffers outlive this synchronous call.
        let ok = unsafe { GetOpenFileNameW(&mut ofn) };
        let extended_error = if ok == 0 {
            // SAFETY: Takes no pointers and reads the thread-local error code recorded by the
            // immediately preceding failed `GetOpenFileNameW` call.
            unsafe { CommDlgExtendedError() }
        } else {
            0
        };
        win32_open_dialog_outcome(ok, extended_error, &file_buf)
    }

    pub(super) fn pick_open_wav_files(initial_dir_hint: Option<&Path>) -> MultiFileDialogResult {
        const { assert!(super::WIN32_FNERR_BUFFERTOOSMALL == FNERR_BUFFERTOOSMALL) };

        let _com_guard = match super::win_shell::init_com_sta("multi-WAV open dialog") {
            Ok(guard) => guard,
            Err(msg) => return MultiFileDialogResult::Error(msg),
        };

        let initial_dir = resolve_initial_dir(initial_dir_hint);
        let filter = wide_filter(&[("WAV Audio (*.wav)", "*.wav"), ("All Files (*.*)", "*.*")]);
        let title = to_wide_null("Import WAV Audio Files");
        let mut file_buf = vec![0u16; MULTI_BUFFER_CHARS];

        // SAFETY: `OPENFILENAMEW` is a plain Win32 C struct of integers, raw pointers,
        // and nullable callbacks; all-zero bits is valid and required for unused fields.
        let mut ofn: OPENFILENAMEW = unsafe { std::mem::zeroed() };
        ofn.lStructSize = size_of::<OPENFILENAMEW>() as u32;
        ofn.lpstrFilter = filter.as_ptr();
        ofn.nFilterIndex = 1;
        ofn.lpstrFile = file_buf.as_mut_ptr();
        ofn.nMaxFile = file_buf.len() as u32;
        ofn.lpstrInitialDir = initial_dir
            .as_ref()
            .map_or(std::ptr::null(), |v| v.as_ptr());
        ofn.lpstrTitle = title.as_ptr();
        ofn.Flags = OFN_ALLOWMULTISELECT
            | OFN_EXPLORER
            | OFN_FILEMUSTEXIST
            | OFN_PATHMUSTEXIST
            | OFN_NOCHANGEDIR;

        // SAFETY: `ofn.lStructSize` matches `OPENFILENAMEW`; `filter` is double-NUL-terminated,
        // `title` and optional `initial_dir` are NUL-terminated, `file_buf` is zero-initialized
        // writable storage of `nMaxFile` UTF-16 units, all live across this synchronous call,
        // and COM STA is initialized for Explorer-style multi-select via `_com_guard`.
        let ok = unsafe { GetOpenFileNameW(&mut ofn) };
        let extended_error = if ok == 0 {
            // SAFETY: Takes no pointers and reads the thread-local error code recorded by the
            // immediately preceding failed `GetOpenFileNameW` call.
            unsafe { CommDlgExtendedError() }
        } else {
            0
        };
        super::win32_multi_open_dialog_outcome(ok, extended_error, &file_buf)
    }
}

fn pick_open_studio_project(initial_path: &str) -> OpenFileDialogResult {
    core::cfg_select! {
        target_os = "windows" => {
            imp::pick_open_studio_project(initial_path)
        }
        target_os = "macos" => {
            macos_file::pick_open_studio_project(initial_path)
        }
        target_os = "linux" => {
            linux_file::pick_open_studio_project(initial_path)
        }
        _ => {
            let _ = initial_path;
            OpenFileDialogResult::Error(
                "Native open project file chooser is not supported on this platform.".to_string(),
            )
        }
    }
}

#[cfg(test)]
fn pick_save_studio_project(
    initial_path: &str,
    default_project_name: &str,
) -> SaveFileDialogResult {
    pick_save_studio_project_with_owner(initial_path, default_project_name, None)
}

pub(crate) fn capture_dialog_owner_hwnd() -> Option<isize> {
    core::cfg_select! {
        target_os = "windows" => {
            win_shell::capture_owner_hwnd()
        }
        _ => {
            None
        }
    }
}

pub(crate) fn pick_save_studio_project_with_owner(
    initial_path: &str,
    default_project_name: &str,
    owner_hwnd: Option<isize>,
) -> SaveFileDialogResult {
    core::cfg_select! {
        target_os = "windows" => {
            win_shell::pick_save_studio_project_with_owner(
                initial_path,
                default_project_name,
                owner_hwnd,
            )
        }
        target_os = "macos" => {
            let _ = owner_hwnd;
            macos_file::pick_save_studio_project(initial_path, default_project_name)
        }
        target_os = "linux" => {
            let _ = owner_hwnd;
            linux_file::pick_save_studio_project(initial_path, default_project_name)
        }
        _ => {
            let _ = (initial_path, default_project_name, owner_hwnd);
            SaveFileDialogResult::Error(
                "Native Save As file chooser is not supported on this platform.".to_string(),
            )
        }
    }
}

fn pick_open_wav_file(initial_dir_hint: Option<&Path>) -> OpenFileDialogResult {
    core::cfg_select! {
        target_os = "windows" => {
            imp::pick_open_wav_file(initial_dir_hint)
        }
        target_os = "macos" => {
            macos_file::pick_open_wav_file(initial_dir_hint)
        }
        target_os = "linux" => {
            linux_file::pick_open_wav_file(initial_dir_hint)
        }
        _ => {
            let _ = initial_dir_hint;
            OpenFileDialogResult::Error(
                "Native open WAV file chooser is not supported on this platform.".to_string(),
            )
        }
    }
}

fn pick_open_wav_files(initial_dir_hint: Option<&Path>) -> MultiFileDialogResult {
    core::cfg_select! {
        target_os = "windows" => {
            imp::pick_open_wav_files(initial_dir_hint)
        }
        target_os = "macos" => {
            macos_file::pick_open_wav_files(initial_dir_hint)
        }
        target_os = "linux" => {
            linux_file::pick_open_wav_files(initial_dir_hint)
        }
        _ => {
            let _ = initial_dir_hint;
            MultiFileDialogResult::Error(
                "Native multi-WAV file chooser is not supported on this platform.".to_string(),
            )
        }
    }
}

fn pick_folder(initial_dir: Option<&Path>, title: &str) -> FolderDialogResult {
    core::cfg_select! {
        target_os = "windows" => {
            win_shell::pick_folder(initial_dir, title)
        }
        target_os = "macos" => {
            macos_folder::pick_folder(initial_dir, title)
        }
        target_os = "linux" => {
            linux_folder::pick_folder(initial_dir, title)
        }
        _ => {
            let _ = (initial_dir, title);
            FolderDialogResult::Error(
                "Native folder chooser is not supported on this platform.".to_string(),
            )
        }
    }
}

fn pick_export_output_folder(initial_dir: Option<&Path>) -> FolderDialogResult {
    pick_folder(initial_dir, "Select Export Output Folder")
}

fn pick_source_wav_folder(initial_dir: Option<&Path>) -> FolderDialogResult {
    pick_folder(initial_dir, "Select Source WAV Folder")
}

#[cfg(target_os = "windows")]
mod win_shell {
    use std::path::Path;

    use windows::Win32::Foundation::{ERROR_CANCELLED, HWND, S_FALSE, S_OK};
    use windows::Win32::System::Com::{
        CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
        CoTaskMemFree, CoUninitialize,
    };
    use windows::Win32::UI::Input::KeyboardAndMouse::GetActiveWindow;
    use windows::Win32::UI::Shell::Common::COMDLG_FILTERSPEC;
    use windows::Win32::UI::Shell::{
        FOS_FORCEFILESYSTEM, FOS_NOCHANGEDIR, FOS_OVERWRITEPROMPT, FOS_PATHMUSTEXIST,
        FOS_PICKFOLDERS, FileOpenDialog, FileSaveDialog, IFileOpenDialog, IFileSaveDialog,
        IShellItem, SHCreateItemFromParsingName, SIGDN_FILESYSPATH,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        GetForegroundWindow, GetWindowThreadProcessId, IsWindow, IsWindowVisible,
    };
    use windows::core::{HSTRING, PCWSTR};

    use super::{
        FolderDialogResult, SaveFileDialogResult, normalize_selected_folder_path,
        resolve_save_dialog_defaults,
    };

    fn usable_hwnd(hwnd: HWND) -> Option<HWND> {
        if hwnd.is_invalid() {
            return None;
        }
        // SAFETY: `IsWindow` accepts any non-invalid `HWND` value and safely reports whether it
        // names an existing window.
        let valid = unsafe { IsWindow(Some(hwnd)) }.as_bool();
        if !valid {
            return None;
        }
        // SAFETY: `IsWindow(Some(hwnd))` returned true on this thread, confirming `hwnd` is valid.
        let visible = unsafe { IsWindowVisible(hwnd) }.as_bool();
        visible.then_some(hwnd)
    }

    fn resolve_owner_hwnd() -> Option<HWND> {
        // SAFETY: `GetActiveWindow` takes no arguments and safely returns the active window handle
        // for the calling thread (or a null/invalid `HWND`).
        let active = unsafe { GetActiveWindow() };
        if let Some(hwnd) = usable_hwnd(active) {
            return Some(hwnd);
        }
        // SAFETY: `GetForegroundWindow` takes no arguments and returns the current foreground
        // `HWND` (or a null/invalid `HWND`).
        let fg = unsafe { GetForegroundWindow() };
        if let Some(hwnd) = usable_hwnd(fg) {
            let mut pid = 0u32;
            // SAFETY: `hwnd` passed `usable_hwnd` (`IsWindow`), and `&raw mut pid` points to
            // initialized, aligned, writable stack storage for a `u32`.
            let _ = unsafe { GetWindowThreadProcessId(hwnd, Some(&raw mut pid)) };
            if pid == std::process::id() {
                return Some(hwnd);
            }
        }
        None
    }

    type ComGuard = core::mem::DropGuard<(), fn(())>;

    pub(super) fn init_com_sta(context: &str) -> Result<ComGuard, String> {
        // SAFETY: Initializes COM on the current thread as STA with null reserved pointer; on
        // `S_OK`/`S_FALSE` the returned `DropGuard` balances it with `CoUninitialize` on drop.
        let hr = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        if hr != S_OK && hr != S_FALSE {
            return Err(format!(
                "Failed to initialize Windows COM apartment for {context} (HRESULT {:#010x}).",
                hr.0
            ));
        }
        Ok(core::mem::DropGuard::new((), |()| {
            // SAFETY: Executed once when `ComGuard` drops after `CoInitializeEx` succeeded with
            // `S_OK` or `S_FALSE` on the same STA thread.
            unsafe {
                CoUninitialize();
            }
        }))
    }

    fn read_shell_item_path(item: &IShellItem) -> Result<String, String> {
        // SAFETY: `item` is a live `IShellItem` COM interface on an active STA apartment; on
        // success Windows allocates a NUL-terminated UTF-16 buffer with `CoTaskMemAlloc`.
        let raw_pwstr = unsafe { item.GetDisplayName(SIGDN_FILESYSPATH) }
            .map_err(|err| format!("Selected item is not a filesystem path: {err}"))?;
        let _pwstr_guard = core::mem::DropGuard::new(raw_pwstr, |p| {
            // SAFETY: `p` was allocated by `IShellItem::GetDisplayName` via `CoTaskMemAlloc` and
            // is freed exactly once when `_pwstr_guard` drops.
            unsafe {
                CoTaskMemFree(Some(p.0.cast()));
            }
        });
        // SAFETY: `raw_pwstr` is a non-null, NUL-terminated UTF-16 string returned by Win32 and
        // remains allocated until `_pwstr_guard` drops at the end of this function.
        unsafe { raw_pwstr.to_string() }
            .map_err(|err| format!("Windows dialog returned invalid UTF-16 path data: {err}"))
    }

    fn shell_item_from_dir(dir: &Path) -> Option<IShellItem> {
        let wide_dir = HSTRING::from(dir.as_os_str());
        // SAFETY: `&wide_dir` is a valid NUL-terminated UTF-16 `HSTRING` living for the call,
        // `pbc` is `None`, and COM is initialized on the calling STA thread.
        unsafe { SHCreateItemFromParsingName::<_, _, IShellItem>(&wide_dir, None) }.ok()
    }

    pub(super) fn pick_folder(initial_dir: Option<&Path>, title: &str) -> FolderDialogResult {
        let _com_guard = match init_com_sta("folder dialog") {
            Ok(guard) => guard,
            Err(msg) => return FolderDialogResult::Error(msg),
        };

        let dialog: IFileOpenDialog =
            // SAFETY: COM STA is active via `_com_guard`; `FileOpenDialog` is the standard OS
            // CLSID with `CLSCTX_INPROC_SERVER` and no aggregation outer unknown.
            match unsafe { CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER) } {
                Ok(dlg) => dlg,
                Err(err) => {
                    return FolderDialogResult::Error(format!(
                        "Failed to create Windows folder dialog: {err}"
                    ));
                }
            };

        // SAFETY: `dialog` is a valid `IFileOpenDialog` created on this STA thread.
        let opts = match unsafe { dialog.GetOptions() } {
            Ok(o) => o,
            Err(err) => {
                return FolderDialogResult::Error(format!(
                    "Failed to query Windows folder dialog options: {err}"
                ));
            }
        };
        // SAFETY: `dialog` is a valid `IFileOpenDialog` on this STA thread with supported flags.
        if let Err(err) = unsafe {
            dialog.SetOptions(opts | FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM | FOS_NOCHANGEDIR)
        } {
            return FolderDialogResult::Error(format!(
                "Failed to configure Windows folder dialog options: {err}"
            ));
        }

        let wide_title = HSTRING::from(title);
        // SAFETY: `dialog` is valid on this STA thread and `&wide_title` is a live NUL-terminated
        // UTF-16 string for the duration of the synchronous COM call.
        if let Err(err) = unsafe { dialog.SetTitle(&wide_title) } {
            return FolderDialogResult::Error(format!(
                "Failed to set Windows folder dialog title: {err}"
            ));
        }

        if let Some(item) = initial_dir
            .filter(|p| p.is_dir())
            .and_then(shell_item_from_dir)
        {
            // SAFETY: `dialog` and `item` are live COM interfaces on the same STA thread.
            let _ = unsafe { dialog.SetFolder(&item) };
        }

        let owner = resolve_owner_hwnd();
        // SAFETY: `dialog` is configured on this STA thread and `owner` is either `None` or a
        // validated, visible `HWND` returned by `usable_hwnd`.
        if let Err(err) = unsafe { dialog.Show(owner) } {
            if err.code() == ERROR_CANCELLED.to_hresult() {
                return FolderDialogResult::Cancelled;
            }
            return FolderDialogResult::Error(format!("Windows folder dialog failed: {err}"));
        }

        // SAFETY: `dialog.Show` succeeded on this STA thread, so `GetResult` returns an `IShellItem`.
        let item = match unsafe { dialog.GetResult() } {
            Ok(i) => i,
            Err(err) => {
                return FolderDialogResult::Error(format!(
                    "Failed to read selected Windows folder item: {err}"
                ));
            }
        };

        let raw = match read_shell_item_path(&item) {
            Ok(s) => s,
            Err(msg) => return FolderDialogResult::Error(msg),
        };

        let normalized = normalize_selected_folder_path(&raw);
        if normalized.is_empty() {
            FolderDialogResult::Error("Folder dialog returned an empty directory path.".to_string())
        } else {
            FolderDialogResult::Selected(normalized)
        }
    }

    pub(super) fn capture_owner_hwnd() -> Option<isize> {
        resolve_owner_hwnd().map(|hwnd| hwnd.0 as isize)
    }

    pub(super) fn pick_save_studio_project_with_owner(
        initial_path: &str,
        default_project_name: &str,
        owner_hwnd: Option<isize>,
    ) -> SaveFileDialogResult {
        let _com_guard = match init_com_sta("Save As dialog") {
            Ok(guard) => guard,
            Err(msg) => return SaveFileDialogResult::Error(msg),
        };

        let dialog: IFileSaveDialog =
            // SAFETY: COM STA is active via `_com_guard`; `FileSaveDialog` is the standard OS
            // CLSID with `CLSCTX_INPROC_SERVER` and no aggregation outer unknown.
            match unsafe { CoCreateInstance(&FileSaveDialog, None, CLSCTX_INPROC_SERVER) } {
                Ok(dlg) => dlg,
                Err(err) => {
                    return SaveFileDialogResult::Error(format!(
                        "Failed to create Windows Save As dialog: {err}"
                    ));
                }
            };

        // SAFETY: `dialog` is a valid `IFileSaveDialog` created on this STA thread.
        let opts = match unsafe { dialog.GetOptions() } {
            Ok(o) => o,
            Err(err) => {
                return SaveFileDialogResult::Error(format!(
                    "Failed to query Windows Save As dialog options: {err}"
                ));
            }
        };
        // SAFETY: `dialog` is a valid `IFileSaveDialog` on this STA thread with supported flags.
        if let Err(err) = unsafe {
            dialog.SetOptions(
                opts | FOS_OVERWRITEPROMPT
                    | FOS_FORCEFILESYSTEM
                    | FOS_PATHMUSTEXIST
                    | FOS_NOCHANGEDIR,
            )
        } {
            return SaveFileDialogResult::Error(format!(
                "Failed to configure Windows Save As dialog options: {err}"
            ));
        }

        let (initial_dir, suggested_name) =
            resolve_save_dialog_defaults(initial_path, default_project_name);

        let filter_label_1 = HSTRING::from("SceneGrid Studio Project (*.studio.json)");
        let filter_spec_1 = HSTRING::from("*.studio.json");
        let filter_label_2 = HSTRING::from("JSON Files (*.json)");
        let filter_spec_2 = HSTRING::from("*.json");
        let filter_label_3 = HSTRING::from("All Files (*.*)");
        let filter_spec_3 = HSTRING::from("*.*");
        let filters = [
            COMDLG_FILTERSPEC {
                pszName: PCWSTR(filter_label_1.as_ptr()),
                pszSpec: PCWSTR(filter_spec_1.as_ptr()),
            },
            COMDLG_FILTERSPEC {
                pszName: PCWSTR(filter_label_2.as_ptr()),
                pszSpec: PCWSTR(filter_spec_2.as_ptr()),
            },
            COMDLG_FILTERSPEC {
                pszName: PCWSTR(filter_label_3.as_ptr()),
                pszSpec: PCWSTR(filter_spec_3.as_ptr()),
            },
        ];
        // SAFETY: `dialog` is valid on this STA thread and all six backing `HSTRING` buffers
        // referenced by `PCWSTR` entries in `filters` stay alive for the synchronous COM call.
        if let Err(err) = unsafe { dialog.SetFileTypes(&filters) } {
            return SaveFileDialogResult::Error(format!(
                "Failed to configure Windows Save As file filters: {err}"
            ));
        }
        // SAFETY: `dialog` is valid on this STA thread and 1-based index 1 is within `filters`.
        let _ = unsafe { dialog.SetFileTypeIndex(1) };

        // SAFETY: `dialog` is valid on this STA thread and the temporary `HSTRING` outlives the
        // synchronous `SetDefaultExtension` COM call.
        if let Err(err) = unsafe { dialog.SetDefaultExtension(&HSTRING::from("studio.json")) } {
            return SaveFileDialogResult::Error(format!(
                "Failed to set default extension on Save As dialog: {err}"
            ));
        }
        // SAFETY: `dialog` is valid on this STA thread and the temporary `HSTRING` outlives the
        // synchronous `SetTitle` COM call.
        let set_title_res =
            unsafe { dialog.SetTitle(&HSTRING::from("Save SceneGrid Studio Project")) };
        if let Err(err) = set_title_res {
            return SaveFileDialogResult::Error(format!(
                "Failed to set Windows Save As dialog title: {err}"
            ));
        }
        // SAFETY: `dialog` is valid on this STA thread and the temporary `HSTRING` outlives the
        // synchronous `SetFileName` COM call.
        if let Err(err) = unsafe { dialog.SetFileName(&HSTRING::from(&suggested_name)) } {
            return SaveFileDialogResult::Error(format!(
                "Failed to set initial filename on Save As dialog: {err}"
            ));
        }

        if let Some(item) = initial_dir
            .as_deref()
            .filter(|p| p.is_dir())
            .and_then(shell_item_from_dir)
        {
            // SAFETY: `dialog` and `item` are live COM interfaces on the same STA thread.
            let _ = unsafe { dialog.SetFolder(&item) };
        }

        let owner = owner_hwnd
            .and_then(|raw| usable_hwnd(HWND(raw as *mut core::ffi::c_void)))
            .or_else(resolve_owner_hwnd);
        // SAFETY: `dialog` is configured on this STA thread and `owner` is either `None` or a
        // validated, visible `HWND` returned by `usable_hwnd`.
        if let Err(err) = unsafe { dialog.Show(owner) } {
            if err.code() == ERROR_CANCELLED.to_hresult() {
                return SaveFileDialogResult::Cancelled;
            }
            return SaveFileDialogResult::Error(format!("Windows Save As dialog failed: {err}"));
        }

        // SAFETY: `dialog.Show` succeeded on this STA thread, so `GetResult` returns an `IShellItem`.
        let item = match unsafe { dialog.GetResult() } {
            Ok(i) => i,
            Err(err) => {
                return SaveFileDialogResult::Error(format!(
                    "Failed to read selected Save As destination: {err}"
                ));
            }
        };

        let raw = match read_shell_item_path(&item) {
            Ok(s) => s,
            Err(msg) => return SaveFileDialogResult::Error(msg),
        };
        let cleaned = raw.trim().to_string();
        if cleaned.is_empty() {
            SaveFileDialogResult::Error("Save As dialog returned an empty file path.".to_string())
        } else {
            SaveFileDialogResult::Selected(cleaned)
        }
    }
}

#[cfg(any(target_os = "macos", target_os = "linux", test))]
enum NativeCancelOrError {
    Cancelled,
    Error(String),
}

#[cfg(any(target_os = "macos", target_os = "linux", test))]
enum NativeFileOutcome {
    Selected(String),
    Cancelled,
    Error(String),
}

#[cfg(any(target_os = "macos", target_os = "linux", test))]
impl From<NativeCancelOrError> for NativeFileOutcome {
    fn from(value: NativeCancelOrError) -> Self {
        match value {
            NativeCancelOrError::Cancelled => Self::Cancelled,
            NativeCancelOrError::Error(msg) => Self::Error(msg),
        }
    }
}

#[cfg(any(target_os = "macos", target_os = "linux", test))]
fn parse_newline_delimited_paths(stdout: &str) -> Vec<String> {
    stdout
        .lines()
        .map(strip_matching_quotes)
        .filter(|line| !line.is_empty())
        .map(ToString::to_string)
        .collect()
}

#[cfg(any(target_os = "macos", test))]
const MACOS_OPEN_PROJECT_APPLESCRIPT: &str = "\
on run argv\n\
    set promptTitle to item 1 of argv\n\
    if (count of argv) > 1 then\n\
        set startPath to POSIX file (item 2 of argv)\n\
        return POSIX path of (choose file of type {\"public.json\", \"json\"} with prompt promptTitle default location startPath)\n\
    else\n\
        return POSIX path of (choose file of type {\"public.json\", \"json\"} with prompt promptTitle)\n\
    end if\n\
end run";

#[cfg(any(target_os = "macos", test))]
const MACOS_OPEN_WAV_APPLESCRIPT: &str = "\
on run argv\n\
    set promptTitle to item 1 of argv\n\
    if (count of argv) > 1 then\n\
        set startPath to POSIX file (item 2 of argv)\n\
        return POSIX path of (choose file of type {\"com.microsoft.waveform-audio\", \"wav\"} with prompt promptTitle default location startPath)\n\
    else\n\
        return POSIX path of (choose file of type {\"com.microsoft.waveform-audio\", \"wav\"} with prompt promptTitle)\n\
    end if\n\
end run";

#[cfg(any(target_os = "macos", test))]
const MACOS_OPEN_WAVS_APPLESCRIPT: &str = "\
on run argv\n\
    set promptTitle to item 1 of argv\n\
    if (count of argv) > 1 then\n\
        set startPath to POSIX file (item 2 of argv)\n\
        set chosenFiles to choose file of type {\"com.microsoft.waveform-audio\", \"wav\"} with prompt promptTitle default location startPath with multiple selections allowed\n\
    else\n\
        set chosenFiles to choose file of type {\"com.microsoft.waveform-audio\", \"wav\"} with prompt promptTitle with multiple selections allowed\n\
    end if\n\
    set outPaths to {}\n\
    repeat with f in chosenFiles\n\
        set end of outPaths to POSIX path of f\n\
    end repeat\n\
    set AppleScript's text item delimiters to linefeed\n\
    return outPaths as text\n\
end run";

#[cfg(any(target_os = "macos", test))]
const MACOS_SAVE_PROJECT_APPLESCRIPT: &str = "\
on run argv\n\
    set promptTitle to item 1 of argv\n\
    set defaultName to item 2 of argv\n\
    if (count of argv) > 2 then\n\
        set startPath to POSIX file (item 3 of argv)\n\
        return POSIX path of (choose file name with prompt promptTitle default name defaultName default location startPath)\n\
    else\n\
        return POSIX path of (choose file name with prompt promptTitle default name defaultName)\n\
    end if\n\
end run";

#[cfg(any(target_os = "macos", test))]
fn build_osascript_open_args(
    script: &str,
    title: &str,
    initial_dir: Option<&Path>,
) -> Vec<OsString> {
    let mut args = vec![
        OsString::from("-e"),
        OsString::from(script),
        OsString::from("--"),
        OsString::from(title),
    ];
    if let Some(dir) = initial_dir.filter(|p| !p.is_empty()) {
        args.push(dir.as_os_str().to_os_string());
    }
    args
}

#[cfg(any(target_os = "macos", test))]
fn build_osascript_open_project_args(initial_dir: Option<&Path>) -> Vec<OsString> {
    build_osascript_open_args(
        MACOS_OPEN_PROJECT_APPLESCRIPT,
        "Open SceneGrid Studio Project",
        initial_dir,
    )
}

#[cfg(any(target_os = "macos", test))]
fn build_osascript_open_wav_args(initial_dir: Option<&Path>) -> Vec<OsString> {
    build_osascript_open_args(
        MACOS_OPEN_WAV_APPLESCRIPT,
        "Select WAV Audio Source",
        initial_dir,
    )
}

#[cfg(any(target_os = "macos", test))]
fn build_osascript_open_wavs_args(initial_dir: Option<&Path>) -> Vec<OsString> {
    build_osascript_open_args(
        MACOS_OPEN_WAVS_APPLESCRIPT,
        "Import WAV Audio Files",
        initial_dir,
    )
}

#[cfg(any(target_os = "macos", test))]
fn build_osascript_save_project_args(
    initial_dir: Option<&Path>,
    suggested_name: &str,
) -> Vec<OsString> {
    let mut args = vec![
        OsString::from("-e"),
        OsString::from(MACOS_SAVE_PROJECT_APPLESCRIPT),
        OsString::from("--"),
        OsString::from("Save SceneGrid Studio Project"),
        OsString::from(suggested_name),
    ];
    if let Some(dir) = initial_dir.filter(|p| !p.is_empty()) {
        args.push(dir.as_os_str().to_os_string());
    }
    args
}

#[cfg(any(target_os = "macos", test))]
fn parse_osascript_failure(dialog_kind: &str, stderr: &str) -> NativeCancelOrError {
    let err_trimmed = stderr.trim();
    let lower = err_trimmed.to_ascii_lowercase();
    if lower.contains("(-128)") || lower.contains("user canceled") {
        NativeCancelOrError::Cancelled
    } else if err_trimmed.is_empty() {
        NativeCancelOrError::Error(format!(
            "Failed to open native macOS {dialog_kind} via osascript."
        ))
    } else {
        NativeCancelOrError::Error(format!("Native macOS {dialog_kind} failed: {err_trimmed}"))
    }
}

#[cfg(any(target_os = "macos", test))]
fn parse_osascript_file_outcome(
    dialog_kind: &str,
    success: bool,
    stdout: &str,
    stderr: &str,
) -> NativeFileOutcome {
    if success {
        let cleaned = strip_matching_quotes(stdout);
        if cleaned.is_empty() {
            NativeFileOutcome::Error(format!("macOS {dialog_kind} returned an empty file path."))
        } else {
            NativeFileOutcome::Selected(cleaned.to_string())
        }
    } else {
        parse_osascript_failure(dialog_kind, stderr).into()
    }
}

#[cfg(any(target_os = "macos", test))]
fn parse_osascript_open_file_output(
    dialog_kind: &str,
    success: bool,
    stdout: &str,
    stderr: &str,
) -> OpenFileDialogResult {
    match parse_osascript_file_outcome(dialog_kind, success, stdout, stderr) {
        NativeFileOutcome::Selected(path) => OpenFileDialogResult::Selected(path),
        NativeFileOutcome::Cancelled => OpenFileDialogResult::Cancelled,
        NativeFileOutcome::Error(msg) => OpenFileDialogResult::Error(msg),
    }
}

#[cfg(any(target_os = "macos", test))]
fn parse_osascript_multi_file_output(
    dialog_kind: &str,
    success: bool,
    stdout: &str,
    stderr: &str,
) -> MultiFileDialogResult {
    if success {
        let paths = parse_newline_delimited_paths(stdout);
        if paths.is_empty() {
            MultiFileDialogResult::Error(format!("macOS {dialog_kind} returned no file paths."))
        } else {
            MultiFileDialogResult::Selected(paths)
        }
    } else {
        match parse_osascript_failure(dialog_kind, stderr) {
            NativeCancelOrError::Cancelled => MultiFileDialogResult::Cancelled,
            NativeCancelOrError::Error(msg) => MultiFileDialogResult::Error(msg),
        }
    }
}

#[cfg(any(target_os = "macos", test))]
fn parse_osascript_save_file_output(
    success: bool,
    stdout: &str,
    stderr: &str,
) -> SaveFileDialogResult {
    match parse_osascript_file_outcome("Save As dialog", success, stdout, stderr) {
        NativeFileOutcome::Selected(path) => SaveFileDialogResult::Selected(path),
        NativeFileOutcome::Cancelled => SaveFileDialogResult::Cancelled,
        NativeFileOutcome::Error(msg) => SaveFileDialogResult::Error(msg),
    }
}

#[cfg(target_os = "macos")]
mod macos_file {
    use std::ffi::OsString;
    use std::path::Path;
    use std::process::Command;

    use super::{
        MultiFileDialogResult, OpenFileDialogResult, SaveFileDialogResult,
        build_osascript_open_project_args, build_osascript_open_wav_args,
        build_osascript_open_wavs_args, build_osascript_save_project_args,
        parse_osascript_multi_file_output, parse_osascript_open_file_output,
        parse_osascript_save_file_output, resolve_open_file_initial_dir,
        resolve_open_project_initial_dir, resolve_save_dialog_defaults,
    };

    fn run_osascript(
        args: &[OsString],
        dialog_kind: &str,
    ) -> Result<(bool, String, String), String> {
        let output = Command::new("/usr/bin/osascript")
            .args(args)
            .output()
            .map_err(|err| {
                format!("Failed to launch macOS {dialog_kind} (/usr/bin/osascript): {err}")
            })?;
        let stdout = String::from_utf8_lossy_owned(output.stdout);
        let stderr = String::from_utf8_lossy_owned(output.stderr);
        Ok((output.status.success(), stdout, stderr))
    }

    pub(super) fn pick_open_studio_project(initial_path: &str) -> OpenFileDialogResult {
        let initial_dir = resolve_open_project_initial_dir(initial_path);
        let args = build_osascript_open_project_args(initial_dir.as_deref());
        match run_osascript(&args, "open project dialog") {
            Ok((success, stdout, stderr)) => {
                parse_osascript_open_file_output("open project dialog", success, &stdout, &stderr)
            }
            Err(msg) => OpenFileDialogResult::Error(msg),
        }
    }

    pub(super) fn pick_open_wav_file(initial_dir_hint: Option<&Path>) -> OpenFileDialogResult {
        let initial_dir = resolve_open_file_initial_dir(initial_dir_hint);
        let args = build_osascript_open_wav_args(initial_dir.as_deref());
        match run_osascript(&args, "open WAV dialog") {
            Ok((success, stdout, stderr)) => {
                parse_osascript_open_file_output("open WAV dialog", success, &stdout, &stderr)
            }
            Err(msg) => OpenFileDialogResult::Error(msg),
        }
    }

    pub(super) fn pick_open_wav_files(initial_dir_hint: Option<&Path>) -> MultiFileDialogResult {
        let initial_dir = resolve_open_file_initial_dir(initial_dir_hint);
        let args = build_osascript_open_wavs_args(initial_dir.as_deref());
        match run_osascript(&args, "multi-WAV open dialog") {
            Ok((success, stdout, stderr)) => parse_osascript_multi_file_output(
                "multi-WAV open dialog",
                success,
                &stdout,
                &stderr,
            ),
            Err(msg) => MultiFileDialogResult::Error(msg),
        }
    }

    pub(super) fn pick_save_studio_project(
        initial_path: &str,
        default_project_name: &str,
    ) -> SaveFileDialogResult {
        let (initial_dir, suggested_name) =
            resolve_save_dialog_defaults(initial_path, default_project_name);
        let args = build_osascript_save_project_args(initial_dir.as_deref(), &suggested_name);
        match run_osascript(&args, "Save As dialog") {
            Ok((success, stdout, stderr)) => {
                parse_osascript_save_file_output(success, &stdout, &stderr)
            }
            Err(msg) => SaveFileDialogResult::Error(msg),
        }
    }
}

#[cfg(any(target_os = "macos", test))]
const MACOS_FOLDER_APPLESCRIPT: &str = "\
on run argv\n\
    set promptTitle to item 1 of argv\n\
    if (count of argv) > 1 then\n\
        set startPath to POSIX file (item 2 of argv)\n\
        return POSIX path of (choose folder with prompt promptTitle default location startPath)\n\
    else\n\
        return POSIX path of (choose folder with prompt promptTitle)\n\
    end if\n\
end run";

#[cfg(any(target_os = "macos", test))]
fn build_osascript_folder_args(initial_dir: Option<&Path>, title: &str) -> Vec<OsString> {
    let mut args = vec![
        OsString::from("-e"),
        OsString::from(MACOS_FOLDER_APPLESCRIPT),
        OsString::from("--"),
        OsString::from(title),
    ];
    if let Some(dir) = initial_dir.filter(|p| !p.is_empty()) {
        args.push(dir.as_os_str().to_os_string());
    }
    args
}

#[cfg(any(target_os = "macos", test))]
fn parse_osascript_folder_output(success: bool, stdout: &str, stderr: &str) -> FolderDialogResult {
    if success {
        let normalized = normalize_selected_folder_path(stdout);
        if normalized.is_empty() {
            FolderDialogResult::Error(
                "macOS folder dialog returned an empty directory path.".to_string(),
            )
        } else {
            FolderDialogResult::Selected(normalized)
        }
    } else {
        let err_trimmed = stderr.trim();
        let lower = err_trimmed.to_ascii_lowercase();
        if lower.contains("(-128)") || lower.contains("user canceled") {
            FolderDialogResult::Cancelled
        } else if err_trimmed.is_empty() {
            FolderDialogResult::Error(
                "Failed to open native macOS folder dialog via osascript.".to_string(),
            )
        } else {
            FolderDialogResult::Error(format!("Native macOS folder dialog failed: {err_trimmed}"))
        }
    }
}

#[cfg(target_os = "macos")]
mod macos_folder {
    use std::path::Path;
    use std::process::Command;

    use super::{FolderDialogResult, build_osascript_folder_args, parse_osascript_folder_output};

    pub(super) fn pick_folder(initial_dir: Option<&Path>, title: &str) -> FolderDialogResult {
        let args = build_osascript_folder_args(initial_dir, title);
        let output = match Command::new("/usr/bin/osascript").args(&args).output() {
            Ok(out) => out,
            Err(err) => {
                return FolderDialogResult::Error(format!(
                    "Failed to launch macOS folder dialog (/usr/bin/osascript): {err}"
                ));
            }
        };
        let stdout = String::from_utf8_lossy_owned(output.stdout);
        let stderr = String::from_utf8_lossy_owned(output.stderr);
        parse_osascript_folder_output(output.status.success(), &stdout, &stderr)
    }
}

#[cfg(any(target_os = "linux", test))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LinuxDialogBackend {
    Zenity,
    KDialog,
}

#[cfg(any(target_os = "linux", test))]
fn linux_backend_order(xdg_current_desktop: Option<&str>) -> [LinuxDialogBackend; 2] {
    if xdg_current_desktop.is_some_and(|desktop| desktop.to_ascii_lowercase().contains("kde")) {
        [LinuxDialogBackend::KDialog, LinuxDialogBackend::Zenity]
    } else {
        [LinuxDialogBackend::Zenity, LinuxDialogBackend::KDialog]
    }
}

#[cfg(any(target_os = "linux", test))]
const ZENITY_PROJECT_FILTERS: &[&str] = &[
    "--file-filter=SceneGrid Studio Project (*.studio.json) | *.studio.json",
    "--file-filter=JSON Files (*.json) | *.json",
    "--file-filter=All Files (*) | *",
];

#[cfg(any(target_os = "linux", test))]
const ZENITY_WAV_FILTERS: &[&str] = &[
    "--file-filter=WAV Audio (*.wav) | *.wav *.WAV",
    "--file-filter=All Files (*) | *",
];

#[cfg(any(target_os = "linux", test))]
const KDIALOG_PROJECT_FILTER: &str =
    "SceneGrid Studio Project (*.studio.json);;JSON Files (*.json);;All Files (*)";

#[cfg(any(target_os = "linux", test))]
const KDIALOG_WAV_FILTER: &str = "WAV Audio (*.wav *.WAV);;All Files (*)";

#[cfg(any(target_os = "linux", test))]
fn append_zenity_dir_hint(args: &mut Vec<OsString>, initial_dir: Option<&Path>) {
    if let Some(dir) = initial_dir.filter(|p| !p.is_empty()) {
        let mut flag = OsString::from("--filename=");
        flag.push(dir.as_os_str());
        if !dir.to_string_lossy().ends_with(['/', '\\']) {
            flag.push("/");
        }
        args.push(flag);
    }
}

#[cfg(any(target_os = "linux", test))]
fn build_zenity_folder_args(initial_dir: Option<&Path>, title: &str) -> Vec<OsString> {
    let mut args = vec![
        OsString::from("--file-selection"),
        OsString::from("--directory"),
        OsString::from(format!("--title={title}")),
    ];
    append_zenity_dir_hint(&mut args, initial_dir);
    args
}

#[cfg(any(target_os = "linux", test))]
fn build_zenity_open_args(
    initial_dir: Option<&Path>,
    title: &str,
    filters: &[&str],
) -> Vec<OsString> {
    let mut args = vec![
        OsString::from("--file-selection"),
        OsString::from(format!("--title={title}")),
    ];
    for filter in filters {
        args.push(OsString::from(filter));
    }
    append_zenity_dir_hint(&mut args, initial_dir);
    args
}

#[cfg(any(target_os = "linux", test))]
fn build_zenity_open_project_args(initial_dir: Option<&Path>) -> Vec<OsString> {
    build_zenity_open_args(
        initial_dir,
        "Open SceneGrid Studio Project",
        ZENITY_PROJECT_FILTERS,
    )
}

#[cfg(any(target_os = "linux", test))]
fn build_zenity_open_wav_args(initial_dir: Option<&Path>) -> Vec<OsString> {
    build_zenity_open_args(initial_dir, "Select WAV Audio Source", ZENITY_WAV_FILTERS)
}

#[cfg(any(target_os = "linux", test))]
fn build_zenity_open_wavs_args(initial_dir: Option<&Path>) -> Vec<OsString> {
    let mut args = vec![
        OsString::from("--file-selection"),
        OsString::from("--multiple"),
        OsString::from("--separator=\n"),
        OsString::from("--title=Import WAV Audio Files"),
    ];
    for filter in ZENITY_WAV_FILTERS {
        args.push(OsString::from(filter));
    }
    append_zenity_dir_hint(&mut args, initial_dir);
    args
}

#[cfg(any(target_os = "linux", test))]
fn save_target_hint(initial_dir: Option<&Path>, suggested_name: &str) -> PathBuf {
    match initial_dir.filter(|p| !p.is_empty()) {
        Some(dir) => dir.join(suggested_name),
        None => PathBuf::from(suggested_name),
    }
}

#[cfg(any(target_os = "linux", test))]
fn build_zenity_save_project_args(
    initial_dir: Option<&Path>,
    suggested_name: &str,
) -> Vec<OsString> {
    let mut args = vec![
        OsString::from("--file-selection"),
        OsString::from("--save"),
        OsString::from("--title=Save SceneGrid Studio Project"),
    ];
    for filter in ZENITY_PROJECT_FILTERS {
        args.push(OsString::from(filter));
    }
    let mut filename_flag = OsString::from("--filename=");
    filename_flag.push(save_target_hint(initial_dir, suggested_name));
    args.push(filename_flag);
    args
}

#[cfg(any(target_os = "linux", test))]
fn build_kdialog_folder_args(initial_dir: Option<&Path>, title: &str) -> Vec<OsString> {
    let mut args = vec![
        OsString::from("--title"),
        OsString::from(title),
        OsString::from("--getexistingdirectory"),
    ];
    if let Some(dir) = initial_dir.filter(|p| !p.is_empty()) {
        args.push(dir.as_os_str().to_os_string());
    }
    args
}

#[cfg(any(target_os = "linux", test))]
fn build_kdialog_open_args(initial_dir: Option<&Path>, title: &str, filter: &str) -> Vec<OsString> {
    let start_dir = initial_dir
        .filter(|p| !p.is_empty())
        .map_or_else(|| OsString::from("."), |p| p.as_os_str().to_os_string());
    vec![
        OsString::from("--title"),
        OsString::from(title),
        OsString::from("--getopenfilename"),
        start_dir,
        OsString::from(filter),
    ]
}

#[cfg(any(target_os = "linux", test))]
fn build_kdialog_open_project_args(initial_dir: Option<&Path>) -> Vec<OsString> {
    build_kdialog_open_args(
        initial_dir,
        "Open SceneGrid Studio Project",
        KDIALOG_PROJECT_FILTER,
    )
}

#[cfg(any(target_os = "linux", test))]
fn build_kdialog_open_wav_args(initial_dir: Option<&Path>) -> Vec<OsString> {
    build_kdialog_open_args(initial_dir, "Select WAV Audio Source", KDIALOG_WAV_FILTER)
}

#[cfg(any(target_os = "linux", test))]
fn build_kdialog_open_wavs_args(initial_dir: Option<&Path>) -> Vec<OsString> {
    let start_dir = initial_dir
        .filter(|p| !p.is_empty())
        .map_or_else(|| OsString::from("."), |p| p.as_os_str().to_os_string());
    vec![
        OsString::from("--title"),
        OsString::from("Import WAV Audio Files"),
        OsString::from("--multiple"),
        OsString::from("--separate-output"),
        OsString::from("--getopenfilename"),
        start_dir,
        OsString::from(KDIALOG_WAV_FILTER),
    ]
}

#[cfg(any(target_os = "linux", test))]
fn build_kdialog_save_project_args(
    initial_dir: Option<&Path>,
    suggested_name: &str,
) -> Vec<OsString> {
    vec![
        OsString::from("--title"),
        OsString::from("Save SceneGrid Studio Project"),
        OsString::from("--getsavefilename"),
        save_target_hint(initial_dir, suggested_name).into_os_string(),
        OsString::from(KDIALOG_PROJECT_FILTER),
    ]
}

#[cfg(any(target_os = "linux", test))]
fn stderr_indicates_display_error(stderr: &str) -> bool {
    let lower = stderr.to_ascii_lowercase();
    lower.contains("cannot open display")
        || lower.contains("unable to init server")
        || lower.contains("failed to open display")
        || lower.contains("failed to create display")
        || lower.contains("could not connect to display")
        || lower.contains("could not connect to any x display")
        || lower.contains("cannot connect to x server")
        || lower.contains("no qt platform plugin")
        || lower.contains("qt.qpa")
        || lower.contains("no display")
        || lower.contains("no wayland")
}

#[cfg(any(target_os = "linux", test))]
fn parse_linux_non_zero_outcome(
    backend_name: &str,
    dialog_kind: &str,
    code: Option<i32>,
    stderr: &str,
) -> NativeCancelOrError {
    match code {
        Some(1) => {
            let trimmed = stderr.trim();
            if stderr_indicates_display_error(trimmed) {
                NativeCancelOrError::Error(format!(
                    "Linux {dialog_kind} ({backend_name}) failed to open a graphical display: {trimmed}"
                ))
            } else {
                NativeCancelOrError::Cancelled
            }
        }
        Some(5) if backend_name == "zenity" => NativeCancelOrError::Cancelled,
        other => {
            let trimmed = stderr.trim();
            let detail = if trimmed.is_empty() {
                format!("exit status {other:?}")
            } else {
                trimmed.to_string()
            };
            NativeCancelOrError::Error(format!(
                "Linux {dialog_kind} ({backend_name}) failed: {detail}"
            ))
        }
    }
}

#[cfg(any(target_os = "linux", test))]
fn parse_linux_file_backend_output(
    backend_name: &str,
    dialog_kind: &str,
    code: Option<i32>,
    stdout: &str,
    stderr: &str,
) -> NativeFileOutcome {
    if code == Some(0) {
        let cleaned = strip_matching_quotes(stdout);
        if cleaned.is_empty() {
            NativeFileOutcome::Error(format!(
                "Linux {dialog_kind} ({backend_name}) returned an empty file path."
            ))
        } else {
            NativeFileOutcome::Selected(cleaned.to_string())
        }
    } else {
        parse_linux_non_zero_outcome(backend_name, dialog_kind, code, stderr).into()
    }
}

#[cfg(any(target_os = "linux", test))]
fn parse_linux_open_file_output(
    backend_name: &str,
    dialog_kind: &str,
    code: Option<i32>,
    stdout: &str,
    stderr: &str,
) -> OpenFileDialogResult {
    match parse_linux_file_backend_output(backend_name, dialog_kind, code, stdout, stderr) {
        NativeFileOutcome::Selected(path) => OpenFileDialogResult::Selected(path),
        NativeFileOutcome::Cancelled => OpenFileDialogResult::Cancelled,
        NativeFileOutcome::Error(msg) => OpenFileDialogResult::Error(msg),
    }
}

#[cfg(any(target_os = "linux", test))]
fn parse_linux_multi_file_output(
    backend_name: &str,
    dialog_kind: &str,
    code: Option<i32>,
    stdout: &str,
    stderr: &str,
) -> MultiFileDialogResult {
    if code == Some(0) {
        let paths = parse_newline_delimited_paths(stdout);
        if paths.is_empty() {
            MultiFileDialogResult::Error(format!(
                "Linux {dialog_kind} ({backend_name}) returned no file paths."
            ))
        } else {
            MultiFileDialogResult::Selected(paths)
        }
    } else {
        match parse_linux_non_zero_outcome(backend_name, dialog_kind, code, stderr) {
            NativeCancelOrError::Cancelled => MultiFileDialogResult::Cancelled,
            NativeCancelOrError::Error(msg) => MultiFileDialogResult::Error(msg),
        }
    }
}

#[cfg(any(target_os = "linux", test))]
fn parse_linux_save_file_output(
    backend_name: &str,
    code: Option<i32>,
    stdout: &str,
    stderr: &str,
) -> SaveFileDialogResult {
    match parse_linux_file_backend_output(backend_name, "Save As dialog", code, stdout, stderr) {
        NativeFileOutcome::Selected(path) => SaveFileDialogResult::Selected(path),
        NativeFileOutcome::Cancelled => SaveFileDialogResult::Cancelled,
        NativeFileOutcome::Error(msg) => SaveFileDialogResult::Error(msg),
    }
}

#[cfg(any(target_os = "linux", test))]
fn linux_missing_file_backends_error(dialog_kind: &str, missing_backends: &[&str]) -> String {
    format!(
        "No supported Linux native {dialog_kind} binary was found on PATH (tried: {}). Install zenity or kdialog, or enter the file path directly.",
        missing_backends.join(", ")
    )
}

#[cfg(target_os = "linux")]
mod linux_file {
    use std::ffi::OsString;
    use std::io::ErrorKind;
    use std::path::Path;
    use std::process::Command;

    use super::{
        LinuxDialogBackend, MultiFileDialogResult, OpenFileDialogResult, SaveFileDialogResult,
        build_kdialog_open_project_args, build_kdialog_open_wav_args, build_kdialog_open_wavs_args,
        build_kdialog_save_project_args, build_zenity_open_project_args,
        build_zenity_open_wav_args, build_zenity_open_wavs_args, build_zenity_save_project_args,
        linux_backend_order, linux_missing_file_backends_error, parse_linux_multi_file_output,
        parse_linux_open_file_output, parse_linux_save_file_output, resolve_open_file_initial_dir,
        resolve_open_project_initial_dir, resolve_save_dialog_defaults,
    };

    fn run_linux_file_dialog<T>(
        dialog_kind: &str,
        build_args: impl Fn(LinuxDialogBackend) -> (&'static str, Vec<OsString>),
        parse: impl Fn(&str, Option<i32>, &str, &str) -> T,
        on_error: impl FnOnce(String) -> T,
    ) -> T {
        let desktop = std::env::var("XDG_CURRENT_DESKTOP").ok();
        let backends = linux_backend_order(desktop.as_deref());
        let mut missing_backends = Vec::new();

        for backend in backends {
            let (program, args) = build_args(backend);
            match Command::new(program).args(&args).output() {
                Ok(output) => {
                    let stdout = String::from_utf8_lossy_owned(output.stdout);
                    let stderr = String::from_utf8_lossy_owned(output.stderr);
                    return parse(program, output.status.code(), &stdout, &stderr);
                }
                Err(err) if err.kind() == ErrorKind::NotFound => {
                    missing_backends.push(program);
                }
                Err(err) => {
                    return on_error(format!(
                        "Failed to launch Linux {dialog_kind} ({program}): {err}"
                    ));
                }
            }
        }

        on_error(linux_missing_file_backends_error(
            dialog_kind,
            &missing_backends,
        ))
    }

    pub(super) fn pick_open_studio_project(initial_path: &str) -> OpenFileDialogResult {
        let initial_dir = resolve_open_project_initial_dir(initial_path);
        run_linux_file_dialog(
            "open project dialog",
            |backend| match backend {
                LinuxDialogBackend::Zenity => (
                    "zenity",
                    build_zenity_open_project_args(initial_dir.as_deref()),
                ),
                LinuxDialogBackend::KDialog => (
                    "kdialog",
                    build_kdialog_open_project_args(initial_dir.as_deref()),
                ),
            },
            |program, code, stdout, stderr| {
                parse_linux_open_file_output(program, "open project dialog", code, stdout, stderr)
            },
            OpenFileDialogResult::Error,
        )
    }

    pub(super) fn pick_open_wav_file(initial_dir_hint: Option<&Path>) -> OpenFileDialogResult {
        let initial_dir = resolve_open_file_initial_dir(initial_dir_hint);
        run_linux_file_dialog(
            "open WAV dialog",
            |backend| match backend {
                LinuxDialogBackend::Zenity => {
                    ("zenity", build_zenity_open_wav_args(initial_dir.as_deref()))
                }
                LinuxDialogBackend::KDialog => (
                    "kdialog",
                    build_kdialog_open_wav_args(initial_dir.as_deref()),
                ),
            },
            |program, code, stdout, stderr| {
                parse_linux_open_file_output(program, "open WAV dialog", code, stdout, stderr)
            },
            OpenFileDialogResult::Error,
        )
    }

    pub(super) fn pick_open_wav_files(initial_dir_hint: Option<&Path>) -> MultiFileDialogResult {
        let initial_dir = resolve_open_file_initial_dir(initial_dir_hint);
        run_linux_file_dialog(
            "multi-WAV open dialog",
            |backend| match backend {
                LinuxDialogBackend::Zenity => (
                    "zenity",
                    build_zenity_open_wavs_args(initial_dir.as_deref()),
                ),
                LinuxDialogBackend::KDialog => (
                    "kdialog",
                    build_kdialog_open_wavs_args(initial_dir.as_deref()),
                ),
            },
            |program, code, stdout, stderr| {
                parse_linux_multi_file_output(
                    program,
                    "multi-WAV open dialog",
                    code,
                    stdout,
                    stderr,
                )
            },
            MultiFileDialogResult::Error,
        )
    }

    pub(super) fn pick_save_studio_project(
        initial_path: &str,
        default_project_name: &str,
    ) -> SaveFileDialogResult {
        let (initial_dir, suggested_name) =
            resolve_save_dialog_defaults(initial_path, default_project_name);
        run_linux_file_dialog(
            "Save As dialog",
            |backend| match backend {
                LinuxDialogBackend::Zenity => (
                    "zenity",
                    build_zenity_save_project_args(initial_dir.as_deref(), &suggested_name),
                ),
                LinuxDialogBackend::KDialog => (
                    "kdialog",
                    build_kdialog_save_project_args(initial_dir.as_deref(), &suggested_name),
                ),
            },
            parse_linux_save_file_output,
            SaveFileDialogResult::Error,
        )
    }
}

#[cfg(any(target_os = "linux", test))]
fn parse_linux_backend_output(
    backend_name: &str,
    code: Option<i32>,
    stdout: &str,
    stderr: &str,
) -> FolderDialogResult {
    if code == Some(0) {
        let normalized = normalize_selected_folder_path(stdout);
        if normalized.is_empty() {
            FolderDialogResult::Error(format!(
                "Linux folder dialog ({backend_name}) returned an empty directory path."
            ))
        } else {
            FolderDialogResult::Selected(normalized)
        }
    } else {
        match parse_linux_non_zero_outcome(backend_name, "folder dialog", code, stderr) {
            NativeCancelOrError::Cancelled => FolderDialogResult::Cancelled,
            NativeCancelOrError::Error(msg) => FolderDialogResult::Error(msg),
        }
    }
}

#[cfg(target_os = "linux")]
mod linux_folder {
    use std::io::ErrorKind;
    use std::path::Path;
    use std::process::Command;

    use super::{
        FolderDialogResult, LinuxDialogBackend, build_kdialog_folder_args,
        build_zenity_folder_args, linux_backend_order, parse_linux_backend_output,
    };

    pub(super) fn pick_folder(initial_dir: Option<&Path>, title: &str) -> FolderDialogResult {
        let desktop = std::env::var("XDG_CURRENT_DESKTOP").ok();
        let backends = linux_backend_order(desktop.as_deref());
        let mut missing_backends = Vec::new();

        for backend in backends {
            let (program, args) = match backend {
                LinuxDialogBackend::Zenity => {
                    ("zenity", build_zenity_folder_args(initial_dir, title))
                }
                LinuxDialogBackend::KDialog => {
                    ("kdialog", build_kdialog_folder_args(initial_dir, title))
                }
            };

            match Command::new(program).args(&args).output() {
                Ok(output) => {
                    let stdout = String::from_utf8_lossy_owned(output.stdout);
                    let stderr = String::from_utf8_lossy_owned(output.stderr);
                    return parse_linux_backend_output(
                        program,
                        output.status.code(),
                        &stdout,
                        &stderr,
                    );
                }
                Err(err) if err.kind() == ErrorKind::NotFound => {
                    missing_backends.push(program);
                }
                Err(err) => {
                    return FolderDialogResult::Error(format!(
                        "Failed to launch Linux folder dialog ({program}): {err}"
                    ));
                }
            }
        }

        FolderDialogResult::Error(format!(
            "No supported Linux native folder dialog binary was found on PATH (tried: {}). Install zenity or kdialog, or enter the Export Destination path directly.",
            missing_backends.join(", ")
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_dir(tag: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "scenegrid-studio-dialogs-{tag}-{}-{nanos}",
            std::process::id()
        ));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn normalize_selected_folder_path_trims_quotes_and_trailing_separators() {
        assert_eq!(
            normalize_selected_folder_path("  \"/tmp/dist/\" \n"),
            "/tmp/dist"
        );
        assert_eq!(normalize_selected_folder_path("/"), "/");
        assert_eq!(
            normalize_selected_folder_path(r"C:\exports\"),
            r"C:\exports"
        );
        assert_eq!(normalize_selected_folder_path(r"C:\"), r"C:\");
        assert_eq!(normalize_selected_folder_path("C:/"), "C:/");
        assert_eq!(normalize_selected_folder_path(r"\\"), r"\\");
    }

    #[test]
    fn resolve_folder_initial_dir_uses_usable_dir_or_fallbacks() {
        let root = temp_dir("init-dir");
        let export_dir = root.join("exports");
        let project_dir = root.join("proj");
        fs::create_dir_all(&export_dir).unwrap();
        fs::create_dir_all(&project_dir).unwrap();

        // Direct existing directory wins over project_dir.
        assert_eq!(
            resolve_folder_initial_dir(&export_dir.to_string_lossy(), Some(&project_dir)),
            Some(export_dir.clone())
        );

        // Non-existent nested child uses existing parent directory.
        let nested_new = export_dir.join("new_sub");
        assert_eq!(
            resolve_folder_initial_dir(&nested_new.to_string_lossy(), Some(&project_dir)),
            Some(export_dir)
        );

        // Unusable single-segment relative default (e.g. "export_out" not present) falls back to project_dir.
        assert_eq!(
            resolve_folder_initial_dir("nonexistent_export_out_xyz", Some(&project_dir)),
            Some(project_dir.clone())
        );

        // Blank input falls back to project_dir.
        assert_eq!(
            resolve_folder_initial_dir("   ", Some(&project_dir)),
            Some(project_dir)
        );

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn resolve_source_wav_initial_dir_and_same_dir_respect_project_path_semantics() {
        let root = temp_dir("src-wav-init");
        let project_dir = root.join("proj");
        let rel_wav_dir = project_dir.join("raw/sfx");
        let abs_wav_dir = root.join("external_wavs");
        let existing_file = project_dir.join("not_a_dir.wav");
        fs::create_dir_all(&rel_wav_dir).unwrap();
        fs::create_dir_all(&abs_wav_dir).unwrap();
        fs::write(&existing_file, b"wav").unwrap();

        // Relative configured directory resolves against project_dir when usable.
        assert_eq!(
            resolve_source_wav_initial_dir("raw/sfx", Some(&project_dir)),
            Some(rel_wav_dir.clone())
        );

        // Usable absolute directory wins regardless of project_dir.
        assert_eq!(
            resolve_source_wav_initial_dir(&abs_wav_dir.to_string_lossy(), Some(&project_dir)),
            Some(abs_wav_dir.clone())
        );

        // Missing or non-directory configured value falls back to project_dir.
        assert_eq!(
            resolve_source_wav_initial_dir("missing_raw", Some(&project_dir)),
            Some(project_dir.clone())
        );
        assert_eq!(
            resolve_source_wav_initial_dir("not_a_dir.wav", Some(&project_dir)),
            Some(project_dir.clone())
        );

        // Unsaved project (`project_dir = None`) with a relative value falls back to cwd without inventing project_dir.
        let expected_cwd = std::env::current_dir().ok().filter(|p| p.is_dir());
        assert_eq!(
            resolve_source_wav_initial_dir("raw/sfx", None),
            expected_cwd
        );

        // Same-directory matching works for exact, trailing-slash, and resolved relative paths.
        assert!(source_wav_paths_refer_to_same_dir(
            &rel_wav_dir.to_string_lossy(),
            "raw/sfx",
            Some(&project_dir)
        ));
        assert!(source_wav_paths_refer_to_same_dir(
            &format!("{}/", abs_wav_dir.display()),
            &abs_wav_dir.to_string_lossy(),
            Some(&project_dir)
        ));
        assert!(!source_wav_paths_refer_to_same_dir(
            &abs_wav_dir.to_string_lossy(),
            "raw/sfx",
            Some(&project_dir)
        ));

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn macos_osascript_args_and_output_parsing_cover_selection_cancel_and_errors() {
        let args =
            build_osascript_folder_args(Some(Path::new("/tmp/my out")), "Select Source WAV Folder");
        assert_eq!(args[0], "-e");
        assert_eq!(args[2], "--");
        assert_eq!(args[3], "Select Source WAV Folder");
        assert_eq!(args[4], "/tmp/my out");

        assert_eq!(
            parse_osascript_folder_output(true, "/tmp/my out/\n", ""),
            FolderDialogResult::Selected("/tmp/my out".to_string())
        );
        assert_eq!(
            parse_osascript_folder_output(false, "", "execution error: User canceled. (-128)"),
            FolderDialogResult::Cancelled
        );
        std::assert_matches!(
            parse_osascript_folder_output(true, "   ", ""),
            FolderDialogResult::Error(_)
        );
        std::assert_matches!(
            parse_osascript_folder_output(false, "", "syntax error"),
            FolderDialogResult::Error(msg) if msg.contains("syntax error")
        );
    }

    #[test]
    fn linux_backends_order_args_and_output_parsing_cover_selection_cancel_and_display_errors() {
        assert_eq!(
            linux_backend_order(Some("KDE")),
            [LinuxDialogBackend::KDialog, LinuxDialogBackend::Zenity]
        );
        assert_eq!(
            linux_backend_order(Some("ubuntu:GNOME")),
            [LinuxDialogBackend::Zenity, LinuxDialogBackend::KDialog]
        );

        let z_args =
            build_zenity_folder_args(Some(Path::new("/tmp/exports")), "Select Source WAV Folder");
        assert!(z_args.iter().any(|a| a == "--directory"));
        assert!(
            z_args
                .iter()
                .any(|a| a == "--title=Select Source WAV Folder")
        );
        assert!(z_args.iter().any(|a| a == "--filename=/tmp/exports/"));

        let k_args =
            build_kdialog_folder_args(Some(Path::new("/tmp/exports")), "Select Source WAV Folder");
        assert!(k_args.iter().any(|a| a == "--getexistingdirectory"));
        assert_eq!(k_args[1], "Select Source WAV Folder");
        assert_eq!(k_args.last().unwrap(), "/tmp/exports");

        assert_eq!(
            parse_linux_backend_output("zenity", Some(0), "/tmp/chosen/\n", ""),
            FolderDialogResult::Selected("/tmp/chosen".to_string())
        );
        assert_eq!(
            parse_linux_backend_output("zenity", Some(1), "", ""),
            FolderDialogResult::Cancelled
        );
        assert_eq!(
            parse_linux_backend_output("kdialog", Some(1), "", ""),
            FolderDialogResult::Cancelled
        );
        std::assert_matches!(
            parse_linux_backend_output(
                "zenity",
                Some(1),
                "",
                "Gtk-WARNING **: 12:00:00.000: cannot open display:"
            ),
            FolderDialogResult::Error(msg) if msg.contains("cannot open display")
        );
        std::assert_matches!(
            parse_linux_backend_output(
                "kdialog",
                Some(1),
                "",
                "qt.qpa.xcb: could not connect to display"
            ),
            FolderDialogResult::Error(msg) if msg.contains("could not connect to display")
        );
    }

    #[test]
    fn resolve_save_dialog_defaults_strips_quotes_resolves_parent_and_sanitizes_fallback() {
        let root = temp_dir("save-defaults");
        let existing_proj = root.join("combat_audio.studio.json");
        fs::write(&existing_proj, "{}").unwrap();

        let (dir_from_file, name_from_file) = resolve_save_dialog_defaults(
            &format!("  \"{}\"  ", existing_proj.display()),
            "Ignored Project",
        );
        assert_eq!(dir_from_file, Some(root.clone()));
        assert_eq!(name_from_file, "combat_audio.studio.json");

        let (dir_from_dir, name_from_dir) =
            resolve_save_dialog_defaults(&root.to_string_lossy(), "My Game: v2");
        assert_eq!(dir_from_dir, Some(root.clone()));
        assert_eq!(name_from_dir, "My_Game__v2.studio.json");

        let single_quoted = format!("'{}'", existing_proj.display());
        let (dir_single_quoted, name_single_quoted) =
            resolve_save_dialog_defaults(&single_quoted, "Ignored");
        assert_eq!(dir_single_quoted, Some(root.clone()));
        assert_eq!(name_single_quoted, "combat_audio.studio.json");

        let expected_cwd = std::env::current_dir().ok().filter(|p| p.is_dir());
        let (dir_fallback, name_fallback) = resolve_save_dialog_defaults("   ", "   ");
        assert_eq!(dir_fallback, expected_cwd);
        assert_eq!(name_fallback, "project.studio.json");

        let (dir_missing_parent, name_missing_parent) = resolve_save_dialog_defaults(
            &root
                .join("missing_parent/custom.studio.json")
                .to_string_lossy(),
            "Fallback",
        );
        assert_eq!(dir_missing_parent, expected_cwd);
        assert_eq!(name_missing_parent, "custom.studio.json");

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn resolve_open_initial_dirs_handle_dirs_files_quotes_and_fallbacks() {
        let root = temp_dir("open-init-dirs");
        let sub_dir = root.join("sub");
        fs::create_dir_all(&sub_dir).unwrap();
        let proj_file = sub_dir.join("audio.studio.json");
        fs::write(&proj_file, "{}").unwrap();
        let expected_cwd = std::env::current_dir().ok().filter(|p| p.is_dir());

        assert_eq!(
            resolve_open_file_initial_dir(Some(&sub_dir)),
            Some(sub_dir.clone())
        );
        assert_eq!(
            resolve_open_file_initial_dir(Some(&proj_file)),
            Some(sub_dir.clone())
        );
        assert_eq!(
            resolve_open_file_initial_dir(Some(&sub_dir.join("new_project.studio.json"))),
            Some(sub_dir.clone())
        );
        assert_eq!(
            resolve_open_file_initial_dir(Some(&root.join("no_such_dir/file.wav"))),
            expected_cwd
        );
        assert_eq!(resolve_open_file_initial_dir(None), expected_cwd);

        assert_eq!(
            resolve_open_project_initial_dir(&format!("  \"{}\"  ", proj_file.display())),
            Some(sub_dir.clone())
        );
        assert_eq!(
            resolve_open_project_initial_dir(&format!("'{}'", sub_dir.display())),
            Some(sub_dir)
        );
        assert_eq!(resolve_open_project_initial_dir("   "), expected_cwd);

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn open_and_save_file_dialog_result_variants_are_constructible_and_distinct() {
        let open_selected = OpenFileDialogResult::Selected("temp/game.studio.json".to_string());
        let open_cancelled = OpenFileDialogResult::Cancelled;
        let open_error = OpenFileDialogResult::Error("open dialog launch failed".to_string());
        assert_ne!(open_selected, open_cancelled);
        assert_ne!(open_selected, open_error);
        assert_ne!(open_cancelled, open_error);

        let selected = SaveFileDialogResult::Selected("temp/game.studio.json".to_string());
        let cancelled = SaveFileDialogResult::Cancelled;
        let error = SaveFileDialogResult::Error("dialog launch failed".to_string());

        assert_ne!(selected, cancelled);
        assert_ne!(selected, error);
        assert_ne!(cancelled, error);
    }

    #[test]
    fn macos_file_osascript_args_and_output_parsing_cover_open_wav_and_save() {
        let open_proj_args = build_osascript_open_project_args(Some(Path::new("/tmp/proj")));
        assert_eq!(open_proj_args[0], "-e");
        assert!(
            open_proj_args[1]
                .to_string_lossy()
                .contains("choose file of type {\"public.json\", \"json\"}")
        );
        assert_eq!(open_proj_args[2], "--");
        assert_eq!(open_proj_args[3], "Open SceneGrid Studio Project");
        assert_eq!(open_proj_args[4], "/tmp/proj");

        let open_proj_no_dir = build_osascript_open_project_args(None);
        assert_eq!(open_proj_no_dir.len(), 4);

        let open_wav_args = build_osascript_open_wav_args(Some(Path::new("/tmp/raw")));
        assert!(
            open_wav_args[1]
                .to_string_lossy()
                .contains("choose file of type {\"com.microsoft.waveform-audio\", \"wav\"}")
        );
        assert_eq!(open_wav_args[3], "Select WAV Audio Source");
        assert_eq!(open_wav_args[4], "/tmp/raw");

        let save_args = build_osascript_save_project_args(
            Some(Path::new("/tmp/proj")),
            "combat_audio.studio.json",
        );
        assert!(save_args[1].to_string_lossy().contains("choose file name"));
        assert!(save_args[1].to_string_lossy().contains("default name"));
        assert_eq!(save_args[2], "--");
        assert_eq!(save_args[3], "Save SceneGrid Studio Project");
        assert_eq!(save_args[4], "combat_audio.studio.json");
        assert_eq!(save_args[5], "/tmp/proj");

        let save_no_dir = build_osascript_save_project_args(None, "project.studio.json");
        assert_eq!(save_no_dir.len(), 5);

        assert_eq!(
            parse_osascript_open_file_output(
                "open project dialog",
                true,
                "/tmp/proj/game.studio.json\n",
                ""
            ),
            OpenFileDialogResult::Selected("/tmp/proj/game.studio.json".to_string())
        );
        assert_eq!(
            parse_osascript_open_file_output(
                "open WAV dialog",
                false,
                "",
                "execution error: User canceled. (-128)"
            ),
            OpenFileDialogResult::Cancelled
        );
        std::assert_matches!(
            parse_osascript_open_file_output("open project dialog", true, "   ", ""),
            OpenFileDialogResult::Error(msg) if msg.contains("empty file path")
        );
        std::assert_matches!(
            parse_osascript_open_file_output("open WAV dialog", false, "", "osascript error"),
            OpenFileDialogResult::Error(msg) if msg.contains("osascript error")
        );
        std::assert_matches!(
            parse_osascript_open_file_output("open project dialog", false, "", ""),
            OpenFileDialogResult::Error(msg) if msg.contains("osascript")
        );

        assert_eq!(
            parse_osascript_save_file_output(true, "/tmp/proj/saved.studio.json\n", ""),
            SaveFileDialogResult::Selected("/tmp/proj/saved.studio.json".to_string())
        );
        assert_eq!(
            parse_osascript_save_file_output(false, "", "User canceled. (-128)"),
            SaveFileDialogResult::Cancelled
        );
        std::assert_matches!(
            parse_osascript_save_file_output(true, "  ", ""),
            SaveFileDialogResult::Error(msg) if msg.contains("empty file path")
        );
        std::assert_matches!(
            parse_osascript_save_file_output(false, "", "permission denied"),
            SaveFileDialogResult::Error(msg) if msg.contains("permission denied")
        );
    }

    #[test]
    fn linux_file_backends_args_filters_and_output_parsing_cover_open_wav_and_save() {
        let z_open_proj = build_zenity_open_project_args(Some(Path::new("/tmp/proj")));
        assert!(z_open_proj.iter().any(|a| a == "--file-selection"));
        assert!(!z_open_proj.iter().any(|a| a == "--directory"));
        assert!(!z_open_proj.iter().any(|a| a == "--save"));
        assert!(
            z_open_proj
                .iter()
                .any(|a| a == "--title=Open SceneGrid Studio Project")
        );
        assert!(
            z_open_proj
                .iter()
                .any(|a| a.to_string_lossy().contains("*.studio.json"))
        );
        assert!(z_open_proj.iter().any(|a| a == "--filename=/tmp/proj/"));

        let z_open_wav = build_zenity_open_wav_args(None);
        assert!(
            z_open_wav
                .iter()
                .any(|a| a == "--title=Select WAV Audio Source")
        );
        assert!(
            z_open_wav
                .iter()
                .any(|a| a.to_string_lossy().contains("*.wav"))
        );
        assert!(
            !z_open_wav
                .iter()
                .any(|a| a.to_string_lossy().starts_with("--filename="))
        );

        let z_save =
            build_zenity_save_project_args(Some(Path::new("/tmp/proj")), "game.studio.json");
        assert!(z_save.iter().any(|a| a == "--file-selection"));
        assert!(z_save.iter().any(|a| a == "--save"));
        assert!(!z_save.iter().any(|a| a == "--confirm-overwrite"));
        assert!(
            z_save
                .iter()
                .any(|a| a == "--title=Save SceneGrid Studio Project")
        );
        assert!(
            z_save
                .iter()
                .any(|a| a.to_string_lossy().contains("*.studio.json"))
        );
        let expected_z_save_flag = format!(
            "--filename={}",
            Path::new("/tmp/proj").join("game.studio.json").display()
        );
        assert!(z_save.iter().any(|a| a == expected_z_save_flag.as_str()));

        let z_save_no_dir = build_zenity_save_project_args(None, "project.studio.json");
        assert!(
            z_save_no_dir
                .iter()
                .any(|a| a == "--filename=project.studio.json")
        );

        let k_open_proj = build_kdialog_open_project_args(Some(Path::new("/tmp/proj")));
        assert_eq!(k_open_proj[0], "--title");
        assert_eq!(k_open_proj[1], "Open SceneGrid Studio Project");
        assert_eq!(k_open_proj[2], "--getopenfilename");
        assert_eq!(k_open_proj[3], "/tmp/proj");
        assert!(k_open_proj[4].to_string_lossy().contains("*.studio.json"));

        let k_open_wav = build_kdialog_open_wav_args(None);
        assert_eq!(k_open_wav[2], "--getopenfilename");
        assert_eq!(k_open_wav[3], ".");
        assert!(k_open_wav[4].to_string_lossy().contains("*.wav"));

        let k_save =
            build_kdialog_save_project_args(Some(Path::new("/tmp/proj")), "game.studio.json");
        assert_eq!(k_save[1], "Save SceneGrid Studio Project");
        assert_eq!(k_save[2], "--getsavefilename");
        assert_eq!(
            k_save[3],
            Path::new("/tmp/proj").join("game.studio.json").as_os_str()
        );
        assert!(k_save[4].to_string_lossy().contains("*.studio.json"));

        assert_eq!(
            parse_linux_open_file_output(
                "zenity",
                "open project dialog",
                Some(0),
                "/tmp/proj/game.studio.json\n",
                ""
            ),
            OpenFileDialogResult::Selected("/tmp/proj/game.studio.json".to_string())
        );
        assert_eq!(
            parse_linux_open_file_output("zenity", "open WAV dialog", Some(1), "", ""),
            OpenFileDialogResult::Cancelled
        );
        assert_eq!(
            parse_linux_open_file_output("zenity", "open WAV dialog", Some(5), "", ""),
            OpenFileDialogResult::Cancelled
        );
        std::assert_matches!(
            parse_linux_open_file_output("kdialog", "open project dialog", Some(0), "  \n", ""),
            OpenFileDialogResult::Error(msg) if msg.contains("empty file path")
        );
        std::assert_matches!(
            parse_linux_open_file_output(
                "zenity",
                "open project dialog",
                Some(1),
                "",
                "Gtk-WARNING **: cannot open display:"
            ),
            OpenFileDialogResult::Error(msg) if msg.contains("cannot open display")
        );
        std::assert_matches!(
            parse_linux_open_file_output(
                "kdialog",
                "open WAV dialog",
                Some(2),
                "",
                "unexpected failure"
            ),
            OpenFileDialogResult::Error(msg) if msg.contains("unexpected failure")
        );

        assert_eq!(
            parse_linux_save_file_output("kdialog", Some(0), "/tmp/proj/saved.studio.json\n", ""),
            SaveFileDialogResult::Selected("/tmp/proj/saved.studio.json".to_string())
        );
        assert_eq!(
            parse_linux_save_file_output("kdialog", Some(1), "", ""),
            SaveFileDialogResult::Cancelled
        );
        std::assert_matches!(
            parse_linux_save_file_output(
                "kdialog",
                Some(1),
                "",
                "qt.qpa.xcb: could not connect to display"
            ),
            SaveFileDialogResult::Error(msg) if msg.contains("could not connect to display")
        );
        assert!(
            linux_missing_file_backends_error("Save As dialog", &["zenity", "kdialog"])
                .contains("zenity, kdialog")
        );
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn win32_open_dialog_outcome_distinguishes_selection_cancel_and_errors() {
        let mut selected_buf: Vec<u16> = "C:\\audio\\ping.wav"
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();
        selected_buf.resize(64, 0);
        assert_eq!(
            imp::win32_open_dialog_outcome(1, 0, &selected_buf),
            OpenFileDialogResult::Selected("C:\\audio\\ping.wav".to_string())
        );

        let empty_buf = vec![0u16; 16];
        std::assert_matches!(
            imp::win32_open_dialog_outcome(1, 0, &empty_buf),
            OpenFileDialogResult::Error(msg) if msg.contains("empty file path")
        );
        assert_eq!(
            imp::win32_open_dialog_outcome(0, 0, &empty_buf),
            OpenFileDialogResult::Cancelled
        );
        std::assert_matches!(
            imp::win32_open_dialog_outcome(0, 0x3002, &empty_buf),
            OpenFileDialogResult::Error(msg) if msg.contains("0x00003002")
        );
    }

    #[test]
    fn paths_refer_to_same_file_handles_identical_canonical_different_and_missing_paths() {
        let root = temp_dir("same-file");
        let sub = root.join("sub");
        fs::create_dir_all(&sub).unwrap();
        let file_a = root.join("alpha.studio.json");
        let file_b = root.join("beta.studio.json");
        fs::write(&file_a, "{}").unwrap();
        fs::write(&file_b, "{}").unwrap();

        let dot_dot_a = sub.join("../alpha.studio.json");
        let missing_a = root.join("missing.studio.json");
        let missing_b = root.join("other_missing.studio.json");

        assert!(paths_refer_to_same_file(&file_a, &file_a));
        assert!(paths_refer_to_same_file(&file_a, &dot_dot_a));
        assert!(!paths_refer_to_same_file(&file_a, &file_b));
        assert!(paths_refer_to_same_file(&missing_a, &missing_a));
        assert!(!paths_refer_to_same_file(&missing_a, &missing_b));
        assert!(!paths_refer_to_same_file(&file_a, &missing_a));

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn multi_file_dialog_result_variants_are_constructible_and_distinct() {
        let selected = MultiFileDialogResult::Selected(vec![
            "raw/kick.wav".to_string(),
            "raw/snare.wav".to_string(),
        ]);
        let cancelled = MultiFileDialogResult::Cancelled;
        let error = MultiFileDialogResult::Error("multi-WAV dialog failed".to_string());
        assert_ne!(selected, cancelled);
        assert_ne!(selected, error);
        assert_ne!(cancelled, error);
    }

    #[test]
    fn win32_multi_open_parser_handles_single_multi_root_cancel_and_errors() {
        // Single-file Explorer format: "<full_path>\0\0"
        let mut single_buf: Vec<u16> = "C:\\audio\\ping.wav\0\0".encode_utf16().collect();
        single_buf.resize(64, 0);
        assert_eq!(
            win32_multi_open_dialog_outcome(1, 0, &single_buf),
            MultiFileDialogResult::Selected(vec!["C:\\audio\\ping.wav".to_string()])
        );

        // Multi-file Explorer format: "<dir>\0<file1>\0<file2>\0\0"
        let mut multi_buf: Vec<u16> = "C:\\audio\0ping.wav\0boom.wav\0\0".encode_utf16().collect();
        multi_buf.resize(64, 0);
        assert_eq!(
            win32_multi_open_dialog_outcome(1, 0, &multi_buf),
            MultiFileDialogResult::Selected(vec![
                "C:\\audio\\ping.wav".to_string(),
                "C:\\audio\\boom.wav".to_string(),
            ])
        );

        // Drive root directory already ends with backslash: "C:\\\0a.wav\0b.wav\0\0"
        let root_buf: Vec<u16> = "C:\\\0a.wav\0b.wav\0\0".encode_utf16().collect();
        assert_eq!(
            parse_win32_multi_open_buffer(&root_buf),
            vec!["C:\\a.wav".to_string(), "C:\\b.wav".to_string()]
        );

        let empty_buf = vec![0u16; 16];
        std::assert_matches!(
            win32_multi_open_dialog_outcome(1, 0, &empty_buf),
            MultiFileDialogResult::Error(msg) if msg.contains("no file paths")
        );
        assert_eq!(
            win32_multi_open_dialog_outcome(0, 0, &empty_buf),
            MultiFileDialogResult::Cancelled
        );
        std::assert_matches!(
            win32_multi_open_dialog_outcome(0, WIN32_FNERR_BUFFERTOOSMALL, &empty_buf),
            MultiFileDialogResult::Error(msg) if msg.contains("FNERR_BUFFERTOOSMALL")
        );
        std::assert_matches!(
            win32_multi_open_dialog_outcome(0, 0x3002, &empty_buf),
            MultiFileDialogResult::Error(msg) if msg.contains("0x00003002")
        );
    }

    #[test]
    fn macos_multi_wav_osascript_args_and_output_parsing_cover_multi_cancel_and_errors() {
        let with_dir = build_osascript_open_wavs_args(Some(Path::new("/tmp/raw")));
        assert_eq!(with_dir[0], "-e");
        assert!(
            with_dir[1]
                .to_string_lossy()
                .contains("with multiple selections allowed")
        );
        assert_eq!(with_dir[2], "--");
        assert_eq!(with_dir[3], "Import WAV Audio Files");
        assert_eq!(with_dir[4], "/tmp/raw");

        let without_dir = build_osascript_open_wavs_args(None);
        assert_eq!(without_dir.len(), 4);

        assert_eq!(
            parse_osascript_multi_file_output(
                "multi-WAV open dialog",
                true,
                "/tmp/raw/kick.wav\n/tmp/raw/snare.wav\n",
                ""
            ),
            MultiFileDialogResult::Selected(vec![
                "/tmp/raw/kick.wav".to_string(),
                "/tmp/raw/snare.wav".to_string(),
            ])
        );
        assert_eq!(
            parse_osascript_multi_file_output(
                "multi-WAV open dialog",
                false,
                "",
                "execution error: User canceled. (-128)"
            ),
            MultiFileDialogResult::Cancelled
        );
        std::assert_matches!(
            parse_osascript_multi_file_output("multi-WAV open dialog", true, " \n ", ""),
            MultiFileDialogResult::Error(msg) if msg.contains("no file paths")
        );
        std::assert_matches!(
            parse_osascript_multi_file_output("multi-WAV open dialog", false, "", "osascript boom"),
            MultiFileDialogResult::Error(msg) if msg.contains("osascript boom")
        );
    }

    #[test]
    fn linux_multi_wav_backends_args_and_output_parsing_cover_zenity_kdialog_and_errors() {
        let z_args = build_zenity_open_wavs_args(Some(Path::new("/tmp/raw")));
        assert!(z_args.iter().any(|a| a == "--file-selection"));
        assert!(z_args.iter().any(|a| a == "--multiple"));
        assert!(z_args.iter().any(|a| a == "--separator=\n"));
        assert!(z_args.iter().any(|a| a == "--title=Import WAV Audio Files"));
        assert!(z_args.iter().any(|a| a == "--filename=/tmp/raw/"));

        let k_args = build_kdialog_open_wavs_args(Some(Path::new("/tmp/raw")));
        assert_eq!(k_args[0], "--title");
        assert_eq!(k_args[1], "Import WAV Audio Files");
        assert!(k_args.iter().any(|a| a == "--multiple"));
        assert!(k_args.iter().any(|a| a == "--separate-output"));
        assert!(k_args.iter().any(|a| a == "--getopenfilename"));
        assert!(k_args.iter().any(|a| a == "/tmp/raw"));

        assert_eq!(
            parse_linux_multi_file_output(
                "zenity",
                "multi-WAV open dialog",
                Some(0),
                "/tmp/raw/a.wav\n/tmp/raw/b.wav\n",
                ""
            ),
            MultiFileDialogResult::Selected(vec![
                "/tmp/raw/a.wav".to_string(),
                "/tmp/raw/b.wav".to_string(),
            ])
        );
        assert_eq!(
            parse_linux_multi_file_output("kdialog", "multi-WAV open dialog", Some(1), "", ""),
            MultiFileDialogResult::Cancelled
        );
        assert_eq!(
            parse_linux_multi_file_output("zenity", "multi-WAV open dialog", Some(5), "", ""),
            MultiFileDialogResult::Cancelled
        );
        std::assert_matches!(
            parse_linux_multi_file_output("zenity", "multi-WAV open dialog", Some(0), " \n", ""),
            MultiFileDialogResult::Error(msg) if msg.contains("no file paths")
        );
        std::assert_matches!(
            parse_linux_multi_file_output(
                "zenity",
                "multi-WAV open dialog",
                Some(1),
                "",
                "Gtk-WARNING **: cannot open display:"
            ),
            MultiFileDialogResult::Error(msg) if msg.contains("cannot open display")
        );
        std::assert_matches!(
            parse_linux_multi_file_output(
                "kdialog",
                "multi-WAV open dialog",
                Some(2),
                "",
                "unexpected kdialog error"
            ),
            MultiFileDialogResult::Error(msg) if msg.contains("unexpected kdialog error")
        );
    }
}
