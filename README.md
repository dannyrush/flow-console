<div align="center">

<img alt="FLOW Console" src="./resources/icon.png" width="64"><br>

# FLOW Console

An unofficial desktop controller for the Behringer FLOW 8 mixer, working over Bluetooth like the FLOW Mix mobile app.

<img alt="The mixer page" src="./resources/screenshots/mixer.png" width="100%">

</div>

## What it does

* **Works over Bluetooth, no cable needed.** The program reads the whole state of the mixer when it connects and follows every change made on the mixer itself.
* **MIXER**: faders, mute, solo, balance and live level meters, with separate layers for MAIN, MON1, MON2, FX1 and FX2. The faders of all outputs can stand next to MAIN, so that every level is on one screen.
* **Outputs**: mute and solo for MAIN, MON1, MON2 and the headphones, and a delay for loudspeakers further away.
* **PHONES**: a fader for the headphone output, which the mobile app does not have.
* **STAGE**: one big knob per channel, arranged the way you like.
* **Channel page**: gain, low cut, compressor, 48 V, phase, 4-band EQ with bands that can be switched off to compare, channel name. Store your own settings, such as "my vocals", and load them onto any channel.
* **Parametric EQ**: a curve for channels and outputs, with points you drag with the mouse or a finger to set frequency, gain and Q.
* **Bus pages**: level, balance, limiter and 9-band EQ for MAIN and the monitors, whose first band can be a low cut; preset, parameters and tap tempo for the effects.
* **Snapshots**: load, save, rename and delete the 15 snapshots in the mixer, and keep any number of mixes on the computer.
* **Stereo pairs**: inputs 1 + 2 and 3 + 4 can move together.
* **Touch screens**: several fingers at once, and a screen lock against accidental touches.
* **Languages**: English, Polish, German, Spanish and French.
* **Setup**: routing, input types and presets, foot switch, output levels, mixer name.
* **System tray** (Windows): closing the window keeps the program running next to the clock. This can be switched off. A click on the icon can show the faders you picked, like the volume of Windows. The program can also start together with Windows.

## Screenshots

| | |
|---|---|
| ![STAGE](./resources/screenshots/stage.png) STAGE | ![Channel page](./resources/screenshots/channel.png) Channel page |
| ![Output page](./resources/screenshots/output.png) Parametric EQ and low cut on MAIN | ![Effects](./resources/screenshots/effects.png) Effects |
| ![Snapshots](./resources/screenshots/snapshots.png) Snapshots | |

## Requirements

* A Behringer FLOW 8. The program has been used with one mixer; other firmware versions may behave differently.
* Windows 10 or 11 with Bluetooth. It also runs on Linux when built from source. The code is written to build on macOS too, but nobody has tried it there.
* The FLOW 8 accepts one Bluetooth control connection at a time, so close the FLOW Mix app on your phone.

A USB cable is optional. When there is one, some controls are sent over it, and the program can be used over USB alone, without meters and without knowing the state of the mixer.

## Installing on Windows

Download **FLOW-Console-Setup** from the [Releases](https://github.com/dannyrush/flow-console/releases) page and run it. It can install just for you, which needs no administrator, or for all users. The installer is not signed, so Windows may warn about an unknown publisher.

**FLOW-Console-Portable** is a zip with the program alone: unpack it anywhere and run it. It keeps its settings in its own folder.

## How to use it

1. Turn on the mixer and start the program.
2. The first time, open the menu on the FLOW 8 and turn on **PAIR APP** when the program asks for it.
3. That is all; the program connects by itself from then on.

More in the **[User Manual](./docs/MANUAL.md)**.

## Building from source

You need [Rust](https://www.rust-lang.org/tools/install) 1.85 or later.

```bash
cargo run --release
```

On Linux, install these first (Debian/Ubuntu names): `libasound2-dev pkg-config libxkbcommon-dev libwayland-dev libdbus-1-dev`.

To look around without a mixer, start the program with the environment variable `FLOW8_DEMO=1`. See the **[Developer Notes](./docs/DEV_MANUAL.md)**.

## Documentation

* **[User Manual](./docs/MANUAL.md)**
* **[Developer Notes](./docs/DEV_MANUAL.md)**
* **[MIDI and Bluetooth protocol](./docs/flow8-midi-implementation.md)**
* [Behringer's own Quick Start Guide and MIDI chart](https://www.behringer.com/behringer/product?modelCode=0603-AEW) are on the manufacturer's page.

## Authors

* This version: **Damian Zbroiński (dannyrush)**
* Based on [FLOW 8 MIDI Controller](https://github.com/abelroes/flow-8-midi) by **Abel Rocha Espinosa**, who wrote the original program and much of the protocol research.

This is a modified version under a new name. Changes made in December 2026 include control, state and meters over Bluetooth, a new interface, the STAGE, routing and input pages, snapshot management, the headphone fader, the system tray icon and the languages.

## Disclaimer

This is not a Behringer product and is not connected with Behringer or Music Tribe. Use it at your own risk; there is no warranty.

## License

[GNU General Public License, version 3](./LICENSE)
