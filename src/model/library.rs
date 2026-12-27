//! Snapshots kept on this computer, one file each.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

use super::prefs::write_file;
use crate::service::ble_protocol::{parse_mixer_state, MixerState};

const FORMAT: &str = "flow8-snapshot";

#[derive(Debug, Clone, Serialize, Deserialize)]
struct StoredSnapshot {
    format: String,
    version: u32,
    name: String,
    /// Local time, as `2026-12-27 18:30:05`.
    saved: String,
    /// The mixer's own state message, in hexadecimal.
    mixer_state: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    pub path: PathBuf,
    pub name: String,
    pub saved: String,
}

#[derive(Debug, Clone, Default)]
pub struct Library {
    dir: Option<PathBuf>,
    pub entries: Vec<Entry>,
}

fn to_hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02X}")).collect()
}

fn from_hex(text: &str) -> Option<Vec<u8>> {
    if !text.is_ascii() || text.len() % 2 != 0 {
        return None;
    }
    (0..text.len()).step_by(2).map(|i| u8::from_str_radix(&text[i..i + 2], 16).ok()).collect()
}

fn read(path: &Path) -> Result<(StoredSnapshot, MixerState), String> {
    let content = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
    let stored: StoredSnapshot = serde_json::from_str(&content).map_err(|_| "not a FLOW 8 snapshot file".to_string())?;
    if stored.format != FORMAT || stored.version != 1 {
        return Err("not a FLOW 8 snapshot file of a known version".into());
    }
    let state = from_hex(&stored.mixer_state)
        .and_then(|raw| parse_mixer_state(&raw))
        .ok_or("the mixer state in the file is damaged")?;
    Ok((stored, state))
}

impl Library {
    pub fn open(dir: PathBuf, by_name: bool) -> Self {
        let mut library = Library { dir: Some(dir), entries: Vec::new() };
        library.refresh(by_name);
        library
    }

    pub fn refresh(&mut self, by_name: bool) {
        if let Some(dir) = &self.dir {
            self.entries = std::fs::read_dir(dir)
                .map(|files| {
                    files
                        .flatten()
                        .map(|f| f.path())
                        .filter(|p| p.extension().is_some_and(|e| e == "json"))
                        .filter_map(|path| read(&path).ok().map(|(s, _)| Entry { path, name: s.name, saved: s.saved }))
                        .collect()
                })
                .unwrap_or_default();
        }
        self.sort(by_name);
    }

    pub fn sort(&mut self, by_name: bool) {
        if by_name {
            self.entries.sort_by_key(|e| (e.name.to_lowercase(), e.saved.clone()));
        } else {
            self.entries.sort_by(|a, b| b.saved.cmp(&a.saved));
        }
    }

    fn write_new(&self, stored: &StoredSnapshot) -> Result<(), String> {
        let dir = self.dir.as_ref().ok_or("no folder for snapshots")?;
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        let safe: String = stored.name.chars().map(|c| if c.is_alphanumeric() { c } else { '_' }).collect();
        let path = (1..)
            .map(|n| dir.join(if n == 1 { format!("{safe}.json") } else { format!("{safe}_{n}.json") }))
            .find(|p| !p.exists())
            .ok_or("no free file name")?;
        let content = serde_json::to_string_pretty(stored).map_err(|e| e.to_string())?;
        write_file(&path, &content).map_err(|e| e.to_string())
    }

    /// Stores the state the mixer reported under a new file.
    pub fn store(&self, name: &str, state: &MixerState) -> Result<(), String> {
        self.write_new(&StoredSnapshot {
            format: FORMAT.into(),
            version: 1,
            name: name.into(),
            saved: chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string(),
            mixer_state: to_hex(&state.raw),
        })
    }

    /// Copies a snapshot file from elsewhere into the library.
    pub fn import(&self, path: &Path) -> Result<String, String> {
        let (stored, _) = read(path)?;
        self.write_new(&stored)?;
        Ok(stored.name)
    }

    pub fn state(path: &Path) -> Result<MixerState, String> {
        read(path).map(|(_, state)| state)
    }

    pub fn rename(path: &Path, name: &str) -> Result<(), String> {
        let (mut stored, _) = read(path)?;
        stored.name = name.into();
        let content = serde_json::to_string_pretty(&stored).map_err(|e| e.to_string())?;
        write_file(path, &content).map_err(|e| e.to_string())
    }

    pub fn delete(path: &Path) -> Result<(), String> {
        std::fs::remove_file(path).map_err(|e| e.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::service::ble_protocol::{restore_commands, tests::captured_state};

    #[test]
    fn a_stored_snapshot_comes_back_unchanged() {
        let dir = std::env::temp_dir().join(format!("flow8-library-{}", std::process::id()));
        let mut lib = Library::open(dir.clone(), false);
        assert!(lib.entries.is_empty());
        let state = captured_state();
        lib.store("Próba 1/2", &state).unwrap();
        lib.store("Próba 1/2", &state).unwrap();
        lib.refresh(false);
        assert_eq!(lib.entries.len(), 2, "the same name must not overwrite");
        let path = lib.entries[0].path.clone();
        assert!(restore_commands(&state, &Library::state(&path).unwrap(), [true; 5]).is_empty());

        Library::rename(&path, "Koncert").unwrap();
        assert_eq!(lib.import(&path).unwrap(), "Koncert");
        lib.refresh(true);
        let names: Vec<_> = lib.entries.iter().map(|e| e.name.as_str()).collect();
        assert_eq!(names, ["Koncert", "Koncert", "Próba 1/2"]);

        let other = dir.join("other.txt");
        std::fs::write(&other, "{}").unwrap();
        assert!(lib.import(&other).is_err());
        Library::delete(&path).unwrap();
        lib.refresh(true);
        assert_eq!(lib.entries.len(), 2);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
