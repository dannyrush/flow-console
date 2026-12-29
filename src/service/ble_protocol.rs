//! FLOW 8 Bluetooth LE protocol: framing, value scales, message codecs.
//!
//! Layout derived from the FLOW Mix app's message schema (see
//! docs/flow8-midi-implementation.md, "BLE protocol: reference from the FLOW
//! Mix app"). Payload fields are packed in schema order: u16 big-endian,
//! consecutive bools bit-packed LSB first, scaled floats as one byte.

// --- Command types --------------------------------------------------------

pub const CMD_CHANNEL_PAN: u8 = 0x00;
pub const CMD_CHANNEL_SOLO: u8 = 0x01;
pub const CMD_CHANNEL_GAIN: u8 = 0x02;
pub const CMD_CHANNEL_GEQ: u8 = 0x03;
pub const CMD_CHANNEL_HPF: u8 = 0x04;
pub const CMD_CHANNEL_LABEL: u8 = 0x05;
pub const CMD_CHANNEL_MASTER: u8 = 0x06;
pub const CMD_GET_SNAPSHOT_LIST: u8 = 0x07;
pub const CMD_CHANNEL_MUTE: u8 = 0x08;
pub const CMD_CHANNEL_PEQ: u8 = 0x09;
pub const CMD_CHANNEL_PHASE: u8 = 0x10;
pub const CMD_FX_SETUP: u8 = 0x11;
pub const CMD_SNAPSHOT_DELETE: u8 = 0x12;
pub const CMD_CHANNEL_COMPRESSOR: u8 = 0x13;
pub const CMD_CHANNEL_LIMITER: u8 = 0x14;
pub const CMD_CHANNEL_PHANTOM: u8 = 0x15;
pub const CMD_GET_CHANNEL_STATE: u8 = 0x16;
pub const CMD_INPUT_CHANNEL_STATE: u8 = 0x17;
pub const CMD_OUTPUT_CHANNEL_STATE: u8 = 0x18;
pub const CMD_SNAPSHOT_SAVE: u8 = 0x19;
pub const CMD_SNAPSHOT_LOAD: u8 = 0x20;
pub const CMD_METER_REQUEST: u8 = 0x21;
pub const CMD_METER_UPDATE: u8 = 0x22;
pub const CMD_SETTING: u8 = 0x25;
pub const CMD_GET_SETTING: u8 = 0x26;
pub const CMD_SNAPSHOT_LIST: u8 = 0x27;
pub const CMD_FX_CHANNEL_STATE: u8 = 0x30;
pub const CMD_FX_LOAD_PRESET: u8 = 0x31;
pub const CMD_SNAPSHOT_RENAME: u8 = 0x32;
pub const CMD_GET_MIXER_STATE: u8 = 0x37;
pub const CMD_MIXER_STATE: u8 = 0x38;
pub const CMD_FX_TEMPO: u8 = 0x40;
pub const CMD_OUTPUT_SELECT: u8 = 0x41;
pub const CMD_CHANNEL_DELAY: u8 = 0x4A;

/// Tags of the global settings (commands 0x25 / 0x26).
pub mod tag {
    pub const PHONES_ONLY: u8 = 0x02;
    pub const FOOT_SNAPSHOT: u8 = 0x03;
    pub const DEVICE_NAME: u8 = 0x05;
    pub const USB_STREAMING: u8 = 0x07;
    pub const MON_ROUTING: u8 = 0x08;
    pub const CH56_USB12: u8 = 0x09;
    pub const CH78_USB34: u8 = 0x0A;
    pub const MON_STEREO_LINK: u8 = 0x0B;
    pub const PHONES_USE_MON: u8 = 0x0C;
    pub const PHONES_POST: u8 = 0x0D;
    pub const MAIN_PAD: u8 = 0x0E;
    pub const MON_PAD: u8 = 0x0F;
    pub const SNAPSHOT_SCOPE: u8 = 0x10;
    pub const MON_POST: u8 = 0x11;
    pub const CHANNEL_STATES: u8 = 0x80;
    pub const LAYER_LINK: u8 = 0xB0;
}

/// Longest name the mixer stores (channels, snapshots, the mixer itself).
pub const NAME_MAX: usize = 20;

// --- Channel IDs ------------------------------------------------------------

/// Inputs 1–4 = 0–3, 5/6 = 4, 7/8 = 5, USB/BT = 6.
pub const INPUT_COUNT: usize = 7;
/// Headphone output. The mobile app has no control for it, but the mixer
/// reports its PHONES knob as (id 9, dst 9) and accepts the same command.
pub const OUT_PHONES: u8 = 9;
pub const OUT_MON1: u8 = 10;
pub const OUT_MON2: u8 = 11;
pub const OUT_FX1: u8 = 12;
pub const OUT_FX2: u8 = 13;
pub const OUT_MAIN: u8 = 15;

/// Input meters: 1–4 mono, 5/6, 7/8 and USB/BT stereo → values 0–9. The output
/// that is shown follows as the eighth channel.
const METER_REQUEST_INPUTS: [u8; 7] = [0x40, 0x41, 0x42, 0x43, 0xC4, 0xC5, 0xC6];

// --- Framing ------------------------------------------------------------------

fn checksum(bytes: &[u8]) -> u8 {
    bytes.iter().fold(0u8, |a, b| a.wrapping_add(*b))
}

/// Builds a single-fragment frame: `[type][0x01][payload][checksum]`.
pub fn frame(cmd: u8, payload: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(payload.len() + 3);
    out.push(cmd);
    out.push(0x01);
    out.extend_from_slice(payload);
    out.push(checksum(&out));
    out
}

/// A message being reassembled: (type, seq, count, fragment payloads).
type Pending = (u8, u8, u8, Vec<Option<Vec<u8>>>);

/// Joins incoming fragments into whole messages.
#[derive(Default)]
pub struct Reassembler {
    pending: Option<Pending>,
}

impl Reassembler {
    /// Feeds one notification. Returns `(type, payload)` once a message is
    /// complete. Frames with a bad checksum are dropped.
    pub fn push(&mut self, data: &[u8]) -> Option<(u8, Vec<u8>)> {
        if data.len() < 3 {
            return None;
        }
        let (body, chk) = data.split_at(data.len() - 1);
        if checksum(body) != chk[0] {
            return None;
        }
        let cmd = body[0];
        let count = body[1];
        if count <= 1 {
            return Some((cmd, body[2..].to_vec()));
        }
        if body.len() < 4 {
            return None;
        }
        let (seq, index) = (body[2], body[3] as usize);
        let restart = match &self.pending {
            Some((t, s, c, _)) => *t != cmd || *s != seq || *c != count,
            None => true,
        };
        if restart {
            self.pending = Some((cmd, seq, count, vec![None; count as usize]));
        }
        let (_, _, _, parts) = self.pending.as_mut()?;
        if index >= parts.len() {
            return None;
        }
        parts[index] = Some(body[4..].to_vec());
        if parts.iter().all(Option::is_some) {
            let (cmd, _, _, parts) = self.pending.take()?;
            return Some((cmd, parts.into_iter().flatten().flatten().collect()));
        }
        None
    }
}

// --- Value scales -----------------------------------------------------------

/// Level scale (faders, sends, meters): byte → dB. 0 = off, 191 = 0 dB,
/// 255 = +10 dB.
#[rustfmt::skip]
const LEVEL_DB: [f32; 256] = [
    -144.000, -88.118, -86.235, -84.353, -82.471, -80.588, -78.706, -76.824,
    -74.941, -73.059, -71.176, -69.294, -67.412, -65.529, -63.647, -61.765,
    -59.961, -59.333, -58.706, -58.078, -57.451, -56.824, -56.196, -55.569,
    -54.941, -54.314, -53.686, -53.059, -52.431, -51.804, -51.176, -50.549,
    -49.922, -49.294, -48.667, -48.039, -47.412, -46.784, -46.157, -45.529,
    -44.902, -44.275, -43.647, -43.020, -42.392, -41.765, -41.137, -40.510,
    -39.882, -39.255, -38.627, -38.000, -37.373, -36.745, -36.118, -35.490,
    -34.863, -34.235, -33.608, -32.980, -32.353, -31.725, -31.098, -30.471,
    -29.922, -29.608, -29.294, -28.980, -28.667, -28.353, -28.039, -27.725,
    -27.412, -27.098, -26.784, -26.471, -26.157, -25.843, -25.529, -25.216,
    -24.902, -24.588, -24.275, -23.961, -23.647, -23.333, -23.020, -22.706,
    -22.392, -22.078, -21.765, -21.451, -21.137, -20.824, -20.510, -20.196,
    -19.882, -19.569, -19.255, -18.941, -18.627, -18.314, -18.000, -17.686,
    -17.373, -17.059, -16.745, -16.431, -16.118, -15.804, -15.490, -15.176,
    -14.863, -14.549, -14.235, -13.922, -13.608, -13.294, -12.980, -12.667,
    -12.353, -12.039, -11.725, -11.412, -11.098, -10.784, -10.471, -10.157,
    -9.922, -9.765, -9.608, -9.451, -9.294, -9.137, -8.980, -8.824,
    -8.667, -8.510, -8.353, -8.196, -8.039, -7.882, -7.725, -7.569,
    -7.412, -7.255, -7.098, -6.941, -6.784, -6.627, -6.471, -6.314,
    -6.157, -6.000, -5.843, -5.686, -5.529, -5.373, -5.216, -5.059,
    -4.902, -4.745, -4.588, -4.431, -4.275, -4.118, -3.961, -3.804,
    -3.647, -3.490, -3.333, -3.176, -3.020, -2.863, -2.706, -2.549,
    -2.392, -2.235, -2.078, -1.922, -1.765, -1.608, -1.451, -1.294,
    -1.137, -0.980, -0.824, -0.667, -0.510, -0.353, -0.196, 0.000,
    0.118, 0.275, 0.431, 0.588, 0.745, 0.902, 1.059, 1.216,
    1.373, 1.529, 1.686, 1.843, 2.000, 2.157, 2.314, 2.471,
    2.627, 2.784, 2.941, 3.098, 3.255, 3.412, 3.569, 3.725,
    3.882, 4.039, 4.196, 4.353, 4.510, 4.667, 4.824, 4.980,
    5.137, 5.294, 5.451, 5.608, 5.765, 5.922, 6.078, 6.235,
    6.392, 6.549, 6.706, 6.863, 7.020, 7.176, 7.333, 7.490,
    7.647, 7.804, 7.961, 8.118, 8.275, 8.431, 8.588, 8.745,
    8.902, 9.059, 9.216, 9.373, 9.529, 9.686, 9.843, 10.000,
];

pub fn level_byte_to_db(b: u8) -> f32 {
    LEVEL_DB[b as usize]
}

pub fn level_db_to_byte(db: f32) -> u8 {
    if db <= LEVEL_DB[1] - 1.0 {
        return 0;
    }
    let mut best = 0usize;
    for (i, v) in LEVEL_DB.iter().enumerate() {
        if (v - db).abs() < (LEVEL_DB[best] - db).abs() {
            best = i;
        }
    }
    best as u8
}

/// UI level CC (0 = off, 1–127 = −70…+10 dB, linear in dB, as in the
/// FLOW 8 MIDI chart) → BLE level byte.
pub fn level_cc_to_byte(cc: u8) -> u8 {
    if cc == 0 {
        return 0;
    }
    level_db_to_byte(-70.0 + (cc.min(127) - 1) as f32 * 80.0 / 126.0)
}

pub fn level_byte_to_cc(b: u8) -> u8 {
    let db = level_byte_to_db(b);
    if b == 0 || db < -70.0 {
        return 0;
    }
    (1.0 + (db + 70.0) * 126.0 / 80.0).round().clamp(1.0, 127.0) as u8
}

/// Meter byte → 0.0…1.0 of the bar. Same curve as in the mobile app: the
/// IEC 60268-18 meter scale, whose top is 0 dB.
pub fn meter_byte_to_fraction(b: u8) -> f32 {
    let db = level_byte_to_db(b);
    let percent = match db {
        _ if db < -70.0 => 0.0,
        _ if db < -60.0 => (db + 70.0) * 0.25,
        _ if db < -50.0 => (db + 60.0) * 0.5 + 2.5,
        _ if db < -40.0 => (db + 50.0) * 0.75 + 7.5,
        _ if db < -30.0 => (db + 40.0) * 1.5 + 15.0,
        _ if db < -20.0 => (db + 30.0) * 2.0 + 30.0,
        _ if db < 0.0 => (db + 20.0) * 2.5 + 50.0,
        _ => 100.0,
    };
    percent / 100.0
}

/// Pan/balance: CC 0…127 (64 = centre) ↔ byte 0…254 (127 = centre).
pub fn pan_cc_to_byte(cc: u8) -> u8 {
    if cc >= 64 {
        (127 + (cc as u32 - 64) * 127 / 63) as u8
    } else {
        (cc as u32 * 127 / 64) as u8
    }
}

pub fn pan_byte_to_cc(b: u8) -> u8 {
    let b = b.min(254) as u32;
    if b >= 127 {
        (64 + ((b - 127) * 63 + 63) / 127) as u8
    } else {
        ((b * 64 + 63) / 127) as u8
    }
}

/// Input gain: CC 0…127 = −20…+60 dB ↔ byte = (dB + 60) × 2.
pub fn gain_cc_to_byte(cc: u8) -> u8 {
    let db = -20.0 + cc.min(127) as f32 * 80.0 / 127.0;
    ((db + 60.0) * 2.0).round().clamp(0.0, 255.0) as u8
}

pub fn gain_byte_to_cc(b: u8) -> u8 {
    let db = b as f32 / 2.0 - 60.0;
    ((db + 20.0) * 127.0 / 80.0).round().clamp(0.0, 127.0) as u8
}

/// Compressor: CC 0…100 (≥ 100 = 100 %) ↔ byte 0…255.
pub fn comp_cc_to_byte(cc: u8) -> u8 {
    (cc.min(100) as u32 * 255 / 100) as u8
}

pub fn comp_byte_to_cc(b: u8) -> u8 {
    ((b as u32 * 100 + 127) / 255) as u8
}

/// EQ gain: CC 0…127 (64 = 0 dB, ±15 dB) ↔ byte (127 = 0 dB).
pub fn eq_byte_to_cc(b: u8) -> u8 {
    pan_byte_to_cc(b)
}

pub fn eq_cc_to_byte(cc: u8) -> u8 {
    pan_cc_to_byte(cc)
}

/// Limiter: CC 0…127 = −30…0 dB ↔ gain-scale byte.
pub fn limiter_byte_to_cc(b: u8) -> u8 {
    let db = b as f32 / 2.0 - 60.0;
    ((db + 30.0) * 127.0 / 30.0).round().clamp(0.0, 127.0) as u8
}

/// Limiter CC → gain-scale byte.
pub fn limiter_cc_to_byte(cc: u8) -> u8 {
    let db = -30.0 + cc.min(127) as f32 * 30.0 / 127.0;
    ((db + 60.0) * 2.0).round() as u8
}

/// EQ bandwidth: bytes 1–101 are 0.3 … 10.3, above that whole numbers from 11.
pub fn q_byte_to_value(b: u8) -> f32 {
    match b {
        0 => 0.0,
        1..=101 => (b - 1) as f32 / 10.0 + 0.3,
        _ => (b - 102) as f32 + 11.0,
    }
}

/// Low cut: CC 0…127 = 20…600 Hz.
pub fn low_cut_cc_to_hz(cc: u8) -> u16 {
    (20.0 + cc.min(127) as f32 * 580.0 / 127.0).round() as u16
}

pub fn low_cut_hz_to_cc(hz: u16) -> u8 {
    ((hz as f32 - 20.0) * 127.0 / 580.0).round().clamp(0.0, 127.0) as u8
}

/// Every band of every EQ can go anywhere the ear can.
pub const EQ_RANGE: (u16, u16) = (20, 20_000);
/// Low cut of an output: its first band with a Q of 0. The gain means nothing then.
pub const LOW_CUT_Q: u8 = 0;
pub const LOW_CUT_RANGE: (u16, u16) = (20, 600);

/// Usual centre of each band of the output EQ.
pub const GEQ_FREQS: [u16; 9] = [63, 125, 250, 500, 1000, 2000, 4000, 8000, 16000];
/// Their usual width (1.0), as a Q byte.
pub const GEQ_Q: u8 = 8;
/// Position 0…127 of a frequency within its band, on a logarithmic scale.
pub fn freq_to_position((low, high): (u16, u16), hz: u16) -> u8 {
    let t = (hz.clamp(low, high) as f32 / low as f32).ln() / (high as f32 / low as f32).ln();
    (t * 127.0).round() as u8
}

pub fn position_to_freq((low, high): (u16, u16), position: u8) -> u16 {
    let hz = low as f32 * (high as f32 / low as f32).powf(position.min(127) as f32 / 127.0);
    (hz.round() as u16).clamp(low, high)
}

/// New frequency when the knob showing `hz` is turned to `position`.
pub fn freq_turned(range: (u16, u16), hz: u16, position: u8) -> u16 {
    let (low, high) = range;
    let new = position_to_freq(range, position);
    match position.cmp(&freq_to_position(range, hz)) {
        std::cmp::Ordering::Greater => new.max(hz + 1).min(high),
        std::cmp::Ordering::Less => new.min(hz - 1).max(low),
        std::cmp::Ordering::Equal => hz,
    }
}

// --- Outgoing commands ------------------------------------------------------

/// `level` is a byte of the level scale. A bus's own fader is (id, id).
pub fn channel_level(id: u8, dst: u8, level: u8) -> Vec<u8> {
    frame(CMD_CHANNEL_MASTER, &[id, dst, level])
}

pub fn channel_mute(id: u8, muted: bool) -> Vec<u8> {
    frame(CMD_CHANNEL_MUTE, &[id, muted as u8])
}

pub fn channel_solo(id: u8, solo: bool) -> Vec<u8> {
    frame(CMD_CHANNEL_SOLO, &[id, solo as u8])
}

/// Turns the signal of an input upside down.
pub fn channel_phase(id: u8, on: bool) -> Vec<u8> {
    frame(CMD_CHANNEL_PHASE, &[id, on as u8])
}

/// Delay of MAIN, MON1 or MON2, in samples.
pub fn channel_delay(id: u8, samples: u32) -> Vec<u8> {
    let [a, b, c, d] = samples.to_be_bytes();
    frame(CMD_CHANNEL_DELAY, &[id, a, b, c, d])
}

pub fn channel_pan(id: u8, cc: u8) -> Vec<u8> {
    frame(CMD_CHANNEL_PAN, &[id, pan_cc_to_byte(cc)])
}

pub fn channel_gain(id: u8, cc: u8) -> Vec<u8> {
    frame(CMD_CHANNEL_GAIN, &[id, gain_cc_to_byte(cc)])
}

pub fn channel_compressor(id: u8, cc: u8) -> Vec<u8> {
    frame(CMD_CHANNEL_COMPRESSOR, &[id, comp_cc_to_byte(cc)])
}

pub fn channel_phantom(id: u8, on: bool) -> Vec<u8> {
    frame(CMD_CHANNEL_PHANTOM, &[id, on as u8])
}

pub fn channel_low_cut(id: u8, cc: u8) -> Vec<u8> {
    channel_hpf(id, cc > 0, low_cut_cc_to_hz(cc))
}

fn channel_hpf(id: u8, on: bool, hz: u16) -> Vec<u8> {
    let [h, l] = hz.to_be_bytes();
    frame(CMD_CHANNEL_HPF, &[id, on as u8, h, l])
}

/// One band of the channel EQ (`CMD_CHANNEL_PEQ`) or bus EQ (`CMD_CHANNEL_GEQ`),
/// with raw Q and gain bytes.
pub fn eq_band(cmd: u8, id: u8, band: u8, hz: u16, q: u8, gain: u8) -> Vec<u8> {
    let [h, l] = hz.to_be_bytes();
    frame(cmd, &[id, band, h, l, q, gain])
}

/// Cuts a name to what fits the mixer without splitting a character.
pub fn fit_name(name: &str) -> &str {
    let mut end = name.len().min(NAME_MAX);
    while !name.is_char_boundary(end) {
        end -= 1;
    }
    &name[..end]
}

fn with_name(head: &[u8], name: &str) -> Vec<u8> {
    let name = fit_name(name);
    let mut p = head.to_vec();
    p.push(name.len() as u8);
    p.extend_from_slice(name.as_bytes());
    p
}

pub fn channel_label(id: u8, icon: u16, name: &str) -> Vec<u8> {
    let [h, l] = icon.to_be_bytes();
    frame(CMD_CHANNEL_LABEL, &with_name(&[id, h, l], name))
}

pub fn snapshot_save(slot: u8, name: &str) -> Vec<u8> {
    frame(CMD_SNAPSHOT_SAVE, &with_name(&[slot], name))
}

pub fn snapshot_rename(slot: u8, name: &str) -> Vec<u8> {
    frame(CMD_SNAPSHOT_RENAME, &with_name(&[slot], name))
}

pub fn snapshot_delete(slot: u8) -> Vec<u8> {
    frame(CMD_SNAPSHOT_DELETE, &[slot])
}

pub fn snapshot_load(slot: u8) -> Vec<u8> {
    frame(CMD_SNAPSHOT_LOAD, &[slot])
}

/// Loads the default mix (RESET), the way the mobile app does.
pub fn snapshot_load_default() -> Vec<u8> {
    snapshot_load(0x7F)
}

/// Limiter of an output (MAIN, MON).
pub fn channel_limiter(id: u8, cc: u8) -> Vec<u8> {
    frame(CMD_CHANNEL_LIMITER, &[id, limiter_cc_to_byte(cc)])
}

pub fn fx_load_preset(id: u8, preset: u8) -> Vec<u8> {
    frame(CMD_FX_LOAD_PRESET, &[id, preset])
}

pub fn setting(tag: u8, data: &[u8]) -> Vec<u8> {
    let mut p = vec![tag, data.len() as u8];
    p.extend_from_slice(data);
    frame(CMD_SETTING, &p)
}

pub fn get_setting(tag: u8) -> Vec<u8> {
    frame(CMD_GET_SETTING, &[tag])
}

pub fn device_name(name: &str) -> Vec<u8> {
    setting(tag::DEVICE_NAME, fit_name(name).as_bytes())
}

pub fn get_channel_state(id: u8) -> Vec<u8> {
    frame(CMD_GET_CHANNEL_STATE, &[id])
}

pub fn output_select(id: u8) -> Vec<u8> {
    frame(CMD_OUTPUT_SELECT, &[id])
}

pub fn fx_tempo(bpm: u16) -> Vec<u8> {
    frame(CMD_FX_TEMPO, &bpm.to_be_bytes())
}

/// Effect parameters together with the outputs the effect returns to.
pub fn fx_setup(fx: &FxState) -> Vec<u8> {
    let routes = fx.routes.iter().enumerate().fold(0u8, |b, (i, on)| b | (*on as u8) << i);
    frame(CMD_FX_SETUP, &[fx.id, fx.val1, fx.val2, fx.val3, routes])
}

/// Asks for the meters of the inputs and one output, as the mobile app does.
/// Main is stereo, the others are mono.
pub fn meter_request(output: u8) -> Vec<u8> {
    let mut channels = METER_REQUEST_INPUTS.to_vec();
    channels.push(if output == OUT_MAIN { 0xC0 } else { 0x40 } | output);
    meter_channels(&channels)
}

/// The inputs, MAIN and the outputs next to it. The mixer has room for 15
/// values and stops all meters when more are asked for, so USB/BT is only
/// measured on the left. MAIN stays eighth, the last with a reduction.
pub fn meter_request_all() -> Vec<u8> {
    let mut channels = METER_REQUEST_INPUTS.to_vec();
    channels[6] = 0x46;
    channels.push(0xC0 | OUT_MAIN);
    channels.extend([OUT_MON1, OUT_MON2, OUT_FX1, OUT_FX2].map(|id| 0x40 | id));
    meter_channels(&channels)
}

fn meter_channels(channels: &[u8]) -> Vec<u8> {
    let mut payload = vec![channels.len() as u8];
    payload.extend_from_slice(channels);
    payload.resize(1 + 15, 0);
    frame(CMD_METER_REQUEST, &payload)
}

pub fn get_mixer_state() -> Vec<u8> {
    frame(CMD_GET_MIXER_STATE, &[])
}

pub fn get_snapshot_list() -> Vec<u8> {
    frame(CMD_GET_SNAPSHOT_LIST, &[])
}

// --- Incoming messages ------------------------------------------------------

/// Sequential reader for packed payloads.
struct Reader<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> Reader<'a> {
    fn new(data: &'a [u8]) -> Self {
        Self { data, pos: 0 }
    }
    fn u8(&mut self) -> Option<u8> {
        let v = *self.data.get(self.pos)?;
        self.pos += 1;
        Some(v)
    }
    fn u16(&mut self) -> Option<u16> {
        Some(u16::from_be_bytes([self.u8()?, self.u8()?]))
    }
    fn u32(&mut self) -> Option<u32> {
        Some(u32::from_be_bytes([self.u8()?, self.u8()?, self.u8()?, self.u8()?]))
    }
    /// Reads `n` (≤ 8) bit-packed bools from one byte.
    fn bools<const N: usize>(&mut self) -> Option<[bool; N]> {
        let b = self.u8()?;
        let mut out = [false; N];
        for (i, v) in out.iter_mut().enumerate() {
            *v = b & (1 << i) != 0;
        }
        Some(out)
    }
    fn bytes<const N: usize>(&mut self) -> Option<[u8; N]> {
        let mut out = [0u8; N];
        for v in out.iter_mut() {
            *v = self.u8()?;
        }
        Some(out)
    }
    fn string(&mut self) -> Option<String> {
        let len = self.u8()? as usize;
        let s = self.data.get(self.pos..self.pos + len)?;
        self.pos += len;
        Some(String::from_utf8_lossy(s).trim_end_matches('\0').trim().to_string())
    }
}

/// Raw scale bytes are kept so the UI converts them once, in one place.
#[derive(Debug, Clone, Default)]
pub struct InputState {
    pub id: u8,
    pub muted: bool,
    pub hpf_on: bool,
    pub phase: bool,
    pub phantom: bool,
    pub solo: bool,
    pub gain: u8,
    pub comp: u8,
    pub hpf_freq: u16,
    pub balance: u8,
    pub peq_gain: [u8; 4],
    pub peq_freq: [u16; 4],
    pub peq_q: [u8; 4],
    pub icon: u16,
    pub label: String,
}

#[derive(Debug, Clone, Default)]
pub struct OutputState {
    pub id: u8,
    pub muted: bool,
    pub solo: bool,
    pub vol: u8,
    pub pan: u8,
    pub limiter: u8,
    /// Level of each input (0–6) on this bus.
    pub input_levels: [u8; INPUT_COUNT],
    pub geq_gain: [u8; 9],
    pub geq_freq: [u16; 9],
    pub geq_q: [u8; 9],
    /// Output delay in samples at 48 kHz.
    pub delay: u32,
}

#[derive(Debug, Clone, Default)]
pub struct FxState {
    pub id: u8,
    pub muted: bool,
    pub vol: u8,
    pub val1: u8,
    pub val2: u8,
    pub val3: u8,
    /// Returned to MAIN, MON 1, MON 2.
    pub routes: [bool; 3],
    pub preset: u8,
    pub input_levels: [u8; INPUT_COUNT],
}

#[derive(Debug, Clone, Default)]
pub struct MixerState {
    pub inputs: Vec<InputState>,
    pub outputs: Vec<OutputState>,
    pub fx: Vec<FxState>,
    pub global: GlobalState,
    /// Headphone level.
    pub phones: u8,
    /// The payload this was read from, kept for snapshots on disk.
    pub raw: Vec<u8>,
}

/// Mixer-wide settings: routing, foot switch, output levels, tempo.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GlobalState {
    /// USB/BT playback only reaches the headphones.
    pub phones_only: bool,
    /// The foot switch steps through snapshots instead of controlling the FX.
    pub foot_snapshot: bool,
    pub usb_streaming: bool,
    pub ch56_usb12: bool,
    pub ch78_usb34: bool,
    pub mon_stereo_link: bool,
    pub phones_use_mon: bool,
    pub phones_post: bool,
    pub main_pad: bool,
    pub mon_pad: bool,
    pub mon_post: bool,
    pub fx_tempo: u16,
    /// Output selected on the mixer itself (BLE output ID).
    pub selected_output: u8,
    /// Snapshot slot loaded last.
    pub last_snapshot: u8,
    /// What feeds MON 1/2: 0 = monitor mix, 1 = USB 1/2, 2 = USB 3/4.
    pub mon_routing: u8,
    /// What a snapshot changes when loaded: CH, FX, MAIN, MON, ROUT.
    pub scope: [bool; 5],
}

impl Default for GlobalState {
    fn default() -> Self {
        Self {
            phones_only: false,
            foot_snapshot: false,
            usb_streaming: false,
            ch56_usb12: false,
            ch78_usb34: false,
            mon_stereo_link: false,
            phones_use_mon: false,
            phones_post: false,
            main_pad: false,
            mon_pad: false,
            mon_post: false,
            fx_tempo: 120,
            selected_output: OUT_MAIN,
            last_snapshot: 0xFF,
            mon_routing: 0,
            scope: [true; 5],
        }
    }
}

pub fn scope_to_byte(scope: [bool; 5]) -> u8 {
    scope.iter().enumerate().fold(0, |b, (i, on)| b | (*on as u8) << i)
}

pub fn scope_from_byte(b: u8) -> [bool; 5] {
    std::array::from_fn(|i| b & (1 << i) != 0)
}

impl GlobalState {
    /// Applies one setting reported by the mixer. False when it is not one of
    /// the simple settings kept here.
    pub fn apply(&mut self, tag: u8, value: u8) -> bool {
        let on = value != 0;
        match tag {
            tag::PHONES_ONLY => self.phones_only = on,
            tag::FOOT_SNAPSHOT => self.foot_snapshot = on,
            tag::USB_STREAMING => self.usb_streaming = on,
            tag::MON_ROUTING => self.mon_routing = value,
            tag::CH56_USB12 => self.ch56_usb12 = on,
            tag::CH78_USB34 => self.ch78_usb34 = on,
            tag::MON_STEREO_LINK => self.mon_stereo_link = on,
            tag::PHONES_USE_MON => self.phones_use_mon = on,
            tag::PHONES_POST => self.phones_post = on,
            tag::MAIN_PAD => self.main_pad = on,
            tag::MON_PAD => self.mon_pad = on,
            tag::MON_POST => self.mon_post = on,
            tag::SNAPSHOT_SCOPE => self.scope = scope_from_byte(value),
            _ => return false,
        }
        true
    }

    /// Value of a simple setting, the counterpart of `apply`.
    pub fn value(&self, tag: u8) -> u8 {
        match tag {
            tag::PHONES_ONLY => self.phones_only as u8,
            tag::FOOT_SNAPSHOT => self.foot_snapshot as u8,
            tag::USB_STREAMING => self.usb_streaming as u8,
            tag::MON_ROUTING => self.mon_routing,
            tag::CH56_USB12 => self.ch56_usb12 as u8,
            tag::CH78_USB34 => self.ch78_usb34 as u8,
            tag::MON_STEREO_LINK => self.mon_stereo_link as u8,
            tag::PHONES_USE_MON => self.phones_use_mon as u8,
            tag::PHONES_POST => self.phones_post as u8,
            tag::MAIN_PAD => self.main_pad as u8,
            tag::MON_PAD => self.mon_pad as u8,
            tag::MON_POST => self.mon_post as u8,
            tag::SNAPSHOT_SCOPE => scope_to_byte(self.scope),
            _ => 0,
        }
    }
}

fn read_global(r: &mut Reader) -> Option<GlobalState> {
    let [_bt_usb, phones_only, foot_snapshot, _mute_inputs, usb_streaming, ch56_usb12, ch78_usb34, mon_stereo_link] = r.bools::<8>()?;
    let [phones_use_mon, phones_post, main_pad, mon_pad, mon_post] = r.bools::<5>()?;
    let fx_tempo = r.u16()?;
    let selected_output = r.u8()?;
    let last_snapshot = r.u8()?;
    let mon_routing = r.u8()?;
    let scope = scope_from_byte(r.u8()?);
    Some(GlobalState {
        phones_only,
        foot_snapshot,
        usb_streaming,
        ch56_usb12,
        ch78_usb34,
        mon_stereo_link,
        phones_use_mon,
        phones_post,
        main_pad,
        mon_pad,
        mon_post,
        fx_tempo,
        selected_output,
        last_snapshot,
        mon_routing,
        scope,
    })
}

/// Settings of one input in the mixer's channel table (setting 0x80).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct ChannelSlot {
    pub left: bool,
    pub right: bool,
    pub preset: u16,
    pub kind: u8,
}

/// Seven inputs, three outputs, two effects.
pub const CHANNEL_SLOTS: usize = 12;
const SLOT_BYTES: usize = 4;

/// Reads slot `index` of the raw channel table.
pub fn channel_slot(table: &[u8], index: usize) -> Option<ChannelSlot> {
    let s = table.get(index * SLOT_BYTES..(index + 1) * SLOT_BYTES)?;
    Some(ChannelSlot { left: s[0] & 1 != 0, right: s[0] & 2 != 0, preset: u16::from_le_bytes([s[1], s[2]]), kind: s[3] })
}

/// Changes one slot, leaving every other byte as the mixer sent it.
pub fn set_channel_slot(table: &mut [u8], index: usize, slot: ChannelSlot) {
    if let Some(s) = table.get_mut(index * SLOT_BYTES..(index + 1) * SLOT_BYTES) {
        let [low, high] = slot.preset.to_le_bytes();
        s.copy_from_slice(&[(s[0] & !3) | slot.left as u8 | (slot.right as u8) << 1, low, high, slot.kind]);
    }
}

fn read_input(r: &mut Reader) -> Option<InputState> {
    let id = r.u8()?;
    let [muted, hpf_on, phase, phantom, _cl, _cr, solo, _res] = r.bools::<8>()?;
    let gain = r.u8()?;
    let comp = r.u8()?;
    let hpf_freq = r.u16()?;
    let balance = r.u8()?;
    let peq_gain = r.bytes::<4>()?;
    let mut peq_freq = [0u16; 4];
    for f in peq_freq.iter_mut() {
        *f = r.u16()?;
    }
    let peq_q = r.bytes::<4>()?;
    let _label_id = r.u8()?;
    let icon = r.u16()?;
    let label = r.string()?;
    Some(InputState { id, muted, hpf_on, phase, phantom, solo, gain, comp, hpf_freq, balance, peq_gain, peq_freq, peq_q, icon, label })
}

fn read_output(r: &mut Reader) -> Option<OutputState> {
    let id = r.u8()?;
    let [muted, solo] = r.bools::<2>()?;
    let vol = r.u8()?;
    let pan = r.u8()?;
    let limiter = r.u8()?;
    let input_levels = r.bytes::<INPUT_COUNT>()?;
    let geq_gain = r.bytes::<9>()?;
    let mut geq_freq = [0u16; 9];
    for f in geq_freq.iter_mut() {
        *f = r.u16()?;
    }
    let geq_q = r.bytes::<9>()?;
    let delay = r.u32()?;
    Some(OutputState { id, muted, solo, vol, pan, limiter, input_levels, geq_gain, geq_freq, geq_q, delay })
}

fn read_fx(r: &mut Reader) -> Option<FxState> {
    let id = r.u8()?;
    let [muted, main, mon1, mon2] = r.bools::<4>()?;
    let vol = r.u8()?;
    let _pan = r.u8()?;
    let val1 = r.u8()?;
    let val2 = r.u8()?;
    let val3 = r.u8()?;
    let preset = r.u8()?;
    let input_levels = r.bytes::<INPUT_COUNT>()?;
    r.bytes::<2>()?;
    Some(FxState { id, muted, vol, val1, val2, val3, routes: [main, mon1, mon2], preset, input_levels })
}

pub fn parse_input_state(p: &[u8]) -> Option<InputState> {
    read_input(&mut Reader::new(p))
}

pub fn parse_output_state(p: &[u8]) -> Option<OutputState> {
    read_output(&mut Reader::new(p))
}

pub fn parse_fx_state(p: &[u8]) -> Option<FxState> {
    read_fx(&mut Reader::new(p))
}

pub fn parse_mixer_state(p: &[u8]) -> Option<MixerState> {
    let mut r = Reader::new(p);
    let mut state = MixerState::default();
    for _ in 0..INPUT_COUNT {
        state.inputs.push(read_input(&mut r)?);
    }
    for _ in 0..3 {
        state.outputs.push(read_output(&mut r)?);
    }
    for _ in 0..2 {
        state.fx.push(read_fx(&mut r)?);
    }
    state.phones = r.u8()?;
    state.global = read_global(&mut r)?;
    state.raw = p.to_vec();
    Some(state)
}

/// ChannelLabel: channel id, icon, text.
pub fn parse_label(p: &[u8]) -> Option<(u8, u16, String)> {
    let mut r = Reader::new(p);
    Some((r.u8()?, r.u16()?, r.string()?))
}

/// FXSetup: effect id, three parameters, the outputs it returns to.
pub fn parse_fx_setup(p: &[u8]) -> Option<(u8, [u8; 3], [bool; 3])> {
    let mut r = Reader::new(p);
    Some((r.u8()?, r.bytes::<3>()?, r.bools::<3>()?))
}

// --- Restoring a stored state ----------------------------------------------

/// Commands that turn `now` into `wanted`, limited to the parts in `scope`
/// (CH, FX, MAIN, MON, ROUT). Only differences are sent: every command takes
/// the mixer 0.1–0.3 s.
pub fn restore_commands(now: &MixerState, wanted: &MixerState, scope: [bool; 5]) -> Vec<Vec<u8>> {
    let mut out = Vec::new();
    let [channels, effects, main, monitors, routing] = scope;
    if channels {
        for (a, b) in now.inputs.iter().zip(&wanted.inputs) {
            restore_input(a, b, &mut out);
        }
    }
    for (a, b) in now.outputs.iter().zip(&wanted.outputs) {
        if if b.id == OUT_MAIN { main } else { monitors } {
            restore_output(a, b, &mut out);
        }
    }
    if effects {
        for (a, b) in now.fx.iter().zip(&wanted.fx) {
            let id = b.id;
            if a.preset != b.preset {
                out.push(fx_load_preset(id, b.preset));
            }
            if (a.preset, a.val1, a.val2, a.val3, a.routes) != (b.preset, b.val1, b.val2, b.val3, b.routes) {
                out.push(fx_setup(b));
            }
            restore_levels(id, (a.vol, &a.input_levels), (b.vol, &b.input_levels), &mut out);
            if a.muted != b.muted {
                out.push(channel_mute(id, b.muted));
            }
        }
        if now.global.fx_tempo != wanted.global.fx_tempo {
            out.push(fx_tempo(wanted.global.fx_tempo));
        }
    }
    if routing {
        for t in [
            tag::PHONES_ONLY, tag::USB_STREAMING, tag::MON_ROUTING, tag::CH56_USB12, tag::CH78_USB34,
            tag::MON_STEREO_LINK, tag::PHONES_USE_MON, tag::PHONES_POST, tag::MON_POST,
        ] {
            if now.global.value(t) != wanted.global.value(t) {
                out.push(setting(t, &[wanted.global.value(t)]));
            }
        }
    }
    out
}

fn restore_input(a: &InputState, b: &InputState, out: &mut Vec<Vec<u8>>) {
    let id = b.id;
    if a.gain != b.gain {
        out.push(frame(CMD_CHANNEL_GAIN, &[id, b.gain]));
    }
    if a.balance != b.balance {
        out.push(frame(CMD_CHANNEL_PAN, &[id, b.balance]));
    }
    if a.muted != b.muted {
        out.push(channel_mute(id, b.muted));
    }
    if a.solo != b.solo {
        out.push(channel_solo(id, b.solo));
    }
    if (a.icon, &a.label) != (b.icon, &b.label) {
        out.push(channel_label(id, b.icon, &b.label));
    }
    if a.phantom != b.phantom {
        out.push(channel_phantom(id, b.phantom));
    }
    if a.phase != b.phase {
        out.push(channel_phase(id, b.phase));
    }
    if (a.hpf_on, a.hpf_freq) != (b.hpf_on, b.hpf_freq) {
        out.push(channel_hpf(id, b.hpf_on, b.hpf_freq));
    }
    if a.comp != b.comp {
        out.push(frame(CMD_CHANNEL_COMPRESSOR, &[id, b.comp]));
    }
    for i in 0..4 {
        if (a.peq_freq[i], a.peq_q[i], a.peq_gain[i]) != (b.peq_freq[i], b.peq_q[i], b.peq_gain[i]) {
            out.push(eq_band(CMD_CHANNEL_PEQ, id, i as u8, b.peq_freq[i], b.peq_q[i], b.peq_gain[i]));
        }
    }
}

fn restore_output(a: &OutputState, b: &OutputState, out: &mut Vec<Vec<u8>>) {
    let id = b.id;
    if a.limiter != b.limiter {
        out.push(frame(CMD_CHANNEL_LIMITER, &[id, b.limiter]));
    }
    if a.pan != b.pan {
        out.push(frame(CMD_CHANNEL_PAN, &[id, b.pan]));
    }
    if a.muted != b.muted {
        out.push(channel_mute(id, b.muted));
    }
    for i in 0..9 {
        if (a.geq_freq[i], a.geq_q[i], a.geq_gain[i]) != (b.geq_freq[i], b.geq_q[i], b.geq_gain[i]) {
            out.push(eq_band(CMD_CHANNEL_GEQ, id, i as u8, b.geq_freq[i], b.geq_q[i], b.geq_gain[i]));
        }
    }
    if a.delay != b.delay {
        out.push(channel_delay(id, b.delay));
    }
    restore_levels(id, (a.vol, &a.input_levels), (b.vol, &b.input_levels), out);
}

type Levels<'a> = (u8, &'a [u8; INPUT_COUNT]);

fn restore_levels(id: u8, a: Levels, b: Levels, out: &mut Vec<Vec<u8>>) {
    for ch in 0..INPUT_COUNT {
        if a.1[ch] != b.1[ch] {
            out.push(frame(CMD_CHANNEL_MASTER, &[ch as u8, id, b.1[ch]]));
        }
    }
    if a.0 != b.0 {
        out.push(frame(CMD_CHANNEL_MASTER, &[id, id, b.0]));
    }
}

/// Level byte of 0 dB.
pub const LEVEL_0_DB: u8 = 191;

/// Meter update: 15 level bytes (in the order of the request, a pair for
/// stereo) and how hard each compressor or limiter works, two bits each.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MeterUpdate {
    pub levels: [u8; 15],
    pub reduction: u16,
    /// MON1, MON2, FX1 and FX2, when they were asked for as well.
    pub beside_main: Option<[u8; 4]>,
}

impl MeterUpdate {
    /// An answer to `meter_request_all`, put into the usual order. None for
    /// one that was still on its way for the shorter request: the mixer fills
    /// what was not asked for with 0 dB.
    pub fn with_outputs(self) -> Option<Self> {
        let l = self.levels;
        if l[12..] == [LEVEL_0_DB; 3] {
            return None;
        }
        let mut levels = l;
        (levels[9], levels[10], levels[11]) = (l[8], l[9], l[10]);
        Some(Self { levels, beside_main: Some([l[11], l[12], l[13], l[14]]), ..self })
    }

    /// 0 (none) … 3 (strong) for inputs 0–6; 7 is the output.
    pub fn reduction(&self, channel: usize) -> u8 {
        (self.reduction >> (2 * channel)) as u8 & 3
    }

    /// Whether an input (0–6) or the output (7) reaches 0 dB.
    pub fn clips(&self, channel: usize, stereo_output: bool) -> bool {
        let values = match channel {
            0..=3 => channel..channel + 1,
            4..=6 => 2 * channel - 4..2 * channel - 2,
            _ => 10..if stereo_output { 12 } else { 11 },
        };
        self.levels[values].iter().any(|&level| level >= LEVEL_0_DB)
    }

    /// Forgets the output until the mixer reports the newly chosen one.
    pub fn clear_output(&mut self) {
        self.levels[10..].fill(0);
        self.reduction &= 0x3FFF;
    }
}

pub fn parse_meters(p: &[u8]) -> Option<MeterUpdate> {
    let mut r = Reader::new(p);
    Some(MeterUpdate { levels: r.bytes::<15>()?, reduction: r.u16()?, beside_main: None })
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    #[test]
    fn reduction_is_two_bits_per_channel() {
        let mut m = parse_meters(&[&[9u8; 15][..], &[0xC0, 0x04][..]].concat()).unwrap();
        assert_eq!((m.reduction(0), m.reduction(1), m.reduction(7)), (0, 1, 3));
        m.clear_output();
        assert_eq!((m.reduction(1), m.reduction(7), m.levels[9], m.levels[10]), (1, 0, 9, 0));
    }

    #[test]
    fn all_outputs_fit_into_one_meter_request() {
        let request = meter_request_all();
        let channels = &request[3..3 + request[2] as usize];
        let values: usize = channels.iter().map(|c| if c & 0x80 != 0 { 2 } else { 1 }).sum();
        assert_eq!((values, channels[7]), (15, 0xCF));
        assert_eq!(request.len(), meter_request(OUT_MAIN).len());
        let m = MeterUpdate { levels: std::array::from_fn(|i| i as u8), reduction: 0, beside_main: None }.with_outputs().unwrap();
        assert_eq!((&m.levels[..12], m.beside_main), (&[0, 1, 2, 3, 4, 5, 6, 7, 8, 8, 9, 10][..], Some([11, 12, 13, 14])));
        let mut old = MeterUpdate { levels: [9; 15], reduction: 0, beside_main: None };
        old.levels[12..].fill(LEVEL_0_DB);
        assert_eq!(old.with_outputs(), None);
    }

    #[test]
    fn clipping_is_seen_on_either_side() {
        let clips = |i: usize, stereo| {
            let mut m = MeterUpdate { levels: [0; 15], reduction: 0, beside_main: None };
            m.levels[i] = 191;
            (0..8).filter(|&ch| m.clips(ch, stereo)).collect::<Vec<_>>()
        };
        let seen: Vec<_> = (0..12).map(|i| clips(i, true)).collect();
        assert_eq!(seen, [[0], [1], [2], [3], [4], [4], [5], [5], [6], [6], [7], [7]]);
        // The second value means nothing for an output that is mono.
        assert!(clips(11, false).is_empty());
    }

    #[test]
    fn frames_match_captures() {
        assert_eq!(frame(0x06, &[0x01, 0x0F, 0xFF]), vec![0x06, 0x01, 0x01, 0x0F, 0xFF, 0x16]);
        assert_eq!(get_mixer_state(), vec![0x37, 0x01, 0x38]);
        assert_eq!(&meter_request(OUT_MAIN)[..11], &[0x21, 0x01, 0x08, 0x40, 0x41, 0x42, 0x43, 0xC4, 0xC5, 0xC6, 0xCF]);
        assert_eq!(meter_request(OUT_FX2)[10], 0x4D);
    }

    #[test]
    fn level_scale() {
        assert_eq!(level_byte_to_db(191), 0.0);
        assert_eq!(level_byte_to_db(255), 10.0);
        assert_eq!(level_db_to_byte(0.0), 191);
        assert_eq!(level_cc_to_byte(0), 0);
        assert_eq!(level_cc_to_byte(127), 255);
        for cc in 1..=127u8 {
            let back = level_byte_to_cc(level_cc_to_byte(cc));
            assert!((back as i16 - cc as i16).abs() <= 1, "cc {cc} -> {back}");
        }
    }

    #[test]
    fn pan_roundtrip() {
        assert_eq!(pan_cc_to_byte(64), 127);
        assert_eq!(pan_cc_to_byte(0), 0);
        assert_eq!(pan_cc_to_byte(127), 254);
        for cc in 0..=127u8 {
            assert_eq!(pan_byte_to_cc(pan_cc_to_byte(cc)), cc);
        }
    }

    /// Frames captured from a real FLOW 8.
    #[test]
    fn decodes_captured_frames() {
        let mut r = Reassembler::default();
        let meters = [
            0x22, 0x01, 0x00, 0x0F, 0x04, 0x00, 0x0A, 0x0A, 0x04, 0x01, 0x00, 0x00, 0x00, 0x00,
            0xBF, 0xBF, 0xBF, 0x00, 0x00, 0x8C,
        ];
        let (cmd, p) = r.push(&meters).unwrap();
        assert_eq!(cmd, CMD_METER_UPDATE);
        assert_eq!(parse_meters(&p).unwrap().levels[..6], [0x00, 0x0F, 0x04, 0x00, 0x0A, 0x0A]);
        assert_eq!(r.push(&[0x36, 0x01, 0x37]), Some((0x36, vec![])));
    }

    #[test]
    fn parses_label() {
        assert_eq!(parse_label(&[2, 0, 1, 3, b'M', b'I', b'C']), Some((2, 1, "MIC".into())));
        assert_eq!(channel_label(2, 1, "MIC")[2..9], [2, 0, 1, 3, b'M', b'I', b'C']);
        // 20 bytes at most, never half a character.
        assert_eq!(fit_name("Gitara akustyczna żółta"), "Gitara akustyczna ż");
    }

    /// The whole state of a real FLOW 8, as four notifications.
    pub fn captured_state() -> MixerState {
        const HEX: [&str; 4] = [
            include_str!("../../resources/test/state0.hex"),
            include_str!("../../resources/test/state1.hex"),
            include_str!("../../resources/test/state2.hex"),
            include_str!("../../resources/test/state3.hex"),
        ];
        let mut r = Reassembler::default();
        let mut whole = None;
        for part in HEX {
            let bytes: Vec<u8> = part.split_whitespace().map(|h| u8::from_str_radix(h, 16).unwrap()).collect();
            whole = r.push(&bytes);
        }
        let (cmd, payload) = whole.expect("all parts with good checksums");
        assert_eq!(cmd, CMD_MIXER_STATE);
        parse_mixer_state(&payload).unwrap()
    }

    #[test]
    fn decodes_the_whole_mixer_state() {
        let s = captured_state();
        assert_eq!(s.inputs[0].label, "MIC");
        assert_eq!(s.inputs[0].peq_freq, [71, 326, 8000, 8000]);
        assert_eq!(q_byte_to_value(s.inputs[0].peq_q[1]), 0.8);
        assert!(s.outputs.iter().all(|o| o.geq_freq == GEQ_FREQS && o.geq_q == [GEQ_Q; 9]), "{:?}", s.outputs);
        assert_eq!(s.outputs[0].geq_freq, [63, 125, 250, 500, 1000, 2000, 4000, 8000, 16000]);
        assert_eq!(s.fx[0].routes, [true, false, false]);
        assert_eq!(s.fx[0].preset, 5);
        // Every one of these was also read back on its own as a setting.
        let g = s.global;
        let expected = GlobalState { mon_stereo_link: true, phones_use_mon: true, fx_tempo: 60, last_snapshot: 0, ..Default::default() };
        assert_eq!(g, expected);
    }

    #[test]
    fn restoring_sends_only_the_differences_in_scope() {
        let now = captured_state();
        assert!(restore_commands(&now, &now, [true; 5]).is_empty());
        let mut wanted = now.clone();
        wanted.inputs[1].gain += 2;
        wanted.outputs[0].input_levels[3] = 100;
        wanted.outputs[1].vol = 50;
        wanted.global.phones_only = true;
        assert_eq!(
            restore_commands(&now, &wanted, [true; 5]),
            vec![
                frame(CMD_CHANNEL_GAIN, &[1, now.inputs[1].gain + 2]),
                frame(CMD_CHANNEL_MASTER, &[3, OUT_MAIN, 100]),
                frame(CMD_CHANNEL_MASTER, &[OUT_MON1, OUT_MON1, 50]),
                setting(tag::PHONES_ONLY, &[1]),
            ]
        );
        let only_main = [false, false, true, false, false];
        assert_eq!(restore_commands(&now, &wanted, only_main).len(), 1);
    }

    #[test]
    fn settings_match_captures() {
        assert_eq!(get_setting(tag::SNAPSHOT_SCOPE), vec![0x26, 0x01, 0x10, 0x37]);
        // Same bytes as the mixer's own report of these settings.
        assert_eq!(setting(tag::SNAPSHOT_SCOPE, &[scope_to_byte([true; 5])]), vec![0x25, 0x01, 0x10, 0x01, 0x1F, 0x56]);
        assert_eq!(setting(tag::MON_STEREO_LINK, &[1]), vec![0x25, 0x01, 0x0B, 0x01, 0x01, 0x33]);
        let mut g = GlobalState::default();
        for t in 0..=0x11u8 {
            if g.apply(t, 1) {
                assert_eq!(g.value(t), 1, "tag {t}");
            }
        }
    }

    #[test]
    fn channel_table_keeps_other_slots() {
        let mut table: Vec<u8> = (0..48).collect();
        let before = table.clone();
        let slot = ChannelSlot { left: true, right: false, preset: 4, kind: 0 };
        set_channel_slot(&mut table, 2, slot);
        assert_eq!(channel_slot(&table, 2), Some(slot));
        assert_eq!((&table[..8], &table[12..]), (&before[..8], &before[12..]));
    }

    #[test]
    fn eq_positions_cover_each_band() {
        for range in [EQ_RANGE, LOW_CUT_RANGE] {
            let (low, high) = range;
            assert_eq!(position_to_freq(range, 0), low);
            assert_eq!(position_to_freq(range, 127), high);
            // One step of the wheel always moves on, also where 1 Hz is coarser.
            let mut hz = low;
            while hz < high {
                let next = freq_turned(range, hz, freq_to_position(range, hz) + 1);
                assert!(next > hz, "{range:?}: stuck at {hz} Hz");
                hz = next;
            }
            assert_eq!(freq_turned(range, high, 126) < high, true);
        }
        for cc in 0..=127 {
            assert_eq!(low_cut_hz_to_cc(low_cut_cc_to_hz(cc)), cc);
            assert_eq!(limiter_byte_to_cc(limiter_cc_to_byte(127)), 127);
        }
    }

    #[test]
    fn meter_scale_matches_the_mobile_app() {
        let at = |db: f32| meter_byte_to_fraction(level_db_to_byte(db));
        for (db, want) in [(0.0, 1.0), (-10.0, 0.75), (-20.0, 0.5), (-30.0, 0.3), (-40.0, 0.15), (-50.0, 0.075)] {
            assert!((at(db) - want).abs() < 0.01, "{db} dB → {}", at(db));
        }
        assert_eq!(meter_byte_to_fraction(0), 0.0);
        assert_eq!(meter_byte_to_fraction(255), 1.0);
        assert!((1..=255u8).all(|b| meter_byte_to_fraction(b) >= meter_byte_to_fraction(b - 1)));
    }

    #[test]
    fn reassembles_fragments() {
        let mut r = Reassembler::default();
        let mk = |idx: u8, data: &[u8]| {
            let mut f = vec![0x38, 2, 7, idx];
            f.extend_from_slice(data);
            f.push(checksum(&f));
            f
        };
        assert!(r.push(&mk(0, &[1, 2])).is_none());
        assert_eq!(r.push(&mk(1, &[3])), Some((0x38, vec![1, 2, 3])));
    }
}
