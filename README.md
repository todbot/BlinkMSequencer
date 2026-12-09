# BlinkM Sequencer

A desktop app for programming [BlinkM](https://thingm.com/products/blinkm/)
RGB LED devices. Build a 48-step color animation sequence, preview it in real
time, and burn it to the BlinkM's EEPROM so it plays back automatically on
power-up.

Connects to a BlinkM via a [LinkM](https://thingm.com/products/linkm/) USB HID
adapter, or via most any Arduino running the included
[SerialLinkM](arduino/SerialLinkM) sketch.

![BlinkM Sequencer screenshot](docs/screenshot.png)

This is a modern [Tauri](https://tauri.app/)-based rewrite of the original
BlinkMSequencer written in Java / Processing.

---

## Features

- **48-step color timeline** — click or drag to select steps, double-click to
  open the OS color picker, or pick from the swatch palette
- **Cut / Copy / Paste / Undo** of steps, with the usual keyboard shortcuts
- **Live hardware preview** — colors are sent to the BlinkM in real time as
  you edit and during playback
- **Playback** — animated playhead with loop and three speed settings
  (3 s / 30 s / 120 s)
- **Upload to BlinkM** — burns the sequence to EEPROM; BlinkM plays it
  automatically on every power-up
- **Download from BlinkM** — reads the sequence currently stored in EEPROM
  back into the editor
- **Open / Save** — load and save sequences as `.json` files

---

## Install

Download the latest from the
[Releases page](https://github.com/todbot/BlinkMSequencer/releases).

- **Windows**: if you have version 0.2 or earlier, uninstall it first
- **Linux**: the `.deb` and `.rpm` install a udev rule for LinkM. If using the
  AppImage, copy [60-linkm.rules](src-tauri/linux/60-linkm.rules) to
  `/etc/udev/rules.d/`. Either way, re-plug the LinkM afterwards.
  To use an Arduino, add yourself to the `dialout` group
  (`sudo usermod -aG dialout $USER`), then log out and back in.

### Requirements

- A [BlinkM](https://thingm.com/products/blinkm/) RGB LED
- One of:
  - A [LinkM](https://thingm.com/products/linkm/) USB HID host adapter
    (VID `0x20A0`, PID `0x4110`)
  - An Arduino with I2C and USB serial, running
    [SerialLinkM](arduino/SerialLinkM). Click **Connect Arduino** and pick
    its serial port

---

## Development

Install [Rust](https://rustup.rs/), [Node](https://nodejs.org/), and the
[Tauri prerequisites](https://tauri.app/start/prerequisites/) for your OS.
On Linux, also install `libudev-dev`.

```
npm install
npm start         # run in dev mode, right-click -> Inspect for devtools
npm run dist      # build app & installer for this OS
```

To run the tests:

```
cd src-tauri
cargo test
```

### File structure

```
src/                   # UI, plain HTML/CSS/JS with no build step
  index.html
  style.css
  renderer.js          # all UI logic
  color-chooser.js     # swatch / HSB / RGB color picker
  blinkm-bridge.js     # window.blinkm.* API, wraps the Rust commands
src-tauri/
  src/main.rs          # app entry point & Tauri commands
  src/blinkm.rs        # BlinkM I2C commands, over either adapter
  src/linkm.rs         # LinkM USB HID transport
  src/serial.rs        # Arduino USB serial transport
  tauri.conf.json      # window, bundle, and installer config
arduino/SerialLinkM/   # Arduino sketch, USB serial to I2C bridge
arduino/test/          # slm_test.py, tests SerialLinkM w/o the app
.github/workflows/
  build.yml            # release builds & codesigning
```

---

## Sequence file format

Sequences are saved as plain JSON. `duration` is in BlinkM ticks: 1 = 3 s,
18 = 30 s, 72 = 120 s.

```json
{
  "version": 1,
  "duration": 1,
  "loop": true,
  "colors": [
    { "r": 255, "g": 0, "b": 0 },
    { "r": 0, "g": 255, "b": 0 },
    "..."
  ]
}
```

---

## How the hardware protocol works

The LinkM appears as a USB HID device. All communication uses HID Feature
Reports (SET_REPORT / GET_REPORT control transfers). Each report is 17 bytes:

```
buf[0]     = 1       (HID report ID)
buf[1]     = 0xDA    (LinkM start byte)
buf[2]     = cmd     (LinkM command, e.g. 1 = I2C transaction)
buf[3]     = nsend   (bytes to write on I2C bus, including device address)
buf[4]     = nrecv   (bytes to read back from the I2C bus)
buf[5..16] = payload (zero-padded)
```

The LinkM forwards the payload as an I2C transaction to the BlinkM (default
address `0x09`). Protocol details sourced from `linkm-lib.c` and `hiddata.c`
in the [LinkM host library](https://github.com/todbot/linkm).

The Arduino sketch speaks the same packet over USB serial at 115200 baud,
without the report ID and padding, and replies to every packet. See the
[SerialLinkM README](arduino/SerialLinkM/README.md).

---

## Credits

BlinkM and LinkM are products of [ThingM Corporation](https://thingm.com).
