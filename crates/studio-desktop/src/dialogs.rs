//! Native OS file dialogs for `.studio.json` / `.wav` files (Windows) and
//! cross-platform export output folder selection (Windows, Linux, macOS).

#[cfg(any(target_os = "macos", target_os = "linux", test))]
use std::ffi::OsString;
use std::path::{Path, PathBuf};

/// Outcome of requesting a native folder chooser dialog.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FolderDialogResult {
    Selected(String),
    Cancelled,
    Error(String),
}

/// Injectable dialog abstraction allowing headless controller tests without OS GUIs.
pub trait DesktopDialogs {
    fn pick_open_studio_project(&self, initial_path: &str) -> Option<String>;
    fn pick_save_studio_project(
        &self,
        initial_path: &str,
        default_project_name: &str,
    ) -> Option<String>;
    fn pick_export_output_folder(&self, initial_dir: Option<&Path>) -> FolderDialogResult;
}

/// Production desktop dialog implementation backed by native platform dialogs.
#[derive(Debug, Default, Clone, Copy)]
pub struct SystemDialogs;

impl DesktopDialogs for SystemDialogs {
    fn pick_open_studio_project(&self, initial_path: &str) -> Option<String> {
        pick_open_studio_project(initial_path)
    }

    fn pick_save_studio_project(
        &self,
        initial_path: &str,
        default_project_name: &str,
    ) -> Option<String> {
        pick_save_studio_project(initial_path, default_project_name)
    }

    fn pick_export_output_folder(&self, initial_dir: Option<&Path>) -> FolderDialogResult {
        pick_export_output_folder(initial_dir)
    }
}

/// Normalizes a raw directory path string returned by a user or native dialog.
pub fn normalize_selected_folder_path(raw: &str) -> String {
    let mut trimmed = raw.trim();
    if trimmed.len() >= 2
        && ((trimmed.starts_with('"') && trimmed.ends_with('"'))
            || (trimmed.starts_with('\'') && trimmed.ends_with('\'')))
    {
        trimmed = trimmed[1..trimmed.len() - 1].trim();
    }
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
pub fn validate_selected_folder(raw: &str) -> Result<String, String> {
    let cleaned = normalize_selected_folder_path(raw);
    if cleaned.is_empty() {
        return Err("Selected export output folder path is empty.".to_string());
    }
    if cleaned.chars().any(char::is_control) {
        return Err(
            "Selected export output folder contains invalid control characters.".to_string(),
        );
    }
    let path = Path::new(&cleaned);
    if path.is_file() {
        return Err(format!(
            "Selected export destination '{cleaned}' points to a file; choose a directory."
        ));
    }
    if !path.is_dir() {
        return Err(format!(
            "Selected export destination '{cleaned}' is not a usable directory."
        ));
    }
    Ok(cleaned)
}

/// Returns `true` when `selected` refers to the same directory as `configured`.
pub fn paths_refer_to_same_dir(selected: &str, configured: &str) -> bool {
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

/// Resolves the initial directory for the export-output folder chooser.
///
/// Uses `current_dir_input` when it is an existing directory (or has an existing
/// parent directory), then falls back to `project_dir`, and finally the current
/// working directory.
pub fn resolve_folder_initial_dir(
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

fn absolutize_dir(path: &Path) -> PathBuf {
    if path.is_absolute() {
        path.to_path_buf()
    } else if let Ok(cwd) = std::env::current_dir() {
        cwd.join(path)
    } else {
        path.to_path_buf()
    }
}

#[cfg(target_os = "windows")]
mod imp {
    use std::ffi::OsString;
    use std::os::windows::ffi::{OsStrExt, OsStringExt};
    use std::path::{Path, PathBuf};

    use windows_sys::Win32::UI::Controls::Dialogs::{
        GetOpenFileNameW, GetSaveFileNameW, OFN_EXPLORER, OFN_FILEMUSTEXIST, OFN_NOCHANGEDIR,
        OFN_OVERWRITEPROMPT, OFN_PATHMUSTEXIST, OPENFILENAMEW,
    };

    const BUFFER_CHARS: usize = 32_768;

    pub(super) fn to_wide_null(s: &str) -> Vec<u16> {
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

    pub(super) fn from_wide_buffer(buf: &[u16]) -> Option<String> {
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

    pub fn pick_open_studio_project(initial_path: &str) -> Option<String> {
        let trimmed = initial_path.trim().trim_matches('"');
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

        let mut ofn: OPENFILENAMEW = unsafe { std::mem::zeroed() };
        ofn.lStructSize = std::mem::size_of::<OPENFILENAMEW>() as u32;
        ofn.lpstrFilter = filter.as_ptr();
        ofn.nFilterIndex = 1;
        ofn.lpstrFile = file_buf.as_mut_ptr();
        ofn.nMaxFile = file_buf.len() as u32;
        ofn.lpstrInitialDir = initial_dir
            .as_ref()
            .map_or(std::ptr::null(), |v| v.as_ptr());
        ofn.lpstrTitle = title.as_ptr();
        ofn.Flags = OFN_EXPLORER | OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR;

        let ok = unsafe { GetOpenFileNameW(&mut ofn) };
        if ok != 0 {
            from_wide_buffer(&file_buf)
        } else {
            None
        }
    }

    pub fn pick_save_studio_project(
        initial_path: &str,
        default_project_name: &str,
    ) -> Option<String> {
        let trimmed = initial_path.trim().trim_matches('"');
        let hint_path = if trimmed.is_empty() {
            None
        } else {
            Some(PathBuf::from(trimmed))
        };
        let initial_dir = resolve_initial_dir(hint_path.as_deref());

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

        let filter = wide_filter(&[
            ("SceneGrid Studio Project (*.studio.json)", "*.studio.json"),
            ("JSON Files (*.json)", "*.json"),
            ("All Files (*.*)", "*.*"),
        ]);
        let def_ext = to_wide_null("studio.json");
        let title = to_wide_null("Save SceneGrid Studio Project");

        let mut file_buf = vec![0u16; BUFFER_CHARS];
        for (idx, unit) in OsString::from(&suggested_name)
            .encode_wide()
            .take(BUFFER_CHARS - 1)
            .enumerate()
        {
            file_buf[idx] = unit;
        }

        let mut ofn: OPENFILENAMEW = unsafe { std::mem::zeroed() };
        ofn.lStructSize = std::mem::size_of::<OPENFILENAMEW>() as u32;
        ofn.lpstrFilter = filter.as_ptr();
        ofn.nFilterIndex = 1;
        ofn.lpstrFile = file_buf.as_mut_ptr();
        ofn.nMaxFile = file_buf.len() as u32;
        ofn.lpstrInitialDir = initial_dir
            .as_ref()
            .map_or(std::ptr::null(), |v| v.as_ptr());
        ofn.lpstrTitle = title.as_ptr();
        ofn.lpstrDefExt = def_ext.as_ptr();
        ofn.Flags = OFN_EXPLORER | OFN_OVERWRITEPROMPT | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR;

        let ok = unsafe { GetSaveFileNameW(&mut ofn) };
        if ok != 0 {
            from_wide_buffer(&file_buf)
        } else {
            None
        }
    }

    pub fn pick_open_wav_file(initial_dir_hint: Option<&Path>) -> Option<String> {
        let initial_dir = resolve_initial_dir(initial_dir_hint);
        let filter = wide_filter(&[("WAV Audio (*.wav)", "*.wav"), ("All Files (*.*)", "*.*")]);
        let title = to_wide_null("Select WAV Audio Source");
        let mut file_buf = vec![0u16; BUFFER_CHARS];

        let mut ofn: OPENFILENAMEW = unsafe { std::mem::zeroed() };
        ofn.lStructSize = std::mem::size_of::<OPENFILENAMEW>() as u32;
        ofn.lpstrFilter = filter.as_ptr();
        ofn.nFilterIndex = 1;
        ofn.lpstrFile = file_buf.as_mut_ptr();
        ofn.nMaxFile = file_buf.len() as u32;
        ofn.lpstrInitialDir = initial_dir
            .as_ref()
            .map_or(std::ptr::null(), |v| v.as_ptr());
        ofn.lpstrTitle = title.as_ptr();
        ofn.Flags = OFN_EXPLORER | OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR;

        let ok = unsafe { GetOpenFileNameW(&mut ofn) };
        if ok != 0 {
            from_wide_buffer(&file_buf)
        } else {
            None
        }
    }
}

#[cfg(not(target_os = "windows"))]
mod imp {
    use std::path::Path;

    pub fn pick_open_studio_project(_initial_path: &str) -> Option<String> {
        None
    }

    pub fn pick_save_studio_project(
        _initial_path: &str,
        _default_project_name: &str,
    ) -> Option<String> {
        None
    }

    pub fn pick_open_wav_file(_initial_dir_hint: Option<&Path>) -> Option<String> {
        None
    }
}

pub fn pick_open_studio_project(initial_path: &str) -> Option<String> {
    imp::pick_open_studio_project(initial_path)
}

pub fn pick_save_studio_project(initial_path: &str, default_project_name: &str) -> Option<String> {
    imp::pick_save_studio_project(initial_path, default_project_name)
}

pub fn pick_open_wav_file(initial_dir_hint: Option<&Path>) -> Option<String> {
    imp::pick_open_wav_file(initial_dir_hint)
}

pub fn pick_export_output_folder(initial_dir: Option<&Path>) -> FolderDialogResult {
    core::cfg_select! {
        target_os = "windows" => {
            win_folder::pick_folder(initial_dir)
        }
        target_os = "macos" => {
            macos_folder::pick_folder(initial_dir)
        }
        target_os = "linux" => {
            linux_folder::pick_folder(initial_dir)
        }
        _ => {
            let _ = initial_dir;
            FolderDialogResult::Error(
                "Native folder chooser is not supported on this platform.".to_string(),
            )
        }
    }
}

#[cfg(target_os = "windows")]
mod win_folder {
    use std::path::Path;

    use windows_sys::Win32::Foundation::{HWND, LPARAM, MAX_PATH, S_FALSE, S_OK, WPARAM};
    use windows_sys::Win32::System::Com::{
        COINIT_APARTMENTTHREADED, CoInitializeEx, CoTaskMemFree, CoUninitialize,
    };
    use windows_sys::Win32::UI::Shell::{
        BFFM_INITIALIZED, BFFM_SETSELECTIONW, BIF_EDITBOX, BIF_NEWDIALOGSTYLE,
        BIF_RETURNONLYFSDIRS, BROWSEINFOW, GPFIDL_DEFAULT, SHBrowseForFolderW,
        SHGetPathFromIDListEx,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::SendMessageW;

    use super::imp::{from_wide_buffer, to_wide_null};
    use super::{FolderDialogResult, normalize_selected_folder_path};

    const FOLDER_PATH_CHARS: usize = 32_768;

    unsafe extern "system" fn browse_folder_callback(
        hwnd: HWND,
        umsg: u32,
        _lparam: LPARAM,
        lpdata: LPARAM,
    ) -> i32 {
        if umsg == BFFM_INITIALIZED && lpdata != 0 {
            unsafe {
                SendMessageW(hwnd, BFFM_SETSELECTIONW, 1 as WPARAM, lpdata);
            }
        }
        0
    }

    pub fn pick_folder(initial_dir: Option<&Path>) -> FolderDialogResult {
        let hr = unsafe { CoInitializeEx(std::ptr::null(), COINIT_APARTMENTTHREADED as u32) };
        if hr != S_OK && hr != S_FALSE {
            return FolderDialogResult::Error(format!(
                "Failed to initialize Windows COM apartment for folder dialog (HRESULT {hr:#010x})."
            ));
        }
        let _com_guard = core::mem::DropGuard::new((), |()| unsafe { CoUninitialize() });

        let title = to_wide_null("Select Export Output Folder");
        let mut display_buf = vec![0u16; MAX_PATH as usize];
        let initial_wide = initial_dir
            .filter(|p| p.is_dir())
            .map(|p| to_wide_null(&p.to_string_lossy()));

        let bi = BROWSEINFOW {
            pszDisplayName: display_buf.as_mut_ptr(),
            lpszTitle: title.as_ptr(),
            ulFlags: BIF_RETURNONLYFSDIRS | BIF_NEWDIALOGSTYLE | BIF_EDITBOX,
            lpfn: Some(browse_folder_callback),
            lParam: initial_wide
                .as_ref()
                .map_or(0, |wide| wide.as_ptr() as LPARAM),
            ..Default::default()
        };

        let pidl = unsafe { SHBrowseForFolderW(&raw const bi) };
        if pidl.is_null() {
            return FolderDialogResult::Cancelled;
        }
        let _pidl_guard =
            core::mem::DropGuard::new(pidl, |ptr| unsafe { CoTaskMemFree(ptr.cast()) });

        let mut path_buf = vec![0u16; FOLDER_PATH_CHARS];
        let ok = unsafe {
            SHGetPathFromIDListEx(
                pidl,
                path_buf.as_mut_ptr(),
                path_buf.len() as u32,
                GPFIDL_DEFAULT,
            )
        };
        if ok == 0 {
            return FolderDialogResult::Error(
                "Selected item is not a filesystem directory path.".to_string(),
            );
        }

        match from_wide_buffer(&path_buf) {
            Some(raw) => {
                let normalized = normalize_selected_folder_path(&raw);
                if normalized.is_empty() {
                    FolderDialogResult::Error(
                        "Folder dialog returned an empty directory path.".to_string(),
                    )
                } else {
                    FolderDialogResult::Selected(normalized)
                }
            }
            None => FolderDialogResult::Error(
                "Folder dialog returned an empty directory path.".to_string(),
            ),
        }
    }
}

#[cfg(any(target_os = "macos", test))]
const MACOS_FOLDER_APPLESCRIPT: &str = "\
on run argv\n\
    if (count of argv) > 0 then\n\
        set startPath to POSIX file (item 1 of argv)\n\
        return POSIX path of (choose folder with prompt \"Select Export Output Folder\" default location startPath)\n\
    else\n\
        return POSIX path of (choose folder with prompt \"Select Export Output Folder\")\n\
    end if\n\
end run";

#[cfg(any(target_os = "macos", test))]
fn build_osascript_folder_args(initial_dir: Option<&Path>) -> Vec<OsString> {
    let mut args = vec![
        OsString::from("-e"),
        OsString::from(MACOS_FOLDER_APPLESCRIPT),
    ];
    if let Some(dir) = initial_dir.filter(|p| !p.is_empty()) {
        args.push(OsString::from("--"));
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

    pub fn pick_folder(initial_dir: Option<&Path>) -> FolderDialogResult {
        let args = build_osascript_folder_args(initial_dir);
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
fn build_zenity_folder_args(initial_dir: Option<&Path>) -> Vec<OsString> {
    let mut args = vec![
        OsString::from("--file-selection"),
        OsString::from("--directory"),
        OsString::from("--title=Select Export Output Folder"),
    ];
    if let Some(dir) = initial_dir.filter(|p| !p.is_empty()) {
        let mut flag = OsString::from("--filename=");
        flag.push(dir.as_os_str());
        if !dir.to_string_lossy().ends_with(['/', '\\']) {
            flag.push("/");
        }
        args.push(flag);
    }
    args
}

#[cfg(any(target_os = "linux", test))]
fn build_kdialog_folder_args(initial_dir: Option<&Path>) -> Vec<OsString> {
    let mut args = vec![
        OsString::from("--title"),
        OsString::from("Select Export Output Folder"),
        OsString::from("--getexistingdirectory"),
    ];
    if let Some(dir) = initial_dir.filter(|p| !p.is_empty()) {
        args.push(dir.as_os_str().to_os_string());
    }
    args
}

#[cfg(any(target_os = "linux", test))]
fn stderr_indicates_display_error(stderr: &str) -> bool {
    let lower = stderr.to_ascii_lowercase();
    lower.contains("cannot open display")
        || lower.contains("unable to init server")
        || lower.contains("failed to open display")
        || lower.contains("could not connect to display")
        || lower.contains("could not connect to any x display")
        || lower.contains("cannot connect to x server")
        || lower.contains("no qt platform plugin")
        || lower.contains("qt.qpa")
        || lower.contains("no display")
}

#[cfg(any(target_os = "linux", test))]
fn parse_linux_backend_output(
    backend_name: &str,
    code: Option<i32>,
    stdout: &str,
    stderr: &str,
) -> FolderDialogResult {
    match code {
        Some(0) => {
            let normalized = normalize_selected_folder_path(stdout);
            if normalized.is_empty() {
                FolderDialogResult::Error(format!(
                    "Linux folder dialog ({backend_name}) returned an empty directory path."
                ))
            } else {
                FolderDialogResult::Selected(normalized)
            }
        }
        Some(1) => {
            let trimmed = stderr.trim();
            if stderr_indicates_display_error(trimmed) {
                FolderDialogResult::Error(format!(
                    "Linux folder dialog ({backend_name}) failed to open a graphical display: {trimmed}"
                ))
            } else {
                FolderDialogResult::Cancelled
            }
        }
        Some(5) if backend_name == "zenity" => FolderDialogResult::Cancelled,
        other => {
            let trimmed = stderr.trim();
            let detail = if trimmed.is_empty() {
                format!("exit status {other:?}")
            } else {
                trimmed.to_string()
            };
            FolderDialogResult::Error(format!(
                "Linux folder dialog ({backend_name}) failed: {detail}"
            ))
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

    pub fn pick_folder(initial_dir: Option<&Path>) -> FolderDialogResult {
        let desktop = std::env::var("XDG_CURRENT_DESKTOP").ok();
        let backends = linux_backend_order(desktop.as_deref());
        let mut missing_backends = Vec::new();

        for backend in backends {
            let (program, args) = match backend {
                LinuxDialogBackend::Zenity => ("zenity", build_zenity_folder_args(initial_dir)),
                LinuxDialogBackend::KDialog => ("kdialog", build_kdialog_folder_args(initial_dir)),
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
    fn macos_osascript_args_and_output_parsing_cover_selection_cancel_and_errors() {
        let args = build_osascript_folder_args(Some(Path::new("/tmp/my out")));
        assert_eq!(args[0], "-e");
        assert_eq!(args[2], "--");
        assert_eq!(args[3], "/tmp/my out");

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

        let z_args = build_zenity_folder_args(Some(Path::new("/tmp/exports")));
        assert!(z_args.iter().any(|a| a == "--directory"));
        assert!(z_args.iter().any(|a| a == "--filename=/tmp/exports/"));

        let k_args = build_kdialog_folder_args(Some(Path::new("/tmp/exports")));
        assert!(k_args.iter().any(|a| a == "--getexistingdirectory"));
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
}
