use std::ops::RangeInclusive;
use std::sync::{mpsc, Arc, Mutex};
use std::time::Instant;

use midir::MidiOutputConnection;

use super::channels::{
    AudioConnection, Bus, BusType, Channel, ChannelType, FxSlot, PhantomPower, PhantomPowerType,
};
use super::page::{MixTarget, Page};
use crate::view::controls::{Dynamics, MeterReading};
use crate::service::ble::{BleConnection, BleEvent, BleStatus};

pub const SNAPSHOT_COUNT: usize = 15;

/// How long the lamp stays on after the signal was too loud.
const CLIP_HOLD: std::time::Duration = std::time::Duration::from_millis(1500);

/// Meter readings shown next to the faders.
#[derive(Debug, Clone, Default)]
pub struct Meters {
    /// One entry per input channel strip (7).
    pub channels: [Option<MeterReading>; 7],
    /// The output that is shown; the second one only for MAIN (left / right).
    pub output: [Option<MeterReading>; 2],
    /// How hard the compressor of each input, and last the limiter of the
    /// output, works: 0 … 3.
    pub reduction: [u8; 8],
    /// When each of them was last too loud.
    pub clipped: [Option<std::time::Instant>; 8],
    /// MON1, MON2, FX1 and FX2 next to MAIN, and when they were too loud.
    pub beside_main: [Option<MeterReading>; 4],
    pub beside_clipped: [Option<std::time::Instant>; 4],
}

impl Meters {
    /// The lamp of an output next to MAIN; the mixer does not tell what its
    /// limiter does.
    pub fn beside_dynamics(&self, i: usize) -> Dynamics {
        Dynamics { reduction: 0, clip: self.beside_clipped[i].is_some_and(|t| t.elapsed() < CLIP_HOLD) }
    }

    pub fn dynamics(&self, i: usize) -> Dynamics {
        let clip = self.clipped[i].is_some_and(|t| t.elapsed() < CLIP_HOLD);
        Dynamics { reduction: self.reduction[i], clip }
    }
}

pub struct FLOW8Controller {
    pub current_page: Page,
    pub midi_conn: Option<MidiOutputConnection>,
    pub channels: Vec<Channel>,
    pub buses: Vec<Bus>,
    pub fx_slots: Vec<FxSlot>,
    pub ble_status: BleStatus,
    pub ble_status_receiver: Option<mpsc::Receiver<BleStatus>>,
    pub ble_available: bool,
    pub started: std::time::Instant,
    pub ble_connection: Arc<Mutex<Option<BleConnection>>>,
    pub tick_counter: u32,
    pub snapshot_names: Vec<Option<String>>,
    pub ble_event_receiver: Option<mpsc::Receiver<BleEvent>>,
    /// Becomes true once the BLE link is ready or the user chose USB only;
    /// until then the connection screen is shown.
    pub ble_gate_passed: bool,
    /// When each BLE parameter (cmd, id, dst) was last sent by us, to ignore
    /// the mixer's echo while a control is being dragged.
    pub ble_recent: std::collections::HashMap<(u8, u8, u8), Instant>,
    pub fx_muted: bool,
    pub snapshot_resync_at: Option<Instant>,
    /// Bus the channel faders currently control (coloured tabs in the top bar).
    pub mix_target: MixTarget,
    /// Live meter readings. `None` until a meter source (BLE stream) is available.
    pub meters: Meters,
    /// Exact level bytes reported by the mixer, by (source, output) BLE ID; a
    /// bus's own fader is (id, id). See [`FLOW8Controller::exact_level`].
    pub level_bytes: std::collections::HashMap<(u8, u8), u8>,
    /// Last raw meter values from the mixer; `meters` glides towards them.
    pub meter_input: Option<crate::service::ble_protocol::MeterUpdate>,
    /// The output (BLE ID) whose meter the mixer reports.
    pub meter_output: u8,
    /// The mixer was asked for the outputs next to MAIN as well.
    pub meter_all: bool,
    pub meter_last_frame: Option<std::time::Instant>,
    /// When RESET was clicked once and waits for the confirming click.
    pub reset_armed_at: Option<std::time::Instant>,
    pub extras: crate::extras::Extras,
    /// The icon next to the clock, while the preference is on.
    pub tray: Option<crate::tray::Tray>,
    /// Windows did not accept the icon; not tried again.
    pub tray_failed: bool,
    /// The window is closed and only the tray icon is left.
    pub in_tray: bool,
    pub main_window: Option<iced::window::Id>,
    /// The fader above the tray icon and when it opened.
    pub tray_fader: Option<(iced::window::Id, std::time::Instant)>,
    pub tray_fader_closed: Option<std::time::Instant>,
    /// The window has a new size that is not saved yet, since then.
    pub window_resized: Option<std::time::Instant>,
    pub window_icons_set: bool,
    /// Started with FLOW8_DEMO=1: no device required, simulated meters.
    pub demo_mode: bool,
}

const CHANNEL_RANGE: RangeInclusive<u8> = 0..=6;
const BUS_RANGE: RangeInclusive<u8> = 7..=11;

impl FLOW8Controller {
    /// Whether the faders of the other outputs stand next to MAIN now.
    pub fn outputs_open(&self) -> bool {
        self.extras.prefs.all_outputs
            && self.mix_target == crate::model::page::MixTarget::Main
            && self.current_page == Page::Mixer
    }

    /// The mixer's exact byte behind the level `cc`, unless the level has
    /// changed since it was reported.
    pub fn exact_level(&self, source: u8, output: u8, cc: u8) -> Option<u8> {
        self.level_bytes
            .get(&(source, output))
            .copied()
            .filter(|b| crate::service::ble_protocol::level_byte_to_cc(*b) == cc)
    }

    /// Position of a fader on the mixer's level scale, see `Fader`.
    pub fn level(&self, source: u8, output: u8) -> u8 {
        use crate::service::ble_protocol as proto;
        let cc = if source == output {
            crate::ble_sync::bus_for_output(output).map(|(idx, _)| self.buses[idx as usize].bus_strip.level)
        } else {
            self.channels.get(source as usize).and_then(|c| match output {
                proto::OUT_MAIN => Some(c.channel_strip.level),
                proto::OUT_MON1 => Some(c.sends.mon1),
                proto::OUT_MON2 => Some(c.sends.mon2),
                proto::OUT_FX1 => Some(c.sends.fx1),
                proto::OUT_FX2 => Some(c.sends.fx2),
                _ => None,
            })
        }
        .unwrap_or(0);
        self.exact_level(source, output, cc).unwrap_or_else(|| proto::level_cc_to_byte(cc))
    }

    pub fn mark_all_synced(&mut self) {
        for ch in &mut self.channels {
            ch.mark_all_synced();
        }
        for bus in &mut self.buses {
            bus.mark_all_synced();
        }
        for fx in &mut self.fx_slots {
            fx.mark_all_synced();
        }
    }

    pub fn mark_all_unsynced(&mut self) {
        for ch in &mut self.channels {
            ch.mark_all_unsynced();
        }
        for bus in &mut self.buses {
            bus.mark_all_unsynced();
        }
        for fx in &mut self.fx_slots {
            fx.mark_all_unsynced();
        }
    }

    #[cfg(test)]
    pub fn is_globally_synced(&self) -> bool {
        self.channels.iter().all(|c| c.is_all_synced())
            && self.buses.iter().all(|b| b.is_all_synced())
            && self.fx_slots.iter().all(|f| f.is_all_synced())
    }

    pub fn new() -> FLOW8Controller {
        FLOW8Controller {
            current_page: Page::Mixer,
            midi_conn: None,
            channels: CHANNEL_RANGE
                .map(|c_id| Channel {
                    id: c_id,
                    phantom_pwr: PhantomPower {
                        is_on: false,
                        phantom_power_type: match c_id {
                            0..=1 => PhantomPowerType::Set48v,
                            _ => PhantomPowerType::None,
                        },
                    },
                    channel_type: match c_id {
                        0..=3 => ChannelType::Mono,
                        _ => ChannelType::Stereo,
                    },
                    audio_connection: match c_id {
                        0..=1 => AudioConnection::Xlr,
                        2..=3 => AudioConnection::ComboXlr,
                        4..=5 => AudioConnection::Line,
                        _ => AudioConnection::UsbBt,
                    },
                    ..Default::default()
                })
                .collect(),
            buses: BUS_RANGE
                .map(|b_id| Bus {
                    id: b_id,
                    index: b_id - *BUS_RANGE.start(),
                    bus_type: match b_id {
                        7 => BusType::Main,
                        8..=9 => BusType::Monitor,
                        _ => BusType::Fx,
                    },
                    ..Default::default()
                })
                .collect(),
            fx_slots: vec![FxSlot::new(0), FxSlot::new(1)],
            ble_status: BleStatus::Unavailable,
            ble_status_receiver: None,
            ble_available: false,
            started: std::time::Instant::now(),
            ble_connection: Arc::new(Mutex::new(None)),
            tick_counter: 0,
            reset_armed_at: None,
            snapshot_names: vec![None; SNAPSHOT_COUNT],
            ble_event_receiver: None,
            ble_gate_passed: false,
            ble_recent: std::collections::HashMap::new(),
            fx_muted: false,
            snapshot_resync_at: None,
            mix_target: MixTarget::Main,
            meters: Meters::default(),
            level_bytes: Default::default(),
            meter_input: None,
            meter_output: crate::service::ble_protocol::OUT_MAIN,
            meter_all: false,
            meter_last_frame: None,
            extras: Default::default(),
            tray: None,
            tray_failed: false,
            in_tray: false,
            main_window: None,
            tray_fader: None,
            tray_fader_closed: None,
            window_resized: None,
            window_icons_set: false,
            demo_mode: false,
        }
    }
}
