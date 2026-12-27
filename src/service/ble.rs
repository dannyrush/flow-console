use btleplug::api::{
    Central, Characteristic, Manager as _, Peripheral as _, ScanFilter, WriteType,
};
use btleplug::platform::{Adapter, Manager, Peripheral};
use std::sync::{mpsc, Arc, Mutex};
use std::time::Duration;
use uuid::Uuid;

use crate::{log, log_debug, log_error, log_warn};

const SERVICE_UUID: &str = "14839ad4-8d7e-415c-9a42-167340cf2339";
const CHARACTERISTIC_UUID: &str = "0034594a-a8e7-4b1a-a6b1-cd5243059a57";
const FLOW8_NAME_KEYWORD: &str = "FLOW";
const SCAN_TIMEOUT: Duration = Duration::from_secs(12);
const SCAN_POLL: Duration = Duration::from_millis(250);
const CONNECT_TIMEOUT: Duration = Duration::from_secs(15);

const AUTH_PACKET: [u8; 19] = [
    0x39, 0x01, 0xFD, 0x06, 0x2B, 0x06, 0x39, 0xF1, 0x7F, 0xE7, 0xB7, 0x27, 0x8B, 0x8F, 0x35,
    0x5A, 0x49, 0x5C, 0x2A,
];
const SESSION_START_PACKET: [u8; 3] = [0x37, 0x01, 0x38];


#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BleStatus {
    Unavailable,
    Scanning,
    Connecting,
    Authenticating,
    /// Connected; waiting for PAIR APP on the mixer so it accepts bonding.
    WaitingForPair,
    Connected,
    Disconnected,
    Error,
}

impl std::fmt::Display for BleStatus {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            BleStatus::Unavailable => write!(f, "BT Unavailable"),
            BleStatus::Scanning => write!(f, "BT Scanning..."),
            BleStatus::Connecting => write!(f, "BT Connecting..."),
            BleStatus::Authenticating => write!(f, "BT Authenticating..."),
            BleStatus::WaitingForPair => write!(f, "BT Waiting for pairing..."),
            BleStatus::Connected => write!(f, "BT Connected"),
            BleStatus::Disconnected => write!(f, "BT Disconnected"),
            BleStatus::Error => write!(f, "BT Error"),
        }
    }
}

fn service_uuid() -> Uuid {
    Uuid::parse_str(SERVICE_UUID).unwrap()
}

fn characteristic_uuid() -> Uuid {
    Uuid::parse_str(CHARACTERISTIC_UUID).unwrap()
}

pub fn is_ble_available() -> bool {
    let rt = match tokio::runtime::Runtime::new() {
        Ok(rt) => rt,
        Err(_) => return false,
    };

    rt.block_on(async {
        let manager = match Manager::new().await {
            Ok(m) => m,
            Err(_) => return false,
        };
        let adapters = match manager.adapters().await {
            Ok(a) => a,
            Err(_) => return false,
        };
        !adapters.is_empty()
    })
}

async fn get_adapter() -> Result<Adapter, String> {
    let manager = Manager::new()
        .await
        .map_err(|e| format!("BLE manager error: {}", e))?;

    let adapters = manager
        .adapters()
        .await
        .map_err(|e| format!("BLE adapter list error: {}", e))?;

    adapters
        .into_iter()
        .next()
        .ok_or_else(|| "No BLE adapter found".to_string())
}

async fn scan_for_flow8(adapter: &Adapter) -> Result<Peripheral, String> {
    log!("[BLE] Scanning for FLOW 8 ({}s timeout)...", SCAN_TIMEOUT.as_secs());

    adapter
        .start_scan(ScanFilter::default())
        .await
        .map_err(|e| format!("Scan start error: {}", e))?;

    // Connect as soon as the mixer has been heard, not after the whole time.
    let deadline = tokio::time::Instant::now() + SCAN_TIMEOUT;
    let found = loop {
        tokio::time::sleep(SCAN_POLL).await;
        match find_flow8(adapter).await {
            Ok(None) if tokio::time::Instant::now() < deadline => {}
            result => break result,
        }
    };
    adapter.stop_scan().await.ok();
    found?.ok_or_else(|| "FLOW 8 LE not found during scan".to_string())
}

/// The mixer among the devices heard so far, by name or else by its service.
async fn find_flow8(adapter: &Adapter) -> Result<Option<Peripheral>, String> {
    let peripherals = adapter
        .peripherals()
        .await
        .map_err(|e| format!("Peripheral list error: {}", e))?;
    let target_svc = service_uuid();
    let mut by_service = None;
    for p in peripherals {
        let Ok(Some(props)) = p.properties().await else { continue };
        if let Some(name) = props.local_name.as_ref().filter(|n| n.to_uppercase().contains(FLOW8_NAME_KEYWORD)) {
            log!("[BLE] Matched by name: \"{}\"", name);
            return Ok(Some(p));
        }
        if by_service.is_none() && props.services.contains(&target_svc) {
            by_service = Some(p);
        }
    }
    if by_service.is_some() {
        log!("[BLE] Matched by service UUID");
    }
    Ok(by_service)
}

async fn connect_peripheral(peripheral: &Peripheral) -> Result<(), String> {
    log!("[BLE] Connecting ({}s timeout)...", CONNECT_TIMEOUT.as_secs());

    tokio::time::timeout(CONNECT_TIMEOUT, peripheral.connect())
        .await
        .map_err(|_| "Connection timed out".to_string())?
        .map_err(|e| format!("Connection failed: {}", e))?;

    log!("[BLE] Connected. Discovering services...");
    peripheral
        .discover_services()
        .await
        .map_err(|e| format!("Service discovery failed: {}", e))?;

    Ok(())
}

const MAX_CONNECT_RETRIES: u32 = 2;

async fn connect_and_auth(
    peripheral: &Peripheral,
    status_tx: &mpsc::Sender<BleStatus>,
) -> Result<(Characteristic, bool), String> {
    let mut last_err = String::new();

    for attempt in 0..=MAX_CONNECT_RETRIES {
        if attempt > 0 {
            log_warn!("[BLE] Retry {}/{}...", attempt, MAX_CONNECT_RETRIES);
            tokio::time::sleep(Duration::from_secs(1)).await;
        }

        let _ = status_tx.send(BleStatus::Connecting);

        match connect_peripheral(peripheral).await {
            Ok(_) => {}
            Err(e) => {
                log_warn!("[BLE] Connect attempt failed: {}", e);
                peripheral.disconnect().await.ok();
                last_err = e;
                continue;
            }
        }

        let target_uuid = characteristic_uuid();
        let characteristic = match peripheral
            .characteristics()
            .into_iter()
            .find(|c| c.uuid == target_uuid)
        {
            Some(c) => c,
            None => {
                last_err = "FLOW 8 BLE characteristic not found".to_string();
                log_warn!("[BLE] {}", last_err);
                peripheral.disconnect().await.ok();
                continue;
            }
        };

        log!("[BLE] Characteristic found (properties: {:?}).", characteristic.properties);

        // The official app enables notifications right after discovery: the
        // mixer already sends its identity (0x35) before authentication.
        let subscribed = match peripheral.subscribe(&characteristic).await {
            Ok(_) => {
                log!("[BLE] Notifications enabled (before auth)");
                true
            }
            Err(e) => {
                log_warn!("[BLE] Subscribe before auth failed: {}", e);
                false
            }
        };
        let _ = status_tx.send(BleStatus::Authenticating);

        log!("[BLE] Sending auth key...");
        if let Err(e) = peripheral
            .write(&characteristic, &AUTH_PACKET, WriteType::WithResponse)
            .await
        {
            log_warn!("[BLE] Auth write failed: {}", e);
            peripheral.disconnect().await.ok();
            last_err = format!("Auth write failed: {}", e);
            continue;
        }

        tokio::time::sleep(Duration::from_millis(300)).await;

        log!("[BLE] Sending session start...");
        if let Err(e) = peripheral
            .write(&characteristic, &SESSION_START_PACKET, WriteType::WithResponse)
            .await
        {
            log_warn!("[BLE] Session start write failed: {}", e);
            peripheral.disconnect().await.ok();
            last_err = format!("Session start write failed: {}", e);
            continue;
        }

        tokio::time::sleep(Duration::from_millis(500)).await;

        log!("[BLE] Authenticated and session started");
        return Ok((characteristic, subscribed));
    }

    Err(last_err)
}
fn parse_snapshot_names(payload: &[u8]) -> Vec<Option<String>> {
    let mut names: Vec<Option<String>> = Vec::new();

    let mut pos = 0;

    log_debug!(
        "[BLE] Parsing snapshot payload: {} bytes",
        payload.len()
    );

    while pos < payload.len() && names.len() < 15 {
        let len = payload[pos] as usize;
        pos += 1;

        if len == 0 {
            names.push(None);
        } else if pos + len <= payload.len() {
            match std::str::from_utf8(&payload[pos..pos + len]) {
                Ok(s) => {
                    let trimmed = s.trim();
                    if trimmed.is_empty() {
                        names.push(None);
                    } else {
                        log_debug!("[BLE] Snapshot {}: \"{}\"", names.len() + 1, trimmed);
                        names.push(Some(trimmed.to_string()));
                    }
                }
                Err(_) => {
                    log_debug!(
                        "[BLE] Snapshot {}: invalid UTF-8 ({} bytes)",
                        names.len() + 1,
                        len
                    );
                    names.push(None);
                }
            }
            pos += len;
        } else {
            log_debug!("[BLE] Snapshot parse ended: pos={} + len={} > payload.len()={}", pos - 1, len, payload.len());
            break;
        }
    }

    names
}

// --- Live session -------------------------------------------------------------

use std::sync::atomic::{AtomicBool, Ordering};

static SKIP_PAIRING: AtomicBool = AtomicBool::new(false);
static STOP_REQUESTED: AtomicBool = AtomicBool::new(false);
static SESSION_RUNNING: AtomicBool = AtomicBool::new(false);
static RETRY_NOW: AtomicBool = AtomicBool::new(false);

/// Stops waiting for PAIR APP and continues with control only.
pub fn skip_pairing() {
    SKIP_PAIRING.store(true, Ordering::SeqCst);
}

use super::ble_protocol::{self as proto, FxState, InputState, MixerState, OutputState};

/// Something the mixer reported over Bluetooth.
#[derive(Debug, Clone)]
pub enum BleEvent {
    SnapshotNames(Vec<Option<String>>),
    Meters([u8; 15]),
    Mixer(Box<MixerState>),
    Input(Box<InputState>),
    Output(Box<OutputState>),
    Fx(Box<FxState>),
    /// Level of input `id` on output `dst` (raw level byte).
    Level { id: u8, dst: u8, value: u8 },
    Mute { id: u8, on: bool },
    Solo { id: u8, on: bool },
    Pan { id: u8, value: u8 },
    Gain { id: u8, value: u8 },
    Compressor { id: u8, value: u8 },
    Phantom { id: u8, on: bool },
    Limiter { id: u8, value: u8 },
    /// One EQ band: 4-band on inputs, 9-band on outputs. Raw Q and gain bytes.
    EqBand { id: u8, band: u8, freq: u16, q: u8, value: u8 },
    LowCut { id: u8, on: bool, freq: u16 },
    Label { id: u8, icon: u16, name: String },
    FxSetup { id: u8, values: [u8; 3], routes: [bool; 3] },
    FxTempo(u16),
    /// The output selected on the mixer itself.
    OutputSelected(u8),
    /// A global setting: tag (see `proto::tag`) and its raw data.
    Setting { tag: u8, data: Vec<u8> },
    /// A snapshot was stored, renamed or deleted: the names are read again.
    SnapshotsChanged,
    /// A snapshot was loaded on the mixer: everything may have changed.
    SnapshotLoaded,
}

enum SessionCommand {
    Send(Vec<u8>),
    Disconnect,
}

/// Handle to a running Bluetooth session. Sending never blocks the UI.
pub struct BleConnection {
    tx: tokio::sync::mpsc::UnboundedSender<SessionCommand>,
}

impl BleConnection {
    pub fn send(&self, packet: Vec<u8>) -> Result<(), String> {
        self.tx
            .send(SessionCommand::Send(packet))
            .map_err(|_| "BLE session closed".to_string())
    }
}

pub fn disconnect(conn: &BleConnection) {
    stop_session();
    let _ = conn.tx.send(SessionCommand::Disconnect);
}

fn decode_event(cmd: u8, p: &[u8]) -> Option<BleEvent> {
    let b = |i: usize| p.get(i).copied();
    Some(match cmd {
        proto::CMD_METER_UPDATE => BleEvent::Meters(proto::parse_meters(p)?),
        proto::CMD_MIXER_STATE => BleEvent::Mixer(Box::new(proto::parse_mixer_state(p)?)),
        proto::CMD_INPUT_CHANNEL_STATE => BleEvent::Input(Box::new(proto::parse_input_state(p)?)),
        proto::CMD_OUTPUT_CHANNEL_STATE => BleEvent::Output(Box::new(proto::parse_output_state(p)?)),
        proto::CMD_FX_CHANNEL_STATE => BleEvent::Fx(Box::new(proto::parse_fx_state(p)?)),
        proto::CMD_SNAPSHOT_LIST => BleEvent::SnapshotNames(parse_snapshot_names(p)),
        proto::CMD_CHANNEL_MASTER => BleEvent::Level { id: b(0)?, dst: b(1)?, value: b(2)? },
        proto::CMD_CHANNEL_MUTE => BleEvent::Mute { id: b(0)?, on: b(1)? & 1 != 0 },
        proto::CMD_CHANNEL_SOLO => BleEvent::Solo { id: b(0)?, on: b(1)? & 1 != 0 },
        proto::CMD_CHANNEL_PAN => BleEvent::Pan { id: b(0)?, value: b(1)? },
        proto::CMD_CHANNEL_GAIN => BleEvent::Gain { id: b(0)?, value: b(1)? },
        proto::CMD_CHANNEL_COMPRESSOR => BleEvent::Compressor { id: b(0)?, value: b(1)? },
        proto::CMD_CHANNEL_PHANTOM => BleEvent::Phantom { id: b(0)?, on: b(1)? & 1 != 0 },
        proto::CMD_CHANNEL_LIMITER => BleEvent::Limiter { id: b(0)?, value: b(1)? },
        // id, band, freq u16, q, gain
        proto::CMD_CHANNEL_PEQ | proto::CMD_CHANNEL_GEQ => {
            BleEvent::EqBand { id: b(0)?, band: b(1)?, freq: u16::from_be_bytes([b(2)?, b(3)?]), q: b(4)?, value: b(5)? }
        }
        proto::CMD_CHANNEL_HPF => {
            BleEvent::LowCut { id: b(0)?, on: b(1)? & 1 != 0, freq: u16::from_be_bytes([b(2)?, b(3)?]) }
        }
        proto::CMD_FX_SETUP => {
            let (id, values, routes) = proto::parse_fx_setup(p)?;
            BleEvent::FxSetup { id, values, routes }
        }
        proto::CMD_FX_TEMPO => BleEvent::FxTempo(u16::from_be_bytes([b(0)?, b(1)?])),
        proto::CMD_OUTPUT_SELECT => BleEvent::OutputSelected(b(0)?),
        proto::CMD_SETTING => {
            let len = b(1)? as usize;
            BleEvent::Setting { tag: b(0)?, data: p.get(2..2 + len)?.to_vec() }
        }
        proto::CMD_SNAPSHOT_SAVE | proto::CMD_SNAPSHOT_RENAME | proto::CMD_SNAPSHOT_DELETE => BleEvent::SnapshotsChanged,
        proto::CMD_CHANNEL_LABEL => {
            let (id, icon, name) = proto::parse_label(p)?;
            BleEvent::Label { id, icon, name }
        }
        proto::CMD_SNAPSHOT_LOAD => BleEvent::SnapshotLoaded,
        _ => return None,
    })
}

/// Packets with the same key set the same parameter; only the newest one
/// needs to reach the mixer. Level commands are keyed by channel and output,
/// EQ commands by channel and band.
fn coalesce_key(p: &[u8]) -> Vec<u8> {
    let n = match p.first() {
        Some(&(proto::CMD_CHANNEL_MASTER | proto::CMD_CHANNEL_PEQ | proto::CMD_CHANNEL_GEQ)) => 4,
        // The first byte of a tempo is not an id.
        Some(&proto::CMD_FX_TEMPO) => 2,
        _ => 3,
    };
    if p.len() > n + 1 {
        p[..n].to_vec()
    } else {
        p.to_vec()
    }
}

async fn subscribe(peripheral: &Peripheral, characteristic: &Characteristic) -> Result<(), String> {
    for attempt in 0..3u64 {
        if attempt > 0 {
            tokio::time::sleep(Duration::from_millis(500 * attempt)).await;
        }
        match peripheral.subscribe(characteristic).await {
            Ok(_) => return Ok(()),
            Err(e) => log_warn!("[BLE] Subscribe attempt {}/3: {}", attempt + 1, e),
        }
    }
    Err("Subscribe failed".to_string())
}

async fn run_session(
    status_tx: mpsc::Sender<BleStatus>,
    event_tx: mpsc::Sender<BleEvent>,
    conn_slot: Arc<Mutex<Option<BleConnection>>>,
) -> Result<(), String> {

    let _ = status_tx.send(BleStatus::Scanning);
    let adapter = get_adapter().await?;
    let peripheral = scan_for_flow8(&adapter).await?;
    let result = live_loop(&peripheral, &status_tx, &event_tx, &conn_slot).await;
    if let Ok(mut guard) = conn_slot.lock() {
        *guard = None;
    }
    // Always release the link, or the mixer stays invisible to the next scan.
    peripheral.disconnect().await.ok();
    result
}

/// The open connection used for writes.
enum Link<'a> {
    Btle(&'a Peripheral, Characteristic),
    #[cfg(windows)]
    Win(super::ble_winrt::WinLink),
}

impl Link<'_> {
    async fn write(&self, packet: &[u8]) -> Result<(), String> {
        match self {
            Link::Btle(p, c) => p
                .write(c, packet, WriteType::WithResponse)
                .await
                .map_err(|e| e.to_string()),
            #[cfg(windows)]
            Link::Win(w) => w.write(packet).await,
        }
    }

    async fn is_connected(&self) -> bool {
        match self {
            Link::Btle(p, _) => p.is_connected().await.unwrap_or(false),
            #[cfg(windows)]
            Link::Win(w) => w.is_connected(),
        }
    }
}

/// Generic path: btleplug connects, authenticates and forwards notifications.
async fn connect_btleplug<'a>(
    peripheral: &'a Peripheral,
    status_tx: &mpsc::Sender<BleStatus>,
    raw_tx: tokio::sync::mpsc::UnboundedSender<Vec<u8>>,
) -> Result<(Link<'a>, bool), String> {
    use tokio_stream::StreamExt;

    let (characteristic, mut subscribed) = connect_and_auth(peripheral, status_tx).await?;
    if !subscribed {
        subscribed = subscribe(peripheral, &characteristic).await.is_ok();
    }
    let mut notifications = peripheral
        .notifications()
        .await
        .map_err(|e| format!("Notification stream error: {}", e))?;
    tokio::spawn(async move {
        while let Some(note) = notifications.next().await {
            if raw_tx.send(note.value).is_err() {
                break;
            }
        }
    });
    Ok((Link::Btle(peripheral, characteristic), subscribed))
}

/// Windows path: btleplug only finds the mixer; the link itself uses the Win32
/// GATT API, the only one that delivers this mixer's notifications.
#[cfg(windows)]
async fn connect_windows(
    peripheral: &Peripheral,
    status_tx: &mpsc::Sender<BleStatus>,
    raw_tx: tokio::sync::mpsc::UnboundedSender<Vec<u8>>,
) -> Result<super::ble_winrt::WinLink, String> {
    use super::ble_winrt;

    let _ = status_tx.send(BleStatus::Connecting);
    SKIP_PAIRING.store(false, Ordering::SeqCst);
    let address: u64 = peripheral.address().into();
    let open = || {
        let raw_tx = raw_tx.clone();
        ble_winrt::connect(address, service_uuid(), characteristic_uuid(), move |v| {
            let _ = raw_tx.send(v);
        })
    };
    log!("[BLE/Win32] Connecting...");
    let link = match open().await {
        Ok(link) => link,
        Err(e) if !ble_winrt::is_paired(address).await => {
            // Windows only creates the service device for a paired mixer.
            log_warn!("[BLE/Win32] Not paired with Windows yet ({})", e);
            let _ = status_tx.send(BleStatus::WaitingForPair);
            while !ble_winrt::ensure_paired(address).await {
                if SKIP_PAIRING.load(Ordering::SeqCst) || STOP_REQUESTED.load(Ordering::SeqCst) {
                    return Err("Pairing skipped".into());
                }
                tokio::time::sleep(Duration::from_secs(2)).await;
            }
            open().await?
        }
        Err(e) => return Err(e),
    };

    let _ = status_tx.send(BleStatus::Authenticating);
    let mut asked_to_pair = false;
    loop {
        link.write(&AUTH_PACKET).await.map_err(|e| format!("Auth write failed: {e}"))?;
        for _ in 0..20 {
            if link.handshake_accepted() {
                log!("[BLE/Win32] Mixer accepted the handshake");
                return Ok(link);
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        if SKIP_PAIRING.load(Ordering::SeqCst) || STOP_REQUESTED.load(Ordering::SeqCst) {
            log_warn!("[BLE/Win32] Continuing without the mixer's handshake reply");
            return Ok(link);
        }
        if !link.is_connected() {
            return Err("Mixer disconnected during the handshake".into());
        }
        if !asked_to_pair {
            // An unknown client is only accepted while PAIR APP is on.
            asked_to_pair = true;
            log!("[BLE] No handshake reply; waiting for PAIR APP on the mixer...");
            let _ = status_tx.send(BleStatus::WaitingForPair);
        }
    }
}

async fn live_loop(
    peripheral: &Peripheral,
    status_tx: &mpsc::Sender<BleStatus>,
    event_tx: &mpsc::Sender<BleEvent>,
    conn_slot: &Arc<Mutex<Option<BleConnection>>>,
) -> Result<(), String> {

    // All notifications end up here, whichever link delivered them.
    let (raw_tx, mut raw_rx) = tokio::sync::mpsc::unbounded_channel::<Vec<u8>>();

    #[cfg(windows)]
    let direct = connect_windows(peripheral, status_tx, raw_tx.clone()).await;
    #[cfg(windows)]
    let (link, mut subscribed) = match direct {
        Ok(link) => (Link::Win(link), true),
        Err(e) => {
            log_warn!("[BLE/Win32] Direct link failed ({}), falling back to btleplug", e);
            connect_btleplug(peripheral, status_tx, raw_tx.clone()).await?
        }
    };
    #[cfg(not(windows))]
    let (link, mut subscribed) = connect_btleplug(peripheral, status_tx, raw_tx.clone()).await?;
    if !subscribed {
        log_warn!("[BLE] Notifications not enabled; listening anyway");
    }
    let mut received_any = false;

    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
    if let Ok(mut guard) = conn_slot.lock() {
        *guard = Some(BleConnection { tx: tx.clone() });
    }
    let _ = status_tx.send(BleStatus::Connected);
    log!("[BLE] Live session started");

    // Full state, snapshot names, and the meter stream.
    for packet in [
        proto::get_mixer_state(),
        proto::get_snapshot_list(),
        proto::get_setting(proto::tag::DEVICE_NAME),
        proto::get_setting(proto::tag::CHANNEL_STATES),
        proto::get_setting(proto::tag::LAYER_LINK),
        proto::meter_request(Some(proto::OUT_FX1)),
    ] {
        let _ = tx.send(SessionCommand::Send(packet));
    }

    let mut reassembler = proto::Reassembler::default();
    let mut last_meter = tokio::time::Instant::now();
    let basic_meters = proto::meter_request(None);
    let mut wanted_meters = proto::meter_request(Some(proto::OUT_FX1));
    let mut all_meters = true;
    let mut meters_received = false;
    let mut watchdog = tokio::time::interval(Duration::from_secs(2));

    loop {
        tokio::select! {
            note = raw_rx.recv() => {
                let Some(value) = note else { break };
                if !received_any {
                    received_any = true;
                    log!("[BLE] First notification received from the mixer");
                }
                if let Some((cmd, payload)) = reassembler.push(&value) {
                    if cmd == proto::CMD_METER_UPDATE {
                        last_meter = tokio::time::Instant::now();
                        meters_received = true;
                    } else {
                        log_debug!("[BLE] <- 0x{:02X} {:02X?}", cmd, &payload[..payload.len().min(24)]);
                    }
                    match cmd {
                        proto::CMD_SNAPSHOT_LOAD => {
                            let _ = tx.send(SessionCommand::Send(proto::get_mixer_state()));
                        }
                        proto::CMD_SNAPSHOT_SAVE | proto::CMD_SNAPSHOT_RENAME | proto::CMD_SNAPSHOT_DELETE => {
                            let _ = tx.send(SessionCommand::Send(proto::get_snapshot_list()));
                        }
                        _ => {}
                    }
                    match decode_event(cmd, &payload) {
                        Some(BleEvent::Meters(mut values)) => {
                            if !all_meters {
                                // Not asked for: the mixer fills these with 0 dB.
                                values[12..].fill(0);
                            }
                            let _ = event_tx.send(BleEvent::Meters(values));
                        }
                        Some(ev) => { let _ = event_tx.send(ev); }
                        None if cmd == proto::CMD_MIXER_STATE => {
                            log_warn!("[BLE] Could not decode mixer state ({} bytes)", payload.len());
                        }
                        None => {}
                    }
                }
            }
            command = rx.recv() => {
                // Each write waits for the mixer's response (~100–300 ms), so
                // gather everything queued meanwhile and send only the latest
                // value per parameter: dragging a fader must not replay every
                // intermediate step.
                let mut batch: Vec<Vec<u8>> = Vec::new();
                let mut stop = false;
                let mut next = command;
                loop {
                    match next {
                        Some(SessionCommand::Send(packet)) => {
                            let key = coalesce_key(&packet);
                            batch.retain(|p| coalesce_key(p) != key);
                            batch.push(packet);
                        }
                        Some(SessionCommand::Disconnect) | None => {
                            stop = true;
                            break;
                        }
                    }
                    match rx.try_recv() {
                        Ok(c) => next = Some(c),
                        Err(_) => break,
                    }
                }
                let mut failed = false;
                for packet in batch {
                    log_debug!("[BLE] -> {:02X?}", packet);
                    if packet[0] == proto::CMD_METER_REQUEST && packet != basic_meters {
                        wanted_meters = packet.clone();
                    }
                    if let Err(e) = link.write(&packet).await {
                        log_warn!("[BLE] Write failed: {}", e);
                        failed = true;
                        break;
                    }
                }
                if stop {
                    log!("[BLE] Disconnect requested");
                    break;
                }
                if failed {
                    break;
                }
            }
            _ = watchdog.tick() => {
                subscribed |= received_any;
                if subscribed && last_meter.elapsed() > Duration::from_secs(3) {
                    // Meters also pause while many faders move. Only a mixer that never
                    // sent any may not know those of the monitors and effects.
                    all_meters = meters_received || !all_meters;
                    log_debug!("[BLE] No meters; asking again, all: {}", all_meters);
                    let request = if all_meters { &wanted_meters } else { &basic_meters };
                    let _ = tx.send(SessionCommand::Send(request.clone()));
                    last_meter = tokio::time::Instant::now();
                }
                if !link.is_connected().await {
                    log_warn!("[BLE] Mixer no longer connected");
                    break;
                }
            }
        }
    }

    Ok(())
}

/// Starts a Bluetooth session on its own thread. It keeps running (sending
/// commands, receiving state and meters) until the mixer goes away or
/// `disconnect` is called. While connected, `conn_slot` holds the handle.
pub fn start_session(
    status_tx: mpsc::Sender<BleStatus>,
    event_tx: mpsc::Sender<BleEvent>,
    conn_slot: Arc<Mutex<Option<BleConnection>>>,
) {
    STOP_REQUESTED.store(false, Ordering::SeqCst);
    SESSION_RUNNING.store(true, Ordering::SeqCst);
    std::thread::spawn(move || {
        let rt = match tokio::runtime::Runtime::new() {
            Ok(rt) => rt,
            Err(e) => {
                log_error!("[BLE] Tokio runtime error: {}", e);
                let _ = status_tx.send(BleStatus::Error);
                SESSION_RUNNING.store(false, Ordering::SeqCst);
                return;
            }
        };
        // Reconnect forever (with growing pauses) until the user disconnects:
        // the link drops after pairing, on sleep/wake, or when the mixer is
        // power-cycled.
        let mut attempt = 0usize;
        loop {
            let started = std::time::Instant::now();
            let result = rt.block_on(run_session(status_tx.clone(), event_tx.clone(), conn_slot.clone()));
            if STOP_REQUESTED.load(Ordering::SeqCst) {
                let _ = status_tx.send(BleStatus::Disconnected);
                log!("[BLE] Disconnected");
                break;
            }
            match result {
                Ok(()) => {
                    let _ = status_tx.send(BleStatus::Disconnected);
                    log_warn!("[BLE] Connection lost; reconnecting");
                }
                Err(e) => {
                    let _ = status_tx.send(BleStatus::Error);
                    log_error!("[BLE] Session failed: {}", e);
                }
            }
            if started.elapsed() > Duration::from_secs(60) {
                attempt = 0;
            }
            const PAUSES: [u64; 5] = [1, 3, 5, 10, 20];
            let pause = Duration::from_secs(PAUSES[attempt.min(PAUSES.len() - 1)]);
            attempt += 1;
            let until = std::time::Instant::now() + pause;
            while std::time::Instant::now() < until
                && !STOP_REQUESTED.load(Ordering::SeqCst)
                && !RETRY_NOW.swap(false, Ordering::SeqCst)
            {
                std::thread::sleep(Duration::from_millis(250));
            }
            if STOP_REQUESTED.load(Ordering::SeqCst) {
                let _ = status_tx.send(BleStatus::Disconnected);
                break;
            }
        }
        SESSION_RUNNING.store(false, Ordering::SeqCst);
    });
}

/// True while the session thread (connected or reconnecting) is alive.
pub fn session_running() -> bool {
    SESSION_RUNNING.load(Ordering::SeqCst)
}

/// Skips the current reconnect pause.
pub fn retry_now() {
    RETRY_NOW.store(true, Ordering::SeqCst);
}

/// Stops the session and its reconnect loop.
pub fn stop_session() {
    STOP_REQUESTED.store(true, Ordering::SeqCst);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_same_parameter_is_replaced_in_the_queue() {
        let same = |a: &[u8], b: &[u8]| coalesce_key(a) == coalesce_key(b);
        let eq = |id, band, gain| proto::eq_band(proto::CMD_CHANNEL_PEQ, id, band, 100, 6, gain);
        assert!(same(&eq(0, 1, 10), &eq(0, 1, 20)));
        assert!(!same(&eq(0, 1, 10), &eq(0, 2, 10)));
        assert!(same(&proto::fx_tempo(90), &proto::fx_tempo(300)));
        assert!(!same(&proto::setting(0x0B, &[1]), &proto::setting(0x0C, &[1])));
        assert!(!same(&proto::get_setting(5), &proto::get_setting(0x80)));
        assert!(!same(&proto::snapshot_delete(3), &proto::snapshot_delete(4)));
    }

    #[test]
    fn reads_all_snapshot_names() {
        let mut p = vec![3, b'd', b'o', b'm'];
        p.extend([0; 13]);
        p.extend([4, b'L', b'I', b'V', b'E']);
        let names = parse_snapshot_names(&p);
        assert_eq!(names.len(), 15);
        assert_eq!(names[0].as_deref(), Some("dom"));
        assert_eq!(names[14].as_deref(), Some("LIVE"));
    }

    #[test]
    fn decodes_settings_and_eq() {
        let e = decode_event(proto::CMD_SETTING, &[0x05, 3, b'F', b'L', b'8']);
        assert!(matches!(e, Some(BleEvent::Setting { tag: 5, data }) if data == b"FL8"));
        // This firmware answers the layer link without a value.
        assert!(matches!(decode_event(proto::CMD_SETTING, &[0xB0, 0]), Some(BleEvent::Setting { tag: 0xB0, data }) if data.is_empty()));
        let e = decode_event(proto::CMD_CHANNEL_PEQ, &[0, 1, 0x01, 0x46, 6, 127]);
        assert!(matches!(e, Some(BleEvent::EqBand { id: 0, band: 1, freq: 326, q: 6, value: 127 })));
    }
}
