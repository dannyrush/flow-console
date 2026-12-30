# FLOW Console: User Manual

- [1. Connecting](#1-connecting)
- [2. MIXER](#2-mixer)
- [3. STAGE](#3-stage)
- [4. Channel page](#4-channel-page)
- [5. Bus and effect pages](#5-bus-and-effect-pages)
- [6. SETUP](#6-setup)
- [7. Closing the program](#7-closing-the-program)
- [8. Troubleshooting](#8-troubleshooting)

## 1. Connecting

The program works with the mixer over **Bluetooth**. Turn on the mixer, start the program and it connects by itself.

The first time, the mixer has to accept this computer: open the menu on the FLOW 8 and turn on **PAIR APP**. The mixer allows 60 seconds. This is needed once.

> The FLOW 8 accepts **one** Bluetooth control connection at a time. Close the FLOW Mix app on your phone first.

After connecting, the program reads the whole state of the mixer. Changes made on the mixer show up in the program, and the other way round. If the connection is lost, the program keeps trying to restore it. The program reads the mixer; it does not change anything until you do.

**USB is optional.** With a cable connected when the program starts, some controls are sent over USB. If Bluetooth does not work, you can skip it and use USB alone, but then there are no meters and the program does not know how the mixer is set.

The Bluetooth button in the top bar shows the connection: blue is connected, yellow is connecting, red is an error, grey is off. Click it to disconnect or connect.

## 2. MIXER

The tabs at the top choose the layer that the channel faders control: **MAIN**, **MON1**, **MON2**, **FX1** or **FX2**. The fader of that bus is on the right, next to the **PHONES** fader.

On the **MAIN** layer, the button with three faders next to the lock slides out the faders of **MON1**, **MON2**, **FX1** and **FX2**, so that every level is on one screen. It hides them again. While they are open, the meter of USB/BT shows only its left side, because the mixer has no room for more values. While the mixer links MON1 and MON2 as a stereo pair, their two faders move together.

Click a header to open its page: the one above a channel for its settings (it shows the name you gave the channel, or else **MIC**, **COMBO** or **LINE**), the coloured one at the top right for the EQ and limiter of the output or for the effect.

On a touch screen, faders and knobs follow your fingers, several at once. Tap twice to reset a control.

* **MUTE** and **SOLO** below MAIN, MON1 and MON2 switch the output in the mixer. The mixer has neither for the headphones, so there the program does it: MUTE turns the level down and back up, SOLO mutes MAIN, MON1 and MON2 and switches them back on afterwards.
* With **FX1** or **FX2** selected, **MUTE FX** below a channel takes only this effect off the channel: it turns the send down and back up. The channel itself keeps playing. **TAP** below the fader of FX2 sets the tempo of its delays and echoes: tap it in time.
* The lock at the top locks the screen: everything stays visible, nothing reacts to the mouse or to touch. Hold the yellow field at the top left for a second to unlock it.
* Drag a fader to move it. It stops at every step the mixer knows and holds for a moment at 0 dB. The mouse wheel moves it in small steps.
* Click the name of a channel or bus to open its page.
* The meters show the signal of the inputs, MAIN, MON1, MON2, FX1 and FX2. They follow the mixer with a short delay, because the mixer only reports levels a few times per second.
* The thin yellow line next to a meter grows from the top while the compressor of the channel, or the limiter of the output, turns the signal down. It has three steps.
* The lamp above a meter turns red when the signal reaches 0 dB, which is too loud. The mixer reports levels only a few times per second, so very short peaks can be missed.
* An orange dot marks a value the mixer has not reported yet.
* The **PHONES** fader and the knob on the mixer set the same level. The knob counts from the last value set, so the two can end up in different positions.

## 3. STAGE

One big knob per channel for the chosen layer, meant for quick changes during a performance. The coloured line inside the ring is the level meter; the thin yellow line next to it is the compressor, and a red dot means too loud. **EDIT** lets you drag the knobs to where you want them, **GRID ALIGN** puts them back in rows and **DONE** ends editing.

## 4. Channel page

GAIN, LOW CUT, COMP, LEVEL, BALANCE, MUTE, SOLO, the name of the channel and its 4-band EQ.

* **LEVEL** controls the layer chosen in the MIXER, for example LEVEL MON1.
* The name of the channel is shown large, with its number in the black box. Click the name or its pencil to change it. Without a name the number is large, and the name is typed in the black box.
* **48 V** needs a double click, so that it is not switched by accident.
* Drag a point in the EQ to change a band. It rests briefly at 0 dB, like the faders. A double click sets it back to 0 dB.
* **PARAMETRIC** turns the EQ into a curve with a numbered point for each band. Drag a point sideways to change its frequency and up or down to change its gain, with the mouse or a finger. The mouse wheel, or the two yellow handles beside the point, change its Q. Every band can go anywhere from 20 Hz to 20 kHz. The curve is calculated by the program and is a guide to what the mixer does. The first and the last band of a channel are shelves and have no Q.
* Click the number above a band to switch the band off, and again to bring it back. **EQ IS ON** switches the whole EQ off, to compare; until it is on again, nothing in it can be moved. Bands that were off before stay off. The mixer itself only knows 0 dB, so a snapshot saved while a band is off stores it at 0 dB.
* **Ø PHASE** turns the signal upside down.
* **MY SETTINGS…** stores gain, low cut, compressor and EQ under a name and loads them onto any channel. Fader, pan, 48 V and the name of the channel stay as they are.
* **RESET EQ** sets all bands back to where they start. It needs a second click.
* The BT/USB channel has no gain, low cut or compressor, as on the mixer.

## 5. Bus and effect pages

**MAIN**, **MON1** and **MON2**: level, limiter, MUTE, SOLO, a 9-band EQ and a **DELAY** of up to 100 ms for loudspeakers further away. MAIN also has balance. **PARAMETRIC** and **RESET EQ** work here too, and **RESET DELAY** sets the delay back to 0 with a second click.

**FX1** and **FX2**: 16 presets with two parameters. **FX MUTE** mutes both effects. **TAP** sets the tempo of FX 2 and only matters for its delay and echo presets (1–12). Tap at least twice.

The button with the frequency under **band 1** turns that band into a **LOW CUT** from 20 to 600 Hz, and back into a normal band with the values it had. While it is a low cut, only its frequency can be set.

## 6. SETUP

Click the gear.

* **MIXER SNAPSHOTS**: click a slot to load, save, rename or delete it. Overwriting, deleting and RESET need a second click. LAST LOADED marks the snapshot the mixer loaded last. WHAT TO LOAD chooses the parts a snapshot changes. **ON THIS COMPUTER** keeps mixes as files on the computer.
* **ROUTING**: sources for the headphones and monitor outputs, USB audio, and where the effects return to.
* **CONFIGURE INPUTS**: which inputs are used, and starting presets for microphones and instruments. APPLY changes gain, low cut, EQ, compressor and pan. The condenser microphone preset switches on 48 V on inputs 1 and 2.
* **STEREO PAIRS** on the same page couple inputs 1 + 2 and 3 + 4: what you change on one in this program also happens on the other. Faders keep their distance. Pan stays separate, and moves on the mixer itself are not coupled.
* **FX SETTINGS**, **EQ OVERVIEW**, **SENDS OVERVIEW**: all channels at a glance.
* **MIXER SETTINGS**: mixer name, foot switch and output levels.
* **PROGRAM**: language (English, Polish, German, Spanish or French), how this program looks and behaves, the window and the icon next to the clock, new versions, and the log.

## 7. Closing the program

On Windows, closing the window hides the program next to the clock and it stays connected. Click the icon to bring the window back, or right-click it and choose **Exit** to quit. Windows may put the icon behind the **^** arrow.

To make closing the window quit the program, set **Closing the window** to **EXITS** in PROGRAM.

**Faders next to the clock:** with **Click on the tray icon** set to **SHOWS FADERS**, one click on the icon opens a small window with the faders you picked, like the volume of Windows. Pick any number of them: the volume of MAIN, MON1, MON2, FX1, FX2 or PHONES, or the level of a channel in one of these mixes, such as USB/BT in MON1. MUTE below a channel in MAIN mutes the channel everywhere; below a channel in a monitor or an effect it only takes the channel out of that mix. The height can be set too. When there are more faders than the screen is wide, scroll sideways. A click elsewhere, on the icon or ESC closes them. Two clicks open the program, and so does one click while the screen lock is on.

**Start with Windows** in PROGRAM starts the program after you sign in, with only the icon next to the clock. It connects to the mixer by itself.

**New versions:** once a day the program asks GitHub whether a newer release exists and shows a yellow bar with **DOWNLOAD** and **LATER**. It only opens the download page, it installs nothing by itself, and it sends nothing about you or your mixer. To stop it, set **Look for new versions** to **OFF** in PROGRAM.

The program opens again with the size the window had, also when it filled the screen.

Only one copy runs at a time. Starting the program again shows the window that is already open.

## 8. Troubleshooting

**"FLOW 8 not found over Bluetooth"**
Check that the mixer is on and near the computer, and that the FLOW Mix app is closed on every phone and tablet. If that does not help, turn the mixer off and on again.

**It keeps waiting for pairing**
Turn PAIR APP on in the menu of the mixer. If the mixer was paired with this computer before, remove "FLOW 8 LE" from the Bluetooth devices in Windows and try again.

**"Bluetooth is not available"**
Turn on Bluetooth on the computer and start the program again.

**Something else**
PROGRAM → LOG has COPY and SAVE FILE. The log contains the name of your computer, so look through it before you post it anywhere. [Report a problem](https://github.com/dannyrush/flow-console/issues).
