//! Windows-only link to the FLOW 8 through the Win32 GATT API.
//!
//! The mixer's characteristic is notifiable but has no CCCD descriptor
//! (0x2902): it simply starts notifying after authentication. WinRT (and so
//! btleplug) refuses to subscribe without a CCCD (0x80650003, "ATT error 3",
//! produced by Windows itself) and then never delivers the notifications.
//! `BluetoothGATTRegisterEvent` only registers a local listener, like
//! Android's `setCharacteristicNotification`, and does deliver them.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

use uuid::Uuid;
use windows::core::{Ref, GUID};
use windows::Devices::Bluetooth::{
    BluetoothCacheMode, BluetoothConnectionStatus, BluetoothLEDevice,
};
use windows::Foundation::TypedEventHandler;
use windows::Win32::Devices::Bluetooth::{
    BluetoothGATTGetCharacteristics, BluetoothGATTRegisterEvent,
    BluetoothGATTSetCharacteristicValue, BluetoothGATTUnregisterEvent,
    CharacteristicValueChangedEvent, BLUETOOTH_GATT_VALUE_CHANGED_EVENT,
    BLUETOOTH_GATT_VALUE_CHANGED_EVENT_REGISTRATION, BTH_LE_GATT_CHARACTERISTIC,
    BTH_LE_GATT_EVENT_TYPE,
};
use windows::Win32::Foundation::{CloseHandle, GENERIC_READ, GENERIC_WRITE, HANDLE};
use windows::Win32::Storage::FileSystem::{
    CreateFileW, FILE_FLAGS_AND_ATTRIBUTES, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
};

use crate::{log, log_warn};

/// The mixer's reply to a client ID it accepts (0x36, empty payload).
const HANDSHAKE_REPLY: [u8; 3] = [0x36, 0x01, 0x37];

type Sink = Box<dyn Fn(Vec<u8>) + Send>;

/// Receiver of the open session's notifications. A static instead of a
/// callback context pointer: a late callback can never see freed memory.
static SINK: Mutex<Option<Sink>> = Mutex::new(None);
static HANDSHAKE_ACCEPTED: AtomicBool = AtomicBool::new(false);

unsafe extern "system" fn on_gatt_event(
    event_type: BTH_LE_GATT_EVENT_TYPE,
    event: *const core::ffi::c_void,
    _context: *const core::ffi::c_void,
) {
    if event_type != CharacteristicValueChangedEvent || event.is_null() {
        return;
    }
    // SAFETY: for this event type Windows passes a valid
    // BLUETOOTH_GATT_VALUE_CHANGED_EVENT for the duration of the call.
    let data = unsafe {
        let event = &*(event as *const BLUETOOTH_GATT_VALUE_CHANGED_EVENT);
        if event.CharacteristicValue.is_null() {
            return;
        }
        let value = event.CharacteristicValue;
        let len = (*value).DataSize as usize;
        std::slice::from_raw_parts(std::ptr::addr_of!((*value).Data) as *const u8, len).to_vec()
    };
    if data == HANDSHAKE_REPLY {
        HANDSHAKE_ACCEPTED.store(true, Ordering::SeqCst);
    }
    if let Ok(guard) = SINK.lock() {
        if let Some(sink) = guard.as_ref() {
            sink(data);
        }
    }
}

/// Owned handle to the mixer's GATT service. Kept as an integer so it can be
/// moved to the blocking thread pool for writes.
struct ServiceHandle(isize);

impl ServiceHandle {
    fn raw(&self) -> HANDLE {
        HANDLE(self.0 as *mut core::ffi::c_void)
    }
}

impl Drop for ServiceHandle {
    fn drop(&mut self) {
        // SAFETY: the handle came from CreateFileW and is closed only here.
        let _ = unsafe { CloseHandle(self.raw()) };
    }
}

/// One open session with the mixer's control characteristic.
pub struct WinLink {
    device: BluetoothLEDevice,
    service: std::sync::Arc<ServiceHandle>,
    characteristic: BTH_LE_GATT_CHARACTERISTIC,
    event: isize,
}

impl Drop for WinLink {
    fn drop(&mut self) {
        // SAFETY: `event` came from BluetoothGATTRegisterEvent.
        let _ = unsafe { BluetoothGATTUnregisterEvent(self.event, 0) };
        if let Ok(mut sink) = SINK.lock() {
            *sink = None;
        }
        let _ = self.device.Close();
    }
}

/// Connects to the mixer and delivers every notification to `on_value`.
pub async fn connect(
    address: u64,
    service: Uuid,
    characteristic: Uuid,
    on_value: impl Fn(Vec<u8>) + Send + 'static,
) -> Result<WinLink, String> {
    let err = |what: &str, e: windows::core::Error| format!("{what}: {e}");
    let device = BluetoothLEDevice::FromBluetoothAddressAsync(address)
        .map_err(|e| err("device", e))?
        .await
        .map_err(|e| err("device", e))?;

    // The uncached lookup makes Windows connect; the service ID is also the
    // path of the device that the Win32 API opens.
    let services = device
        .GetGattServicesForUuidWithCacheModeAsync(
            GUID::from_u128(service.as_u128()),
            BluetoothCacheMode::Uncached,
        )
        .map_err(|e| err("services", e))?
        .await
        .map_err(|e| err("services", e))?;
    let svc = services
        .Services()
        .and_then(|l| l.GetAt(0))
        .map_err(|_| format!("service lookup: status {:?}", services.Status()))?;
    let path = svc.DeviceId().map_err(|e| err("service id", e))?;
    // WinRT must let go of the service before Win32 opens it.
    let _ = svc.Close();
    drop(svc);

    // SAFETY: plain Win32 calls on valid, live arguments.
    let handle = unsafe {
        CreateFileW(
            &path,
            (GENERIC_READ | GENERIC_WRITE).0,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            None,
            OPEN_EXISTING,
            FILE_FLAGS_AND_ATTRIBUTES(0),
            None,
        )
    }
    .map_err(|e| err("open service", e))?;
    let handle = std::sync::Arc::new(ServiceHandle(handle.0 as isize));

    let mut list = [BTH_LE_GATT_CHARACTERISTIC::default(); 16];
    let mut count = 0u16;
    unsafe { BluetoothGATTGetCharacteristics(handle.raw(), None, Some(&mut list), &mut count, 0) }
        .map_err(|e| err("characteristics", e))?;
    let wanted = GUID::from_u128(characteristic.as_u128());
    let chr = list[..(count as usize).min(list.len())]
        .iter()
        .copied()
        // SAFETY: the union member read is the one IsShortUuid selects.
        .find(|c| !c.CharacteristicUuid.IsShortUuid && unsafe { c.CharacteristicUuid.Value.LongUuid } == wanted)
        .ok_or("characteristic not available")?;

    HANDSHAKE_ACCEPTED.store(false, Ordering::SeqCst);
    if let Ok(mut sink) = SINK.lock() {
        *sink = Some(Box::new(on_value));
    }
    let registration = BLUETOOTH_GATT_VALUE_CHANGED_EVENT_REGISTRATION {
        NumCharacteristics: 1,
        Characteristics: [chr],
    };
    let mut event = 0isize;
    unsafe {
        BluetoothGATTRegisterEvent(
            handle.raw(),
            CharacteristicValueChangedEvent,
            &registration as *const _ as *const core::ffi::c_void,
            Some(on_gatt_event),
            None,
            &mut event,
            0,
        )
    }
    .map_err(|e| err("register for notifications", e))?;
    log!("[BLE/Win32] Listening for notifications (value handle 0x{:04X})", chr.CharacteristicValueHandle);
    Ok(WinLink { device, service: handle, characteristic: chr, event })
}

impl WinLink {
    pub fn is_connected(&self) -> bool {
        self.device
            .ConnectionStatus()
            .map(|s| s == BluetoothConnectionStatus::Connected)
            .unwrap_or(false)
    }

    /// True once the mixer has accepted our client ID.
    pub fn handshake_accepted(&self) -> bool {
        HANDSHAKE_ACCEPTED.load(Ordering::SeqCst)
    }

    /// Writes with response. The call blocks for the round trip (~100 ms), so
    /// it runs on the blocking pool.
    pub async fn write(&self, bytes: &[u8]) -> Result<(), String> {
        let service = self.service.clone();
        let chr = self.characteristic;
        // BTH_LE_GATT_CHARACTERISTIC_VALUE: u32 size, then the bytes. Built
        // from u32s for its alignment.
        let mut value = vec![0u32; 1 + bytes.len().div_ceil(4).max(1)];
        value[0] = bytes.len() as u32;
        for (i, chunk) in bytes.chunks(4).enumerate() {
            let mut word = [0u8; 4];
            word[..chunk.len()].copy_from_slice(chunk);
            value[1 + i] = u32::from_ne_bytes(word);
        }
        tokio::task::spawn_blocking(move || {
            // SAFETY: `value` has the layout described above and outlives the call.
            unsafe {
                BluetoothGATTSetCharacteristicValue(
                    service.raw(),
                    &chr,
                    value.as_ptr() as *const _,
                    None,
                    0,
                )
            }
            .map_err(|e| e.to_string())
        })
        .await
        .map_err(|e| e.to_string())?
    }
}

pub async fn is_paired(address: u64) -> bool {
    let Ok(op) = BluetoothLEDevice::FromBluetoothAddressAsync(address) else { return false };
    let Ok(device) = op.await else { return false };
    device
        .DeviceInformation()
        .and_then(|i| i.Pairing())
        .and_then(|p| p.IsPaired())
        .unwrap_or(false)
}

/// Pairs (bonds) Windows with the mixer, so Windows creates the service device
/// that [`connect`] opens. The mixer accepts this while PAIR APP is active.
/// Returns true when the device is paired afterwards.
pub async fn ensure_paired(address: u64) -> bool {
    use windows::Devices::Enumeration::{
        DeviceInformationCustomPairing, DevicePairingKinds, DevicePairingProtectionLevel,
        DevicePairingRequestedEventArgs, DevicePairingResultStatus,
    };

    let device = match BluetoothLEDevice::FromBluetoothAddressAsync(address) {
        Ok(op) => match op.await {
            Ok(d) => d,
            Err(e) => {
                log_warn!("[BLE/WinRT] Pairing: device error {}", e);
                return false;
            }
        },
        Err(e) => {
            log_warn!("[BLE/WinRT] Pairing: device error {}", e);
            return false;
        }
    };
    let Ok(pairing) = device.DeviceInformation().and_then(|i| i.Pairing()) else {
        log_warn!("[BLE/WinRT] Pairing info unavailable");
        return false;
    };
    if pairing.IsPaired().unwrap_or(false) {
        log!("[BLE/WinRT] Already paired");
        return true;
    }
    log!(
        "[BLE/WinRT] Pairing with mixer (can pair: {:?}, protection {:?})...",
        pairing.CanPair(),
        pairing.ProtectionLevel().map(|p| p.0)
    );
    let Ok(custom) = pairing.Custom() else { return false };
    let handler = TypedEventHandler::new(
        |_: Ref<DeviceInformationCustomPairing>, args: Ref<DevicePairingRequestedEventArgs>| {
            if let Ok(args) = args.ok() {
                log!("[BLE/WinRT] Pairing request kind {:?}", args.PairingKind().map(|k| k.0));
                args.Accept()?;
            }
            Ok(())
        },
    );
    let Ok(token) = custom.PairingRequested(&handler) else { return false };
    let kinds = DevicePairingKinds::ConfirmOnly | DevicePairingKinds::ConfirmPinMatch | DevicePairingKinds::DisplayPin;
    let mut paired = false;
    for level in [DevicePairingProtectionLevel::Encryption, DevicePairingProtectionLevel::None] {
        match custom.PairWithProtectionLevelAsync(kinds, level) {
            Ok(op) => match op.await {
                Ok(result) => {
                    let status = result.Status().unwrap_or(DevicePairingResultStatus::Failed);
                    log!("[BLE/WinRT] Pairing result ({:?}): {:?}", level, status);
                    if status == DevicePairingResultStatus::Paired
                        || status == DevicePairingResultStatus::AlreadyPaired
                    {
                        paired = true;
                        break;
                    }
                }
                Err(e) => log_warn!("[BLE/WinRT] Pairing failed: {}", e),
            },
            Err(e) => log_warn!("[BLE/WinRT] Pairing failed: {}", e),
        }
    }
    let _ = custom.RemovePairingRequested(token);
    paired
}
