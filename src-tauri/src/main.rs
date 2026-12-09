// SPDX-FileCopyrightText: Copyright (c) 2026 Tod Kurt / ThingM
// SPDX-License-Identifier: GPL-3.0-or-later

// Prevents additional console window on Windows in release builds
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod blinkm;
mod linkm;
mod serial;

use blinkm::{Adapter, BlinkM};
use linkm::LinkM;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use serial::SerialLink;
use std::sync::Mutex;
use std::thread::sleep;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, State};
use tauri_plugin_dialog::DialogExt;

const NUM_SLICES: u8 = 48;

const WEBSITE: &str = "https://blinkm.thingm.com";

// (ticks, fadeSpeed) for durations 3s, 30s, 120s. From BlinkMComm.pde
const FADE_SPEEDS: [(u8, u8); 3] = [(1, 100), (18, 25), (72, 5)];

// Sending faster than ~33 Hz crashes LinkM firmware
const MIN_SEND_TIME: Duration = Duration::from_millis(30);

// EEPROM write cycle time
const EEPROM_WAIT: Duration = Duration::from_millis(50);

type CmdResult<T = ()> = Result<T, String>;

#[derive(Default)]
struct AppState {
    bm: BlinkM,
    last_sent: Option<(Color, Instant)>,
}

type SharedState = Mutex<AppState>;

#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
struct Color {
    r: u8,
    g: u8,
    b: u8,
}

// "unset" tile color, burns as black. Must match DEFAULT_RGB in renderer.js
const UNSET: Color = Color { r: 55, g: 55, b: 55 };
const BLACK: Color = Color { r: 0, g: 0, b: 0 };

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Status {
    connected: bool,
    linkm_present: bool,
}

#[derive(Debug, PartialEq, Serialize)]
struct Script {
    colors: Vec<Color>,
    ticks: u8,
}

fn fade_speed_for_ticks(ticks: u8) -> u8 {
    FADE_SPEEDS
        .iter()
        .find(|(t, _)| *t == ticks)
        .map_or(FADE_SPEEDS[0].1, |(_, speed)| *speed)
}

fn closest_ticks_for_fade_speed(fade_speed: u8) -> u8 {
    FADE_SPEEDS
        .iter()
        .min_by_key(|(_, speed)| speed.abs_diff(fade_speed))
        .map_or(1, |(ticks, _)| *ticks)
}

// Script lines are [ticks, cmd, arg1, arg2, arg3]
fn parse_script(lines: &[[u8; 5]]) -> Script {
    let mut line_ticks = None;
    let mut fade_speed = None;
    let colors = lines
        .iter()
        .map(|&[ticks, cmd, a1, a2, a3]| match cmd {
            b'c' => {
                line_ticks.get_or_insert(ticks);
                Color { r: a1, g: a2, b: a3 }
            }
            b'f' => {
                fade_speed.get_or_insert(a1);
                UNSET
            }
            _ => UNSET,
        })
        .collect();
    let ticks = line_ticks
        .or(fade_speed.map(closest_ticks_for_fade_speed))
        .unwrap_or(1);
    Script { colors, ticks }
}

// Run a BlinkM operation, telling the UI if the adapter went away
fn with_blinkm<T>(
    app: &AppHandle,
    bm: &mut BlinkM,
    op: impl FnOnce(&mut BlinkM) -> CmdResult<T>,
) -> CmdResult<T> {
    let was_connected = bm.is_connected();
    let result = op(bm);
    if was_connected && !bm.is_connected() {
        let _ = app.emit("blinkm-status", "disconnected");
    }
    result
}

fn emit_progress(app: &AppHandle, cur: usize) {
    let _ = app.emit("blinkm-burn-progress", cur);
}

// connect & status enumerate HID devices, so are sync commands to stay on the
// main thread: hidapi on macOS ties device matching to one thread's run loop

fn connect_adapter(state: &SharedState, adapter: Adapter) -> String {
    let mut st = state.lock().unwrap();
    st.bm.connect(adapter);
    st.last_sent = None;
    st.bm.adapter_name().unwrap_or_default()
}

// Returns the adapter name
#[tauri::command]
fn blinkm_connect(state: State<SharedState>) -> CmdResult<String> {
    if let Some(name) = state.lock().unwrap().bm.adapter_name() {
        return Ok(name);
    }
    Ok(connect_adapter(&state, Adapter::LinkM(LinkM::open()?)))
}

#[tauri::command(async)]
fn blinkm_serial_ports() -> CmdResult<Vec<serial::PortInfo>> {
    serial::ports()
}

// Returns the adapter name. Opening can take seconds, so don't hold the lock
#[tauri::command(async)]
fn blinkm_connect_serial(state: State<SharedState>, path: String) -> CmdResult<String> {
    if let Some(name) = state.lock().unwrap().bm.adapter_name() {
        return Ok(name);
    }
    Ok(connect_adapter(&state, Adapter::Serial(SerialLink::open(&path)?)))
}

#[tauri::command]
fn blinkm_disconnect(state: State<SharedState>) {
    state.lock().unwrap().bm.disconnect();
}

#[tauri::command]
fn blinkm_status(state: State<SharedState>) -> Status {
    Status {
        connected: state.lock().unwrap().bm.is_connected(),
        linkm_present: LinkM::present(),
    }
}

#[tauri::command(async)]
fn blinkm_send_color(app: AppHandle, state: State<SharedState>, color: Color) -> CmdResult {
    // if busy w/ upload or download, just drop the preview color
    let Ok(mut st) = state.try_lock() else {
        return Ok(());
    };
    if let Some((last_color, last_time)) = st.last_sent {
        if color == last_color || last_time.elapsed() < MIN_SEND_TIME {
            return Ok(());
        }
    }
    with_blinkm(&app, &mut st.bm, |bm| bm.fade_to_rgb(color.r, color.g, color.b))?;
    st.last_sent = Some((color, Instant::now()));
    Ok(())
}

// Stop current script & set fade speed
#[tauri::command(async)]
fn blinkm_prepare_preview(app: AppHandle, state: State<SharedState>, ticks: u8) -> CmdResult {
    {
        let mut st = state.lock().unwrap();
        if !st.bm.is_connected() {
            return Ok(());
        }
        with_blinkm(&app, &mut st.bm, |bm| bm.stop_script())?;
    }
    // unlocked, so the first preview color isn't dropped by blinkm_send_color
    sleep(Duration::from_millis(40));
    let mut st = state.lock().unwrap();
    with_blinkm(&app, &mut st.bm, |bm| {
        bm.set_fade_speed(fade_speed_for_ticks(ticks))
    })
}

// Write sequence to BlinkM EEPROM
#[tauri::command(async)]
fn blinkm_burn(
    app: AppHandle,
    state: State<SharedState>,
    colors: Vec<Color>,
    ticks: u8,
    repeat: bool,
) -> CmdResult {
    if colors.len() != NUM_SLICES as usize {
        return Err(format!("expected {NUM_SLICES} colors, got {}", colors.len()));
    }
    let fade_speed = fade_speed_for_ticks(ticks);
    let reps = if repeat { 0 } else { 1 };

    let mut st = state.lock().unwrap();
    with_blinkm(&app, &mut st.bm, |bm| {
        for (i, &color) in colors.iter().enumerate() {
            let (c, t) = if color == UNSET { (BLACK, 0) } else { (color, ticks) };
            bm.write_script_line(i as u8, t, c.r, c.g, c.b)?;
            emit_progress(&app, i);
            sleep(EEPROM_WAIT);
        }
        bm.set_script_length(0, NUM_SLICES, reps)?;
        sleep(EEPROM_WAIT);
        bm.set_boot_params(fade_speed, reps)?;
        sleep(EEPROM_WAIT);
        bm.set_fade_speed(fade_speed)?;
        sleep(Duration::from_millis(30));
        bm.play_script(0, reps, 0)?;
        emit_progress(&app, colors.len());
        Ok(())
    })
}

// Read sequence from BlinkM EEPROM
#[tauri::command(async)]
fn blinkm_download(app: AppHandle, state: State<SharedState>) -> CmdResult<Script> {
    let mut st = state.lock().unwrap();
    with_blinkm(&app, &mut st.bm, |bm| {
        bm.stop_script()?;
        sleep(Duration::from_millis(100));
        let mut lines = Vec::new();
        for i in 0..NUM_SLICES {
            lines.push(bm.read_script_line(i)?);
            emit_progress(&app, lines.len());
            sleep(EEPROM_WAIT);
        }
        Ok(parse_script(&lines))
    })
}

// Returns false if user cancelled
#[tauri::command]
async fn seq_save(app: AppHandle, data: Value) -> CmdResult<bool> {
    let file = app
        .dialog()
        .file()
        .set_title("Save Sequence")
        .set_file_name("blinkm-sequence.json")
        .add_filter("BlinkM Sequence", &["json"])
        .blocking_save_file();
    let Some(file) = file else { return Ok(false) };
    let path = file.into_path().map_err(|e| e.to_string())?;
    let text = serde_json::to_string_pretty(&data).map_err(|e| e.to_string())?;
    std::fs::write(path, text).map_err(|e| e.to_string())?;
    Ok(true)
}

// Returns null if user cancelled
#[tauri::command]
async fn seq_open(app: AppHandle) -> CmdResult<Option<Value>> {
    let file = app
        .dialog()
        .file()
        .set_title("Open Sequence")
        .add_filter("BlinkM Sequence", &["json"])
        .blocking_pick_file();
    let Some(file) = file else { return Ok(None) };
    let path = file.into_path().map_err(|e| e.to_string())?;
    let text = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
    let data = serde_json::from_str(&text).map_err(|e| e.to_string())?;
    Ok(Some(data))
}

// In the system browser, not the app's webview
#[tauri::command]
fn open_website() -> CmdResult {
    open::that_detached(WEBSITE).map_err(|e| e.to_string())
}

fn main() {
    // WebKitGTK 2.52 can crash under native Wayland. Must be set before GTK inits
    #[cfg(target_os = "linux")]
    if std::env::var_os("GDK_BACKEND").is_none() {
        std::env::set_var("GDK_BACKEND", "x11");
    }

    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage(SharedState::default())
        .invoke_handler(tauri::generate_handler![
            blinkm_connect,
            blinkm_serial_ports,
            blinkm_connect_serial,
            blinkm_disconnect,
            blinkm_status,
            blinkm_send_color,
            blinkm_prepare_preview,
            blinkm_burn,
            blinkm_download,
            seq_save,
            seq_open,
            open_website,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fade_speeds() {
        assert_eq!(fade_speed_for_ticks(18), 25);
        assert_eq!(fade_speed_for_ticks(99), 100);
        assert_eq!(closest_ticks_for_fade_speed(100), 1);
        assert_eq!(closest_ticks_for_fade_speed(20), 18);
        assert_eq!(closest_ticks_for_fade_speed(1), 72);
    }

    #[test]
    fn script_ticks_come_from_color_lines_first() {
        let script = parse_script(&[[0, b'f', 5, 0, 0], [18, b'c', 1, 2, 3], [0; 5]]);
        assert_eq!(script.ticks, 18);
        assert_eq!(script.colors, [UNSET, Color { r: 1, g: 2, b: 3 }, UNSET]);
    }

    #[test]
    fn script_ticks_fall_back_to_fade_speed() {
        assert_eq!(parse_script(&[[0, b'f', 5, 0, 0]]).ticks, 72);
        assert_eq!(parse_script(&[[0; 5]]).ticks, 1);
    }
}
