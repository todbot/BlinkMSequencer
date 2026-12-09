// SPDX-FileCopyrightText: Copyright (c) 2026 Tod Kurt / ThingM
// SPDX-License-Identifier: GPL-3.0-or-later
//
// LinkM USB HID transport
// Protocol source: linkm-lib.c / hiddata.c (ThingM)

use crate::blinkm::TxError;
use hidapi::{HidApi, HidDevice, HidError};
use std::thread;
use std::time::Duration;

const LINKM_VID: u16 = 0x20A0;
const LINKM_PID: u16 = 0x4110;

const REPORT_ID: u8 = 1;
const REPORT1_SIZE: usize = 17; // must match firmware usbconfig.h

pub struct LinkM {
    device: HidDevice,
}

impl LinkM {
    pub fn present() -> bool {
        HidApi::new().is_ok_and(|api| {
            api.device_list()
                .any(|d| d.vendor_id() == LINKM_VID && d.product_id() == LINKM_PID)
        })
    }

    /// Opens the first found LinkM
    pub fn open() -> Result<Self, String> {
        if !Self::present() {
            return Err("No LinkM device found".into());
        }
        let api = HidApi::new().map_err(|e| e.to_string())?;
        let device = api.open(LINKM_VID, LINKM_PID).map_err(|e| e.to_string())?;
        Ok(Self { device })
    }

    pub fn transact(&mut self, packet: &[u8], nrecv: usize) -> Result<Vec<u8>, TxError> {
        let resp = hid_transact(&self.device, &make_report(packet), nrecv)
            .map_err(|e| TxError::Io(format!("LinkM USB error: {e}")))?;
        // resp[0] = reportId, resp[1] = LinkM error code, resp[2..] = data
        if resp[1] != 0 {
            return Err(TxError::Status(resp[1]));
        }
        Ok(resp[2..2 + nrecv].to_vec())
    }
}

// [REPORT_ID, packet...], zero-padded
fn make_report(packet: &[u8]) -> [u8; REPORT1_SIZE] {
    let mut buf = [0u8; REPORT1_SIZE];
    buf[0] = REPORT_ID;
    buf[1..1 + packet.len()].copy_from_slice(packet);
    buf
}

fn hid_transact(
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
    use crate::blinkm::i2c_packet;

    #[test]
    fn report_layout() {
        assert_eq!(
            make_report(&i2c_packet(&[b'R', 0, 7], 5)),
            [1, 0xDA, 1, 4, 5, 9, b'R', 0, 7, 0, 0, 0, 0, 0, 0, 0, 0]
        );
    }
}
