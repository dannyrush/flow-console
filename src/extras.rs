//! Everything the FLOW Mix app offers besides the mix itself: snapshots,
//! routing, input set-up, names, parametric EQ, the STAGE layout and
//! preferences. Holds the state, the messages and what they do.

use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use crate::ble_sync::{bus_for_output, output_for_bus, send};
use crate::lang::{t, tf, Lang};
use crate::model::channel_presets::{ChannelPreset, ChannelPresets};
use crate::model::channels::{FourBandEQ, NineBandEQ};
use crate::model::flow8::{FLOW8Controller, SNAPSHOT_COUNT};
use crate::model::library::{Entry, Library};
use crate::model::message::InterfaceMessage;
use crate::model::page::Page;
use crate::model::prefs::{data_dir, Prefs, StageLayout, STAGE_GRID};
use crate::service::ble::BleStatus;
use crate::service::ble_protocol::{self as proto, tag, ChannelSlot, FxState, GlobalState, MixerState};
use crate::updates::Updates;
use crate::{log, log_warn};

/// Time to confirm an action that cannot be undone with a second click.
pub const CONFIRM: Duration = Duration::from_secs(3);
/// The mixer reports effect parameters only when asked.
const FX_REFRESH_DELAY: Duration = Duration::from_millis(300);
/// After this time the mixer is asked what it made of a change. Longer than
/// our own changes win over its reports.
const CHECK_DELAY: Duration = Duration::from_millis(600);
/// A pause this long starts a new tempo.
const TAP_PAUSE: Duration = Duration::from_secs(2);
const TAPS: usize = 5;

/// The switches on the preferences page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pref {
    Decibel,
    FinerSliders,
    ShowMute,
    AllOutputs,
    Parametric,
    CircularKnobs,
    AlwaysOn,
    LayerLink,
    CloseToTray,
    TrayFader,
    Autostart,
    Updates,
}

/// Actions that need a second click.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Confirm {
    SnapshotSave(u8),
    SnapshotDelete(u8),
    LibraryLoad(PathBuf),
    LibraryDelete(PathBuf),
    OutputLevel(u8),
    PeqReset(u8),
    GeqReset(u8),
    DelayReset(u8),
    PresetReplace(String),
    PresetLoad(u8, String),
    PresetDelete(String),
}

#[derive(Debug, Clone)]
pub enum Extra {
    /// Nothing on the screen reacts until it is unlocked.
    Lock(bool),
    Language(Lang),
    /// Inputs 1 + 2 (0) or 3 + 4 (1) move together or not.
    Pair(usize, bool),
    Phase(u8),
    /// Outputs by their index in the interface.
    OutputMute(u8),
    OutputSolo(u8),
    /// In samples.
    Delay(u8, u32),
    DelayReset(u8),
    PhonesMute,
    /// Takes an input out of one effect and back in: input, output id.
    SendMute(u8, u8),
    PhonesSolo,
    /// One EQ band of a channel or an output (Bluetooth ID) off or on.
    EqBand(u8, u8),
    /// All bands at once, to compare.
    EqAll(u8),
    /// The first band of an output becomes a low cut or a point again.
    LowCutMode(u8, bool),
    /// Adds a fader to the ones above the tray icon, or takes it away.
    TrayPick(crate::view::tray_fader::Target),
    TrayHeight(u16),
    PresetsOpen(bool),
    PresetPick(String),
    PresetName(String),
    PresetStore(u8),
    PresetLoad(u8),
    PresetDelete,
    Toggle(Pref),
    /// A simple mixer setting: tag and value.
    Setting(u8, u8),
    /// An output level switch, which jumps by 14 dB.
    OutputLevel(u8, u8),
    /// Effect 0/1 returned to MAIN, MON 1 or MON 2.
    FxRoute(usize, usize),
    Slot(usize, ChannelSlot),
    PresetPicked(usize, u16),
    PresetApply(usize),
    NameEdit(u8, String),
    NameSave(u8),
    /// The pencil beside the name, and leaving the name as it was.
    NameOpen(u8),
    NameCancel,
    PeqFreq(u8, usize, u8),
    PeqQ(u8, usize, u8),
    /// Frequency and width of a band of MAIN, MON1 or MON2.
    GeqFreq(u8, usize, u8),
    GeqQ(u8, usize, u8),
    /// A band as it was dragged: channel or output (Bluetooth ID), band,
    /// frequency, width and gain.
    EqPoint(u8, u8, u16, u8, u8),
    /// All bands of a channel or an output back to where they start.
    PeqReset(u8),
    GeqReset(u8),
    Phones(u8),
    DeviceEdit(String),
    DeviceSave,
    SnapshotPick(u8),
    SnapshotName(String),
    SnapshotSave,
    SnapshotRename,
    SnapshotDelete,
    Scope(usize),
    ShowLibrary(bool),
    LibraryPick(PathBuf),
    LibraryName(String),
    LibraryStore,
    LibraryLoad,
    LibraryRename,
    LibraryDelete,
    LibrarySort(bool),
    LibraryImport,
    StageEdit,
    StageMove(usize, [f32; 2]),
    StageGrid,
    StageDone,
    UpdateCheck,
    UpdateLater,
}

/// What to do with the next full state from the mixer.
enum Pending {
    Store(String),
    Restore(Box<MixerState>),
    Check(Box<MixerState>),
}

pub struct Extras {
    pub prefs: Prefs,
    /// The program starts together with Windows, which is where this is kept.
    pub autostart: bool,
    pub updates: Updates,
    pub global: GlobalState,
    /// The mixer has reported its state since the connection was made.
    pub known: bool,
    /// Raw channel table (setting 0x80).
    pub table: Option<Vec<u8>>,
    pub icons: [u16; proto::INPUT_COUNT],
    pub fx: [FxState; 2],
    /// Frequencies and Qs of the EQ of MAIN, MON1 and MON2, once reported.
    pub geq: [Option<([u16; 9], [u8; 9])>; 3],
    /// Headphone level byte, once the mixer has reported it.
    pub phones: Option<u8>,
    /// The mixer has no MUTE for the headphones: the level that comes back.
    pub phones_before: Option<u8>,
    /// While only the headphones play: what was muted before.
    solo_before: Option<[bool; 3]>,
    pub locked: bool,
    pub presets: ChannelPresets,
    /// The channel page shows the user's settings instead of the EQ.
    pub presets_open: bool,
    pub preset_pick: Option<String>,
    pub preset_edit: String,
    pub preset_notice: Option<String>,
    pub device_name: String,
    pub device_edit: Option<String>,
    pub name_edit: Option<(u8, String)>,
    pub preset_choice: [Option<u16>; proto::INPUT_COUNT],
    pub snapshot: Option<u8>,
    pub snapshot_edit: Option<String>,
    pub show_library: bool,
    pub library: Library,
    pub library_pick: Option<PathBuf>,
    pub library_edit: String,
    /// The STAGE layout while it is being edited.
    pub stage: Option<StageLayout>,
    /// Result of the last snapshot action, shown on the snapshot page.
    pub notice: Option<String>,
    armed: Option<(Confirm, Instant)>,
    pending: Option<Pending>,
    /// Channels and outputs whose state is read again.
    refresh_at: Vec<(u8, Instant)>,
    taps: Vec<Instant>,
    import: Option<mpsc::Receiver<Option<PathBuf>>>,
}

impl Default for Extras {
    fn default() -> Self {
        Self {
            autostart: false,
            updates: Updates::default(),
            prefs: Prefs::default(),
            global: GlobalState::default(),
            known: false,
            table: None,
            icons: [0; proto::INPUT_COUNT],
            fx: [
                FxState { id: proto::OUT_FX1, routes: [true, false, false], ..Default::default() },
                FxState { id: proto::OUT_FX2, routes: [true, false, false], ..Default::default() },
            ],
            geq: [None; 3],
            phones: None,
            phones_before: None,
            solo_before: None,
            locked: false,
            presets: ChannelPresets::default(),
            presets_open: false,
            preset_pick: None,
            preset_edit: String::new(),
            preset_notice: None,
            device_name: String::new(),
            device_edit: None,
            name_edit: None,
            preset_choice: [None; proto::INPUT_COUNT],
            snapshot: None,
            snapshot_edit: None,
            show_library: false,
            library: Library::default(),
            library_pick: None,
            library_edit: String::new(),
            stage: None,
            notice: None,
            armed: None,
            pending: None,
            refresh_at: Vec::new(),
            taps: Vec::new(),
            import: None,
        }
    }
}

// ── Input presets, as in the mobile app ───────────────────────────────

pub const INPUT_KINDS: [&str; 4] = ["Dynamic mic", "Condenser mic", "Line instrument", "Guitar / bass"];

pub struct InputPreset {
    pub id: u16,
    pub name: &'static str,
    label: &'static str,
    pub kind: u8,
    gain_db: f32,
    /// Low cut in Hz, 0 = off.
    low_cut: u16,
    phantom: bool,
}

const fn preset(id: u16, name: &'static str, label: &'static str, kind: u8, gain_db: f32, low_cut: u16) -> InputPreset {
    InputPreset { id, name, label, kind, gain_db, low_cut, phantom: kind == 1 }
}

pub const INPUT_PRESETS: [InputPreset; 8] = [
    preset(1, "Acoustic guitar", "ACOUSTIC", 3, 20.0, 150),
    preset(2, "Electric guitar", "ELECTRIC", 3, 20.0, 120),
    preset(3, "Bass guitar", "BASS", 3, 20.0, 40),
    preset(4, "Vocal mic", "DYN-MIC", 0, 45.0, 120),
    preset(5, "Condenser mic", "C-MIC", 1, 35.0, 120),
    preset(6, "Bass drum", "B-DRUM", 0, 35.0, 40),
    preset(7, "Keyboard", "KEYBOARD", 2, 20.0, 0),
    preset(8, "Snare drum", "S-DRUM", 0, 35.0, 180),
];

pub fn input_preset(id: u16) -> Option<&'static InputPreset> {
    INPUT_PRESETS.iter().find(|p| p.id == id)
}

/// 0 dB on the scale of the EQ controls.
const EQ_FLAT: u8 = 64;
const EQ_DEFAULT_FREQS: [u16; 4] = [100, 500, 2000, 12000];
/// Shelves at both ends, 0.8 in the middle.
const EQ_DEFAULT_QS: [u8; 4] = [0, 6, 6, 0];

impl Extras {
    /// Loads what is kept on this computer.
    pub fn load() -> Self {
        let dir = data_dir();
        let prefs = Prefs::load(&dir);
        let library = Library::open(dir.join("snapshots"), prefs.library_by_name);
        let presets = ChannelPresets::load(&dir);
        let extras = Extras { prefs, library, presets, autostart: crate::autostart::is_on(), ..Default::default() };
        extras.apply_prefs();
        extras
    }

    /// Plausible content for the demo mode, nothing is read or written.
    pub fn demo() -> Self {
        let entry = |name: &str, saved: &str| Entry { path: PathBuf::from(name), name: name.into(), saved: saved.into() };
        let mut table = vec![0u8; proto::CHANNEL_SLOTS * 4];
        for i in 0..proto::CHANNEL_SLOTS {
            table[i * 4] = 3;
        }
        proto::set_channel_slot(&mut table, 0, ChannelSlot { left: true, right: true, preset: 4, kind: 0 });
        proto::set_channel_slot(&mut table, 3, ChannelSlot { left: true, right: true, preset: 1, kind: 3 });
        let mut library = Library::default();
        library.entries = vec![entry("Koncert plenerowy", "2026-12-20 18:42:10"), entry("Próba", "2026-12-14 20:05:33")];
        Extras {
            known: true,
            table: Some(table),
            phones: Some(114),
            device_name: "FLOW 8 Demo".into(),
            library,
            ..Default::default()
        }
    }

    pub fn is_armed(&self, what: &Confirm) -> bool {
        self.armed.as_ref().is_some_and(|(armed, t)| armed == what && t.elapsed() < CONFIRM)
    }

    /// True on the second click within the time allowed.
    fn confirm(&mut self, what: Confirm) -> bool {
        if self.is_armed(&what) {
            self.armed = None;
            return true;
        }
        self.armed = Some((what, Instant::now()));
        false
    }

    pub fn slot(&self, input: usize) -> Option<ChannelSlot> {
        proto::channel_slot(self.table.as_ref()?, input)
    }

    /// False when the input is switched off in the input set-up.
    pub fn input_active(&self, input: usize) -> bool {
        self.slot(input).is_none_or(|s| s.left || s.right)
    }

    /// Asks for the effect's state once its parameters have settled.
    pub fn fx_changed(&mut self, slot: u8) {
        self.read_again(proto::OUT_FX1 + slot, FX_REFRESH_DELAY);
    }

    fn read_again(&mut self, id: u8, after: Duration) {
        self.refresh_at.retain(|(other, _)| *other != id);
        self.refresh_at.push((id, Instant::now() + after));
    }

    /// The gain that comes back when this EQ band is switched on again.
    pub fn band_off(&self, id: u8, band: u8) -> Option<u8> {
        self.prefs.eq_off.iter().find(|(i, b, _)| (*i, *b) == (id, band)).map(|(.., gain)| *gain)
    }

    /// The whole EQ is off, and nothing in it moves until it is on again.
    pub fn eq_bypassed(&self, id: u8) -> bool {
        self.prefs.eq_bypass.iter().any(|(i, _)| *i == id)
    }

    /// The level a muted effect send goes back to. The mixer has no such MUTE,
    /// the program turns the send down instead.
    pub fn send_off(&self, ch: u8, output: u8) -> Option<u8> {
        self.prefs.sends_off.iter().find(|(c, o, _)| (*c, *o) == (ch, output)).map(|(.., level)| *level)
    }

    /// Any other level ends the MUTE of a send.
    pub fn send_moved(&mut self, ch: u8, output: u8, level: u8) {
        if level > 0 && self.send_off(ch, output).is_some() {
            self.prefs.sends_off.retain(|(c, o, _)| (*c, *o) != (ch, output));
            self.prefs.save();
        }
    }

    /// The EQ of a channel or output, or of all, is set anew; with all of them
    /// the sends are too.
    pub fn forget_eq_off(&mut self, id: Option<u8>) {
        if id.is_none() && !self.prefs.sends_off.is_empty() {
            self.prefs.sends_off.clear();
            self.prefs.save();
        }
        let count = |p: &Prefs| p.eq_off.len() + p.eq_bypass.len() + p.low_cut_off.len();
        let before = count(&self.prefs);
        self.prefs.eq_off.retain(|(i, ..)| id.is_some_and(|id| id != *i));
        self.prefs.eq_bypass.retain(|(i, _)| id.is_some_and(|id| id != *i));
        self.prefs.low_cut_off.retain(|(i, _)| id.is_some_and(|id| id != *i));
        if count(&self.prefs) != before {
            self.prefs.save();
        }
    }

    /// A gain other than 0 dB means that the band is in use again.
    pub fn band_gain_changed(&mut self, id: u8, band: u8, gain: u8) {
        if gain != EQ_FLAT && (self.eq_bypassed(id) || self.band_off(id, band).is_some()) {
            self.prefs.eq_off.retain(|(i, b, _)| (*i, *b) != (id, band));
            // Changed in the mixer: the other bands can still be brought back.
            self.prefs.eq_bypass.retain(|(i, _)| *i != id);
            self.prefs.save();
        }
    }

    /// Frequency of the low cut of an output, also while it is switched off.
    pub fn low_cut(&self, bus: u8) -> Option<u16> {
        let id = output_for_bus(bus);
        let off = self.prefs.low_cut_off.iter().find(|(i, _)| *i == id).map(|(_, hz)| *hz);
        let on = || self.geq.get(bus as usize).copied().flatten().filter(|(_, qs)| qs[0] == proto::LOW_CUT_Q).map(|(freqs, _)| freqs[0]);
        off.or_else(on)
    }

    /// The mixer has a low cut that was off here: a snapshot, or another app.
    pub fn low_cut_reported(&mut self, bus: u8) {
        let id = output_for_bus(bus);
        let on = self.geq.get(bus as usize).copied().flatten().is_some_and(|(_, qs)| qs[0] == proto::LOW_CUT_Q);
        if on && self.prefs.low_cut_off.iter().any(|(i, _)| *i == id) {
            self.prefs.low_cut_off.retain(|(i, _)| *i != id);
            self.prefs.eq_off.retain(|(i, band, _)| (*i, *band) != (id, 0));
            self.prefs.eq_bypass.retain(|(i, _)| *i != id);
            self.prefs.save();
        }
    }

    /// The other monitor while the mixer links MON1 and MON2 (Bluetooth IDs).
    pub fn linked_monitor(&self, id: u8) -> Option<u8> {
        match id {
            proto::OUT_MON1 if self.global.mon_stereo_link => Some(proto::OUT_MON2),
            proto::OUT_MON2 if self.global.mon_stereo_link => Some(proto::OUT_MON1),
            _ => None,
        }
    }

    /// The other input of a stereo pair.
    pub fn partner(&self, ch: u8) -> Option<u8> {
        let on = self.prefs.pairs.get(ch as usize / 2).copied().unwrap_or(false);
        on.then_some(ch ^ 1)
    }

    /// Forgets what belonged to the lost connection.
    pub fn disconnected(&mut self) {
        self.known = false;
        self.phones = None;
        self.table = None;
        self.geq = [None; 3];
        self.refresh_at.clear();
        if self.pending.take().is_some() {
            self.notice = Some(t("Connection lost, the snapshot was not finished.").into());
        }
    }

    fn apply_prefs(&self) {
        crate::lang::set(self.prefs.language);
        crate::view::controls::set_gestures(self.prefs.finer_sliders, self.prefs.circular_knobs);
        keep_awake(self.prefs.always_on);
    }

    /// Tempo of the taps so far, from the second one on.
    fn tap(&mut self, now: Instant) -> Option<u16> {
        if self.taps.last().is_some_and(|t| now.duration_since(*t) > TAP_PAUSE) {
            self.taps.clear();
        }
        self.taps.push(now);
        if self.taps.len() > TAPS {
            self.taps.remove(0);
        }
        let beats = self.taps.len() - 1;
        let time = now.duration_since(self.taps[0]).as_secs_f32();
        (beats > 0 && time > 0.0).then(|| (60.0 * beats as f32 / time).round().min(999.0) as u16)
    }
}

/// Keeps the screen on while the program runs.
#[cfg(windows)]
fn keep_awake(on: bool) {
    #[link(name = "kernel32")]
    extern "system" {
        fn SetThreadExecutionState(flags: u32) -> u32;
    }
    const CONTINUOUS: u32 = 0x8000_0000;
    const SYSTEM_AND_DISPLAY: u32 = 0x1 | 0x2;
    // SAFETY: a plain system call without pointers.
    unsafe { SetThreadExecutionState(if on { CONTINUOUS | SYSTEM_AND_DISPLAY } else { CONTINUOUS }) };
}

#[cfg(not(windows))]
fn keep_awake(_on: bool) {}

/// These settings only travel over Bluetooth.
pub fn can_edit(c: &FLOW8Controller) -> bool {
    c.demo_mode || (c.ble_status == BleStatus::Connected && c.extras.known)
}

/// Sends a command; in the demo it only has to look as if.
fn deliver(c: &FLOW8Controller, packet: Vec<u8>) -> bool {
    c.demo_mode || send(c, packet)
}

fn deliver_all(c: &FLOW8Controller, packets: Vec<Vec<u8>>) -> bool {
    packets.into_iter().all(|p| deliver(c, p))
}

/// A name as the mixer can keep it.
fn clean_name(text: &str) -> String {
    let text: String = text.chars().filter(|c| !c.is_control()).collect();
    proto::fit_name(text.trim()).trim().to_string()
}

/// Limits typing to what the mixer can keep.
fn typed_name(text: String) -> String {
    proto::fit_name(&text).to_string()
}

pub fn update(c: &mut FLOW8Controller, message: Extra) {
    match message {
        Extra::Lock(on) => c.extras.locked = on,
        Extra::Language(lang) => {
            c.extras.prefs.language = lang;
            c.extras.prefs.save();
            c.extras.apply_prefs();
        }
        Extra::Pair(which, on) => {
            c.extras.prefs.pairs[which] = on;
            c.extras.prefs.save();
        }
        Extra::Phase(ch) => {
            let on = !c.channels[ch as usize].phase;
            if can_edit(c) && deliver(c, proto::channel_phase(ch, on)) {
                c.channels[ch as usize].phase = on;
                c.extras.read_again(ch, CHECK_DELAY);
            }
        }
        Extra::OutputMute(idx) => mute_output(c, idx, !c.buses[idx as usize].is_muted),
        Extra::OutputSolo(idx) => {
            let (id, on) = (output_for_bus(idx), !c.buses[idx as usize].is_soloed);
            if can_edit(c) && deliver(c, proto::channel_solo(id, on)) {
                c.buses[idx as usize].is_soloed = on;
                c.extras.read_again(id, CHECK_DELAY);
            }
        }
        Extra::Delay(idx, samples) => {
            let (id, samples) = (output_for_bus(idx), samples.min(MAX_DELAY));
            if can_edit(c) {
                let packet = crate::ble_sync::delay(c, id, samples);
                if deliver(c, packet) {
                    c.buses[idx as usize].delay = samples;
                    c.extras.read_again(id, CHECK_DELAY);
                }
            }
        }
        Extra::DelayReset(idx) => {
            if can_edit(c) && c.extras.confirm(Confirm::DelayReset(idx)) {
                update(c, Extra::Delay(idx, 0));
            }
        }
        Extra::PhonesMute => {
            let (now, before) = (c.extras.phones.unwrap_or(0), c.extras.phones_before);
            match before {
                Some(level) => set_phones(c, level),
                None if now > 0 => {
                    set_phones(c, 0);
                    if c.extras.phones == Some(0) {
                        c.extras.phones_before = Some(now);
                    }
                }
                None => {}
            }
        }
        Extra::PhonesSolo => {
            if !can_edit(c) {
                return;
            }
            if phones_solo(c) {
                let before = c.extras.solo_before.take().unwrap_or_default();
                (0..3).filter(|i| !before[*i]).for_each(|i| mute_output(c, i as u8, false));
            } else {
                c.extras.solo_before = Some([0, 1, 2].map(|i: usize| c.buses[i].is_muted));
                (0..3).filter(|i| !c.buses[*i].is_muted).collect::<Vec<_>>().into_iter().for_each(|i| mute_output(c, i as u8, true));
            }
        }
        Extra::SendMute(ch, output) => {
            let fader = |level| InterfaceMessage::Fader { source: ch, output, level };
            match (c.level(ch, output), c.extras.send_off(ch, output)) {
                (0, Some(before)) => crate::change(c, fader(before)),
                (0, None) => {}
                (now, _) => {
                    crate::change(c, fader(0));
                    c.extras.prefs.sends_off.retain(|(i, o, _)| (*i, *o) != (ch, output));
                    c.extras.prefs.sends_off.push((ch, output, now));
                    c.extras.prefs.save();
                }
            }
        }
        Extra::EqBand(id, band) => set_band(c, id, band, c.extras.band_off(id, band).is_some()),
        Extra::EqAll(id) => {
            let bypass = &mut c.extras.prefs.eq_bypass;
            let back = bypass.iter().position(|(i, _)| *i == id).map(|at| bypass.swap_remove(at).1);
            let mut before = 0;
            for (band, gain) in eq_gains(c, id).into_iter().enumerate() {
                let off = c.extras.band_off(id, band as u8).is_some();
                match back {
                    Some(stays) if off && stays >> band & 1 == 0 => set_band(c, id, band as u8, true),
                    Some(_) => {}
                    None if off => before |= 1 << band,
                    None if gain != EQ_FLAT || (band == 0 && has_low_cut(c, id)) => set_band(c, id, band as u8, false),
                    None => {}
                }
            }
            if back.is_none() {
                c.extras.prefs.eq_bypass.push((id, before));
            }
            c.extras.prefs.save();
        }
        Extra::LowCutMode(bus, on) => low_cut_mode(c, bus, on),
        Extra::TrayHeight(height) => {
            c.extras.prefs.tray_height = height;
            c.extras.prefs.save();
        }
        Extra::TrayPick(target) => {
            let prefs = &mut c.extras.prefs;
            let mut faders = prefs.tray_faders.clone();
            match faders.iter().position(|f| *f == target) {
                Some(at) => drop(faders.remove(at)),
                None => faders.push(target),
            }
            // One always stays.
            if !faders.is_empty() {
                prefs.tray_faders = crate::view::tray_fader::in_order(&faders);
                prefs.save();
            }
        }
        Extra::PresetsOpen(on) => {
            c.extras.presets_open = on;
            c.extras.preset_notice = None;
        }
        Extra::PresetPick(name) => {
            c.extras.preset_edit = name.clone();
            c.extras.preset_pick = Some(name);
            c.extras.preset_notice = None;
        }
        Extra::PresetName(text) => c.extras.preset_edit = typed_name(text),
        Extra::PresetStore(ch) => store_preset(c, ch),
        Extra::PresetLoad(ch) => load_preset(c, ch),
        Extra::PresetDelete => {
            let Some(name) = c.extras.preset_pick.clone() else { return };
            if c.extras.confirm(Confirm::PresetDelete(name.clone())) {
                let result = c.extras.presets.delete(&name);
                c.extras.preset_pick = None;
                c.extras.preset_notice = Some(told(result, tf("Deleted \"{}\".", &[&name])));
            }
        }
        Extra::Toggle(which) => toggle(c, which),
        Extra::UpdateCheck => {
            if !c.demo_mode {
                c.extras.updates.check();
            }
        }
        Extra::UpdateLater => c.extras.updates.later(),
        Extra::Setting(tag, value) => set(c, tag, value),
        Extra::OutputLevel(tag, value) => {
            if can_edit(c) && c.extras.confirm(Confirm::OutputLevel(tag)) {
                set(c, tag, value);
            }
        }
        Extra::FxRoute(slot, output) => {
            if can_edit(c) {
                let mut fx = c.extras.fx[slot].clone();
                fx.routes[output] = !fx.routes[output];
                if deliver(c, proto::fx_setup(&fx)) {
                    c.extras.fx[slot] = fx;
                }
            }
        }
        Extra::Scope(part) => {
            let mut scope = c.extras.global.scope;
            scope[part] = !scope[part];
            set(c, tag::SNAPSHOT_SCOPE, proto::scope_to_byte(scope));
        }

        Extra::Slot(input, slot) => set_slot(c, input, slot),
        Extra::PresetPicked(input, id) => c.extras.preset_choice[input] = Some(id),
        Extra::PresetApply(input) => apply_preset(c, input),

        Extra::NameEdit(ch, text) => c.extras.name_edit = Some((ch, typed_name(text))),
        Extra::NameOpen(ch) => c.extras.name_edit = Some((ch, c.channels[ch as usize].name.trim().to_string())),
        Extra::NameCancel => c.extras.name_edit = None,
        Extra::NameSave(ch) => {
            if let Some((_, text)) = c.extras.name_edit.take_if(|(edited, _)| *edited == ch) {
                rename_channel(c, ch, clean_name(&text));
            }
        }
        Extra::PeqFreq(ch, band, position) => {
            let hz = &mut c.channels[ch as usize].four_band_eq.freqs[band];
            *hz = proto::freq_turned(proto::EQ_RANGE, *hz, position);
            send_peq(c, ch, band);
        }
        Extra::PeqQ(ch, band, q) => {
            c.channels[ch as usize].four_band_eq.qs[band] = q;
            send_peq(c, ch, band);
        }
        Extra::GeqFreq(bus, band, position) => {
            if let (0, Some(hz)) = (band, c.extras.low_cut(bus)) {
                move_low_cut(c, bus, proto::freq_turned(proto::LOW_CUT_RANGE, hz, position));
            } else if let Some((freqs, _)) = &mut c.extras.geq[bus as usize] {
                freqs[band] = proto::freq_turned(proto::EQ_RANGE, freqs[band], position);
                send_geq(c, bus, band);
            }
        }
        Extra::GeqQ(bus, band, q) => {
            if let Some((_, qs)) = &mut c.extras.geq[bus as usize] {
                qs[band] = q;
                send_geq(c, bus, band);
            }
        }
        Extra::EqPoint(id, band, hz, q, gain) => {
            if !can_edit(c) {
                return;
            }
            let i = band as usize;
            let within = |(low, high): (u16, u16)| hz.clamp(low, high);
            let bus = bus_for_output(id).map(|(idx, _)| idx);
            if let Some(idx) = bus.filter(|idx| i == 0 && c.extras.low_cut(*idx).is_some()) {
                return move_low_cut(c, idx, hz);
            }
            if let Some(idx) = bus {
                let Some((freqs, qs)) = &mut c.extras.geq[idx as usize] else { return };
                (freqs[i], qs[i]) = (within(proto::EQ_RANGE), q);
            } else {
                let eq = &mut c.channels[id as usize].four_band_eq;
                (eq.freqs[i], eq.qs[i]) = (within(proto::EQ_RANGE), q);
            }
            // One command carries all three.
            crate::update_interface(c, eq_message(id, band, gain));
            match bus {
                Some(idx) => send_geq(c, idx, i),
                None => send_peq(c, id, i),
            }
        }
        Extra::PeqReset(ch) => {
            if can_edit(c) && c.extras.confirm(Confirm::PeqReset(ch)) {
                let flat = FourBandEQ::default();
                for ch in [Some(ch), c.extras.partner(ch)].into_iter().flatten() {
                    c.extras.forget_eq_off(Some(ch));
                    let eq = &mut c.channels[ch as usize].four_band_eq;
                    (eq.freqs, eq.qs) = (flat.freqs, flat.qs);
                    (eq.low, eq.low_mid, eq.hi_mid, eq.hi) = (flat.low, flat.low_mid, flat.hi_mid, flat.hi);
                    (0..4).for_each(|band| send_peq(c, ch, band));
                }
            }
        }
        Extra::GeqReset(bus) => {
            let known = c.extras.geq[bus as usize].is_some();
            if known && can_edit(c) && c.extras.confirm(Confirm::GeqReset(bus)) {
                c.extras.forget_eq_off(Some(output_for_bus(bus)));
                c.extras.geq[bus as usize] = Some((proto::GEQ_FREQS, [proto::GEQ_Q; 9]));
                c.buses[bus as usize].nine_band_eq = NineBandEQ { bands_synced: [true; 9], ..Default::default() };
                (0..9).for_each(|band| send_geq(c, bus, band));
            }
        }
        Extra::Phones(level) => set_phones(c, level),
        Extra::DeviceEdit(text) => c.extras.device_edit = Some(typed_name(text)),
        Extra::DeviceSave => {
            if let Some(name) = c.extras.device_edit.take().map(|t| clean_name(&t)).filter(|n| !n.is_empty()) {
                if can_edit(c) && deliver(c, proto::device_name(&name)) {
                    c.extras.device_name = name;
                }
            }
        }

        Extra::SnapshotPick(slot) => {
            c.extras.snapshot = Some(slot);
            c.extras.snapshot_edit = None;
            c.extras.notice = None;
        }
        Extra::SnapshotName(text) => c.extras.snapshot_edit = Some(typed_name(text)),
        Extra::SnapshotSave => save_snapshot(c),
        Extra::SnapshotRename => {
            let Some(slot) = c.extras.snapshot else { return };
            let name = c.extras.snapshot_edit.as_deref().map(clean_name).unwrap_or_default();
            if !name.is_empty() && can_edit(c) && deliver(c, proto::snapshot_rename(slot, &name)) {
                snapshots_changed(c, slot, Some(name));
            }
        }
        Extra::SnapshotDelete => {
            let Some(slot) = c.extras.snapshot else { return };
            if can_edit(c) && c.extras.confirm(Confirm::SnapshotDelete(slot)) && deliver(c, proto::snapshot_delete(slot)) {
                snapshots_changed(c, slot, None);
            }
        }

        Extra::ShowLibrary(on) => {
            c.extras.show_library = on;
            c.extras.notice = None;
            let by_name = c.extras.prefs.library_by_name;
            c.extras.library.refresh(by_name);
        }
        Extra::LibraryPick(path) => {
            let name = c.extras.library.entries.iter().find(|e| e.path == path).map(|e| e.name.clone());
            c.extras.library_edit = name.unwrap_or_default();
            c.extras.library_pick = Some(path);
            c.extras.notice = None;
        }
        Extra::LibraryName(text) => c.extras.library_edit = typed_name(text),
        Extra::LibraryStore => store_in_library(c),
        Extra::LibraryLoad => load_from_library(c),
        Extra::LibraryRename => {
            let name = clean_name(&c.extras.library_edit);
            if let Some(path) = c.extras.library_pick.clone().filter(|_| !name.is_empty()) {
                let result = Library::rename(&path, &name);
                library_done(c, result, tf("Renamed to \"{}\".", &[&name]));
            }
        }
        Extra::LibraryDelete => {
            let Some(path) = c.extras.library_pick.clone() else { return };
            if c.extras.confirm(Confirm::LibraryDelete(path.clone())) {
                let result = Library::delete(&path);
                c.extras.library_pick = None;
                library_done(c, result, t("Deleted from this computer.").into());
            }
        }
        Extra::LibrarySort(by_name) => {
            c.extras.prefs.library_by_name = by_name;
            c.extras.prefs.save();
            c.extras.library.sort(by_name);
        }
        Extra::LibraryImport => {
            if c.extras.import.is_none() {
                let (tx, rx) = mpsc::channel();
                // The system's file window blocks its thread until it is closed.
                std::thread::spawn(move || {
                    let _ = tx.send(rfd::FileDialog::new().add_filter("FLOW 8 snapshot", &["json"]).pick_file());
                });
                c.extras.import = Some(rx);
            }
        }

        Extra::StageEdit => c.extras.stage = Some(c.extras.prefs.stage_layout),
        Extra::StageMove(knob, place) => {
            if let Some(layout) = &mut c.extras.stage {
                layout[knob] = place;
            }
        }
        Extra::StageGrid => {
            if let Some(layout) = &mut c.extras.stage {
                *layout = STAGE_GRID;
            }
        }
        Extra::StageDone => {
            if let Some(layout) = c.extras.stage.take() {
                c.extras.prefs.stage_layout = layout;
                c.extras.prefs.save();
            }
        }
    }
}

/// Longest delay offered here: 100 ms, about 34 m of sound.
pub const MAX_DELAY: u32 = 4800;

fn set_phones(c: &mut FLOW8Controller, level: u8) {
    if !can_edit(c) {
        return;
    }
    let packet = crate::ble_sync::phones(c, level);
    if deliver(c, packet) {
        c.extras.phones = Some(level);
        c.extras.phones_before = None;
    }
}

/// The headphones are the only output that plays, made so by their SOLO.
pub fn phones_solo(c: &FLOW8Controller) -> bool {
    c.extras.solo_before.is_some() && c.buses[..3].iter().all(|b| b.is_muted)
}

fn mute_output(c: &mut FLOW8Controller, idx: u8, on: bool) {
    let id = output_for_bus(idx);
    if can_edit(c) && deliver(c, proto::channel_mute(id, on)) {
        output_muted(c, id, on);
        c.extras.read_again(id, CHECK_DELAY);
        if let Some(other) = c.extras.linked_monitor(id) {
            c.extras.read_again(other, CHECK_DELAY);
        }
    }
}

/// An output was muted or not, here or on the mixer.
pub fn output_muted(c: &mut FLOW8Controller, id: u8, on: bool) {
    let Some((idx, _)) = bus_for_output(id) else { return };
    c.buses[idx as usize].is_muted = on;
    if let Some(fx) = c.extras.fx.iter_mut().find(|fx| fx.id == id) {
        fx.muted = on;
        if c.midi_conn.is_none() {
            c.fx_muted = c.extras.fx.iter().all(|fx| fx.muted);
        }
    }
}

// ── Switching EQ bands off and on ─────────────────────────────────────

/// The gains of a channel or an output (Bluetooth ID).
fn eq_gains(c: &FLOW8Controller, id: u8) -> Vec<u8> {
    match bus_for_output(id) {
        Some((idx, _)) => c.buses[idx as usize].nine_band_eq.gains().to_vec(),
        None => c.channels.get(id as usize).map(|ch| ch.four_band_eq.gains().to_vec()).unwrap_or_default(),
    }
}

fn eq_message(id: u8, band: u8, gain: u8) -> InterfaceMessage {
    match (bus_for_output(id), band) {
        (Some((idx, bus_id)), _) => InterfaceMessage::BusNineBandEq(idx, bus_id, band, gain),
        (None, 0) => InterfaceMessage::EqLow(id, gain),
        (None, 1) => InterfaceMessage::EqLowMid(id, gain),
        (None, 2) => InterfaceMessage::EqHiMid(id, gain),
        (None, _) => InterfaceMessage::EqHi(id, gain),
    }
}

/// The band a message sets: channel or output, band and gain.
pub fn eq_change(message: &InterfaceMessage) -> Option<(u8, u8, u8)> {
    Some(match *message {
        InterfaceMessage::EqLow(ch, v) => (ch, 0, v),
        InterfaceMessage::EqLowMid(ch, v) => (ch, 1, v),
        InterfaceMessage::EqHiMid(ch, v) => (ch, 2, v),
        InterfaceMessage::EqHi(ch, v) => (ch, 3, v),
        InterfaceMessage::BusNineBandEq(idx, _, band, v) => (output_for_bus(idx), band, v),
        _ => return None,
    })
}

/// Whether the message changes an EQ that is switched off as a whole.
pub fn eq_locked(c: &FLOW8Controller, message: &InterfaceMessage) -> bool {
    let id = match *message {
        InterfaceMessage::Extra(
            Extra::EqPoint(id, ..) | Extra::EqBand(id, _) | Extra::PeqFreq(id, ..) | Extra::PeqQ(id, ..),
        ) => id,
        // A low cut has no width and no gain.
        InterfaceMessage::Extra(Extra::GeqQ(bus, 0, _)) if c.extras.low_cut(bus).is_some() => return true,
        InterfaceMessage::BusNineBandEq(bus, _, 0, _) if c.extras.low_cut(bus).is_some() => return true,
        InterfaceMessage::Extra(Extra::GeqFreq(bus, ..) | Extra::GeqQ(bus, ..) | Extra::LowCutMode(bus, _)) => output_for_bus(bus),
        _ => match eq_change(message) {
            Some((id, ..)) => id,
            None => return false,
        },
    };
    c.extras.eq_bypassed(id)
}

/// The mixer knows no switch for a band: off is 0 dB, and the gain is kept.
fn set_band(c: &mut FLOW8Controller, id: u8, band: u8, on: bool) {
    if band == 0 && has_low_cut(c, id) {
        return switch_low_cut(c, id, on);
    }
    let kept = c.extras.band_off(id, band);
    c.extras.prefs.eq_off.retain(|(i, b, _)| (*i, *b) != (id, band));
    let gain = if on {
        kept.unwrap_or(EQ_FLAT)
    } else {
        let gain = eq_gains(c, id).get(band as usize).copied().unwrap_or(EQ_FLAT);
        c.extras.prefs.eq_off.push((id, band, gain));
        EQ_FLAT
    };
    c.extras.prefs.save();
    crate::change(c, eq_message(id, band, gain));
}

// ── Low cut on the outputs ────────────────────────────────────────────

/// Quiet enough to start with.
pub const LOW_CUT_START: u16 = 40;

fn has_low_cut(c: &FLOW8Controller, id: u8) -> bool {
    bus_for_output(id).is_some_and(|(idx, _)| c.extras.low_cut(idx).is_some())
}

/// Sets the first band of an output with everything that belongs to it.
fn first_band(c: &mut FLOW8Controller, bus: u8, hz: u16, q: u8, gain: u8) {
    let Some((freqs, qs)) = &mut c.extras.geq[bus as usize] else { return };
    (freqs[0], qs[0]) = (hz, q);
    crate::update_interface(c, eq_message(output_for_bus(bus), 0, gain));
    send_geq(c, bus, 0);
}

fn low_cut_mode(c: &mut FLOW8Controller, bus: u8, on: bool) {
    let id = output_for_bus(bus);
    let Some((freqs, qs)) = c.extras.geq[bus as usize].filter(|_| can_edit(c)) else { return };
    if on == c.extras.low_cut(bus).is_some() {
        return;
    }
    let kept = c.extras.band_off(id, 0);
    let prefs = &mut c.extras.prefs;
    prefs.eq_off.retain(|(i, band, _)| (*i, *band) != (id, 0));
    prefs.low_cut_off.retain(|(i, _)| *i != id);
    let before = prefs.first_band.iter().position(|(i, ..)| *i == id).map(|at| prefs.first_band.swap_remove(at));
    if on {
        let gain = kept.unwrap_or(c.buses[bus as usize].nine_band_eq.gains()[0]);
        prefs.first_band.push((id, freqs[0], qs[0], gain));
        first_band(c, bus, LOW_CUT_START, proto::LOW_CUT_Q, EQ_FLAT);
    } else {
        let (_, hz, q, gain) = before.unwrap_or((id, proto::GEQ_FREQS[0], proto::GEQ_Q, EQ_FLAT));
        first_band(c, bus, hz, q, gain);
    }
    c.extras.prefs.save();
}

/// Off is a flat band; the frequency of the low cut is kept.
fn switch_low_cut(c: &mut FLOW8Controller, id: u8, on: bool) {
    let Some((bus, _)) = bus_for_output(id).filter(|_| can_edit(c)) else { return };
    let Some(hz) = c.extras.low_cut(bus) else { return };
    let prefs = &mut c.extras.prefs;
    prefs.eq_off.retain(|(i, band, _)| (*i, *band) != (id, 0));
    prefs.low_cut_off.retain(|(i, _)| *i != id);
    if !on {
        prefs.eq_off.push((id, 0, EQ_FLAT));
        prefs.low_cut_off.push((id, hz));
    }
    prefs.save();
    first_band(c, bus, hz, if on { proto::LOW_CUT_Q } else { proto::GEQ_Q }, EQ_FLAT);
}

fn move_low_cut(c: &mut FLOW8Controller, bus: u8, hz: u16) {
    let hz = hz.clamp(proto::LOW_CUT_RANGE.0, proto::LOW_CUT_RANGE.1);
    let id = output_for_bus(bus);
    if let Some(off) = c.extras.prefs.low_cut_off.iter_mut().find(|(i, _)| *i == id) {
        off.1 = hz;
    } else if can_edit(c) {
        first_band(c, bus, hz, proto::LOW_CUT_Q, EQ_FLAT);
    }
}

// ── Stereo pairs ──────────────────────────────────────────────────────

/// Where a fader goes when the other one of its pair moves: the distance in
/// decibels stays, but nothing jumps up from below -60 dB.
fn follow(old: u8, new: u8, partner: u8) -> u8 {
    const QUIET: u8 = 16;
    if new == 0 || old < QUIET || partner < QUIET {
        return new;
    }
    let db = proto::level_byte_to_db;
    proto::level_db_to_byte(db(partner) + db(new) - db(old))
}

/// The same change for the other input of a stereo pair. Pan, 48 V, phase
/// and name stay with each input.
pub fn for_partner(c: &FLOW8Controller, message: &InterfaceMessage) -> Option<InterfaceMessage> {
    use InterfaceMessage as M;
    let channel = match *message {
        // The mixer gives both monitors the same level.
        M::Fader { source, output, level } if source == output => {
            return c.extras.linked_monitor(source).map(|id| M::Fader { source: id, output: id, level });
        }
        M::Fader { source, output, .. } if source != output => source,
        M::Mute(ch, _) | M::Solo(ch, _) | M::Gain(ch, _) | M::LowCut(ch, _) | M::Compressor(ch, _) => ch,
        M::EqLow(ch, _) | M::EqLowMid(ch, _) | M::EqHiMid(ch, _) | M::EqHi(ch, _) => ch,
        M::Extra(Extra::EqPoint(ch, ..)) => ch,
        M::Extra(Extra::PeqFreq(ch, ..) | Extra::PeqQ(ch, ..) | Extra::EqBand(ch, _) | Extra::EqAll(ch) | Extra::SendMute(ch, _)) => ch,
        _ => return None,
    };
    let other = c.extras.partner(channel)?;
    let (a, b) = (c.channels.get(channel as usize)?, c.channels.get(other as usize)?);
    let moved = |old: u8, new: u8, partner: u8, max: i16| (partner as i16 + new as i16 - old as i16).clamp(0, max) as u8;
    let (sa, sb) = (&a.channel_strip, &b.channel_strip);
    Some(match *message {
        M::Fader { source, output, level } => {
            M::Fader { source: other, output, level: follow(c.level(source, output), level, c.level(other, output)) }
        }
        // The message carries the state before the click.
        M::Mute(_, was) => (b.is_muted == was).then_some(M::Mute(other, was))?,
        M::Solo(_, was) => (b.is_soloed == was).then_some(M::Solo(other, was))?,
        M::Gain(_, v) => M::Gain(other, moved(sa.gain, v, sb.gain, 127)),
        M::LowCut(_, v) => M::LowCut(other, moved(sa.low_cut, v, sb.low_cut, 127)),
        M::Compressor(_, v) => M::Compressor(other, moved(sa.compressor, v, sb.compressor, 100)),
        M::Extra(Extra::PeqFreq(_, band, v)) => M::Extra(Extra::PeqFreq(other, band, v)),
        M::Extra(Extra::PeqQ(_, band, v)) => M::Extra(Extra::PeqQ(other, band, v)),
        M::Extra(Extra::EqPoint(_, band, hz, q, gain)) => {
            let i = band as usize;
            let gain = moved(a.four_band_eq.gains()[i], gain, b.four_band_eq.gains()[i], 127);
            M::Extra(Extra::EqPoint(other, band, hz, q, gain))
        }
        M::Extra(Extra::EqBand(_, band)) => {
            let off = |ch| c.extras.band_off(ch, band).is_some();
            (off(channel) == off(other)).then_some(M::Extra(Extra::EqBand(other, band)))?
        }
        M::Extra(Extra::SendMute(_, output)) => {
            let off = |ch| c.level(ch, output) == 0;
            (off(channel) == off(other)).then_some(M::Extra(Extra::SendMute(other, output)))?
        }
        M::Extra(Extra::EqAll(_)) => {
            (c.extras.eq_bypassed(channel) == c.extras.eq_bypassed(other)).then_some(M::Extra(Extra::EqAll(other)))?
        }
        _ => {
            let (_, band, v) = eq_change(message)?;
            let i = band as usize;
            eq_message(other, band, moved(a.four_band_eq.gains()[i], v, b.four_band_eq.gains()[i], 127))
        }
    })
}

// ── The user's channel settings ───────────────────────────────────────

fn told(result: Result<(), String>, done: String) -> String {
    match result {
        Ok(()) => done,
        Err(e) => {
            log_warn!("[APP] {}", e);
            tf("That did not work: {}", &[&e])
        }
    }
}

fn store_preset(c: &mut FLOW8Controller, ch: u8) {
    let name = clean_name(&c.extras.preset_edit);
    if name.is_empty() {
        return;
    }
    if c.extras.presets.find(&name).is_some() && !c.extras.confirm(Confirm::PresetReplace(name.clone())) {
        return;
    }
    let channel = &c.channels[ch as usize];
    let (s, eq) = (&channel.channel_strip, &channel.four_band_eq);
    let mut eq_gains = eq.gains();
    for (band, gain) in eq_gains.iter_mut().enumerate() {
        // A band that is only switched off to compare is stored as it was.
        *gain = c.extras.band_off(ch, band as u8).unwrap_or(*gain);
    }
    let preset = ChannelPreset {
        name: name.clone(),
        gain: s.gain,
        low_cut: s.low_cut,
        compressor: s.compressor,
        eq_gains,
        eq_freqs: eq.freqs,
        eq_qs: eq.qs,
    };
    let result = c.extras.presets.store(preset);
    c.extras.preset_notice = Some(told(result, tf("Stored \"{}\".", &[&name])));
    c.extras.preset_pick = Some(name);
}

fn load_preset(c: &mut FLOW8Controller, ch: u8) {
    let Some(preset) = c.extras.preset_pick.as_deref().and_then(|name| c.extras.presets.find(name)).cloned() else { return };
    if !can_edit(c) || !c.extras.confirm(Confirm::PresetLoad(ch, preset.name.clone())) {
        return;
    }
    log!("[APP] Input {}: own settings loaded", ch + 1);
    c.extras.forget_eq_off(Some(ch));
    let eq = &mut c.channels[ch as usize].four_band_eq;
    (eq.freqs, eq.qs) = (preset.eq_freqs, preset.eq_qs);
    if ch < proto::INPUT_COUNT as u8 - 1 {
        // USB/BT has none of these.
        crate::change(c, InterfaceMessage::Gain(ch, preset.gain));
        crate::change(c, InterfaceMessage::LowCut(ch, preset.low_cut));
        crate::change(c, InterfaceMessage::Compressor(ch, preset.compressor));
    }
    for (band, gain) in preset.eq_gains.into_iter().enumerate() {
        crate::change(c, eq_message(ch, band as u8, gain));
    }
    c.extras.preset_notice = Some(tf("Loaded \"{}\".", &[&preset.name]));
}

fn toggle(c: &mut FLOW8Controller, which: Pref) {
    if which == Pref::Autostart {
        let on = !c.extras.autostart;
        if c.demo_mode {
            c.extras.autostart = on;
            return;
        }
        if let Err(e) = crate::autostart::set(on) {
            log_warn!("[APP] Start with Windows could not be changed: {}", e);
        }
        c.extras.autostart = crate::autostart::is_on();
        return;
    }
    let p = &mut c.extras.prefs;
    let value = match which {
        Pref::Decibel => &mut p.show_decibel,
        Pref::FinerSliders => &mut p.finer_sliders,
        Pref::ShowMute => &mut p.show_mute,
        Pref::AllOutputs => &mut p.all_outputs,
        Pref::Parametric => &mut p.full_parametric,
        Pref::CircularKnobs => &mut p.circular_knobs,
        Pref::AlwaysOn => &mut p.always_on,
        Pref::LayerLink => &mut p.layer_link,
        Pref::CloseToTray => &mut p.close_to_tray,
        Pref::TrayFader => &mut p.tray_fader,
        Pref::Updates => &mut p.look_for_updates,
        Pref::Autostart => return,
    };
    *value = !*value;
    p.save();
    c.extras.apply_prefs();
    if which == Pref::LayerLink {
        send_layer_link(c);
        layer_selected(c);
    }
}

pub fn send_layer_link(c: &FLOW8Controller) {
    deliver(c, proto::setting(tag::LAYER_LINK, &[c.extras.prefs.layer_link as u8]));
}

/// Tells a linked mixer which layer is shown here.
pub fn layer_selected(c: &FLOW8Controller) {
    if c.extras.prefs.layer_link {
        deliver(c, proto::output_select(output_for_bus(c.mix_target.bus_index())));
    }
}

fn set(c: &mut FLOW8Controller, tag: u8, value: u8) {
    if can_edit(c) && deliver(c, proto::setting(tag, &[value])) {
        c.extras.global.apply(tag, value);
    }
}

fn set_slot(c: &mut FLOW8Controller, input: usize, slot: ChannelSlot) {
    let Some(mut table) = c.extras.table.clone().filter(|_| can_edit(c)) else { return };
    proto::set_channel_slot(&mut table, input, slot);
    if deliver(c, proto::setting(tag::CHANNEL_STATES, &table)) {
        c.extras.table = Some(table);
    }
}

fn apply_preset(c: &mut FLOW8Controller, input: usize) {
    let Some(id) = c.extras.preset_choice[input].take() else { return };
    let (Some(p), Some(slot)) = (input_preset(id), c.extras.slot(input)) else { return };
    if !can_edit(c) {
        return;
    }
    log!("[APP] Input {}: preset \"{}\"", input + 1, p.name);
    set_slot(c, input, ChannelSlot { preset: id, kind: p.kind, ..slot });
    let ch = input as u8;
    let gain = ((p.gain_db + 20.0) * 127.0 / 80.0).round() as u8;
    let low_cut = if p.low_cut == 0 { 0 } else { proto::low_cut_hz_to_cc(p.low_cut) };
    c.extras.forget_eq_off(Some(ch));
    let eq = &mut c.channels[input].four_band_eq;
    eq.freqs = EQ_DEFAULT_FREQS;
    eq.qs = EQ_DEFAULT_QS;
    for message in [
        InterfaceMessage::Gain(ch, gain),
        InterfaceMessage::LowCut(ch, low_cut),
        InterfaceMessage::Balance(ch, 64),
        InterfaceMessage::Compressor(ch, 0),
        InterfaceMessage::EqLow(ch, 64),
        InterfaceMessage::EqLowMid(ch, 64),
        InterfaceMessage::EqHiMid(ch, 64),
        InterfaceMessage::EqHi(ch, 64),
    ] {
        crate::change(c, message);
    }
    if c.channels[input].has_phantom() && deliver(c, proto::channel_phantom(ch, p.phantom)) {
        c.channels[input].phantom_pwr.is_on = p.phantom;
    }
    // A name given by the user stays.
    if c.channels[input].name.is_empty() {
        rename_channel(c, ch, p.label.to_string());
    }
}

fn rename_channel(c: &mut FLOW8Controller, ch: u8, name: String) {
    if can_edit(c) && deliver(c, proto::channel_label(ch, c.extras.icons[ch as usize], &name)) {
        c.channels[ch as usize].name = name;
    }
}

/// Sends one EQ band as it is shown.
fn send_peq(c: &mut FLOW8Controller, ch: u8, band: usize) {
    let eq = &c.channels[ch as usize].four_band_eq;
    let gain = eq.gains()[band];
    let packet = crate::ble_sync::peq(c, ch, band as u8, gain);
    deliver(c, packet);
}

fn send_geq(c: &mut FLOW8Controller, bus: u8, band: usize) {
    let gain = c.buses[bus as usize].nine_band_eq.gains()[band];
    if let Some(packet) = crate::ble_sync::geq(c, bus, band as u8, gain) {
        deliver(c, packet);
    }
}

fn save_snapshot(c: &mut FLOW8Controller) {
    let Some(slot) = c.extras.snapshot.filter(|_| can_edit(c)) else { return };
    let old = c.snapshot_names.get(slot as usize).cloned().flatten();
    // Only an empty slot is written with the first click.
    if old.is_some() && !c.extras.confirm(Confirm::SnapshotSave(slot)) {
        return;
    }
    let typed = c.extras.snapshot_edit.as_deref().map(clean_name).filter(|n| !n.is_empty());
    let name = typed.or(old).unwrap_or_else(|| format!("SNAPSHOT {:02}", slot + 1));
    if deliver(c, proto::snapshot_save(slot, &name)) {
        log!("[APP] Saving the mix as snapshot {}", slot + 1);
        snapshots_changed(c, slot, Some(name));
    }
}

fn snapshots_changed(c: &mut FLOW8Controller, slot: u8, name: Option<String>) {
    c.snapshot_names.resize(SNAPSHOT_COUNT, None);
    c.snapshot_names[slot as usize] = name;
    c.extras.snapshot_edit = None;
    deliver(c, proto::get_snapshot_list());
}

fn library_done(c: &mut FLOW8Controller, result: Result<(), String>, done: String) {
    c.extras.notice = Some(told(result, done));
    let by_name = c.extras.prefs.library_by_name;
    c.extras.library.refresh(by_name);
}

/// Both need the mixer's present state first; `mixer_state` continues.
fn store_in_library(c: &mut FLOW8Controller) {
    let name = clean_name(&c.extras.library_edit);
    if name.is_empty() {
        c.extras.notice = Some(t("Type a name for the snapshot first.").into());
    } else if c.demo_mode {
        c.extras.notice = Some(t("Nothing is stored in the demo.").into());
    } else if can_edit(c) && c.extras.pending.is_none() && send(c, proto::get_mixer_state()) {
        c.extras.pending = Some(Pending::Store(name));
        c.extras.notice = Some(t("Reading the mixer…").into());
    }
}

fn load_from_library(c: &mut FLOW8Controller) {
    let Some(path) = c.extras.library_pick.clone() else { return };
    if !can_edit(c) || c.extras.pending.is_some() || !c.extras.confirm(Confirm::LibraryLoad(path.clone())) {
        return;
    }
    if c.demo_mode {
        c.extras.notice = Some(t("Nothing is loaded in the demo.").into());
        return;
    }
    match Library::state(&path) {
        Ok(state) => {
            if send(c, proto::get_mixer_state()) {
                c.extras.pending = Some(Pending::Restore(Box::new(state)));
                c.extras.notice = Some(t("Loading…").into());
            }
        }
        Err(e) => library_done(c, Err(e), String::new()),
    }
}

/// Called with every full state from the mixer, after it was applied.
pub fn mixer_state(c: &mut FLOW8Controller, state: &MixerState) {
    let first = !std::mem::replace(&mut c.extras.known, true);
    c.extras.global = state.global;
    if first && c.extras.prefs.layer_link {
        send_layer_link(c);
        layer_selected(c);
    }
    match c.extras.pending.take() {
        None => {}
        Some(Pending::Store(name)) => {
            let result = c.extras.library.store(&name, state);
            library_done(c, result, tf("Stored \"{}\" on this computer.", &[&name]));
        }
        Some(Pending::Restore(wanted)) => {
            let mut commands = proto::restore_commands(state, &wanted, c.extras.global.scope);
            log!("[APP] Loading a stored snapshot: {} changes", commands.len());
            c.extras.forget_eq_off(None);
            c.extras.notice = Some(tf("Loading… {} changes", &[&commands.len()]));
            commands.push(proto::get_mixer_state());
            if deliver_all(c, commands) {
                c.extras.pending = Some(Pending::Check(wanted));
            } else {
                c.extras.notice = Some(t("Connection lost, the snapshot was not finished.").into());
            }
        }
        Some(Pending::Check(wanted)) => {
            let left = proto::restore_commands(state, &wanted, c.extras.global.scope);
            for command in &left {
                log_warn!("[APP] The mixer did not take over {:02X?}", command);
            }
            c.extras.notice = Some(match left.len() {
                0 => t("Snapshot loaded.").into(),
                n => tf("Snapshot loaded, but the mixer kept {} of its own values.", &[&n]),
            });
        }
    }
}

/// A setting reported by the mixer.
pub fn setting_reported(c: &mut FLOW8Controller, tag: u8, data: Vec<u8>) {
    match (tag, data.as_slice()) {
        (tag::DEVICE_NAME, name) => {
            c.extras.device_name = String::from_utf8_lossy(name).trim_end_matches('\0').trim().to_string();
        }
        (tag::CHANNEL_STATES, table) if table.len() >= proto::CHANNEL_SLOTS * 4 => c.extras.table = Some(data),
        (tag, [value]) => {
            c.extras.global.apply(tag, *value);
        }
        _ => {}
    }
}

/// TAP TEMPO: shows the tapped tempo at once. The mixer counts the taps itself
/// over MIDI; without MIDI the result is sent.
pub fn tap_tempo(c: &mut FLOW8Controller) {
    if let Some(bpm) = c.extras.tap(Instant::now()) {
        c.extras.global.fx_tempo = bpm;
        if c.midi_conn.is_none() {
            deliver(c, proto::fx_tempo(bpm));
        }
    }
}

/// Work that waits for time to pass.
pub fn tick(c: &mut FLOW8Controller) {
    if !c.demo_mode {
        let automatic = c.extras.prefs.look_for_updates;
        c.extras.updates.tick(automatic);
    }
    let now = Instant::now();
    let due: Vec<u8> = c.extras.refresh_at.iter().filter(|(_, at)| *at <= now).map(|(id, _)| *id).collect();
    if !due.is_empty() {
        c.extras.refresh_at.retain(|(_, at)| *at > now);
        for id in due {
            send(c, proto::get_channel_state(id));
        }
    }
    match c.extras.import.as_ref().map(|rx| rx.try_recv()) {
        None | Some(Err(mpsc::TryRecvError::Empty)) => {}
        Some(answer) => {
            c.extras.import = None;
            if let Ok(Some(path)) = answer {
                import(c, &path);
            }
        }
    }
}

fn import(c: &mut FLOW8Controller, path: &Path) {
    match c.extras.library.import(path) {
        Ok(name) => library_done(c, Ok(()), tf("Added \"{}\".", &[&name])),
        Err(e) => library_done(c, Err(e), String::new()),
    }
}

/// Page to return to from the detail view of a channel or bus.
pub fn back_page(c: &FLOW8Controller) -> Page {
    if c.extras.stage.is_some() {
        Page::Stage
    } else {
        Page::Mixer
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn demo() -> FLOW8Controller {
        let mut c = FLOW8Controller::new();
        c.demo_mode = true;
        c.extras = Extras::demo();
        c
    }

    #[test]
    fn used_snapshots_are_only_changed_by_a_second_click() {
        let mut c = demo();
        c.snapshot_names[2] = Some("KONCERT".into());
        update(&mut c, Extra::SnapshotPick(2));
        update(&mut c, Extra::SnapshotDelete);
        assert!(c.snapshot_names[2].is_some());
        update(&mut c, Extra::SnapshotName("NOWY".into()));
        update(&mut c, Extra::SnapshotSave);
        assert_eq!(c.snapshot_names[2].as_deref(), Some("KONCERT"), "delete does not confirm save");
        update(&mut c, Extra::SnapshotSave);
        assert_eq!(c.snapshot_names[2].as_deref(), Some("NOWY"));
        update(&mut c, Extra::SnapshotDelete);
        update(&mut c, Extra::SnapshotDelete);
        assert!(c.snapshot_names[2].is_none());
        // An empty slot has nothing to lose.
        update(&mut c, Extra::SnapshotSave);
        assert_eq!(c.snapshot_names[2].as_deref(), Some("SNAPSHOT 03"));
    }

    #[test]
    fn nothing_is_changed_without_the_mixer() {
        let mut c = FLOW8Controller::new();
        let before = c.extras.global;
        update(&mut c, Extra::Setting(tag::PHONES_ONLY, 1));
        update(&mut c, Extra::Scope(0));
        assert_eq!(c.extras.global, before);
        update(&mut c, Extra::NameEdit(0, "WOKAL".into()));
        update(&mut c, Extra::NameSave(0));
        assert_eq!(c.channels[0].name, "");
    }

    #[test]
    fn a_preset_sets_up_the_input_but_keeps_its_name() {
        let mut c = demo();
        c.channels[1].name = "ANNA".into();
        update(&mut c, Extra::PresetPicked(1, 5));
        update(&mut c, Extra::PresetApply(1));
        let ch = &c.channels[1];
        assert_eq!(ch.name, "ANNA");
        assert!(ch.phantom_pwr.is_on);
        assert_eq!(proto::low_cut_cc_to_hz(ch.channel_strip.low_cut).abs_diff(120) < 5, true);
        assert_eq!(c.extras.slot(1).unwrap(), ChannelSlot { left: true, right: true, preset: 5, kind: 1 });
        // Inputs without 48 V never get it.
        update(&mut c, Extra::PresetPicked(3, 5));
        update(&mut c, Extra::PresetApply(3));
        assert!(!c.channels[3].phantom_pwr.is_on);
        assert_eq!(c.channels[3].name, "C-MIC");
    }

    #[test]
    fn a_dragged_band_reaches_the_pair_and_stays_in_its_range() {
        let mut c = demo();
        update(&mut c, Extra::Pair(0, true));
        let point = |id, band, hz, q, gain| InterfaceMessage::Extra(Extra::EqPoint(id, band, hz, q, gain));
        crate::update(&mut c, point(0, 1, 700, 20, 90));
        for ch in 0..2 {
            let eq = &c.channels[ch].four_band_eq;
            assert_eq!((eq.freqs[1], eq.qs[1], eq.low_mid), (700, 20, 90));
        }
        assert_eq!(c.channels[2].four_band_eq.low_mid, 64);
        // Moved sideways a band that is off stays off, up or down it is on again.
        update(&mut c, Extra::EqBand(2, 1));
        crate::update(&mut c, point(2, 1, 30_000, 6, 64));
        assert_eq!(c.channels[2].four_band_eq.freqs[1], 20_000);
        assert!(c.extras.band_off(2, 1).is_some());
        crate::update(&mut c, point(2, 1, 900, 6, 70));
        assert!(c.extras.band_off(2, 1).is_none());

        // Outputs only once their frequencies are known.
        crate::update(&mut c, point(proto::OUT_MAIN, 4, 900, 12, 50));
        assert_eq!(c.buses[0].nine_band_eq.gains()[4], 64);
        c.extras.geq[0] = Some((proto::GEQ_FREQS, [proto::GEQ_Q; 9]));
        crate::update(&mut c, point(proto::OUT_MAIN, 4, 900, 12, 50));
        let (freqs, qs) = c.extras.geq[0].unwrap();
        assert_eq!((freqs[4], qs[4], c.buses[0].nine_band_eq.gains()[4]), (900, 12, 50));
    }

    #[test]
    fn the_first_band_of_an_output_can_be_a_low_cut() {
        let mut c = demo();
        let main = proto::OUT_MAIN;
        c.extras.geq[0] = Some((proto::GEQ_FREQS, [proto::GEQ_Q; 9]));
        let first = |c: &FLOW8Controller| {
            let (freqs, qs) = c.extras.geq[0].unwrap();
            (freqs[0], qs[0], c.buses[0].nine_band_eq.gains()[0])
        };
        let send = |c: &mut FLOW8Controller, m| crate::update(c, InterfaceMessage::Extra(m));
        send(&mut c, Extra::EqPoint(main, 0, 80, 12, 90));
        send(&mut c, Extra::LowCutMode(0, true));
        assert_eq!((first(&c), c.extras.low_cut(0)), ((LOW_CUT_START, 0, 64), Some(LOW_CUT_START)));
        // Only its frequency moves, up to 600 Hz.
        send(&mut c, Extra::EqPoint(main, 0, 9000, 30, 110));
        assert_eq!(first(&c), (600, 0, 64));
        send(&mut c, Extra::GeqQ(0, 0, 30));
        crate::update(&mut c, InterfaceMessage::BusNineBandEq(0, 7, 0, 100));
        assert_eq!(first(&c), (600, 0, 64));
        send(&mut c, Extra::EqPoint(main, 0, 100, 0, 64));
        // Off alone, and with the whole EQ, it does nothing and comes back.
        for message in [Extra::EqBand(main, 0), Extra::EqAll(main)] {
            send(&mut c, message.clone());
            assert_eq!((first(&c), c.extras.low_cut(0)), ((100, proto::GEQ_Q, 64), Some(100)));
            assert!(c.extras.band_off(main, 0).is_some());
            send(&mut c, message);
            assert_eq!((first(&c), c.extras.band_off(main, 0)), ((100, 0, 64), None));
        }
        // With the EQ off the mode stays; the point comes back as it was.
        send(&mut c, Extra::EqAll(main));
        send(&mut c, Extra::LowCutMode(0, false));
        assert!(c.extras.low_cut(0).is_some());
        send(&mut c, Extra::EqAll(main));
        send(&mut c, Extra::LowCutMode(0, false));
        assert_eq!((first(&c), c.extras.low_cut(0)), ((80, 12, 90), None));
        // Switched on in the mixer while it is off here.
        send(&mut c, Extra::LowCutMode(0, true));
        send(&mut c, Extra::EqBand(main, 0));
        c.extras.geq[0].as_mut().unwrap().1[0] = 0;
        c.extras.low_cut_reported(0);
        assert_eq!((c.extras.low_cut(0), c.extras.band_off(main, 0)), (Some(LOW_CUT_START), None));
        // RESET EQ makes it a point again.
        send(&mut c, Extra::GeqReset(0));
        send(&mut c, Extra::GeqReset(0));
        assert_eq!((first(&c), c.extras.low_cut(0)), ((63, proto::GEQ_Q, 64), None));
    }

    #[test]
    fn the_delay_is_only_reset_by_a_second_click() {
        let mut c = demo();
        update(&mut c, Extra::Delay(1, 960));
        update(&mut c, Extra::DelayReset(1));
        assert_eq!(c.buses[1].delay, 960);
        update(&mut c, Extra::DelayReset(1));
        assert_eq!(c.buses[1].delay, 0);
    }

    fn fader(source: u8, level: u8) -> InterfaceMessage {
        InterfaceMessage::Fader { source, output: proto::OUT_MAIN, level }
    }

    #[test]
    fn faders_of_the_tray_icon_are_picked_one_by_one() {
        let mut c = demo();
        let mut pick = |source, output| {
            update(&mut c, Extra::TrayPick((source, output)));
            c.extras.prefs.tray_faders.clone()
        };
        let (main, mon2, phones) = (proto::OUT_MAIN, proto::OUT_MON2, proto::OUT_PHONES);
        assert_eq!(pick(phones, phones), [(main, main), (phones, phones)]);
        // The same channel in two mixes.
        assert_eq!(pick(6, mon2), [(6, mon2), (main, main), (phones, phones)]);
        assert_eq!(pick(6, main), [(6, main), (6, mon2), (main, main), (phones, phones)]);
        // There is no such level in the mixer.
        assert_eq!(pick(6, phones).len(), 4);
        for (source, output) in [(main, main), (6, main), (6, mon2)] {
            pick(source, output);
        }
        assert_eq!(pick(phones, phones), [(phones, phones)], "one always stays");
    }

    #[test]
    fn a_channel_can_be_muted_in_one_monitor() {
        let mut c = demo();
        let mon = proto::OUT_MON1;
        crate::update(&mut c, InterfaceMessage::Fader { source: 6, output: mon, level: 140 });
        let main = c.level(6, proto::OUT_MAIN);
        for expected in [0, 140] {
            crate::update(&mut c, InterfaceMessage::Extra(Extra::SendMute(6, mon)));
            assert_eq!((c.level(6, mon), c.level(6, proto::OUT_MAIN), c.channels[6].is_muted), (expected, main, false));
        }
    }

    #[test]
    fn linked_monitors_share_their_level() {
        let mut c = demo();
        let (one, two) = (proto::OUT_MON1, proto::OUT_MON2);
        let master = |id, level| InterfaceMessage::Fader { source: id, output: id, level };
        c.extras.global.mon_stereo_link = false;
        crate::update(&mut c, master(one, 150));
        crate::update(&mut c, master(two, 100));
        assert_eq!((c.level(one, one), c.level(two, two)), (150, 100));
        c.extras.global.mon_stereo_link = true;
        crate::update(&mut c, master(two, 120));
        assert_eq!((c.level(one, one), c.level(two, two)), (120, 120));
        let main = c.level(proto::OUT_MAIN, proto::OUT_MAIN);
        crate::update(&mut c, master(one, 170));
        assert_eq!((c.level(two, two), c.level(proto::OUT_MAIN, proto::OUT_MAIN)), (170, main));
    }

    #[test]
    fn a_stereo_pair_moves_together() {
        let mut c = demo();
        let level = |c: &FLOW8Controller, ch| proto::level_byte_to_db(c.level(ch, proto::OUT_MAIN));
        for (ch, v) in [(0, 191), (1, 171), (2, 100)] {
            crate::update(&mut c, fader(ch, v));
        }
        update(&mut c, Extra::Pair(0, true));
        assert_eq!(c.level(1, proto::OUT_MAIN), 171, "pairing alone changes nothing");
        let distance = level(&c, 0) - level(&c, 1);
        for v in [180, 160, 140, 175, 200] {
            crate::update(&mut c, fader(0, v));
            assert!((level(&c, 0) - level(&c, 1) - distance).abs() < 0.7, "{v}");
        }
        // From silence both go up together, never louder than the one moved.
        crate::update(&mut c, fader(0, 0));
        assert_eq!(c.level(1, proto::OUT_MAIN), 0);
        crate::update(&mut c, fader(1, 120));
        assert_eq!((c.level(0, proto::OUT_MAIN), c.level(1, proto::OUT_MAIN)), (120, 120));
        assert_eq!(c.level(2, proto::OUT_MAIN), 100, "other inputs stay");

        // MUTE ends in the same state on both, also when it was different.
        c.channels[1].is_muted = true;
        crate::update(&mut c, InterfaceMessage::Mute(0, false));
        assert!(c.channels[0].is_muted && c.channels[1].is_muted);
        crate::update(&mut c, InterfaceMessage::Mute(1, true));
        assert!(!c.channels[0].is_muted && !c.channels[1].is_muted);
        crate::update(&mut c, InterfaceMessage::EqHi(1, 80));
        assert_eq!(c.channels[0].four_band_eq.hi, 80);
        // Pan belongs to each side.
        crate::update(&mut c, InterfaceMessage::Balance(0, 0));
        assert_eq!(c.channels[1].channel_strip.balance, 64);
    }

    #[test]
    fn eq_bands_come_back_as_they_were() {
        let mut c = demo();
        let gains = |c: &FLOW8Controller| c.channels[2].four_band_eq.gains();
        crate::update(&mut c, InterfaceMessage::EqLow(2, 90));
        crate::update(&mut c, InterfaceMessage::EqHiMid(2, 30));
        update(&mut c, Extra::EqBand(2, 0));
        assert_eq!((gains(&c), c.extras.band_off(2, 0)), ([64, 64, 30, 64], Some(90)));
        // All of them off and on; the one that was off before stays off.
        for expected in [[64; 4], [64, 64, 30, 64], [64; 4]] {
            update(&mut c, Extra::EqAll(2));
            assert_eq!(gains(&c), expected);
        }
        // Meanwhile nothing in this EQ moves, but in others it does.
        let freqs = c.channels[2].four_band_eq.freqs;
        for message in [
            InterfaceMessage::EqLowMid(2, 100),
            InterfaceMessage::Extra(Extra::EqPoint(2, 1, 700, 9, 100)),
            InterfaceMessage::Extra(Extra::EqBand(2, 0)),
            InterfaceMessage::Extra(Extra::PeqFreq(2, 1, 9)),
        ] {
            crate::update(&mut c, message);
        }
        assert_eq!((gains(&c), c.channels[2].four_band_eq.freqs), ([64; 4], freqs));
        crate::update(&mut c, InterfaceMessage::EqLowMid(3, 100));
        assert_eq!(c.channels[3].four_band_eq.gains()[1], 100);
        update(&mut c, Extra::EqAll(2));
        assert_eq!((gains(&c), c.extras.eq_bypassed(2)), ([64, 64, 30, 64], false));
        update(&mut c, Extra::EqBand(2, 0));
        assert_eq!(gains(&c), [90, 64, 30, 64]);
        // A change made in the mixer ends it, and the rest can come back.
        update(&mut c, Extra::EqAll(2));
        crate::update_interface(&mut c, InterfaceMessage::EqHi(2, 80));
        assert!(!c.extras.eq_bypassed(2));
        assert_eq!((gains(&c), c.extras.band_off(2, 0)), ([64, 64, 64, 80], Some(90)));
        update(&mut c, Extra::EqBand(2, 0));
        // A band that is moved while it is off is on again.
        update(&mut c, Extra::EqBand(2, 0));
        crate::update(&mut c, InterfaceMessage::EqLow(2, 70));
        assert_eq!((gains(&c)[0], c.extras.band_off(2, 0)), (70, None));
        // The same for an output.
        let main = proto::OUT_MAIN;
        crate::update(&mut c, InterfaceMessage::BusNineBandEq(0, 7, 8, 100));
        update(&mut c, Extra::EqAll(main));
        assert_eq!((c.buses[0].nine_band_eq.freq_16_khz, c.extras.band_off(main, 8)), (64, Some(100)));
        update(&mut c, Extra::EqAll(main));
        assert_eq!(c.buses[0].nine_band_eq.freq_16_khz, 100);
    }

    #[test]
    fn mute_takes_a_channel_out_of_one_effect_only() {
        let mut c = demo();
        let (fx1, fx2) = (proto::OUT_FX1, proto::OUT_FX2);
        for (output, level) in [(fx1, 150), (fx2, 90)] {
            crate::update(&mut c, InterfaceMessage::Fader { source: 2, output, level });
        }
        let main = c.level(2, proto::OUT_MAIN);
        let state = |c: &FLOW8Controller| (c.level(2, fx1), c.level(2, fx2), c.extras.send_off(2, fx1));
        update(&mut c, Extra::SendMute(2, fx1));
        assert_eq!(state(&c), (0, 90, Some(150)));
        assert_eq!((c.level(2, proto::OUT_MAIN), c.channels[2].is_muted), (main, false));
        update(&mut c, Extra::SendMute(2, fx1));
        assert_eq!(state(&c), (150, 90, None));
        // Moving the fader ends the MUTE, and there is nothing to mute at zero.
        update(&mut c, Extra::SendMute(2, fx1));
        crate::update(&mut c, InterfaceMessage::Fader { source: 2, output: fx1, level: 40 });
        assert_eq!(state(&c), (40, 90, None));
        crate::update(&mut c, InterfaceMessage::Fader { source: 2, output: fx1, level: 0 });
        update(&mut c, Extra::SendMute(2, fx1));
        assert_eq!(state(&c), (0, 90, None));
        // Both inputs of a pair.
        update(&mut c, Extra::Pair(1, true));
        crate::update(&mut c, InterfaceMessage::Fader { source: 3, output: fx2, level: 120 });
        let before = (c.level(2, fx2), c.level(3, fx2));
        for expected in [(0, 0), before] {
            crate::update(&mut c, InterfaceMessage::Extra(Extra::SendMute(2, fx2)));
            assert_eq!((c.level(2, fx2), c.level(3, fx2)), expected);
        }
    }

    #[test]
    fn phones_mute_and_solo_put_everything_back() {
        let mut c = demo();
        update(&mut c, Extra::PhonesMute);
        assert_eq!(c.extras.phones, Some(0));
        update(&mut c, Extra::PhonesMute);
        assert_eq!((c.extras.phones, c.extras.phones_before), (Some(114), None));
        // Moving the fader ends the MUTE.
        update(&mut c, Extra::PhonesMute);
        update(&mut c, Extra::Phones(50));
        assert_eq!(c.extras.phones_before, None);

        update(&mut c, Extra::OutputMute(2));
        update(&mut c, Extra::PhonesSolo);
        assert!(phones_solo(&c));
        update(&mut c, Extra::PhonesSolo);
        assert_eq!([0, 1, 2].map(|i: usize| c.buses[i].is_muted), [false, false, true]);
        assert!(!phones_solo(&c));
    }

    #[test]
    fn delay_stays_within_its_range_and_needs_the_mixer() {
        let mut c = demo();
        update(&mut c, Extra::Delay(1, 480));
        update(&mut c, Extra::Delay(0, u32::MAX));
        assert_eq!((c.buses[0].delay, c.buses[1].delay), (MAX_DELAY, 480));
        assert_eq!(proto::channel_delay(10, 480)[..7], [0x4A, 1, 10, 0, 0, 1, 0xE0]);
        let mut offline = FLOW8Controller::new();
        for message in [Extra::Delay(0, 480), Extra::Phase(0), Extra::OutputMute(0), Extra::OutputSolo(0), Extra::PhonesSolo] {
            update(&mut offline, message);
        }
        assert!(offline.buses.iter().all(|b| b.delay == 0 && !b.is_muted && !b.is_soloed) && !offline.channels[0].phase);
    }

    #[test]
    fn own_settings_load_onto_another_channel() {
        let mut c = demo();
        for m in [InterfaceMessage::Gain(0, 90), InterfaceMessage::Compressor(0, 40), InterfaceMessage::EqHi(0, 80)] {
            crate::update(&mut c, m);
        }
        c.channels[0].four_band_eq.freqs[1] = 700;
        update(&mut c, Extra::EqBand(0, 3));
        update(&mut c, Extra::PresetName("mój wokal".into()));
        update(&mut c, Extra::PresetStore(0));
        update(&mut c, Extra::PresetLoad(3));
        assert_ne!(c.channels[3].channel_strip.gain, 90, "takes a second click");
        let fader = c.level(3, proto::OUT_MAIN);
        update(&mut c, Extra::PresetLoad(3));
        let ch = &c.channels[3];
        assert_eq!((ch.channel_strip.gain, ch.channel_strip.compressor, ch.four_band_eq.hi, ch.four_band_eq.freqs[1]), (90, 40, 80, 700));
        assert_eq!(c.level(3, proto::OUT_MAIN), fader);
        // The same name is only replaced by a second click.
        c.channels[0].channel_strip.gain = 10;
        update(&mut c, Extra::PresetStore(0));
        assert_eq!(c.extras.presets.list[0].gain, 90);
        update(&mut c, Extra::PresetStore(0));
        assert_eq!(c.extras.presets.list[0].gain, 10);
    }

    #[test]
    fn stage_layout_is_kept_when_done() {
        let mut c = demo();
        update(&mut c, Extra::StageMove(0, [0.5, 0.5]));
        assert_eq!(c.extras.prefs.stage_layout, STAGE_GRID);
        update(&mut c, Extra::StageEdit);
        update(&mut c, Extra::StageMove(0, [0.5, 0.5]));
        update(&mut c, Extra::StageDone);
        assert_eq!(c.extras.prefs.stage_layout[0], [0.5, 0.5]);
        update(&mut c, Extra::StageEdit);
        update(&mut c, Extra::StageGrid);
        assert_eq!(c.extras.stage, Some(STAGE_GRID));
    }

    #[test]
    fn taps_give_the_tempo() {
        let mut e = Extras::default();
        let start = Instant::now();
        assert_eq!(e.tap(start), None);
        assert_eq!(e.tap(start + Duration::from_millis(500)), Some(120));
        assert_eq!(e.tap(start + Duration::from_millis(1000)), Some(120));
        // After a pause it starts anew.
        let later = start + Duration::from_secs(10);
        assert_eq!(e.tap(later), None);
        assert_eq!(e.tap(later + Duration::from_millis(1000)), Some(60));
    }

    #[test]
    fn a_stored_snapshot_is_loaded_after_reading_the_mixer() {
        let mut c = demo();
        let state = proto::tests::captured_state();
        c.extras.pending = Some(Pending::Restore(Box::new(state.clone())));
        mixer_state(&mut c, &state);
        assert!(matches!(c.extras.pending, Some(Pending::Check(_))));
        mixer_state(&mut c, &state);
        assert!(c.extras.pending.is_none());
        assert_eq!(c.extras.notice.as_deref(), Some("Snapshot loaded."));
    }
}
