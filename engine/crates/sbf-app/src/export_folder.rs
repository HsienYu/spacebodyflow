//! Export folder chosen with a native folder picker and persisted in the data folder.
//!
//! The picker is a separate process (`osascript` on macOS, `zenity` elsewhere), so the app
//! needs no GUI dependency and the window keeps rendering while the dialog is open.
use serde::{Deserialize, Serialize};
use std::path::{Component, Path, PathBuf};
use std::process::Command;
use std::sync::mpsc;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ExportFolderSettings {
    /// None means the data folder's `exports/`.
    pub folder: Option<PathBuf>,
}
fn check_folder(path: &Path) -> Result<(), String> {
    if !path.is_absolute() {
        return Err(format!(
            "Export folder must be absolute: {}",
            path.display()
        ));
    }
    if path.components().any(|c| c == Component::ParentDir) {
        return Err(format!(
            "Export folder must not contain '..': {}",
            path.display()
        ));
    }
    Ok(())
}
impl ExportFolderSettings {
    pub fn validate(&self) -> Result<(), String> {
        self.folder.as_deref().map_or(Ok(()), check_folder)
    }
    pub fn load(path: &Path) -> Result<Self, String> {
        if !path.exists() {
            return Ok(Self::default());
        }
        let bytes = std::fs::read(path).map_err(|e| format!("Read {}: {e}", path.display()))?;
        let s: Self = serde_json::from_slice(&bytes)
            .map_err(|e| format!("Invalid {}: {e}", path.display()))?;
        s.validate()?;
        Ok(s)
    }
    pub fn save(&self, path: &Path) -> Result<(), String> {
        self.validate()?;
        let bytes = serde_json::to_vec_pretty(self).map_err(|e| e.to_string())?;
        let temp = path.with_extension("tmp");
        std::fs::write(&temp, bytes).map_err(|e| format!("Write {}: {e}", temp.display()))?;
        std::fs::rename(&temp, path).map_err(|e| format!("Save {}: {e}", path.display()))
    }
}

/// The folder exports go to. A chosen folder must still exist: it is never recreated, so an
/// unplugged drive gives a visible error instead of files written to a stray mount point.
pub fn resolve_export_dir(chosen: Option<&Path>, default: &Path) -> Result<PathBuf, String> {
    let Some(dir) = chosen else {
        return Ok(default.to_path_buf());
    };
    check_folder(dir)?;
    if !dir.is_dir() {
        return Err(format!(
            "Export folder not found: {}. Choose another folder or press Default.",
            dir.display()
        ));
    }
    Ok(dir.to_path_buf())
}

/// The folder dialog. The start folder is passed as an argument, never spliced into script text.
pub fn folder_picker_command(macos: bool, start: &Path) -> Command {
    if macos {
        let mut cmd = Command::new("osascript");
        cmd.args([
            "-e",
            "on run argv",
            "-e",
            "POSIX path of (choose folder with prompt \"Choose the export folder\" default location (POSIX file (item 1 of argv)))",
            "-e",
            "end run",
        ]);
        cmd.arg(start);
        cmd
    } else {
        let mut cmd = Command::new("zenity");
        cmd.args([
            "--file-selection",
            "--directory",
            "--title=Choose the export folder",
        ]);
        cmd.arg(format!(
            "--filename={}/",
            start.display().to_string().trim_end_matches('/')
        ));
        cmd
    }
}

/// Ok(None) when the user cancelled.
pub fn parse_picker_result(
    success: bool,
    stdout: &str,
    stderr: &str,
) -> Result<Option<PathBuf>, String> {
    if !success {
        let err = stderr.trim();
        if err.is_empty() || err.contains("(-128)") || err.contains("User canceled") {
            return Ok(None);
        }
        return Err(format!("Folder picker failed: {err}"));
    }
    let out = stdout.trim_end_matches(['\n', '\r']);
    if out.trim().is_empty() || out.contains('\n') {
        return Err(format!("Folder picker returned no single folder: {out:?}"));
    }
    let path = PathBuf::from(out);
    check_folder(&path)?;
    Ok(Some(path))
}

/// A running folder dialog.
pub struct FolderPicker {
    rx: mpsc::Receiver<Result<Option<PathBuf>, String>>,
}
impl FolderPicker {
    pub fn start(mut cmd: Command) -> Self {
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let result = match cmd.output() {
                Ok(out) => parse_picker_result(
                    out.status.success(),
                    &String::from_utf8_lossy(&out.stdout),
                    &String::from_utf8_lossy(&out.stderr),
                ),
                Err(e) => Err(format!("Folder picker unavailable: {e}")),
            };
            let _ = tx.send(result);
        });
        Self { rx }
    }
    /// Some once the dialog closed.
    pub fn poll(&self) -> Option<Result<Option<PathBuf>, String>> {
        match self.rx.try_recv() {
            Ok(r) => Some(r),
            Err(mpsc::TryRecvError::Empty) => None,
            Err(mpsc::TryRecvError::Disconnected) => Some(Err("Folder picker stopped".into())),
        }
    }
}
