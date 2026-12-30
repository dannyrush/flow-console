//! Preferences of this program, kept in a small file.

use crate::view::tray_fader::Target;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

use crate::log_warn;

const FILE_NAME: &str = "flow8-settings.json";

/// Centre of each STAGE knob, as fractions of the free area.
pub type StageLayout = [[f32; 2]; 7];

/// Four knobs above, three below, moved by half a column.
pub const STAGE_GRID: StageLayout = [
    [0.125, 0.25], [0.375, 0.25], [0.625, 0.25], [0.875, 0.25],
    [0.25, 0.75], [0.5, 0.75], [0.75, 0.75],
];

/// MAIN.
const TRAY_FADER: Target = (crate::service::ble_protocol::OUT_MAIN, crate::service::ble_protocol::OUT_MAIN);

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Prefs {
    pub language: crate::lang::Lang,
    pub show_decibel: bool,
    pub finer_sliders: bool,
    pub show_mute: bool,
    /// The faders of the other outputs stand next to MAIN.
    pub all_outputs: bool,
    pub full_parametric: bool,
    pub circular_knobs: bool,
    pub always_on: bool,
    /// The selected layer follows the mixer and the other way round.
    pub layer_link: bool,
    pub library_by_name: bool,
    /// Closing the window keeps the program running next to the clock.
    pub close_to_tray: bool,
    /// A click on the tray icon shows faders instead of the program, and
    /// which ones.
    pub tray_fader: bool,
    pub tray_faders: Vec<Target>,
    pub tray_height: u16,
    /// Ask GitHub once a day whether a newer version exists.
    pub look_for_updates: bool,
    /// A mixer has been connected before, so pairing needs no explaining.
    pub connected_before: bool,
    /// Size of the window when it does not fill the screen; none before the
    /// first change.
    pub window: Option<[f32; 2]>,
    pub maximized: bool,
    pub stage_layout: StageLayout,
    /// Inputs 1 + 2 and 3 + 4 move together.
    pub pairs: [bool; 2],
    /// EQ bands that are switched off: channel or output, band, and the gain
    /// that comes back.
    pub eq_off: Vec<(u8, u8, u8)>,
    /// Channels and outputs whose whole EQ is off, with a bit for each band
    /// that was off before and stays so.
    pub eq_bypass: Vec<(u8, u16)>,
    /// Outputs whose low cut is switched off, with its frequency.
    pub low_cut_off: Vec<(u8, u16)>,
    /// What the first band of an output was before it became a low cut:
    /// frequency, width and gain.
    pub first_band: Vec<(u8, u16, u8, u8)>,
    /// Effect sends that are muted: input, effect and the level to go back to.
    pub sends_off: Vec<(u8, u8, u8)>,
    #[serde(skip)]
    file: Option<PathBuf>,
}

impl Default for Prefs {
    fn default() -> Self {
        Self {
            language: Default::default(),
            show_decibel: true,
            finer_sliders: false,
            show_mute: true,
            all_outputs: false,
            full_parametric: false,
            circular_knobs: false,
            always_on: false,
            layer_link: false,
            library_by_name: false,
            close_to_tray: true,
            tray_fader: false,
            tray_faders: vec![TRAY_FADER],
            tray_height: 380,
            look_for_updates: true,
            connected_before: false,
            window: None,
            maximized: false,
            stage_layout: STAGE_GRID,
            pairs: [false; 2],
            eq_off: Vec::new(),
            eq_bypass: Vec::new(),
            low_cut_off: Vec::new(),
            first_band: Vec::new(),
            sends_off: Vec::new(),
            file: None,
        }
    }
}

/// Folder for the files of the program: next to it, or in the user's
/// application data when it was installed.
pub fn data_dir() -> PathBuf {
    let program = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(Path::to_path_buf))
        .unwrap_or_else(|| PathBuf::from("."));
    choose_dir(program, std::env::var_os("APPDATA").map(PathBuf::from))
}

fn choose_dir(program: PathBuf, app_data: Option<PathBuf>) -> PathBuf {
    // Put there by the installer.
    if program.join("unins000.exe").exists() {
        if let Some(dir) = app_data.map(|d| d.join("FLOW Console")) {
            if std::fs::create_dir_all(&dir).is_ok() {
                return dir;
            }
        }
    }
    program
}

/// Replaces a file in one step, so a crash never leaves half of it.
pub fn write_file(path: &Path, content: &str) -> std::io::Result<()> {
    let temporary = path.with_extension("tmp");
    std::fs::write(&temporary, content)?;
    std::fs::rename(&temporary, path)
}

impl Prefs {
    /// Only for a look before the program starts; `load` deals with problems.
    pub fn peek(dir: &Path) -> Self {
        let content = std::fs::read_to_string(dir.join(FILE_NAME)).unwrap_or_default();
        serde_json::from_str(&content).unwrap_or_default()
    }

    pub fn load(dir: &Path) -> Self {
        let file = dir.join(FILE_NAME);
        let mut prefs: Prefs = match std::fs::read_to_string(&file) {
            Ok(content) => serde_json::from_str(&content).unwrap_or_else(|e| {
                log_warn!("[APP] {} is not readable ({}); using the defaults", FILE_NAME, e);
                // Keep the damaged file for a look instead of overwriting it.
                let _ = std::fs::rename(&file, file.with_extension("damaged.json"));
                Prefs::default()
            }),
            Err(_) => Prefs::default(),
        };
        if prefs.stage_layout.iter().flatten().any(|v| !(0.0..=1.0).contains(v)) {
            prefs.stage_layout = STAGE_GRID;
        }
        use crate::view::tray_fader::{in_order, HEIGHTS};
        prefs.tray_height = prefs.tray_height.clamp(*HEIGHTS.start(), *HEIGHTS.end());
        prefs.tray_faders = in_order(&prefs.tray_faders);
        if prefs.tray_faders.is_empty() {
            prefs.tray_faders.push(TRAY_FADER);
        }
        prefs.file = Some(file);
        prefs
    }

    pub fn save(&self) {
        let Some(file) = &self.file else { return };
        let result = serde_json::to_string_pretty(self)
            .map_err(std::io::Error::from)
            .and_then(|content| write_file(file, &content));
        if let Err(e) = result {
            log_warn!("[APP] Could not save the preferences: {}", e);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_installed_program_keeps_its_files_apart() {
        let dir = std::env::temp_dir().join(format!("flow8-dirs-{}", std::process::id()));
        let (program, app_data) = (dir.join("program"), dir.join("data"));
        std::fs::create_dir_all(&program).unwrap();
        assert_eq!(choose_dir(program.clone(), Some(app_data.clone())), program);
        std::fs::write(program.join("unins000.exe"), "").unwrap();
        assert_eq!(choose_dir(program.clone(), None), program);
        let chosen = choose_dir(program, Some(app_data.clone()));
        assert_eq!(chosen, app_data.join("FLOW Console"));
        assert!(chosen.is_dir());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn preferences_survive_a_restart() {
        let dir = std::env::temp_dir().join(format!("flow8-prefs-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut p = Prefs::load(&dir);
        assert_eq!(p.stage_layout, STAGE_GRID);
        p.finer_sliders = true;
        p.stage_layout[3] = [0.9, 0.4];
        p.window = Some([1300.0, 700.5]);
        p.save();
        assert_eq!(Prefs::load(&dir), p);
        assert_eq!(Prefs::peek(&dir).window, p.window);
        // A file from another version, or a damaged one, must not stop the program.
        std::fs::write(dir.join(FILE_NAME), r#"{"show_mute":false,"new_thing":1}"#).unwrap();
        assert!(!Prefs::load(&dir).show_mute);
        assert!(Prefs::load(&dir).close_to_tray);
        std::fs::write(dir.join(FILE_NAME), "{oops").unwrap();
        assert!(Prefs::load(&dir).show_mute);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
