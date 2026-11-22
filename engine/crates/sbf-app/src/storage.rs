use crate::{TakeEntry, list_takes};
use serde::{Deserialize, Serialize};
use std::{
    fs::{self, OpenOptions},
    io::{self, Write},
    path::{Component, Path, PathBuf},
    process::Command,
    time::{SystemTime, UNIX_EPOCH},
};

#[derive(Debug, Serialize, Deserialize)]
struct AppConfig {
    data_dir: PathBuf,
}

pub fn config_path(home: &Path, xdg: Option<&Path>, macos: bool) -> PathBuf {
    if macos {
        home.join("Library/Application Support/SpaceBodyFlow/config.json")
    } else {
        xdg.unwrap_or(&home.join(".config"))
            .join("spacebodyflow/config.json")
    }
}

fn validate_path(path: &Path) -> Result<(), String> {
    if !path.is_absolute() {
        return Err(format!(
            "Data folder must be an absolute path: {}",
            path.display()
        ));
    }
    if path.components().any(|c| c == Component::ParentDir) {
        return Err(format!(
            "Data folder must not contain '..': {}",
            path.display()
        ));
    }
    Ok(())
}

pub fn resolve_data_dir(
    home: &Path,
    config: &Path,
    override_dir: Option<&Path>,
) -> Result<PathBuf, String> {
    let path = if let Some(path) = override_dir {
        path.to_path_buf()
    } else if config.exists() {
        let bytes = fs::read(config).map_err(|e| format!("Read {}: {e}", config.display()))?;
        let data: AppConfig = serde_json::from_slice(&bytes)
            .map_err(|e| format!("Invalid {}: {e}", config.display()))?;
        data.data_dir
    } else {
        home.join("Documents/SpaceBodyFlow")
    };
    validate_path(&path)?;
    Ok(path)
}

#[derive(Clone, Debug)]
pub struct DataStore {
    root: PathBuf,
    config: PathBuf,
    overridden: bool,
}

impl DataStore {
    pub fn from_environment() -> Result<Self, String> {
        let home = std::env::var_os("HOME").ok_or("HOME is not set")?;
        let home = PathBuf::from(home);
        let xdg = std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from);
        let override_dir = std::env::var_os("SBF_DATA_DIR").map(PathBuf::from);
        let config = config_path(&home, xdg.as_deref(), cfg!(target_os = "macos"));
        let root = resolve_data_dir(&home, &config, override_dir.as_deref())?;
        Self::open(root, config, override_dir.is_some())
    }
    pub fn open(root: PathBuf, config: PathBuf, overridden: bool) -> Result<Self, String> {
        let root = prepare_folder(&root)?;
        Ok(Self {
            root,
            config,
            overridden,
        })
    }
    pub fn root(&self) -> &Path {
        &self.root
    }
    pub fn overridden(&self) -> bool {
        self.overridden
    }
    pub fn settings(&self) -> PathBuf {
        self.root.join("settings.json")
    }
    pub fn export_settings(&self) -> PathBuf {
        self.root.join("export.json")
    }
    pub fn tracking_settings(&self) -> PathBuf {
        self.root.join("tracking.json")
    }
    pub fn takes(&self) -> PathBuf {
        self.root.join("takes")
    }
    pub fn exports(&self) -> PathBuf {
        self.root.join("exports")
    }
    pub fn logs(&self) -> PathBuf {
        self.root.join("logs")
    }
    pub fn ensure_takes(&self) -> Result<PathBuf, String> {
        prepare_folder(&self.takes())
    }
    pub fn ensure_exports(&self) -> Result<PathBuf, String> {
        prepare_folder(&self.exports())
    }
    pub fn ensure_logs(&self) -> Result<PathBuf, String> {
        prepare_folder(&self.logs())
    }
    pub fn export_destination(&self, input: &str) -> Result<PathBuf, String> {
        let typed = PathBuf::from(input.trim());
        if typed.as_os_str().is_empty() {
            return Err("Export destination is empty".into());
        }
        if typed.components().any(|c| c == Component::ParentDir) {
            return Err(format!(
                "Export destination must not contain '..': {}",
                typed.display()
            ));
        }
        Ok(if typed.is_absolute() {
            typed
        } else {
            self.exports().join(typed)
        })
    }
    pub fn save_settings_if_missing(&self, bytes: &[u8]) -> Result<bool, String> {
        let path = self.settings();
        let mut out = match OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(file) => file,
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => return Ok(false),
            Err(e) => return Err(format!("Create {}: {e}", path.display())),
        };
        if let Err(e) = out.write_all(bytes) {
            drop(out);
            let _ = fs::remove_file(&path);
            return Err(format!("Write {}: {e}", path.display()));
        }
        Ok(true)
    }
    pub fn apply(&mut self, path: PathBuf) -> Result<(), String> {
        if self.overridden {
            return Err(
                "SBF_DATA_DIR overrides the data folder; remove it to change the folder in the app"
                    .into(),
            );
        }
        let new_root = prepare_folder(&path)?;
        let parent = self.config.parent().ok_or("Invalid config path")?;
        fs::create_dir_all(parent).map_err(|e| format!("Create {}: {e}", parent.display()))?;
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let temp = self.config.with_extension(format!("{stamp}.tmp"));
        let bytes = serde_json::to_vec_pretty(&AppConfig {
            data_dir: new_root.clone(),
        })
        .map_err(|e| e.to_string())?;
        {
            let mut out = OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&temp)
                .map_err(|e| format!("Create {}: {e}", temp.display()))?;
            out.write_all(&bytes)
                .map_err(|e| format!("Write {}: {e}", temp.display()))?;
        }
        fs::rename(&temp, &self.config)
            .map_err(|e| format!("Save {}: {e}", self.config.display()))?;
        self.root = new_root;
        Ok(())
    }
}

fn prepare_folder(path: &Path) -> Result<PathBuf, String> {
    validate_path(path)?;
    if path.exists() && !path.is_dir() {
        return Err(format!(
            "Data folder is not a directory: {}",
            path.display()
        ));
    }
    fs::create_dir_all(path).map_err(|e| format!("Create {}: {e}", path.display()))?;
    let canonical = path
        .canonicalize()
        .map_err(|e| format!("Resolve {}: {e}", path.display()))?;
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let probe = canonical.join(format!(".sbf-write-check-{}-{stamp}", std::process::id()));
    OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&probe)
        .map_err(|e| format!("Data folder is not writable, {}: {e}", canonical.display()))?;
    fs::remove_file(&probe).map_err(|e| format!("Remove write check {}: {e}", probe.display()))?;
    Ok(canonical)
}

pub fn migrate_settings(repo_root: &Path, data_dir: &Path) -> Result<Option<PathBuf>, String> {
    let dest = data_dir.join("settings.json");
    if dest.exists() {
        return Ok(None);
    }
    for source in [
        repo_root.join("engine/settings.json"),
        repo_root.join("settings.json"),
    ] {
        if source.is_file() {
            fs::create_dir_all(data_dir).map_err(|e| e.to_string())?;
            let mut input =
                fs::File::open(&source).map_err(|e| format!("Read {}: {e}", source.display()))?;
            let mut output = match OpenOptions::new().write(true).create_new(true).open(&dest) {
                Ok(file) => file,
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => return Ok(None),
                Err(e) => return Err(format!("Create {}: {e}", dest.display())),
            };
            if let Err(e) = io::copy(&mut input, &mut output) {
                drop(output);
                let _ = fs::remove_file(&dest);
                return Err(format!("Copy {}: {e}", source.display()));
            }
            return Ok(Some(source));
        }
    }
    Ok(None)
}

pub fn list_all_takes(data_dir: &Path, repo_root: &Path) -> Result<Vec<TakeEntry>, String> {
    let mut entries = list_takes(&data_dir.join("takes"))?;
    for old in [repo_root.join("engine/takes"), repo_root.join("takes")] {
        for mut entry in list_takes(&old)? {
            entry.label = format!("Old location: {}", entry.label);
            entries.push(entry);
        }
    }
    entries.sort_by(|a, b| b.path.file_name().cmp(&a.path.file_name()));
    Ok(entries)
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct ImportCounts {
    pub copied: usize,
    pub skipped: usize,
}

pub fn import_old_takes(repo_root: &Path, data_dir: &Path) -> Result<ImportCounts, String> {
    let dest_dir = data_dir.join("takes");
    fs::create_dir_all(&dest_dir).map_err(|e| format!("Create {}: {e}", dest_dir.display()))?;
    let mut counts = ImportCounts::default();
    for old in [repo_root.join("engine/takes"), repo_root.join("takes")] {
        if !old.exists() {
            continue;
        }
        for source in fs::read_dir(&old).map_err(|e| format!("Read {}: {e}", old.display()))? {
            let source = source.map_err(|e| e.to_string())?.path();
            if !source.is_file() || source.extension().is_none_or(|e| e != "sbftake") {
                continue;
            }
            let dest = dest_dir.join(source.file_name().ok_or("Take name missing")?);
            let mut input = fs::File::open(&source).map_err(|e| e.to_string())?;
            let mut output = match OpenOptions::new().write(true).create_new(true).open(&dest) {
                Ok(file) => file,
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {
                    counts.skipped += 1;
                    continue;
                }
                Err(e) => return Err(format!("Create {}: {e}", dest.display())),
            };
            if let Err(e) = io::copy(&mut input, &mut output) {
                drop(output);
                let _ = fs::remove_file(&dest);
                return Err(format!("Import {}: {e}", source.display()));
            }
            counts.copied += 1;
        }
    }
    Ok(counts)
}

pub fn external_open_command(path: &Path, reveal: bool, macos: bool) -> Command {
    if macos {
        let mut cmd = Command::new("open");
        if reveal {
            cmd.arg("-R");
        }
        cmd.arg(path);
        cmd
    } else {
        let mut cmd = Command::new("xdg-open");
        cmd.arg(if reveal {
            path.parent().unwrap_or(path)
        } else {
            path
        });
        cmd
    }
}
