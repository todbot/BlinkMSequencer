// SPDX-FileCopyrightText: Copyright (c) 2026 Tod Kurt / ThingM
// SPDX-License-Identifier: GPL-3.0-or-later

// Prevents additional console window on Windows in release builds
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod linkm;

use linkm::LinkM;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::sync::Mutex;
use std::thread::sleep;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, State};
use tauri_plugin_dialog::DialogExt;

const NUM_SLICES: u8 = 48;

// (ticks, fadeSpeed) for durations 3s, 30s, 120s. From BlinkMComm.pde
const FADE_SPEEDS: [(u8, u8); 3] = [(1, 100), (18, 25), (72, 5)];

// Sending faster than ~33 Hz crashes LinkM firmware
const MIN_SEND_TIME: Duration = Duration::from_millis(30);

// EEPROM write cycle time
const EEPROM_WAIT: Duration = Duration::from_millis(50);

type CmdResult<T = ()> = Result<T, String>;

#[derive(Default)]
struct AppState {
    lm: LinkM,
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
struct Status {
    connected: bool,
    #[serde(rename = "devicePresent")]
    device_present: bool,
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

// Run a LinkM operation, telling the UI if the device went away
fn with_linkm<T>(
    app: &AppHandle,
    lm: &mut LinkM,
    op: impl FnOnce(&mut LinkM) -> CmdResult<T>,
) -> CmdResult<T> {
    let was_connected = lm.is_connected();
    let result = op(lm);
    if was_connected && !lm.is_connected() {
        let _ = app.emit("linkm-status", "disconnected");
    }
    result
}

fn emit_progress(app: &AppHandle, cur: usize) {
    let _ = app.emit("linkm-burn-progress", cur);
}

// connect & status enumerate HID devices, so are sync commands to stay on the
// main thread: hidapi on macOS ties device matching to one thread's run loop

#[tauri::command]
fn linkm_connect(state: State<SharedState>) -> CmdResult {
    let mut st = state.lock().unwrap();
    st.last_sent = None;
    st.lm.connect()
}

#[tauri::command]
fn linkm_disconnect(state: State<SharedState>) {
    state.lock().unwrap().lm.disconnect();
}

#[tauri::command]
fn linkm_status(state: State<SharedState>) -> Status {
    Status {
        connected: state.lock().unwrap().lm.is_connected(),
        device_present: LinkM::device_present(),
    }
}

#[tauri::command(async)]
fn linkm_send_color(app: AppHandle, state: State<SharedState>, color: Color) -> CmdResult {
    // if LinkM is busy w/ upload or download, just drop the preview color
    let Ok(mut st) = state.try_lock() else {
        return Ok(());
    };
    if let Some((last_color, last_time)) = st.last_sent {
        if color == last_color || last_time.elapsed() < MIN_SEND_TIME {
            return Ok(());
        }
    }
    with_linkm(&app, &mut st.lm, |lm| lm.fade_to_rgb(color.r, color.g, color.b))?;
    st.last_sent = Some((color, Instant::now()));
    Ok(())
}

// Stop current script & set fade speed
#[tauri::command(async)]
fn linkm_prepare_preview(app: AppHandle, state: State<SharedState>, ticks: u8) -> CmdResult {
    {
        let mut st = state.lock().unwrap();
        if !st.lm.is_connected() {
            return Ok(());
        }
        with_linkm(&app, &mut st.lm, |lm| lm.stop_script())?;
    }
    // unlocked, so the first preview color isn't dropped by linkm_send_color
    sleep(Duration::from_millis(40));
    let mut st = state.lock().unwrap();
    with_linkm(&app, &mut st.lm, |lm| {
        lm.set_fade_speed(fade_speed_for_ticks(ticks))
    })
}

// Write sequence to BlinkM EEPROM
#[tauri::command(async)]
fn linkm_burn(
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
    with_linkm(&app, &mut st.lm, |lm| {
        for (i, &color) in colors.iter().enumerate() {
            let (c, t) = if color == UNSET { (BLACK, 0) } else { (color, ticks) };
            lm.write_script_line(i as u8, t, c.r, c.g, c.b)?;
            emit_progress(&app, i);
            sleep(EEPROM_WAIT);
        }
        lm.set_script_length(0, NUM_SLICES, reps)?;
        sleep(EEPROM_WAIT);
        lm.set_boot_params(fade_speed, reps)?;
        sleep(EEPROM_WAIT);
        lm.set_fade_speed(fade_speed)?;
        sleep(Duration::from_millis(30));
        lm.play_script(0, reps, 0)?;
        emit_progress(&app, colors.len());
        Ok(())
    })
}

// Read sequence from BlinkM EEPROM
#[tauri::command(async)]
fn linkm_download(app: AppHandle, state: State<SharedState>) -> CmdResult<Script> {
    let mut st = state.lock().unwrap();
    with_linkm(&app, &mut st.lm, |lm| {
        lm.stop_script()?;
        sleep(Duration::from_millis(100));
        let mut lines = Vec::new();
        for i in 0..NUM_SLICES {
            lines.push(lm.read_script_line(i)?);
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
            linkm_connect,
            linkm_disconnect,
            linkm_status,
            linkm_send_color,
            linkm_prepare_preview,
            linkm_burn,
            linkm_download,
            seq_save,
            seq_open,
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
