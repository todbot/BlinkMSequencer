# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

## BlinkM Sequencer (Tauri)

A Tauri v2 desktop app for sequencing BlinkM LED colors via a LinkM USB HID
adapter, or an Arduino running `arduino/SerialLinkM` on USB serial. Single track, single BlinkM. Replaced an earlier Electron version
(see git history), which replaced the Processing (Java) original. The user does
git commits manually. See `README.md` for file layout and
`docs/making-releases.md` for the release process.

### Build & Run

```
npm install
npm start                       # tauri dev
npm run dist                    # installer for this OS
cd src-tauri && cargo test
```

### LinkM HID Protocol

Sourced from `~/projects/blinkm/linkM/c_host/linkm-lib.c` and `hiddata.c` — always refer to these files rather than guessing. Key constants:

- VID=`0x20A0`, PID=`0x4110`
- HID Feature Reports: `send_feature_report` = SET_FEATURE, `get_feature_report` = GET_FEATURE
- Report format: `[1, 0xDA, cmd, nsend, nrecv, data...(zero-padded to 17 bytes)]`
  - `buf[0]` = Report ID = 1
  - `buf[1]` = START_BYTE = 0xDA
  - `buf[2]` = command code
  - `buf[3]` = number of bytes to send (I2C addr + payload)
  - `buf[4]` = number of bytes to receive
  - `buf[5..16]` = payload

### Serial (Arduino) Protocol

Same packet as the HID report minus the report ID and padding, at 115200.
Details in `arduino/SerialLinkM/README.md`.

- Host: `[0xDA, cmd, nsend, nrecv, payload...]`
- Arduino always replies `[0xDA, status, data[nrecv]]`, even for writes
- cmd 1 = I2CTRANS, cmd 100 = VERSIONGET (replies `'B','M','C',ver,bus`,
  used to check the chosen port is running the sketch)

### BlinkM I2C Commands (default addr 0x09)

| Command | Byte | Args |
|---|---|---|
| fadeToRGB | `0x63` ('c') | r, g, b |
| stopScript | `0x6F` ('o') | — |
| setFadeSpeed | `0x66` ('f') | speed |
| playScript | `0x70` ('p') | id, reps, pos |
| setScriptLength | `0x4C` ('L') | id, len, reps |
| setBootParams | `0x42` ('B') | 1, 0, reps, fadeSpeed, 0 |
| writeScriptLine | `0x57` ('W') | 0, line, ticks, 0x63, r, g, b |
| readScriptLine  | `0x52` ('R') | 0, line → response: [ticks, cmd, arg1, arg2, arg3] |

### Duration → BlinkM Timing Map

| Duration (s) | ticks | fadeSpeed |
|---|---|---|
| 3 | 1 | 100 |
| 30 | 18 | 25 |
| 120 | 72 | 5 |

### Known Hardware Constraints

- **EEPROM write cycle**: wait 50ms between `write_script_line` calls during burn, and between subsequent burn commands (`set_script_length`, `set_boot_params`, etc.)
- **HID write rate**: sending `fade_to_rgb` faster than ~33Hz crashes the LinkM firmware. Rate-limit to `MIN_SEND_TIME` (30ms) and deduplicate by color in `main.rs`.
- **Playback sendColor**: only send when the playhead crosses a new slice index (not every animation frame). This caps hardware writes to 48 per playback cycle regardless of frame rate.
- **No background polling**: do not poll for device presence. Check only on startup (`blinkm_status`) and when a Connect button is pressed.
- **Serial ports are only opened when the user picks one** via Connect Arduino, never at startup or to search: opening a port resets Uno-style boards (connect waits up to 2.5s for that). Listing ports doesn't open them.

### Architecture Notes

- `src/` is plain JS with no bundler, so uses `withGlobalTauri`. CSP is set in
  `tauri.conf.json`
- BlinkM commands are in `blinkm.rs`, sent over an `Adapter`: `LinkM`
  (`linkm.rs`, HID) or `SerialLink` (`serial.rs`). `BlinkM` is held in a Mutex
  in Tauri state
- `blinkm_connect` (LinkM) is sync, as hidapi on macOS needs the main thread.
  `blinkm_connect_serial` is async and opens the port without holding the lock
- Rust commands return `Result`. `blinkm-bridge.js` turns those into the
  `{ ok, error }` objects `renderer.js` expects
- Transport errors (`TxError::Io`) drop the adapter and emit `blinkm-status`,
  I2C errors (`TxError::Status`) don't
- Cut/copy/paste/undo is a JS keydown handler, not menu accelerators, so that
  text fields keep normal copy & paste
- Playback uses `requestAnimationFrame` + elapsed time (no drift)
- LED fade preview mirrors `ColorPreview.pde`'s ColorFader: step=25 every 25ms
- "Unset" tile color `rgb(55,55,55)` burns to BlinkM as black
- `reps=0` means loop forever in BlinkM; `reps=1` means play once

### Build Notes

- App version lives only in `src-tauri/Cargo.toml`
- `[profile.release.build-override] strip = false` is load-bearing on macOS 27
  with Homebrew rustc
- Homebrew rustc can't build `universal-apple-darwin`, needs rustup. CI does it
- Windows signing only happens via `bundle.windows.signCommand`, with `%1` in
  its args. There's no env var for it. CI generates that config
- CI builds unsigned w/ `tauri build --no-sign`
- Tod's npm config has a 15-day cooldown on new packages (`min-release-age`).
  If `npm install` fails with `ETARGET`, use an older version, don't bypass it.
  Keep the Tauri crates on the same minor version as `@tauri-apps/cli`
