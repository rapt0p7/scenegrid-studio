//! Native OS file dialogs for picking `.studio.json` project files and `.wav` assets.

use std::path::Path;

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
                .filter(|p| !p.as_os_str().is_empty() && p.is_dir())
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
