# BlinkM Sequencer

A desktop app for programming [BlinkM](https://thingm.com/products/blinkm/)
RGB LED devices. Build a 48-step color animation sequence, preview it in real
time, and burn it to the BlinkM's EEPROM so it plays back automatically on
power-up.

Connects to a BlinkM via a [LinkM](https://thingm.com/products/linkm/) USB HID
adapter. No Arduino or serial port required.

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

### Requirements

- A [BlinkM](https://thingm.com/products/blinkm/) RGB LED
- A [LinkM](https://thingm.com/products/linkm/) USB HID host adapter
  (VID `0x20A0`, PID `0x4110`)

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
  linkm-bridge.js      # window.linkm.* API, wraps the Rust commands
src-tauri/
  src/main.rs          # app entry point & Tauri commands
  src/linkm.rs         # LinkM USB HID driver + BlinkM I2C commands
  tauri.conf.json      # window, bundle, and installer config
.github/workflows/
  build.yml            # release builds & codesigning
```

---

## Making a release

1. Bump `version` in `src-tauri/Cargo.toml` (it's the only place), run
   `cargo check` there to update `Cargo.lock`, then commit and push
2. Publish a GitHub release

The [Build workflow](.github/workflows/build.yml) then builds for macOS
(universal), Windows, and Linux, signs the macOS and Windows builds, and
attaches the installers to the release. The build fails if the signatures
aren't valid.

To try out a build without a release, run the workflow by hand from the
Actions tab.

### Codesigning secrets

The workflow needs these GitHub Actions repository secrets:

| Secret | Description |
|---|---|
| `MACOS_CERTIFICATE` | base64 of Developer ID Application `.p12` |
| `MACOS_CERTIFICATE_PWD` | password for that `.p12` |
| `APPLE_ID` | Apple ID email, for notarizing |
| `APPLE_APP_SPECIFIC_PASSWORD` | app-specific password for that Apple ID |
| `APPLE_TEAM_ID` | Apple Developer team ID |
| `AZURE_TENANT_ID` | Azure app registration |
| `AZURE_CLIENT_ID` | Azure app registration |
| `AZURE_CLIENT_SECRET` | Azure app registration |
| `AZURE_TRUSTED_SIGNING_ENDPOINT` | Trusted Signing endpoint URL |
| `AZURE_TRUSTED_SIGNING_ACCOUNT` | Trusted Signing account name |
| `AZURE_TRUSTED_SIGNING_CERT_PROFILE` | certificate profile name |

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

---

## Credits

BlinkM and LinkM are products of [ThingM Corporation](https://thingm.com).
