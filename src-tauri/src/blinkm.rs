// SPDX-FileCopyrightText: Copyright (c) 2026 Tod Kurt / ThingM
// SPDX-License-Identifier: GPL-3.0-or-later
//
// BlinkM I2C command set, over a LinkM or a serial adapter

use crate::linkm::LinkM;
use crate::serial::SerialLink;

// LinkM protocol, shared by both adapters. See linkm-lib.h
pub const START_BYTE: u8 = 0xDA;
pub const CMD_I2CTRANS: u8 = 1;
pub const CMD_VERSIONGET: u8 = 100;

const BLINKM_ADDR: u8 = 0x09;

pub enum TxError {
    /// Adapter unplugged or wedged, needs a reconnect
    Io(String),
    /// Adapter reported an error, usually the BlinkM didn't answer
    Status(u8),
}

pub enum Adapter {
    LinkM(LinkM),
    Serial(SerialLink),
}

impl Adapter {
    fn transact(&mut self, packet: &[u8], nrecv: usize) -> Result<Vec<u8>, TxError> {
        match self {
            Adapter::LinkM(a) => a.transact(packet, nrecv),
            Adapter::Serial(a) => a.transact(packet, nrecv),
        }
    }

    fn name(&self) -> String {
        match self {
            Adapter::LinkM(_) => "LinkM".into(),
            Adapter::Serial(a) => format!("Arduino ({})", a.name()),
        }
    }
}

#[derive(Default)]
pub struct BlinkM {
    adapter: Option<Adapter>,
}

impl BlinkM {
    pub fn is_connected(&self) -> bool {
        self.adapter.is_some()
    }

    pub fn adapter_name(&self) -> Option<String> {
        self.adapter.as_ref().map(Adapter::name)
    }

    pub fn connect(&mut self, adapter: Adapter) {
        self.adapter = Some(adapter);
    }

    pub fn disconnect(&mut self) {
        self.adapter = None;
    }

    /// Send I2C bytes to BlinkM and read back N bytes
    fn i2c<const N: usize>(&mut self, bytes: &[u8]) -> Result<[u8; N], String> {
        let adapter = self.adapter.as_mut().ok_or("Not connected")?;
        match adapter.transact(&i2c_packet(bytes, N), N) {
            Ok(resp) => {
                let mut data = [0; N];
                data.copy_from_slice(&resp[..N]);
                Ok(data)
            }
            Err(TxError::Status(code)) => Err(format!("BlinkM I2C error code: {code}")),
            Err(TxError::Io(e)) => {
                self.disconnect();
                Err(e)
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

/// [START_BYTE, cmd, nsend, nrecv, payload...]
pub fn packet(cmd: u8, payload: &[u8], nrecv: usize) -> Vec<u8> {
    let mut p = vec![START_BYTE, cmd, payload.len() as u8, nrecv as u8];
    p.extend_from_slice(payload);
    p
}

pub fn i2c_packet(bytes: &[u8], nrecv: usize) -> Vec<u8> {
    let mut payload = vec![BLINKM_ADDR];
    payload.extend_from_slice(bytes);
    packet(CMD_I2CTRANS, &payload, nrecv)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn packet_layout() {
        assert_eq!(i2c_packet(&[b'R', 0, 7], 5), [0xDA, 1, 4, 5, 9, b'R', 0, 7]);
        assert_eq!(packet(CMD_VERSIONGET, &[], 5), [0xDA, 100, 0, 5]);
    }

    #[test]
    fn boot_params_order() {
        assert_eq!(boot_params(25, 0), [0x42, 1, 0, 0, 25, 0]);
        assert_eq!(boot_params(25, 1), [0x42, 1, 0, 1, 25, 0]);
    }
}
