// SPDX-FileCopyrightText: Copyright (c) 2026 Tod Kurt / ThingM
// SPDX-License-Identifier: GPL-3.0-or-later
//
// USB serial transport, for an Arduino running arduino/SerialLinkM

use crate::blinkm::{packet, TxError, CMD_VERSIONGET, START_BYTE};
use serde::Serialize;
use serialport::{ClearBuffer, SerialPort, SerialPortType};
use std::io::{self, Read, Write};
use std::time::{Duration, Instant};

const BAUD: u32 = 115200;
const READ_TIMEOUT: Duration = Duration::from_millis(250);
// Uno-style boards reset on open, then sit in the bootloader for a bit
const PROBE_TIME: Duration = Duration::from_millis(2500);
const MAX_JUNK: usize = 64;
const MAGIC: &[u8] = b"BMC";

pub struct SerialLink {
    port: Box<dyn SerialPort>,
    name: String,
}

#[derive(Serialize)]
pub struct PortInfo {
    path: String,
    label: String,
}

/// USB serial ports, w/o opening them
pub fn ports() -> Result<Vec<PortInfo>, String> {
    let ports = serialport::available_ports().map_err(|e| e.to_string())?;
    Ok(ports
        .into_iter()
        // macOS lists ports as both cu.* & tty.*, and tty.* can block on open
        .filter(|p| !p.port_name.starts_with("/dev/tty."))
        .filter_map(|p| match p.port_type {
            SerialPortType::UsbPort(usb) => {
                let desc = usb
                    .product
                    .or(usb.manufacturer)
                    .unwrap_or_else(|| format!("{:04x}:{:04x}", usb.vid, usb.pid));
                let label = format!("{} ({desc})", short_name(&p.port_name));
                Some(PortInfo { path: p.port_name, label })
            }
            _ => None,
        })
        .collect())
}

impl SerialLink {
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Opens port & checks that it's running SerialLinkM
    pub fn open(path: &str) -> Result<Self, String> {
        let port = serialport::new(path, BAUD)
            .timeout(READ_TIMEOUT)
            .dtr_on_open(true) // some native USB boards won't send without it
            .open()
            .map_err(|e| format!("{}: {e}", short_name(path)))?;
        let mut link = Self { port, name: short_name(path) };
        let start = Instant::now();
        while start.elapsed() < PROBE_TIME {
            let _ = link.port.clear(ClearBuffer::Input);
            let ping = packet(CMD_VERSIONGET, &[], 5);
            link.port.write_all(&ping).map_err(|e| e.to_string())?;
            if let Ok(resp) = read_reply(&mut link.port, 5) {
                if resp.starts_with(MAGIC) {
                    return Ok(link);
                }
                break;
            }
        }
        Err(format!("SerialLinkM not found on {}", link.name))
    }

    pub fn transact(&mut self, packet: &[u8], nrecv: usize) -> Result<Vec<u8>, TxError> {
        self.port.write_all(packet).map_err(io_err)?;
        read_reply(&mut self.port, nrecv)
    }
}

// Reply is [START_BYTE, status, data[nrecv]], maybe after junk like boot messages
fn read_reply(r: &mut impl Read, nrecv: usize) -> Result<Vec<u8>, TxError> {
    let mut b = [0u8];
    for _ in 0..=MAX_JUNK {
        r.read_exact(&mut b).map_err(io_err)?;
        if b[0] == START_BYTE {
            let mut resp = vec![0u8; 1 + nrecv];
            r.read_exact(&mut resp).map_err(io_err)?;
            return match resp.remove(0) {
                0 => Ok(resp),
                status => Err(TxError::Status(status)),
            };
        }
    }
    Err(TxError::Io("Serial error: garbled reply".into()))
}

fn short_name(path: &str) -> String {
    path.rsplit('/').next().unwrap_or(path).to_string()
}

fn io_err(e: io::Error) -> TxError {
    TxError::Io(format!("Serial error: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reply(bytes: &[u8], nrecv: usize) -> Result<Vec<u8>, TxError> {
        read_reply(&mut &bytes[..], nrecv)
    }

    #[test]
    fn reply_parsing() {
        assert!(matches!(reply(&[0xDA, 0], 0), Ok(v) if v.is_empty()));
        assert!(matches!(
            reply(&[b'x', 0, 0xDA, 0, b'B', b'M', b'C', 1, 0], 5),
            Ok(v) if v.starts_with(MAGIC)
        ));
        assert!(matches!(reply(&[0xDA, 103, 0, 0], 2), Err(TxError::Status(103))));
        assert!(matches!(reply(&[0xDA, 0, 1], 2), Err(TxError::Io(_))));
        assert!(matches!(reply(&[0; 100], 0), Err(TxError::Io(_))));
    }
}
