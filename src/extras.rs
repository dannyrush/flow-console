//! Everything the FLOW Mix app offers besides the mix itself: snapshots,
//! routing, input set-up, names, parametric EQ, the STAGE layout and
//! preferences. Holds the state, the messages and what they do.

use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use crate::ble_sync::{output_for_bus, send};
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
/// A pause this long starts a new tempo.
const TAP_PAUSE: Duration = Duration::from_secs(2);
const TAPS: usize = 5;

/// The switches on the preferences page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pref {
    Decibel,
    FinerSliders,
    ShowMute,
    Parametric,
    CircularKnobs,
    AlwaysOn,
    LayerLink,
    CloseToTray,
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
}

#[derive(Debug, Clone)]
pub enum Extra {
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
    PeqFreq(u8, usize, u8),
    PeqQ(u8, usize, u8),
    /// Frequency and width of a band of MAIN, MON1 or MON2.
    GeqFreq(u8, usize, u8),
    GeqQ(u8, usize, u8),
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
    /// Delay of the MAIN output in samples at 48 kHz.
    pub main_delay: u32,
    /// Headphone level byte, once the mixer has reported it.
    pub phones: Option<u8>,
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
    fx_refresh_at: [Option<Instant>; 2],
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
            main_delay: 0,
            phones: None,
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
            fx_refresh_at: [None; 2],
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

const EQ_DEFAULT_FREQS: [u16; 4] = [100, 500, 2000, 12000];
/// Shelves at both ends, 0.8 in the middle.
const EQ_DEFAULT_QS: [u8; 4] = [0, 6, 6, 0];

impl Extras {
    /// Loads what is kept on this computer.
    pub fn load() -> Self {
        let dir = data_dir();
        let prefs = Prefs::load(&dir);
        let library = Library::open(dir.join("snapshots"), prefs.library_by_name);
        let extras = Extras { prefs, library, autostart: crate::autostart::is_on(), ..Default::default() };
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

    pub fn delay_ms(&self) -> f32 {
        self.main_delay as f32 / 48.0
    }

    /// Asks for the effect's state once its parameters have settled.
    pub fn fx_changed(&mut self, slot: u8) {
        if let Some(t) = self.fx_refresh_at.get_mut(slot as usize) {
            *t = Some(Instant::now() + FX_REFRESH_DELAY);
        }
    }

    /// Forgets what belonged to the lost connection.
    pub fn disconnected(&mut self) {
        self.known = false;
        self.phones = None;
        self.table = None;
        self.geq = [None; 3];
        self.fx_refresh_at = [None; 2];
        if self.pending.take().is_some() {
            self.notice = Some("Connection lost, the snapshot was not finished.".into());
        }
    }

    fn apply_prefs(&self) {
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
        Extra::NameSave(ch) => {
            if let Some((_, text)) = c.extras.name_edit.take_if(|(edited, _)| *edited == ch) {
                rename_channel(c, ch, clean_name(&text));
            }
        }
        Extra::PeqFreq(ch, band, position) => {
            let hz = &mut c.channels[ch as usize].four_band_eq.freqs[band];
            *hz = proto::freq_turned(proto::PEQ_RANGES[band], *hz, position);
            send_peq(c, ch, band);
        }
        Extra::PeqQ(ch, band, q) => {
            c.channels[ch as usize].four_band_eq.qs[band] = q;
            send_peq(c, ch, band);
        }
        Extra::GeqFreq(bus, band, position) => {
            if let Some((freqs, _)) = &mut c.extras.geq[bus as usize] {
                freqs[band] = proto::freq_turned(proto::GEQ_RANGES[band], freqs[band], position);
                send_geq(c, bus, band);
            }
        }
        Extra::GeqQ(bus, band, q) => {
            if let Some((_, qs)) = &mut c.extras.geq[bus as usize] {
                qs[band] = q;
                send_geq(c, bus, band);
            }
        }
        Extra::PeqReset(ch) => {
            if can_edit(c) && c.extras.confirm(Confirm::PeqReset(ch)) {
                let flat = FourBandEQ::default();
                let eq = &mut c.channels[ch as usize].four_band_eq;
                (eq.freqs, eq.qs) = (flat.freqs, flat.qs);
                (eq.low, eq.low_mid, eq.hi_mid, eq.hi) = (flat.low, flat.low_mid, flat.hi_mid, flat.hi);
                (0..4).for_each(|band| send_peq(c, ch, band));
            }
        }
        Extra::GeqReset(bus) => {
            let known = c.extras.geq[bus as usize].is_some();
            if known && can_edit(c) && c.extras.confirm(Confirm::GeqReset(bus)) {
                c.extras.geq[bus as usize] = Some((proto::GEQ_FREQS, [proto::GEQ_Q; 9]));
                c.buses[bus as usize].nine_band_eq = NineBandEQ { bands_synced: [true; 9], ..Default::default() };
                (0..9).for_each(|band| send_geq(c, bus, band));
            }
        }
        Extra::Phones(cc) => {
            let packet = crate::ble_sync::phones(c, cc);
            if can_edit(c) && deliver(c, packet) {
                c.extras.phones = Some(proto::level_cc_to_byte(cc));
            }
        }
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
                library_done(c, result, format!("Renamed to \"{name}\"."));
            }
        }
        Extra::LibraryDelete => {
            let Some(path) = c.extras.library_pick.clone() else { return };
            if c.extras.confirm(Confirm::LibraryDelete(path.clone())) {
                let result = Library::delete(&path);
                c.extras.library_pick = None;
                library_done(c, result, "Deleted from this computer.".into());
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
        Pref::Parametric => &mut p.full_parametric,
        Pref::CircularKnobs => &mut p.circular_knobs,
        Pref::AlwaysOn => &mut p.always_on,
        Pref::LayerLink => &mut p.layer_link,
        Pref::CloseToTray => &mut p.close_to_tray,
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
        crate::update(c, message);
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
    let gain = [eq.low, eq.low_mid, eq.hi_mid, eq.hi][band];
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
    c.extras.notice = Some(match result {
        Ok(()) => done,
        Err(e) => {
            log_warn!("[APP] Snapshot library: {}", e);
            format!("That did not work: {e}")
        }
    });
    let by_name = c.extras.prefs.library_by_name;
    c.extras.library.refresh(by_name);
}

/// Both need the mixer's present state first; `mixer_state` continues.
fn store_in_library(c: &mut FLOW8Controller) {
    let name = clean_name(&c.extras.library_edit);
    if name.is_empty() {
        c.extras.notice = Some("Type a name for the snapshot first.".into());
    } else if c.demo_mode {
        c.extras.notice = Some("Nothing is stored in the demo.".into());
    } else if can_edit(c) && c.extras.pending.is_none() && send(c, proto::get_mixer_state()) {
        c.extras.pending = Some(Pending::Store(name));
        c.extras.notice = Some("Reading the mixer…".into());
    }
}

fn load_from_library(c: &mut FLOW8Controller) {
    let Some(path) = c.extras.library_pick.clone() else { return };
    if !can_edit(c) || c.extras.pending.is_some() || !c.extras.confirm(Confirm::LibraryLoad(path.clone())) {
        return;
    }
    if c.demo_mode {
        c.extras.notice = Some("Nothing is loaded in the demo.".into());
        return;
    }
    match Library::state(&path) {
        Ok(state) => {
            if send(c, proto::get_mixer_state()) {
                c.extras.pending = Some(Pending::Restore(Box::new(state)));
                c.extras.notice = Some("Loading…".into());
            }
        }
        Err(e) => library_done(c, Err(e), String::new()),
    }
}

/// Called with every full state from the mixer, after it was applied.
pub fn mixer_state(c: &mut FLOW8Controller, state: &MixerState) {
    let first = !std::mem::replace(&mut c.extras.known, true);
    c.extras.global = state.global;
    if let Some(main) = state.outputs.iter().find(|o| o.id == proto::OUT_MAIN) {
        c.extras.main_delay = main.delay;
    }
    if first && c.extras.prefs.layer_link {
        send_layer_link(c);
        layer_selected(c);
    }
    match c.extras.pending.take() {
        None => {}
        Some(Pending::Store(name)) => {
            let result = c.extras.library.store(&name, state);
            library_done(c, result, format!("Stored \"{name}\" on this computer."));
        }
        Some(Pending::Restore(wanted)) => {
            let mut commands = proto::restore_commands(state, &wanted, c.extras.global.scope);
            log!("[APP] Loading a stored snapshot: {} changes", commands.len());
            c.extras.notice = Some(format!("Loading… {} changes", commands.len()));
            commands.push(proto::get_mixer_state());
            if deliver_all(c, commands) {
                c.extras.pending = Some(Pending::Check(wanted));
            } else {
                c.extras.notice = Some("Connection lost, the snapshot was not finished.".into());
            }
        }
        Some(Pending::Check(wanted)) => {
            let left = proto::restore_commands(state, &wanted, c.extras.global.scope);
            for command in &left {
                log_warn!("[APP] The mixer did not take over {:02X?}", command);
            }
            c.extras.notice = Some(match left.len() {
                0 => "Snapshot loaded.".into(),
                n => format!("Snapshot loaded, but the mixer kept {n} of its own values."),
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
    for slot in 0..2 {
        if c.extras.fx_refresh_at[slot].is_some_and(|t| t <= Instant::now()) {
            c.extras.fx_refresh_at[slot] = None;
            send(c, proto::get_channel_state(c.extras.fx[slot].id));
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
        Ok(name) => library_done(c, Ok(()), format!("Added \"{name}\".")),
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
