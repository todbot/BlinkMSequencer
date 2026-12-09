# SerialLinkM

An Arduino sketch that turns almost any Arduino into a USB serial to I2C
adapter for a BlinkM, so BlinkM Sequencer can use it in place of a LinkM.
It only needs `Wire` and `Serial`, with no extra libraries.

## Use

1. Load `SerialLinkM.ino` onto the Arduino.
2. Connect a BlinkM to the Arduino's I2C pins or Qwiic / STEMMA QT port
   (BlinkM `d` to SDA, `c` to SCL, `+` to 5V or 3.3V, `-` to GND).
3. In BlinkM Sequencer, click **Connect Arduino** and pick its serial port.

On boards with two I2C buses, the sketch looks for the BlinkM on `Wire` first,
then `Wire1`, since some boards wire their Qwiic port to `Wire1`. If the
autodetect of `Wire1` is wrong for your board, set `HAS_WIRE1` at the top of
the sketch.

For the classic setup of a BlinkM plugged directly into Uno pins A2-A5,
uncomment `BLINKM_POWER_PINS` so A2/A3 power it.

On Adafruit boards with a switched Qwiic / STEMMA QT power pin
(`PIN_I2C_POWER`), the sketch turns that power on.

## Protocol

115200 baud. Same framing as LinkM's HID reports, minus the report ID and
padding. Every command gets a reply, which is always `2 + nrecv` bytes long,
even on error.

```
host -> Arduino: [0xDA, cmd, nsend, nrecv, payload[nsend]...]
Arduino -> host: [0xDA, status, data[nrecv]...]
```

| cmd | name       | payload             | reply data                    |
|-----|------------|---------------------|-------------------------------|
| 1   | I2CTRANS   | addr, bytes to send | bytes read from I2C device    |
| 100 | VERSIONGET | none                | 'B', 'M', 'C', version, bus   |

VERSIONGET is the identify handshake. It also re-checks which bus the BlinkM
(address 0x09) is on: `bus` is 0 for `Wire`, 1 for `Wire1`, 0xFF for not
found.

| status | meaning                        |
|--------|--------------------------------|
| 0      | OK                             |
| 102    | bad args (too long, bad cmd)   |
| 103    | I2C error, device didn't ACK   |
| 104    | I2C read came back short       |

`nsend` and `nrecv` are at most 16. The sketch never prints anything else to
Serial, since that would break the framing.

## Testing

[`../test/slm_test.py`](../test/slm_test.py) talks to the sketch without
BlinkM Sequencer. It checks the sketch answers and finds a BlinkM, and can
set the BlinkM to a color and read it back. Needs `pyserial`.

```
python3 arduino/test/slm_test.py /dev/cu.usbmodem11101
python3 arduino/test/slm_test.py /dev/cu.usbmodem11101 255 0 255
```

## Tested boards

Tested with a BlinkM:

- Raspberry Pi Pico 2 (`Wire`: BlinkM `d` to GP4, `c` to GP5, 10k pullups on each)

Compile tested only, so far:

- Arduino Uno, Leonardo, Uno R4 WiFi (`Wire1`)
- Adafruit QT Py M0, Metro M4, Feather nRF52840
- Raspberry Pi Pico, Adafruit QT Py RP2040 (`Wire1`)
- Adafruit QT Py ESP32-S3, Feather ESP32-S3 TFT (`Wire1`), ESP32-C3
- Teensy 4.1 (`Wire1`)
