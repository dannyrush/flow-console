# FLOW Console: Developer Notes

See also the [protocol description](./flow8-midi-implementation.md).

## Build and test

```bash
cargo run
cargo test
cargo clippy --release -- -D warnings
```

`resources/test/` holds the full state of a real FLOW 8 as captured over Bluetooth. The tests decode it.

## Running without a mixer

| Variable | Effect |
|---|---|
| `FLOW8_DEMO=1` | No connection, simulated meters |
| `FLOW8_PAGE` | Start page: `mixer`, `stage`, `channel:N`, `bus:N`, `snapshots`, `routing`, `inputs`, `fx`, `eq`, `sends`, `settings`, or a connection screen: `searching`, `pairing`, `notfound` |
| `FLOW8_MIX` | Layer: `main`, `mon1`, `mon2`, `fx1`, `fx2` |
| `FLOW8_VARIANT` | Other states of a page, separated by commas; see `demo_variant` in `src/main.rs` |
| `FLOW8_DIR` | Folder with preferences for the demo, which otherwise has none |
| `FLOW8_TRAY=1` | Tray icon and single copy in the demo too |

`FLOW8_PAGE`, `FLOW8_MIX` and `FLOW8_VARIANT` only work in the demo. With a mixer, `FLOW8_MIDI_ONLY=1` sends everything over USB MIDI.

## Where things are

| Path | Contents |
|---|---|
| `src/main.rs` | Start, connecting, the update loop, demo mode |
| `src/ble_sync.rs` | Which command each control sends, and applying what the mixer reports |
| `src/extras.rs` | Snapshots, routing, inputs, STAGE layout, preferences |
| `src/autostart.rs` | Start with Windows |
| `src/tray.rs` | Tray icon and the single-copy lock (Windows) |
| `src/service/ble_protocol.rs` | Bluetooth frames, value scales, state records |
| `src/service/ble.rs` | Bluetooth session: scan, connect, reconnect |
| `src/service/ble_winrt.rs` | The Bluetooth link on Windows, through the Win32 GATT functions |
| `src/service/midi.rs`, `midi_mapper.rs` | USB MIDI |
| `src/model/` | State of the mixer, preferences, stored mixes |
| `src/view/` | Pages and controls |

## Files the program writes

`flow8-settings.json` (preferences and STAGE layout), `flow-console.log` and the folder `snapshots` (mixes kept on the computer). They are next to the program, or in `%APPDATA%\FLOW Console` when it was installed. Uninstalling leaves them there.

**Start with Windows** is an entry in `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` that starts the program with `--hidden`.

## Installer and release

With [Inno Setup 6](https://jrsoftware.org/isinfo.php), after `cargo build --release`:

```bash
ISCC installer/flow-console.iss
powershell -ExecutionPolicy Bypass -File installer/portable.ps1
```

The installer and the portable zip are in `target/installer`. Pushing a tag such as `v1.0.0` builds everything on GitHub and makes a release. The version is the one in `Cargo.toml`.
