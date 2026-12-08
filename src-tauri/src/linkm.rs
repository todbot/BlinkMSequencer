// SPDX-FileCopyrightText: Copyright (c) 2026 Tod Kurt / ThingM
// SPDX-License-Identifier: GPL-3.0-or-later
//
// LinkM USB HID driver + BlinkM I2C command set
// Protocol source: linkm-lib.c / hiddata.c (ThingM)

use hidapi::{HidApi, HidDevice, HidError};
use std::thread;
use std::time::Duration;

const LINKM_VID: u16 = 0x20A0;
const LINKM_PID: u16 = 0x4110;

const REPORT_ID: u8 = 1;
const START_BYTE: u8 = 0xDA;
const REPORT1_SIZE: usize = 17; // must match firmware usbconfig.h

const CMD_I2CTRANS: u8 = 1; // I2C read/write transaction

const BLINKM_ADDR: u8 = 0x09;

#[derive(Default)]
pub struct LinkM {
    device: Option<HidDevice>,
}

impl LinkM {
    pub fn is_connected(&self) -> bool {
        self.device.is_some()
    }

    pub fn device_present() -> bool {
        HidApi::new().is_ok_and(|api| {
            api.device_list()
                .any(|d| d.vendor_id() == LINKM_VID && d.product_id() == LINKM_PID)
        })
    }

    /// Opens the first found LinkM
    pub fn connect(&mut self) -> Result<(), String> {
        if self.is_connected() {
            return Ok(());
        }
        if !Self::device_present() {
            return Err("No LinkM device found".into());
        }
        let api = HidApi::new().map_err(|e| e.to_string())?;
        let device = api.open(LINKM_VID, LINKM_PID).map_err(|e| e.to_string())?;
        self.device = Some(device);
        Ok(())
    }

    pub fn disconnect(&mut self) {
        self.device = None;
    }

    // ── HID transport ────────────────────────────────────────────────────────

    /// Send I2C bytes to BlinkM and read back N bytes
    fn i2c<const N: usize>(&mut self, bytes: &[u8]) -> Result<[u8; N], String> {
        let dev = self.device.as_ref().ok_or("LinkM not connected")?;
        match transact(dev, &make_report(bytes, N), N) {
            Ok(resp) => {
                // resp[0] = reportId, resp[1] = LinkM error code, resp[2..] = data
                if resp[1] != 0 {
                    return Err(format!("LinkM error code: {}", resp[1]));
                }
                let mut data = [0; N];
                data.copy_from_slice(&resp[2..2 + N]);
                Ok(data)
            }
            Err(e) => {
                // HID errors mean unplugged or wedged, either way needs a reconnect
                self.disconnect();
                Err(format!("LinkM USB error: {e}"))
            }
        }
    }

    fn i2c_write(&mut self, bytes: &[u8]) -> Result<(), String> {
        self.i2c::<0>(bytes).map(|_| ())
    }

    // ── BlinkM I2C command set (BlinkM datasheet) ────────────────────────────

    pub fn fade_to_rgb(&mut self, r: u8, g: u8, b: u8) -> Result<(), String> {
        self.i2c_write(&[b'c', r, g, b])
    }

    pub fn stop_script(&mut self) -> Result<(), String> {
        self.i2c_write(b"o")
    }

    /// speed: 1=slow ... 255=instant
    pub fn set_fade_speed(&mut self, speed: u8) -> Result<(), String> {
        self.i2c_write(&[b'f', speed])
    }

    /// reps=0 loops forever
    pub fn play_script(&mut self, id: u8, reps: u8, pos: u8) -> Result<(), String> {
        self.i2c_write(&[b'p', id, reps, pos])
    }

    pub fn set_script_length(&mut self, id: u8, len: u8, reps: u8) -> Result<(), String> {
        self.i2c_write(&[b'L', id, len, reps])
    }

    /// Play script 0 on power-up
    pub fn set_boot_params(&mut self, fade_speed: u8, reps: u8) -> Result<(), String> {
        self.i2c_write(&boot_params(fade_speed, reps))
    }

    /// Write a fadeToRGB line to script 0
    pub fn write_script_line(
        &mut self,
        line: u8,
        ticks: u8,
        r: u8,
        g: u8,
        b: u8,
    ) -> Result<(), String> {
        self.i2c_write(&[b'W', 0, line, ticks, b'c', r, g, b])
    }

    /// Returns [ticks, cmd, arg1, arg2, arg3]
    pub fn read_script_line(&mut self, line: u8) -> Result<[u8; 5], String> {
        self.i2c(&[b'R', 0, line])
    }
}

// 'B', mode, script_id, reps, fade_speed, time_adjust
fn boot_params(fade_speed: u8, reps: u8) -> [u8; 6] {
    [b'B', 1, 0, reps, fade_speed, 0]
}

// [REPORT_ID, START_BYTE, cmd, nsend, nrecv, payload...], zero-padded
fn make_report(bytes: &[u8], recv_len: usize) -> [u8; REPORT1_SIZE] {
    let mut buf = [0u8; REPORT1_SIZE];
    buf[..6].copy_from_slice(&[
        REPORT_ID,
        START_BYTE,
        CMD_I2CTRANS,
        bytes.len() as u8 + 1, // +1 for I2C addr
        recv_len as u8,
        BLINKM_ADDR,
    ]);
    buf[6..6 + bytes.len()].copy_from_slice(bytes);
    buf
}

fn transact(
    dev: &HidDevice,
    report: &[u8],
    recv_len: usize,
) -> Result<[u8; REPORT1_SIZE], HidError> {
    let mut resp = [0u8; REPORT1_SIZE];
    dev.send_feature_report(report)?;
    if recv_len > 0 {
        // linkm-lib.c waits ~50ms before reading response
        thread::sleep(Duration::from_millis(60));
        resp[0] = REPORT_ID;
        dev.get_feature_report(&mut resp)?;
    }
    Ok(resp)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn report_layout() {
        assert_eq!(
            make_report(&[b'R', 0, 7], 5),
            [1, 0xDA, 1, 4, 5, 9, b'R', 0, 7, 0, 0, 0, 0, 0, 0, 0, 0]
        );
    }

    #[test]
    fn boot_params_order() {
        assert_eq!(boot_params(25, 0), [0x42, 1, 0, 0, 25, 0]);
        assert_eq!(boot_params(25, 1), [0x42, 1, 0, 1, 25, 0]);
    }
}
