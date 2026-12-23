//! Workspace filesystem boundary enforcement for `studio-mcp` file-touching tools.

use std::ffi::OsString;
use std::fs;
use std::path::{Component, Path, PathBuf};

use crate::error::McpToolError;

/// Canonicalized workspace root enforcing that all file operations stay inside the workspace.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkspaceBoundary {
    root: PathBuf,
}

impl WorkspaceBoundary {
    /// Creates a new boundary rooted at `root`, canonicalizing and verifying it is a directory.
    pub fn new(root: impl AsRef<Path>) -> Result<Self, McpToolError> {
        let root_ref = root.as_ref();
        let canonical = fs::canonicalize(root_ref).map_err(|err| McpToolError::InvalidPath {
            path: root_ref.display().to_string(),
            reason: format!("workspace root could not be canonicalized: {err}"),
        })?;
        if !canonical.is_dir() {
            return Err(McpToolError::InvalidPath {
                path: root_ref.display().to_string(),
                reason: "workspace root must be an existing directory".to_string(),
            });
        }
        Ok(Self { root: canonical })
    }

    /// Returns the canonicalized workspace root path used for containment checks.
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Returns the workspace root formatted for user display and `StudioCore` paths.
    pub fn display_root(&self) -> PathBuf {
        strip_windows_verbatim_prefix(self.root.clone())
    }

    /// Resolves an existing path relative to the workspace root, rejecting escapes and symlinks
    /// pointing outside the workspace.
    pub fn resolve_existing_path(&self, raw: impl AsRef<Path>) -> Result<PathBuf, McpToolError> {
        let raw_ref = raw.as_ref();
        let candidate = self.resolve_target_path_canonical(&self.root, raw_ref)?;

        match fs::canonicalize(&candidate) {
            Ok(canonical) => {
                if !canonical.starts_with(&self.root) {
                    return Err(self.outside_error(raw_ref));
                }
                Ok(strip_windows_verbatim_prefix(canonical))
            }
            Err(err) => {
                if fs::symlink_metadata(&candidate).is_ok_and(|meta| meta.file_type().is_symlink())
                {
                    return Err(self.classify_dangling_symlink(&candidate, raw_ref));
                }
                Err(McpToolError::InvalidPath {
                    path: raw_ref.display().to_string(),
                    reason: format!("path does not exist or cannot be accessed: {err}"),
                })
            }
        }
    }

    /// Resolves a potentially non-existent target path relative to the workspace root,
    /// rejecting lexical `..` traversal and symlink ancestor escapes.
    pub fn resolve_target_path(&self, raw: impl AsRef<Path>) -> Result<PathBuf, McpToolError> {
        self.resolve_target_path_from(&self.root, raw)
    }

    /// Resolves a potentially non-existent target path relative to `base_dir` (when `raw` is
    /// relative) and verifies it stays inside the workspace root.
    pub fn resolve_target_path_from(
        &self,
        base_dir: &Path,
        raw: impl AsRef<Path>,
    ) -> Result<PathBuf, McpToolError> {
        let canonical = self.resolve_target_path_canonical(base_dir, raw.as_ref())?;
        Ok(strip_windows_verbatim_prefix(canonical))
    }

    /// Resolves an export destination directory inside the workspace root.
    ///
    /// Rejects both escaping paths and the workspace root directory itself because transactional
    /// package export creates its staging sibling directory in `output_dir.parent()`.
    pub fn resolve_export_dir(&self, raw: impl AsRef<Path>) -> Result<PathBuf, McpToolError> {
        let raw_ref = raw.as_ref();
        let canonical = self.resolve_target_path_canonical(&self.root, raw_ref)?;
        if canonical == self.root {
            return Err(McpToolError::PathOutsideWorkspace {
                requested: raw_ref.display().to_string(),
                workspace_root: self.display_root().display().to_string(),
            });
        }
        Ok(strip_windows_verbatim_prefix(canonical))
    }

    fn resolve_target_path_canonical(
        &self,
        base_dir: &Path,
        raw: &Path,
    ) -> Result<PathBuf, McpToolError> {
        let raw_text = raw.to_string_lossy();
        if raw_text.trim().is_empty() {
            return Err(McpToolError::InvalidPath {
                path: raw_text.into_owned(),
                reason: "path must not be empty".to_string(),
            });
        }
        if raw_text.chars().any(char::is_control) {
            return Err(McpToolError::InvalidPath {
                path: raw_text.into_owned(),
                reason: "path contains invalid control characters".to_string(),
            });
        }
        if !raw.is_absolute()
            && (raw.has_root() || matches!(raw.components().next(), Some(Component::Prefix(_))))
        {
            return Err(McpToolError::InvalidPath {
                path: raw_text.into_owned(),
                reason: "drive-relative or root-relative paths are not allowed".to_string(),
            });
        }

        let joined = if raw.is_absolute() {
            raw.to_path_buf()
        } else if base_dir.is_absolute() {
            base_dir.join(raw)
        } else {
            self.root.join(base_dir).join(raw)
        };

        let (root_prefix, mut segments) = self.normalize_lexical(&joined, raw)?;

        let mut cursor = root_prefix.clone();
        for seg in &segments {
            cursor.push(seg);
        }

        let mut tail = Vec::<OsString>::new();
        let mut found_existing = false;
        loop {
            if fs::symlink_metadata(&cursor).is_ok() {
                found_existing = true;
                break;
            }
            let Some(last) = segments.pop() else {
                break;
            };
            tail.push(last);
            cursor = root_prefix.clone();
            for seg in &segments {
                cursor.push(seg);
            }
        }

        if !found_existing {
            return Err(self.outside_error(raw));
        }

        let ancestor_canonical = match fs::canonicalize(&cursor) {
            Ok(canon) => canon,
            Err(err) => {
                if fs::symlink_metadata(&cursor).is_ok_and(|meta| meta.file_type().is_symlink()) {
                    return Err(self.classify_dangling_symlink(&cursor, raw));
                }
                return Err(McpToolError::InvalidPath {
                    path: raw.display().to_string(),
                    reason: format!(
                        "ancestor '{}' could not be canonicalized: {err}",
                        cursor.display()
                    ),
                });
            }
        };

        if !ancestor_canonical.starts_with(&self.root) {
            return Err(self.outside_error(raw));
        }

        let mut resolved = ancestor_canonical;
        for seg in tail.into_iter().rev() {
            resolved.push(seg);
        }

        if !resolved.starts_with(&self.root) {
            return Err(self.outside_error(raw));
        }

        Ok(resolved)
    }

    fn normalize_lexical(
        &self,
        path: &Path,
        requested: &Path,
    ) -> Result<(PathBuf, Vec<OsString>), McpToolError> {
        let mut root_prefix = PathBuf::new();
        let mut segments = Vec::<OsString>::new();

        for component in path.components() {
            match component {
                Component::Prefix(prefix) => root_prefix.push(prefix.as_os_str()),
                Component::RootDir => root_prefix.push(component.as_os_str()),
                Component::CurDir => {}
                Component::Normal(seg) => segments.push(seg.to_os_string()),
                Component::ParentDir => {
                    if segments.pop().is_none() {
                        return Err(self.outside_error(requested));
                    }
                }
            }
        }

        Ok((root_prefix, segments))
    }

    fn classify_dangling_symlink(&self, link_path: &Path, requested: &Path) -> McpToolError {
        if let Ok(target) = fs::read_link(link_path) {
            let parent = link_path.parent().unwrap_or(&self.root);
            let combined = if target.is_absolute() {
                target
            } else {
                parent.join(target)
            };
            if let Ok((root_prefix, segments)) = self.normalize_lexical(&combined, requested) {
                let mut normalized = root_prefix;
                for seg in segments {
                    normalized.push(seg);
                }
                if !normalized.starts_with(&self.root) {
                    return self.outside_error(requested);
                }
            } else {
                return self.outside_error(requested);
            }
        }
        McpToolError::InvalidPath {
            path: requested.display().to_string(),
            reason: "path points to a broken symlink".to_string(),
        }
    }

    fn outside_error(&self, requested: &Path) -> McpToolError {
        McpToolError::PathOutsideWorkspace {
            requested: requested.display().to_string(),
            workspace_root: self.display_root().display().to_string(),
        }
    }
}

/// Strips the Windows `\\?\` verbatim prefix after canonical containment has been verified so
/// downstream `std::path::Path` joins with forward-slash relative assets work on Windows.
fn strip_windows_verbatim_prefix(path: PathBuf) -> PathBuf {
    #[cfg(windows)]
    {
        if let Some(raw) = path.to_str() {
            if let Some(rest) = raw.strip_prefix(r"\\?\UNC\") {
                return PathBuf::from(format!(r"\\{rest}"));
            }
            if let Some(rest) = raw.strip_prefix(r"\\?\") {
                let bytes = rest.as_bytes();
                if bytes.len() >= 3
                    && bytes[0].is_ascii_alphabetic()
                    && bytes[1] == b':'
                    && bytes[2] == b'\\'
                {
                    return PathBuf::from(rest);
                }
            }
        }
        path
    }
    #[cfg(not(windows))]
    {
        path
    }
}

#[cfg(test)]
mod tests {
    use std::assert_matches;
    use std::time::{SystemTime, UNIX_EPOCH};

    use super::*;

    struct TempWorkspace {
        dir: PathBuf,
    }

    impl TempWorkspace {
        fn new(tag: &str) -> Self {
            let nanos = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_or(0, |d| d.as_nanos());
            let dir = std::env::temp_dir().join(format!(
                "scenegrid-boundary-{tag}-{}-{nanos}",
                std::process::id()
            ));
            fs::create_dir_all(&dir).unwrap();
            Self { dir }
        }
    }

    impl Drop for TempWorkspace {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.dir);
        }
    }

    #[test]
    fn resolves_valid_relative_and_nested_targets_inside_workspace() {
        let ws = TempWorkspace::new("valid");
        let boundary = WorkspaceBoundary::new(&ws.dir).unwrap();

        let existing = ws.dir.join("existing.studio.json");
        fs::write(&existing, "{}").unwrap();

        let resolved_existing = boundary
            .resolve_existing_path("existing.studio.json")
            .unwrap();
        assert!(resolved_existing.ends_with("existing.studio.json"));

        let resolved_target = boundary
            .resolve_target_path("nested/sub/project.studio.json")
            .unwrap();
        assert!(resolved_target.starts_with(boundary.display_root()));
        assert!(resolved_target.ends_with("project.studio.json"));

        let export_dir = boundary.resolve_export_dir("export_out").unwrap();
        assert!(export_dir.starts_with(boundary.display_root()));
    }

    #[test]
    fn rejects_parent_traversal_root_export_and_sibling_prefix_escapes() {
        let parent = TempWorkspace::new("parent");
        let ws_dir = parent.dir.join("workspace");
        let sibling_dir = parent.dir.join("workspace-sibling");
        fs::create_dir_all(&ws_dir).unwrap();
        fs::create_dir_all(&sibling_dir).unwrap();

        let boundary = WorkspaceBoundary::new(&ws_dir).unwrap();

        assert_matches!(
            boundary.resolve_target_path("../outside.studio.json"),
            Err(McpToolError::PathOutsideWorkspace { .. })
        );
        assert_matches!(
            boundary.resolve_existing_path("../outside.studio.json"),
            Err(McpToolError::PathOutsideWorkspace { .. })
        );
        assert_matches!(
            boundary.resolve_target_path("../workspace-sibling/escape.studio.json"),
            Err(McpToolError::PathOutsideWorkspace { .. })
        );
        assert_matches!(
            boundary.resolve_target_path(sibling_dir.join("abs.studio.json")),
            Err(McpToolError::PathOutsideWorkspace { .. })
        );
        assert_matches!(
            boundary.resolve_export_dir("."),
            Err(McpToolError::PathOutsideWorkspace { .. })
        );
        assert_matches!(
            boundary.resolve_target_path(""),
            Err(McpToolError::InvalidPath { .. })
        );
        assert_matches!(
            boundary.resolve_target_path("bad\0path.json"),
            Err(McpToolError::InvalidPath { .. })
        );
    }

    #[cfg(windows)]
    #[test]
    fn rejects_windows_root_relative_and_drive_relative_paths() {
        let ws = TempWorkspace::new("win-rel");
        let boundary = WorkspaceBoundary::new(&ws.dir).unwrap();

        assert_matches!(
            boundary.resolve_target_path("/root_rel.studio.json"),
            Err(McpToolError::InvalidPath { .. })
        );
        assert_matches!(
            boundary.resolve_target_path(r"\root_rel.studio.json"),
            Err(McpToolError::InvalidPath { .. })
        );
        assert_matches!(
            boundary.resolve_target_path("C:drive_rel.studio.json"),
            Err(McpToolError::InvalidPath { .. })
        );
    }

    #[cfg(windows)]
    #[test]
    fn strips_only_valid_windows_verbatim_drive_and_unc_prefixes() {
        assert_eq!(
            strip_windows_verbatim_prefix(PathBuf::from(r"\\?\C:\workspace\file.json")),
            PathBuf::from(r"C:\workspace\file.json")
        );
        assert_eq!(
            strip_windows_verbatim_prefix(PathBuf::from(r"\\?\UNC\server\share\file.json")),
            PathBuf::from(r"\\server\share\file.json")
        );

        for unchanged in [
            r"\\?\C:",
            r"\\?\1:\foo",
            r"\\?\Cx\foo",
            r"\\?\C:foo",
            r"\\?\Volume{01234567}\foo",
        ] {
            let path = PathBuf::from(unchanged);
            assert_eq!(strip_windows_verbatim_prefix(path.clone()), path);
        }

        let ws = TempWorkspace::new("verbatim");
        let boundary = WorkspaceBoundary::new(&ws.dir).unwrap();
        assert!(
            !boundary
                .display_root()
                .to_string_lossy()
                .starts_with(r"\\?\")
        );
    }

    #[test]
    fn classifies_dangling_symlinks_inside_vs_outside_workspace_when_supported() {
        let parent = TempWorkspace::new("dangling");
        let ws_dir = parent.dir.join("workspace");
        let outside_dir = parent.dir.join("outside");
        fs::create_dir_all(&ws_dir).unwrap();
        fs::create_dir_all(&outside_dir).unwrap();

        let boundary = WorkspaceBoundary::new(&ws_dir).unwrap();
        let in_link = ws_dir.join("dangling_in.studio.json");
        let out_link = ws_dir.join("dangling_out.studio.json");

        #[cfg(unix)]
        let (res_in, res_out) = (
            std::os::unix::fs::symlink("missing_inside.studio.json", &in_link),
            std::os::unix::fs::symlink("../outside/missing_outside.studio.json", &out_link),
        );
        #[cfg(windows)]
        let (res_in, res_out) = (
            std::os::windows::fs::symlink_file("missing_inside.studio.json", &in_link),
            std::os::windows::fs::symlink_file("../outside/missing_outside.studio.json", &out_link),
        );

        if res_in.is_ok() && res_out.is_ok() {
            assert_matches!(
                boundary.resolve_existing_path("dangling_in.studio.json"),
                Err(McpToolError::InvalidPath { .. })
            );
            assert_matches!(
                boundary.resolve_target_path("dangling_in.studio.json"),
                Err(McpToolError::InvalidPath { .. })
            );
            assert_matches!(
                boundary.resolve_existing_path("dangling_out.studio.json"),
                Err(McpToolError::PathOutsideWorkspace { .. })
            );
            assert_matches!(
                boundary.resolve_target_path("dangling_out.studio.json"),
                Err(McpToolError::PathOutsideWorkspace { .. })
            );
        }
    }
}
