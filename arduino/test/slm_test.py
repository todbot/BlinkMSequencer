#!/usr/bin/env python3
# SPDX-FileCopyrightText: Copyright (c) 2026 Tod Kurt / ThingM
# SPDX-License-Identifier: GPL-3.0-or-later
"""
Test an Arduino running SerialLinkM, w/o BlinkM Sequencer.

Checks the sketch answers & finds a BlinkM, then optionally sets the BlinkM
to a color & reads it back. Needs pyserial (pip install pyserial).

  python3 slm_test.py /dev/cu.usbmodem11101
  python3 slm_test.py /dev/cu.usbmodem11101 255 0 255
"""
import sys, time, serial

def cmd(s, c, payload=b'', nrecv=0):
    s.write(bytes([0xDA, c, len(payload), nrecv]) + payload)
    resp = s.read(2 + nrecv)
    if len(resp) < 2 or resp[0] != 0xDA:
        sys.exit(f'bad/no reply: {resp.hex()}')
    return resp[1], resp[2:]

if len(sys.argv) not in (2, 5):
    sys.exit(__doc__)

port = sys.argv[1]
s = serial.Serial(port, 115200, timeout=1)
time.sleep(2)  # Uno-style boards reset on open
s.reset_input_buffer()

status, d = cmd(s, 100, nrecv=5)
print(f'VERSIONGET status={status} id={d[:3]} ver={d[3]} bus={d[4]:#x}')
if d[4] == 0xFF:
    sys.exit('sketch is running, but no BlinkM found at 0x09 on Wire or Wire1')

if len(sys.argv) == 5:
    r, g, b = (int(x) for x in sys.argv[2:5])
    status, _ = cmd(s, 1, bytes([0x09, ord('o')]))           # stop script
    print('stopScript status', status)
    status, _ = cmd(s, 1, bytes([0x09, ord('n'), r, g, b]))  # go to RGB now
    print('goToRGB status', status)
    time.sleep(0.1)
    status, d = cmd(s, 1, bytes([0x09, ord('g')]), nrecv=3)  # get current RGB
    print(f'getRGB status={status} rgb={tuple(d)}')
