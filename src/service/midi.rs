use crate::{log, log_debug};
use midir::{MidiOutput, MidiOutputConnection};

const NOTE_ON_PREFIX: u8 = 0x90;
const CONTROL_CHANGE_PREFIX: u8 = 0xB0;
const PROGRAM_CHANGE_PREFIX: u8 = 0xC0;
const FLOW_CLIENT_NAME: &str = "FLOW Console";
const FLOW_DEVICE_KEYWORD: &str = "FLOW 8";

#[derive(Clone, Debug)]
pub struct MidiDeviceInfo {
    pub index: usize,
    pub name: String,
    pub is_flow8: bool,
}

pub fn list_midi_output_devices() -> Vec<MidiDeviceInfo> {
    let midi_out = match MidiOutput::new(FLOW_CLIENT_NAME) {
        Ok(out) => out,
        Err(e) => {
            log!("[MIDI] Failed to initialize MIDI output: {:?}", e);
            return vec![];
        }
    };

    let ports = midi_out.ports();
    log!("[MIDI] Found {} output port(s):", ports.len());

    let mut devices: Vec<MidiDeviceInfo> = ports
        .iter()
        .enumerate()
        .filter_map(|(i, port)| {
            midi_out.port_name(port).ok().map(|name| {
                let is_flow8 = name.to_uppercase().contains(&FLOW_DEVICE_KEYWORD.to_uppercase());
                log!("  [{}] \"{}\" {}", i, name, if is_flow8 { "<-- FLOW 8" } else { "" });
                MidiDeviceInfo {
                    index: i,
                    name,
                    is_flow8,
                }
            })
        })
        .collect();

    devices.sort_by_key(|d| std::cmp::Reverse(d.is_flow8));
    devices
}

pub fn connect_to_device(device_index: usize) -> Result<MidiOutputConnection, String> {
    log!("[MIDI] Connecting to output device index {}...", device_index);
    let midi_out =
        MidiOutput::new(FLOW_CLIENT_NAME).map_err(|e| format!("MIDI output error: {}", e))?;

    let ports = midi_out.ports();
    let port = ports
        .get(device_index)
        .ok_or_else(|| "Invalid port index".to_string())?;

    let conn = midi_out
        .connect(port, "flow-console")
        .map_err(|e| format!("Connection failed: {}", e))?;

    log!("[MIDI] Output connected successfully");
    Ok(conn)
}

pub fn send_cc(midi_conn: &mut MidiOutputConnection, midi_channel: u8, cc: u8, value: u8) {
    log_debug!(
        "[MIDI] CC#{} val={} ch#{}",
        cc,
        value,
        midi_channel + 1
    );
    midi_conn
        .send(&[CONTROL_CHANGE_PREFIX | midi_channel, cc, value])
        .unwrap_or_else(|e| {
            log!(
                "Failed to send CC#{} value {} on ch#{}: {:?}",
                cc,
                value,
                midi_channel + 1,
                e
            )
        });
}

pub fn send_note_on(midi_conn: &mut MidiOutputConnection, midi_channel: u8, note: u8, velocity: u8) {
    log_debug!(
        "[MIDI] NoteOn note={} vel={} ch#{}",
        note,
        velocity,
        midi_channel + 1
    );
    midi_conn
        .send(&[NOTE_ON_PREFIX | midi_channel, note, velocity])
        .unwrap_or_else(|e| {
            log!(
                "Failed to send NoteOn note={} vel={} on ch#{}: {:?}",
                note,
                velocity,
                midi_channel + 1,
                e
            )
        });
}

pub fn send_program_change(midi_conn: &mut MidiOutputConnection, midi_channel: u8, program: u8) {
    log_debug!(
        "[MIDI] PC={} ch#{}",
        program,
        midi_channel + 1
    );
    midi_conn
        .send(&[PROGRAM_CHANGE_PREFIX | midi_channel, program])
        .unwrap_or_else(|e| {
            log!(
                "Failed to send PC {} on ch#{}: {:?}",
                program,
                midi_channel + 1,
                e
            )
        });
}
