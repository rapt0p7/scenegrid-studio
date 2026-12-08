//! Native OS file dialogs for `.studio.json` / `.wav` files (Windows) and
//! cross-platform folder selection (Windows, Linux, macOS).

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

/// Outcome of requesting a native save-file dialog.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SaveFileDialogResult {
    #[cfg(any(target_os = "windows", test))]
    Selected(String),
    Cancelled,
    Error(String),
}

/// Injectable dialog abstraction allowing headless controller tests without OS GUIs.
pub trait DesktopDialogs {
    fn pick_open_studio_project(&self, initial_path: &str) -> Option<String>;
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
pub struct SystemDialogs;

impl DesktopDialogs for SystemDialogs {
    fn pick_open_studio_project(&self, initial_path: &str) -> Option<String> {
        pick_open_studio_project(initial_path)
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
pub fn validate_selected_folder_for(raw: &str, label: &str) -> Result<String, String> {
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
pub fn validate_selected_folder(raw: &str) -> Result<String, String> {
    validate_selected_folder_for(raw, "export destination")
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

/// Returns `true` when `selected` refers to the same directory as a stored
/// `source_wav_dir` setting (including relative paths resolved against `project_dir`).
pub fn source_wav_paths_refer_to_same_dir(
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
pub fn resolve_source_wav_initial_dir(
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

#[cfg(any(target_os = "windows", test))]
fn resolve_save_dialog_defaults(
    initial_path: &str,
    default_project_name: &str,
) -> (Option<PathBuf>, String) {
    let trimmed = initial_path.trim().trim_matches('"');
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

#[cfg(target_os = "windows")]
mod imp {
    use std::ffi::OsString;
    use std::os::windows::ffi::{OsStrExt, OsStringExt};
    use std::path::Path;

    use windows_sys::Win32::UI::Controls::Dialogs::{
        GetOpenFileNameW, OFN_EXPLORER, OFN_FILEMUSTEXIST, OFN_NOCHANGEDIR, OFN_PATHMUSTEXIST,
        OPENFILENAMEW,
    };

    const BUFFER_CHARS: usize = 32_768;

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

    pub fn pick_open_wav_file(_initial_dir_hint: Option<&Path>) -> Option<String> {
        None
    }
}

pub fn pick_open_studio_project(initial_path: &str) -> Option<String> {
    imp::pick_open_studio_project(initial_path)
}

#[cfg(test)]
pub fn pick_save_studio_project(
    initial_path: &str,
    default_project_name: &str,
) -> SaveFileDialogResult {
    pick_save_studio_project_with_owner(initial_path, default_project_name, None)
}

pub fn capture_dialog_owner_hwnd() -> Option<isize> {
    core::cfg_select! {
        target_os = "windows" => {
            win_shell::capture_owner_hwnd()
        }
        _ => {
            None
        }
    }
}

pub fn pick_save_studio_project_with_owner(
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
        _ => {
            let _ = (initial_path, default_project_name, owner_hwnd);
            SaveFileDialogResult::Cancelled
        }
    }
}

pub fn pick_open_wav_file(initial_dir_hint: Option<&Path>) -> Option<String> {
    imp::pick_open_wav_file(initial_dir_hint)
}

pub fn pick_folder(initial_dir: Option<&Path>, title: &str) -> FolderDialogResult {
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

pub fn pick_export_output_folder(initial_dir: Option<&Path>) -> FolderDialogResult {
    pick_folder(initial_dir, "Select Export Output Folder")
}

pub fn pick_source_wav_folder(initial_dir: Option<&Path>) -> FolderDialogResult {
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
        let valid = unsafe { IsWindow(Some(hwnd)) }.as_bool();
        let visible = unsafe { IsWindowVisible(hwnd) }.as_bool();
        (valid && visible).then_some(hwnd)
    }

    fn resolve_owner_hwnd() -> Option<HWND> {
        let active = unsafe { GetActiveWindow() };
        if let Some(hwnd) = usable_hwnd(active) {
            return Some(hwnd);
        }
        let fg = unsafe { GetForegroundWindow() };
        if let Some(hwnd) = usable_hwnd(fg) {
            let mut pid = 0u32;
            let _ = unsafe { GetWindowThreadProcessId(hwnd, Some(&raw mut pid)) };
            if pid == std::process::id() {
                return Some(hwnd);
            }
        }
        None
    }

    type ComGuard = core::mem::DropGuard<(), fn(())>;

    fn init_com_sta(context: &str) -> Result<ComGuard, String> {
        let hr = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        if hr != S_OK && hr != S_FALSE {
            return Err(format!(
                "Failed to initialize Windows COM apartment for {context} (HRESULT {:#010x}).",
                hr.0
            ));
        }
        Ok(core::mem::DropGuard::new((), |()| unsafe {
            CoUninitialize();
        }))
    }

    fn read_shell_item_path(item: &IShellItem) -> Result<String, String> {
        let raw_pwstr = unsafe { item.GetDisplayName(SIGDN_FILESYSPATH) }
            .map_err(|err| format!("Selected item is not a filesystem path: {err}"))?;
        let _pwstr_guard =
            core::mem::DropGuard::new(raw_pwstr, |p| unsafe { CoTaskMemFree(Some(p.0.cast())) });
        unsafe { raw_pwstr.to_string() }
            .map_err(|err| format!("Windows dialog returned invalid UTF-16 path data: {err}"))
    }

    fn shell_item_from_dir(dir: &Path) -> Option<IShellItem> {
        let wide_dir = HSTRING::from(dir.as_os_str());
        unsafe { SHCreateItemFromParsingName::<_, _, IShellItem>(&wide_dir, None) }.ok()
    }

    pub fn pick_folder(initial_dir: Option<&Path>, title: &str) -> FolderDialogResult {
        let _com_guard = match init_com_sta("folder dialog") {
            Ok(guard) => guard,
            Err(msg) => return FolderDialogResult::Error(msg),
        };

        let dialog: IFileOpenDialog =
            match unsafe { CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER) } {
                Ok(dlg) => dlg,
                Err(err) => {
                    return FolderDialogResult::Error(format!(
                        "Failed to create Windows folder dialog: {err}"
                    ));
                }
            };

        let opts = match unsafe { dialog.GetOptions() } {
            Ok(o) => o,
            Err(err) => {
                return FolderDialogResult::Error(format!(
                    "Failed to query Windows folder dialog options: {err}"
                ));
            }
        };
        if let Err(err) = unsafe {
            dialog.SetOptions(opts | FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM | FOS_NOCHANGEDIR)
        } {
            return FolderDialogResult::Error(format!(
                "Failed to configure Windows folder dialog options: {err}"
            ));
        }

        let wide_title = HSTRING::from(title);
        if let Err(err) = unsafe { dialog.SetTitle(&wide_title) } {
            return FolderDialogResult::Error(format!(
                "Failed to set Windows folder dialog title: {err}"
            ));
        }

        if let Some(item) = initial_dir
            .filter(|p| p.is_dir())
            .and_then(shell_item_from_dir)
        {
            let _ = unsafe { dialog.SetFolder(&item) };
        }

        let owner = resolve_owner_hwnd();
        if let Err(err) = unsafe { dialog.Show(owner) } {
            if err.code() == ERROR_CANCELLED.to_hresult() {
                return FolderDialogResult::Cancelled;
            }
            return FolderDialogResult::Error(format!("Windows folder dialog failed: {err}"));
        }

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

    pub fn capture_owner_hwnd() -> Option<isize> {
        resolve_owner_hwnd().map(|hwnd| hwnd.0 as isize)
    }

    pub fn pick_save_studio_project_with_owner(
        initial_path: &str,
        default_project_name: &str,
        owner_hwnd: Option<isize>,
    ) -> SaveFileDialogResult {
        let _com_guard = match init_com_sta("Save As dialog") {
            Ok(guard) => guard,
            Err(msg) => return SaveFileDialogResult::Error(msg),
        };

        let dialog: IFileSaveDialog =
            match unsafe { CoCreateInstance(&FileSaveDialog, None, CLSCTX_INPROC_SERVER) } {
                Ok(dlg) => dlg,
                Err(err) => {
                    return SaveFileDialogResult::Error(format!(
                        "Failed to create Windows Save As dialog: {err}"
                    ));
                }
            };

        let opts = match unsafe { dialog.GetOptions() } {
            Ok(o) => o,
            Err(err) => {
                return SaveFileDialogResult::Error(format!(
                    "Failed to query Windows Save As dialog options: {err}"
                ));
            }
        };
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
        if let Err(err) = unsafe { dialog.SetFileTypes(&filters) } {
            return SaveFileDialogResult::Error(format!(
                "Failed to configure Windows Save As file filters: {err}"
            ));
        }
        let _ = unsafe { dialog.SetFileTypeIndex(1) };

        if let Err(err) = unsafe { dialog.SetDefaultExtension(&HSTRING::from("studio.json")) } {
            return SaveFileDialogResult::Error(format!(
                "Failed to set default extension on Save As dialog: {err}"
            ));
        }
        if let Err(err) =
            unsafe { dialog.SetTitle(&HSTRING::from("Save SceneGrid Studio Project")) }
        {
            return SaveFileDialogResult::Error(format!(
                "Failed to set Windows Save As dialog title: {err}"
            ));
        }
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
            let _ = unsafe { dialog.SetFolder(&item) };
        }

        let owner = owner_hwnd
            .and_then(|raw| usable_hwnd(HWND(raw as *mut core::ffi::c_void)))
            .or_else(resolve_owner_hwnd);
        if let Err(err) = unsafe { dialog.Show(owner) } {
            if err.code() == ERROR_CANCELLED.to_hresult() {
                return SaveFileDialogResult::Cancelled;
            }
            return SaveFileDialogResult::Error(format!("Windows Save As dialog failed: {err}"));
        }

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

    pub fn pick_folder(initial_dir: Option<&Path>, title: &str) -> FolderDialogResult {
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
fn build_zenity_folder_args(initial_dir: Option<&Path>, title: &str) -> Vec<OsString> {
    let mut args = vec![
        OsString::from("--file-selection"),
        OsString::from("--directory"),
        OsString::from(format!("--title={title}")),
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

    pub fn pick_folder(initial_dir: Option<&Path>, title: &str) -> FolderDialogResult {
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

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn save_file_dialog_result_variants_are_constructible_and_distinct() {
        let selected = SaveFileDialogResult::Selected("temp/game.studio.json".to_string());
        let cancelled = SaveFileDialogResult::Cancelled;
        let error = SaveFileDialogResult::Error("dialog launch failed".to_string());

        assert_ne!(selected, cancelled);
        assert_ne!(selected, error);
        assert_ne!(cancelled, error);
    }
}
