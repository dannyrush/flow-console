//! Live two-way sync with the mixer over Bluetooth: sends control changes as
//! BLE commands and applies what the mixer reports (state, echoes of changes
//! made on the hardware or another device, and meters) to the UI model.

use std::time::{Duration, Instant};

use crate::model::flow8::FLOW8Controller;
use crate::extras;
use crate::model::message::InterfaceMessage;
use crate::model::page::{MixTarget, Page};
use crate::service::ble::{self, BleEvent, BleStatus};
use crate::service::ble_protocol::{self as proto, FxState, InputState, OutputState};
use crate::view::controls::MeterReading;
use crate::{log, log_debug};

/// How long our own changes win over the mixer's echo of them, so a control
/// being dragged does not jump back to a slightly rounded value.
const ECHO_HOLD: Duration = Duration::from_millis(400);

/// Peak-hold fall rate per second (fraction of full scale).
const PEAK_FALL_PER_SEC: f32 = 0.15;
/// How fast bars rise / fall towards the last reported level. The mixer only
/// reports every ~300 ms, so the bars glide in between.
const METER_ATTACK_SECS: f32 = 0.04;
const METER_RELEASE_SECS: f32 = 0.18;

fn ble_control_enabled() -> bool {
    std::env::var("FLOW8_MIDI_ONLY").map(|v| v == "0").unwrap_or(true)
}

/// Sends `message` to the mixer over Bluetooth when a live session is up and
/// the parameter has a BLE command. Returns false when MIDI should be used.
pub fn send_over_ble(controller: &mut FLOW8Controller, message: &InterfaceMessage) -> bool {
    if controller.ble_status != BleStatus::Connected || !ble_control_enabled() {
        return false;
    }
    let packet = packet_for(controller, message);
    if controller.midi_conn.is_some() {
        return packet.is_some_and(|p| send_packet(controller, p));
    }
    // Without a USB cable everything goes over Bluetooth.
    match packet.or_else(|| packet_without_usb(controller, message)) {
        Some(p) => send_packet(controller, p),
        None => false,
    }
}

/// The command for controls that always use Bluetooth while it is connected.
fn packet_for(controller: &mut FLOW8Controller, message: &InterfaceMessage) -> Option<Vec<u8>> {
    Some(match *message {
        InterfaceMessage::Mute(ch, current) => proto::channel_mute(ch, !current),
        InterfaceMessage::Solo(ch, current) => proto::channel_solo(ch, !current),
        InterfaceMessage::Balance(ch, v) => {
            mark_sent(controller, proto::CMD_CHANNEL_PAN, ch, 0);
            proto::channel_pan(ch, v)
        }
        InterfaceMessage::Gain(ch, v) => {
            mark_sent(controller, proto::CMD_CHANNEL_GAIN, ch, 0);
            proto::channel_gain(ch, v)
        }
        InterfaceMessage::Compressor(ch, v) => {
            mark_sent(controller, proto::CMD_CHANNEL_COMPRESSOR, ch, 0);
            proto::channel_compressor(ch, v)
        }
        InterfaceMessage::LowCut(ch, v) => {
            mark_sent(controller, proto::CMD_CHANNEL_HPF, ch, 0);
            proto::channel_low_cut(ch, v)
        }
        // Frequency and Q travel with the gain, so they have to be known.
        InterfaceMessage::EqLow(ch, v) if controller.extras.known => peq(controller, ch, 0, v),
        InterfaceMessage::EqLowMid(ch, v) if controller.extras.known => peq(controller, ch, 1, v),
        InterfaceMessage::EqHiMid(ch, v) if controller.extras.known => peq(controller, ch, 2, v),
        InterfaceMessage::EqHi(ch, v) if controller.extras.known => peq(controller, ch, 3, v),
        InterfaceMessage::FxPreset(fx, _) => {
            controller.extras.fx_changed(fx);
            return None;
        }
        InterfaceMessage::FxParam1(fx, _) | InterfaceMessage::FxParam2(fx, _) => {
            mark_sent(controller, proto::CMD_FX_SETUP, proto::OUT_FX1 + fx, 0);
            controller.extras.fx_changed(fx);
            return None;
        }
        // Sent over MIDI, but the mixer still reports the change back over BLE.
        InterfaceMessage::BusBalance(idx, ..) => return midi_bus(controller, proto::CMD_CHANNEL_PAN, idx),
        InterfaceMessage::BusLimiter(idx, ..) => return midi_bus(controller, proto::CMD_CHANNEL_LIMITER, idx),
        InterfaceMessage::BusNineBandEq(idx, _, band, _) => {
            mark_sent(controller, proto::CMD_CHANNEL_GEQ, output_for_bus(idx), band);
            return None;
        }
        InterfaceMessage::EqLow(ch, _) => return midi_peq(controller, ch, 0),
        InterfaceMessage::EqLowMid(ch, _) => return midi_peq(controller, ch, 1),
        InterfaceMessage::EqHiMid(ch, _) => return midi_peq(controller, ch, 2),
        InterfaceMessage::EqHi(ch, _) => return midi_peq(controller, ch, 3),
        _ => return None,
    })
}

/// The command for controls that use USB MIDI when there is a cable.
fn packet_without_usb(controller: &mut FLOW8Controller, message: &InterfaceMessage) -> Option<Vec<u8>> {
    Some(match *message {
        InterfaceMessage::BusBalance(idx, _, v) => proto::channel_pan(output_for_bus(idx), v),
        InterfaceMessage::BusLimiter(idx, _, v) => proto::channel_limiter(output_for_bus(idx), v),
        InterfaceMessage::BusNineBandEq(idx, _, band, v) => {
            // Frequency and Q travel with the gain, so they have to be known.
            geq(controller, idx, band, v)?
        }
        InterfaceMessage::FxPreset(slot, v) if controller.extras.known => {
            let fx = controller.extras.fx.get_mut(slot as usize)?;
            fx.preset = v;
            proto::fx_load_preset(fx.id, v)
        }
        InterfaceMessage::FxParam1(slot, v) if controller.extras.known => {
            let fx = controller.extras.fx.get_mut(slot as usize)?;
            fx.val1 = v;
            proto::fx_setup(fx)
        }
        InterfaceMessage::FxParam2(slot, v) if controller.extras.known => {
            let fx = controller.extras.fx.get_mut(slot as usize)?;
            fx.val2 = (v > 0) as u8;
            proto::fx_setup(fx)
        }
        InterfaceMessage::LoadSnapshot(slot) => proto::snapshot_load(slot),
        InterfaceMessage::ResetMixer => proto::snapshot_load_default(),
        _ => return None,
    })
}

/// One EQ band of a channel with the given gain and its present frequency and Q.
pub fn peq(controller: &mut FLOW8Controller, ch: u8, band: u8, cc: u8) -> Vec<u8> {
    mark_sent(controller, proto::CMD_CHANNEL_PEQ, ch, band);
    let eq = &controller.channels[ch as usize].four_band_eq;
    let i = band as usize;
    proto::eq_band(proto::CMD_CHANNEL_PEQ, ch, band, eq.freqs[i], eq.qs[i], proto::eq_cc_to_byte(cc))
}

/// The same for a band of an output, once its frequencies are known.
pub fn geq(controller: &mut FLOW8Controller, bus: u8, band: u8, cc: u8) -> Option<Vec<u8>> {
    let (freqs, qs) = (*controller.extras.geq.get(bus as usize)?)?;
    let (id, i) = (output_for_bus(bus), band as usize);
    mark_sent(controller, proto::CMD_CHANNEL_GEQ, id, band);
    Some(proto::eq_band(proto::CMD_CHANNEL_GEQ, id, band, freqs[i], qs[i], proto::eq_cc_to_byte(cc)))
}

/// Sends a command while a live session is up. False when there is none.
pub fn send(controller: &FLOW8Controller, packet: Vec<u8>) -> bool {
    controller.ble_status == BleStatus::Connected && ble_control_enabled() && send_packet(controller, packet)
}

/// FX MUTE without a USB cable: both effects are muted one by one.
pub fn send_fx_mute(controller: &mut FLOW8Controller, muted: bool) {
    for i in 0..controller.extras.fx.len() {
        let id = controller.extras.fx[i].id;
        controller.extras.fx[i].muted = muted;
        controller.buses[3 + i].is_muted = muted;
        send(controller, proto::channel_mute(id, muted));
    }
}

/// Phantom power is toggled from the update logic directly.
pub fn send_phantom(controller: &FLOW8Controller, ch: u8, on: bool) -> bool {
    send(controller, proto::channel_phantom(ch, on))
}

/// Moves a fader over Bluetooth. False when there is no session.
pub fn send_level(controller: &mut FLOW8Controller, source: u8, output: u8, level: u8) -> bool {
    if !send(controller, proto::channel_level(source, output, level)) {
        return false;
    }
    mark_sent(controller, proto::CMD_CHANNEL_MASTER, source, if source == output { 0 } else { output });
    true
}

/// The level message for a fader, on the scale of the USB MIDI commands.
pub fn level_message(source: u8, output: u8, cc: u8) -> Option<InterfaceMessage> {
    if source == output {
        return bus_for_output(output).map(|(idx, bus_id)| InterfaceMessage::BusLevel(idx, bus_id, cc));
    }
    Some(match output {
        proto::OUT_MAIN => InterfaceMessage::Level(source, cc),
        proto::OUT_MON1 => InterfaceMessage::SendMon1(source, cc),
        proto::OUT_MON2 => InterfaceMessage::SendMon2(source, cc),
        proto::OUT_FX1 => InterfaceMessage::SendFx1(source, cc),
        proto::OUT_FX2 => InterfaceMessage::SendFx2(source, cc),
        _ => return None,
    })
}

/// The headphone level.
pub fn phones(controller: &mut FLOW8Controller, level: u8) -> Vec<u8> {
    mark_sent(controller, proto::CMD_CHANNEL_MASTER, proto::OUT_PHONES, proto::OUT_PHONES);
    proto::channel_level(proto::OUT_PHONES, proto::OUT_PHONES, level)
}

/// Delay of an output.
pub fn delay(controller: &mut FLOW8Controller, output: u8, samples: u32) -> Vec<u8> {
    mark_sent(controller, proto::CMD_CHANNEL_DELAY, output, 0);
    proto::channel_delay(output, samples)
}

/// The mixer reported its headphone level.
fn phones_reported(controller: &mut FLOW8Controller, value: u8) {
    if !recently_sent(controller, proto::CMD_CHANNEL_MASTER, proto::OUT_PHONES, proto::OUT_PHONES) {
        controller.extras.phones = Some(value);
        if value > 0 {
            controller.extras.phones_before = None;
        }
    }
}

fn midi_bus(controller: &mut FLOW8Controller, cmd: u8, idx: u8) -> Option<Vec<u8>> {
    mark_sent(controller, cmd, output_for_bus(idx), 0);
    None
}

fn midi_peq(controller: &mut FLOW8Controller, ch: u8, band: u8) -> Option<Vec<u8>> {
    mark_sent(controller, proto::CMD_CHANNEL_PEQ, ch, band);
    None
}

fn mark_sent(controller: &mut FLOW8Controller, cmd: u8, id: u8, dst: u8) {
    controller.ble_recent.insert((cmd, id, dst), Instant::now());
}

fn recently_sent(controller: &FLOW8Controller, cmd: u8, id: u8, dst: u8) -> bool {
    controller
        .ble_recent
        .get(&(cmd, id, dst))
        .is_some_and(|t| t.elapsed() < ECHO_HOLD)
}

fn send_packet(controller: &FLOW8Controller, packet: Vec<u8>) -> bool {
    controller
        .ble_connection
        .lock()
        .ok()
        .and_then(|guard| guard.as_ref().map(|conn| conn.send(packet).is_ok()))
        .unwrap_or(false)
}

/// Applies everything the BLE session has received since the last tick.
pub fn drain_events(controller: &mut FLOW8Controller, apply: &mut dyn FnMut(&mut FLOW8Controller, InterfaceMessage)) {
    let events: Vec<BleEvent> = match controller.ble_event_receiver {
        Some(ref rx) => rx.try_iter().collect(),
        None => return,
    };
    for event in events {
        apply_event(controller, event, apply);
    }
    if controller.ble_status != BleStatus::Connected && !controller.demo_mode {
        controller.meters = Default::default();
        controller.meter_input = None;
        controller.meter_output = proto::OUT_MAIN;
        controller.meter_all = false;
        controller.extras.disconnected();
    }
    choose_output_meter(controller);
    animate_meters(controller);
}

/// Asks for the meter of the output that is open.
fn choose_output_meter(controller: &mut FLOW8Controller) {
    let bus = match controller.current_page {
        Page::Bus(idx) => idx,
        _ => controller.mix_target.bus_index(),
    };
    // The fader above the tray icon may show any output; it takes the meters
    // of all of them unless the program itself shows another one than MAIN.
    let tray = controller.tray_fader.is_some() && (controller.in_tray || bus == 0);
    let output = output_for_bus(if tray { 0 } else { bus });
    let all = controller.outputs_open() || tray;
    let request = if all { proto::meter_request_all() } else { proto::meter_request(output) };
    if (output, all) != (controller.meter_output, controller.meter_all)
        && controller.ble_status == BleStatus::Connected
        && send_packet(controller, request)
    {
        controller.meter_all = all;
        controller.meters.beside_main = Default::default();
        controller.meters.beside_clipped = Default::default();
        if output == controller.meter_output {
            // MAIN goes on.
            return;
        }
        controller.meter_output = output;
        controller.meters.output = Default::default();
        controller.meters.clipped[7] = None;
        if let Some(update) = &mut controller.meter_input {
            update.clear_output();
        }
    }
}

fn input_ok(id: u8) -> bool {
    (id as usize) < proto::INPUT_COUNT
}

fn apply_event(
    controller: &mut FLOW8Controller,
    event: BleEvent,
    apply: &mut dyn FnMut(&mut FLOW8Controller, InterfaceMessage),
) {
    match event {
        BleEvent::SnapshotNames(names) => {
            log!("[BLE] Received {} snapshot names", names.len());
            controller.snapshot_names = names;
        }
        BleEvent::Meters(values) => {
            let values = if controller.meter_all { values.with_outputs() } else { Some(values) };
            controller.meter_input = values.or(controller.meter_input);
        }
        BleEvent::Mixer(state) => {
            log!(
                "[BLE] Mixer state: {} inputs, {} outputs, {} FX",
                state.inputs.len(),
                state.outputs.len(),
                state.fx.len()
            );
            for input in &state.inputs {
                apply_input(controller, input, apply);
            }
            for output in &state.outputs {
                apply_output(controller, output, apply);
            }
            for fx in &state.fx {
                apply_fx(controller, fx, apply);
            }
            extras::mixer_state(controller, &state);
            phones_reported(controller, state.phones);
        }
        BleEvent::Input(s) => apply_input(controller, &s, apply),
        BleEvent::Output(s) => apply_output(controller, &s, apply),
        BleEvent::Fx(s) => apply_fx(controller, &s, apply),
        // An FX bus also reports its sends to the monitors (dst MON1/MON2),
        // which have no control here.
        BleEvent::Level { id, dst, .. } if id != dst && matches!(id, proto::OUT_FX1 | proto::OUT_FX2)
            && matches!(dst, proto::OUT_MON1 | proto::OUT_MON2) => {}
        BleEvent::Level { id: proto::OUT_PHONES, value, .. } => phones_reported(controller, value),
        // A bus's own master fader.
        BleEvent::Level { id, value, .. } if bus_for_output(id).is_some() => {
            if let Some((idx, bus_id)) = bus_for_output(id) {
                if !recently_sent(controller, proto::CMD_CHANNEL_MASTER, id, 0) {
                    controller.level_bytes.insert((id, id), value);
                    apply(controller, InterfaceMessage::BusLevel(idx, bus_id, proto::level_byte_to_cc(value)));
                }
            }
        }
        BleEvent::Pan { id, value } if bus_for_output(id).is_some() => {
            if let Some((idx, bus_id)) = bus_for_output(id) {
                if !recently_sent(controller, proto::CMD_CHANNEL_PAN, id, 0) {
                    apply(controller, InterfaceMessage::BusBalance(idx, bus_id, proto::pan_byte_to_cc(value)));
                }
            }
        }
        BleEvent::Limiter { id, value } => {
            if let Some((idx, bus_id)) = bus_for_output(id) {
                if !recently_sent(controller, proto::CMD_CHANNEL_LIMITER, id, 0) {
                    apply(controller, InterfaceMessage::BusLimiter(idx, bus_id, proto::limiter_byte_to_cc(value)));
                }
            }
        }
        BleEvent::EqBand { id, band, freq, q, value } => {
            let cc = proto::eq_byte_to_cc(value);
            if let Some((idx, bus_id)) = bus_for_output(id) {
                if !recently_sent(controller, proto::CMD_CHANNEL_GEQ, id, band) {
                    if let Some(Some((freqs, qs))) = controller.extras.geq.get_mut(idx as usize) {
                        if let (Some(f), Some(w)) = (freqs.get_mut(band as usize), qs.get_mut(band as usize)) {
                            (*f, *w) = (freq, q);
                        }
                    }
                    controller.extras.low_cut_reported(idx);
                    apply(controller, InterfaceMessage::BusNineBandEq(idx, bus_id, band, cc));
                }
            } else if input_ok(id) && !recently_sent(controller, proto::CMD_CHANNEL_PEQ, id, band) {
                if let Some(slot) = controller.channels[id as usize].four_band_eq.freqs.get_mut(band as usize) {
                    *slot = freq;
                    controller.channels[id as usize].four_band_eq.qs[band as usize] = q;
                }
                let msg = match band {
                    0 => InterfaceMessage::EqLow(id, cc),
                    1 => InterfaceMessage::EqLowMid(id, cc),
                    2 => InterfaceMessage::EqHiMid(id, cc),
                    3 => InterfaceMessage::EqHi(id, cc),
                    _ => return,
                };
                apply(controller, msg);
            }
        }
        BleEvent::Label { id, icon, name } if input_ok(id) => {
            controller.channels[id as usize].name = name;
            controller.extras.icons[id as usize] = icon;
        }
        BleEvent::LowCut { id, on, freq } if input_ok(id) => {
            if !recently_sent(controller, proto::CMD_CHANNEL_HPF, id, 0) {
                apply(controller, InterfaceMessage::LowCut(id, low_cut_cc(on, freq)));
            }
        }
        BleEvent::FxSetup { id, values, routes } => {
            if let Some(fx) = controller.extras.fx.iter_mut().find(|fx| fx.id == id) {
                [fx.val1, fx.val2, fx.val3] = values;
                fx.routes = routes;
                show_fx(controller, id, apply);
            }
        }
        BleEvent::FxTempo(bpm) => controller.extras.global.fx_tempo = bpm,
        BleEvent::OutputSelected(id) => {
            controller.extras.global.selected_output = id;
            if controller.extras.prefs.layer_link {
                if let Some(target) = MixTarget::TABS.into_iter().find(|t| output_for_bus(t.bus_index()) == id) {
                    controller.mix_target = target;
                }
            }
        }
        BleEvent::Setting { tag, data } => extras::setting_reported(controller, tag, data),
        BleEvent::SnapshotsChanged => log!("[BLE] Snapshots changed on the mixer; names requested"),
        BleEvent::SnapshotLoaded => {
            log!("[BLE] Snapshot loaded on the mixer; state requested");
            controller.extras.forget_eq_off(None);
        }
        BleEvent::Level { id, dst, value } => {
            if !input_ok(id) || recently_sent(controller, proto::CMD_CHANNEL_MASTER, id, dst) {
                return;
            }
            controller.level_bytes.insert((id, dst), value);
            let cc = proto::level_byte_to_cc(value);
            if let Some(msg) = level_message(id, dst, cc) {
                apply(controller, msg);
            }
        }
        BleEvent::Mute { id, on } if input_ok(id) => {
            let c = &mut controller.channels[id as usize];
            c.is_muted = on;
            c.mute_synced = true;
        }
        BleEvent::Solo { id, on } if input_ok(id) => {
            let c = &mut controller.channels[id as usize];
            c.is_soloed = on;
            c.solo_synced = true;
        }
        BleEvent::Mute { id, on } if bus_for_output(id).is_some() => extras::output_muted(controller, id, on),
        BleEvent::Solo { id, on } => {
            if let Some((idx, _)) = bus_for_output(id) {
                controller.buses[idx as usize].is_soloed = on;
            }
        }
        BleEvent::Phase { id, on } if input_ok(id) => controller.channels[id as usize].phase = on,
        BleEvent::Delay { id, samples } => {
            if let Some((idx, _)) = bus_for_output(id).filter(|_| !recently_sent(controller, proto::CMD_CHANNEL_DELAY, id, 0)) {
                controller.buses[idx as usize].delay = samples;
            }
        }
        BleEvent::Phantom { id, on } if input_ok(id) => {
            let c = &mut controller.channels[id as usize];
            c.phantom_pwr.is_on = on;
            c.phantom_synced = true;
        }
        BleEvent::Pan { id, value } if input_ok(id) => {
            if !recently_sent(controller, proto::CMD_CHANNEL_PAN, id, 0) {
                apply(controller, InterfaceMessage::Balance(id, proto::pan_byte_to_cc(value)));
            }
        }
        BleEvent::Gain { id, value } if input_ok(id) => {
            if !recently_sent(controller, proto::CMD_CHANNEL_GAIN, id, 0) {
                apply(controller, InterfaceMessage::Gain(id, proto::gain_byte_to_cc(value)));
            }
        }
        BleEvent::Compressor { id, value } if input_ok(id) => {
            if !recently_sent(controller, proto::CMD_CHANNEL_COMPRESSOR, id, 0) {
                apply(controller, InterfaceMessage::Compressor(id, proto::comp_byte_to_cc(value)));
            }
        }
        other => log_debug!("[BLE] Ignored event {:?}", other),
    }
}

fn apply_input(
    controller: &mut FLOW8Controller,
    s: &InputState,
    apply: &mut dyn FnMut(&mut FLOW8Controller, InterfaceMessage),
) {
    if !input_ok(s.id) {
        return;
    }
    let id = s.id;
    {
        let c = &mut controller.channels[id as usize];
        c.is_muted = s.muted;
        c.is_soloed = s.solo;
        c.phase = s.phase;
        c.phantom_pwr.is_on = s.phantom;
        c.mute_synced = true;
        c.solo_synced = true;
        c.phantom_synced = true;
        if s.peq_freq.iter().all(|f| (10..=24_000).contains(f)) {
            c.four_band_eq.freqs = s.peq_freq;
            c.four_band_eq.qs = s.peq_q;
        }
        c.name = s.label.clone();
        c.name_synced = true;
        controller.extras.icons[id as usize] = s.icon;
    }
    for (cmd, message) in [
        (proto::CMD_CHANNEL_GAIN, InterfaceMessage::Gain(id, proto::gain_byte_to_cc(s.gain))),
        (proto::CMD_CHANNEL_COMPRESSOR, InterfaceMessage::Compressor(id, proto::comp_byte_to_cc(s.comp))),
        (proto::CMD_CHANNEL_PAN, InterfaceMessage::Balance(id, proto::pan_byte_to_cc(s.balance))),
        (proto::CMD_CHANNEL_HPF, InterfaceMessage::LowCut(id, low_cut_cc(s.hpf_on, s.hpf_freq))),
    ] {
        if !recently_sent(controller, cmd, id, 0) {
            apply(controller, message);
        }
    }
    let eq = [
        InterfaceMessage::EqLow as fn(u8, u8) -> InterfaceMessage,
        InterfaceMessage::EqLowMid,
        InterfaceMessage::EqHiMid,
        InterfaceMessage::EqHi,
    ];
    for (band, make) in eq.iter().enumerate() {
        if !recently_sent(controller, proto::CMD_CHANNEL_PEQ, id, band as u8) {
            apply(controller, make(id, proto::eq_byte_to_cc(s.peq_gain[band])));
        }
    }
}

fn low_cut_cc(on: bool, hz: u16) -> u8 {
    if on {
        proto::low_cut_hz_to_cc(hz).max(1)
    } else {
        0
    }
}

/// Bus index in the UI model (Main 0, Mon1 1, Mon2 2, FX1 3, FX2 4) and its
/// MIDI bus id (7–11).
pub fn bus_for_output(id: u8) -> Option<(u8, u8)> {
    match id {
        proto::OUT_MAIN => Some((0, 7)),
        proto::OUT_MON1 => Some((1, 8)),
        proto::OUT_MON2 => Some((2, 9)),
        proto::OUT_FX1 => Some((3, 10)),
        proto::OUT_FX2 => Some((4, 11)),
        _ => None,
    }
}

/// BLE output ID of a UI bus index.
pub fn output_for_bus(idx: u8) -> u8 {
    match idx {
        0 => proto::OUT_MAIN,
        1 => proto::OUT_MON1,
        2 => proto::OUT_MON2,
        3 => proto::OUT_FX1,
        _ => proto::OUT_FX2,
    }
}

fn apply_output(
    controller: &mut FLOW8Controller,
    s: &OutputState,
    apply: &mut dyn FnMut(&mut FLOW8Controller, InterfaceMessage),
) {
    let Some((idx, bus_id)) = bus_for_output(s.id) else {
        log_debug!("[BLE] Output state for unknown id {}", s.id);
        return;
    };
    for (ch, &value) in s.input_levels.iter().enumerate() {
        let ch = ch as u8;
        if recently_sent(controller, proto::CMD_CHANNEL_MASTER, ch, s.id) {
            continue;
        }
        controller.level_bytes.insert((ch, s.id), value);
        let cc = proto::level_byte_to_cc(value);
        if let Some(msg) = level_message(ch, s.id, cc) {
            apply(controller, msg);
        }
    }
    if let Some(Some((mut freqs, mut qs))) = controller.extras.geq.get(idx as usize).copied() {
        for band in 0..9 {
            // An older report must not undo what was just changed here.
            if !recently_sent(controller, proto::CMD_CHANNEL_GEQ, s.id, band as u8) {
                (freqs[band], qs[band]) = (s.geq_freq[band], s.geq_q[band]);
            }
        }
        controller.extras.geq[idx as usize] = Some((freqs, qs));
    } else if let Some(geq) = controller.extras.geq.get_mut(idx as usize) {
        *geq = Some((s.geq_freq, s.geq_q));
    }
    controller.extras.low_cut_reported(idx);
    let bus = &mut controller.buses[idx as usize];
    (bus.is_muted, bus.is_soloed) = (s.muted, s.solo);
    if !recently_sent(controller, proto::CMD_CHANNEL_DELAY, s.id, 0) {
        controller.buses[idx as usize].delay = s.delay;
    }
    if !recently_sent(controller, proto::CMD_CHANNEL_MASTER, s.id, 0) {
        controller.level_bytes.insert((s.id, s.id), s.vol);
        apply(controller, InterfaceMessage::BusLevel(idx, bus_id, proto::level_byte_to_cc(s.vol)));
    }
    if !recently_sent(controller, proto::CMD_CHANNEL_PAN, s.id, 0) {
        apply(controller, InterfaceMessage::BusBalance(idx, bus_id, proto::pan_byte_to_cc(s.pan)));
    }
    if !recently_sent(controller, proto::CMD_CHANNEL_LIMITER, s.id, 0) {
        apply(controller, InterfaceMessage::BusLimiter(idx, bus_id, proto::limiter_byte_to_cc(s.limiter)));
    }
    for (band, &g) in s.geq_gain.iter().enumerate() {
        if !recently_sent(controller, proto::CMD_CHANNEL_GEQ, s.id, band as u8) {
            apply(controller, InterfaceMessage::BusNineBandEq(idx, bus_id, band as u8, proto::eq_byte_to_cc(g)));
        }
    }
}

fn apply_fx(
    controller: &mut FLOW8Controller,
    s: &FxState,
    apply: &mut dyn FnMut(&mut FLOW8Controller, InterfaceMessage),
) {
    let Some((idx, bus_id)) = bus_for_output(s.id) else {
        log_debug!("[BLE] FX state for unknown id {}", s.id);
        return;
    };
    for (ch, &value) in s.input_levels.iter().enumerate() {
        let ch = ch as u8;
        if recently_sent(controller, proto::CMD_CHANNEL_MASTER, ch, s.id) {
            continue;
        }
        controller.level_bytes.insert((ch, s.id), value);
        let cc = proto::level_byte_to_cc(value);
        if let Some(msg) = level_message(ch, s.id, cc) {
            apply(controller, msg);
        }
    }
    controller.buses[idx as usize].is_muted = s.muted;
    if let Some(fx) = controller.extras.fx.iter_mut().find(|fx| fx.id == s.id) {
        *fx = s.clone();
        show_fx(controller, s.id, apply);
    }
    if !recently_sent(controller, proto::CMD_CHANNEL_MASTER, s.id, 0) {
        controller.level_bytes.insert((s.id, s.id), s.vol);
        apply(controller, InterfaceMessage::BusLevel(idx, bus_id, proto::level_byte_to_cc(s.vol)));
    }
}

/// Takes the effect settings of one FX bus over to the FX pages.
fn show_fx(controller: &mut FLOW8Controller, id: u8, apply: &mut dyn FnMut(&mut FLOW8Controller, InterfaceMessage)) {
    let Some(slot) = controller.extras.fx.iter().position(|fx| fx.id == id) else { return };
    let (preset, val1, val2) = {
        let fx = &controller.extras.fx[slot];
        (fx.preset, fx.val1, fx.val2)
    };
    if controller.midi_conn.is_none() {
        controller.fx_muted = controller.extras.fx.iter().all(|fx| fx.muted);
    }
    let slot = slot as u8;
    apply(controller, InterfaceMessage::FxPreset(slot, preset.min(15)));
    if !recently_sent(controller, proto::CMD_FX_SETUP, id, 0) {
        apply(controller, InterfaceMessage::FxParam1(slot, val1.min(100)));
        apply(controller, InterfaceMessage::FxParam2(slot, if val2 > 0 { 127 } else { 0 }));
    }
}

fn glide(previous: Option<MeterReading>, byte: u8, dt: f32) -> Option<MeterReading> {
    let target = proto::meter_byte_to_fraction(byte);
    let p = previous.unwrap_or_default();
    let tau = if target > p.level { METER_ATTACK_SECS } else { METER_RELEASE_SECS };
    let level = p.level + (target - p.level) * (1.0 - (-dt / tau).exp());
    let peak = (p.peak - PEAK_FALL_PER_SEC * dt).max(level);
    Some(MeterReading { level, peak })
}

/// Moves the bars towards the last reported values: inputs 1–4, then L/R pairs
/// for 5/6, 7/8 and USB/BT, then the output.
fn animate_meters(controller: &mut FLOW8Controller) {
    let now = Instant::now();
    let dt = controller
        .meter_last_frame
        .replace(now)
        .map_or(0.0, |t| (now - t).as_secs_f32());
    let Some(update) = controller.meter_input else { return };
    let v = update.levels;
    let m = &mut controller.meters;
    for ch in 0..4 {
        m.channels[ch] = glide(m.channels[ch], v[ch], dt);
    }
    for (ch, pair) in [(4usize, 4usize), (5, 6), (6, 8)] {
        m.channels[ch] = glide(m.channels[ch], v[pair].max(v[pair + 1]), dt);
    }
    m.output[0] = glide(m.output[0], v[10], dt);
    m.output[1] = if controller.meter_output == proto::OUT_MAIN { glide(m.output[1], v[11], dt) } else { None };
    if let Some(levels) = update.beside_main.filter(|_| controller.meter_all) {
        for (i, level) in levels.into_iter().enumerate() {
            m.beside_main[i] = glide(m.beside_main[i], level, dt);
            if level >= proto::LEVEL_0_DB {
                m.beside_clipped[i] = Some(now);
            }
        }
    }
    m.reduction = std::array::from_fn(|i| update.reduction(i));
    let stereo = controller.meter_output == proto::OUT_MAIN;
    for (i, clipped) in m.clipped.iter_mut().enumerate() {
        if update.clips(i, stereo) {
            *clipped = Some(now);
        }
    }
}

/// Disconnects a live session, if any.
pub fn disconnect(controller: &FLOW8Controller) {
    if let Ok(mut guard) = controller.ble_connection.lock() {
        if let Some(ref conn) = *guard {
            ble::disconnect(conn);
        }
        *guard = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn headphones_use_the_command_the_mixer_accepted() {
        let mut c = FLOW8Controller::new();
        phones_reported(&mut c, 0x72);
        assert_eq!(c.extras.phones, Some(0x72));
        let packet = phones(&mut c, 0x5F);
        assert_eq!(packet[..5], [0x06, 0x01, 9, 9, 0x5F]);
        // The echo of our own change does not move the knob back.
        phones_reported(&mut c, 0x10);
        assert_eq!(c.extras.phones, Some(0x72));
    }

    #[test]
    fn everything_works_without_a_usb_cable() {
        use InterfaceMessage::*;
        let state = proto::tests::captured_state();
        let mut c = FLOW8Controller::new();
        let mut apply = |c: &mut FLOW8Controller, m| crate::update_interface(c, m);
        apply_event(&mut c, BleEvent::Mixer(Box::new(state)), &mut apply);
        // The effects are shown as the mixer has them.
        let shown: Vec<_> = c.fx_slots.iter().map(|f| (f.preset, f.param1, f.param2_is_on())).collect();
        assert_eq!(shown, [(5, 0, true), (0, 17, true)]);
        assert!(c.is_globally_synced(), "nothing is left that only USB reports");

        let mut sent = |m: InterfaceMessage| {
            assert_eq!(packet_for(&mut c, &m), None, "USB is used for this when there is a cable");
            packet_without_usb(&mut c, &m).expect("has a Bluetooth command")
        };
        assert_eq!(sent(BusBalance(0, 7, 64))[..4], [0, 1, 15, 127]);
        assert_eq!(sent(BusLimiter(1, 8, 127))[..4], [0x14, 1, 10, 120]);
        assert_eq!(sent(BusNineBandEq(2, 9, 4, 64))[..8], [3, 1, 11, 4, 0x03, 0xE8, 8, 127]);
        assert_eq!(sent(FxPreset(1, 3))[..4], [0x31, 1, 13, 3]);
        // The other parameters and the routing stay as they are.
        assert_eq!(sent(FxParam1(1, 50))[..7], [0x11, 1, 13, 50, 1, 0, 1]);
        assert_eq!(sent(FxParam2(1, 0))[..7], [0x11, 1, 13, 50, 0, 0, 1]);
        assert_eq!(sent(LoadSnapshot(4))[..3], [0x20, 1, 4]);
        assert_eq!(sent(ResetMixer)[..3], [0x20, 1, 0x7F]);
    }

    #[test]
    fn faders_reach_every_step_of_the_mixer() {
        let mut c = FLOW8Controller::new();
        c.demo_mode = true;
        for output in [proto::OUT_MAIN, proto::OUT_MON2, proto::OUT_FX1] {
            for source in [2, output] {
                for level in 0..=255 {
                    crate::update(&mut c, InterfaceMessage::Fader { source, output, level });
                    assert_eq!(c.level(source, output), level);
                }
            }
        }
    }

    #[test]
    fn a_fader_pulled_to_zero_stays_there() {
        let mut c = FLOW8Controller::new();
        c.demo_mode = true;
        // As read from a real mixer: off for the display, but not quite zero.
        c.channels[5].channel_strip.level = 0;
        c.level_bytes.insert((5, proto::OUT_MAIN), 7);
        assert_eq!(c.level(5, proto::OUT_MAIN), 7);
        crate::update(&mut c, InterfaceMessage::Fader { source: 5, output: proto::OUT_MAIN, level: 0 });
        assert_eq!(c.exact_level(5, proto::OUT_MAIN, 0), Some(0));
    }
}
