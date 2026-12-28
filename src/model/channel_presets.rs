//! The user's own channel settings ("my vocal"), kept in one file on this
//! computer and loaded onto any channel.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

use super::prefs::write_file;
use crate::log_warn;

const FILE_NAME: &str = "channel-presets.json";

/// Everything that shapes the sound of a channel, on the scales of the
/// controls. Fader, pan, 48 V, phase and name belong to the channel itself.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ChannelPreset {
    pub name: String,
    pub gain: u8,
    pub low_cut: u8,
    pub compressor: u8,
    pub eq_gains: [u8; 4],
    pub eq_freqs: [u16; 4],
    pub eq_qs: [u8; 4],
}

impl ChannelPreset {
    /// Values a hand-edited file must not push past the controls.
    fn limited(mut self) -> Self {
        self.gain = self.gain.min(127);
        self.low_cut = self.low_cut.min(127);
        self.compressor = self.compressor.min(100);
        self.eq_gains = self.eq_gains.map(|g| g.min(127));
        self.eq_freqs = self.eq_freqs.map(|f| f.clamp(20, 18_000));
        self
    }
}

#[derive(Debug, Clone, Default)]
pub struct ChannelPresets {
    file: Option<PathBuf>,
    pub list: Vec<ChannelPreset>,
}

impl ChannelPresets {
    pub fn load(dir: &Path) -> Self {
        let file = dir.join(FILE_NAME);
        let list: Vec<ChannelPreset> = match std::fs::read_to_string(&file) {
            Ok(content) => serde_json::from_str(&content).unwrap_or_else(|e| {
                log_warn!("[APP] {} is not readable: {}", FILE_NAME, e);
                // Keep the damaged file for a look instead of overwriting it.
                let _ = std::fs::rename(&file, file.with_extension("damaged.json"));
                Vec::new()
            }),
            Err(_) => Vec::new(),
        };
        let mut presets = Self { file: Some(file), list: list.into_iter().map(ChannelPreset::limited).collect() };
        presets.sort();
        presets
    }

    fn sort(&mut self) {
        self.list.sort_by_key(|p| p.name.to_lowercase());
    }

    pub fn find(&self, name: &str) -> Option<&ChannelPreset> {
        self.list.iter().find(|p| p.name == name)
    }

    /// Adds it or replaces the one of the same name.
    pub fn store(&mut self, preset: ChannelPreset) -> Result<(), String> {
        self.list.retain(|p| p.name != preset.name);
        self.list.push(preset);
        self.sort();
        self.save()
    }

    pub fn delete(&mut self, name: &str) -> Result<(), String> {
        self.list.retain(|p| p.name != name);
        self.save()
    }

    fn save(&self) -> Result<(), String> {
        // The demo has no file.
        let Some(file) = &self.file else { return Ok(()) };
        let content = serde_json::to_string_pretty(&self.list).map_err(|e| e.to_string())?;
        write_file(file, &content).map_err(|e| e.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn preset(name: &str, gain: u8) -> ChannelPreset {
        ChannelPreset {
            name: name.into(),
            gain,
            low_cut: 20,
            compressor: 30,
            eq_gains: [64, 70, 60, 64],
            eq_freqs: [100, 500, 2000, 12000],
            eq_qs: [0, 6, 6, 0],
        }
    }

    #[test]
    fn channel_presets_survive_a_restart() {
        let dir = std::env::temp_dir().join(format!("flow8-presets-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut presets = ChannelPresets::load(&dir);
        presets.store(preset("mój wokal", 80)).unwrap();
        presets.store(preset("Gitara", 50)).unwrap();
        presets.store(preset("mój wokal", 90)).unwrap();
        let read = ChannelPresets::load(&dir);
        assert_eq!(read.list, presets.list);
        assert_eq!(read.list.len(), 2, "the same name replaces");
        assert_eq!(read.find("mój wokal").unwrap().gain, 90);
        presets.delete("Gitara").unwrap();
        assert_eq!(ChannelPresets::load(&dir).list.len(), 1);

        std::fs::write(dir.join(FILE_NAME), serde_json::to_string(&[preset("x", 255)]).unwrap()).unwrap();
        assert_eq!(ChannelPresets::load(&dir).list[0].gain, 127);
        std::fs::write(dir.join(FILE_NAME), "{oops").unwrap();
        assert!(ChannelPresets::load(&dir).list.is_empty());
        assert!(dir.join("channel-presets.damaged.json").exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
