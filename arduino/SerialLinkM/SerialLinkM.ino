// SPDX-FileCopyrightText: Copyright (c) 2026 Tod Kurt / ThingM
// SPDX-License-Identifier: GPL-3.0-or-later
//
// SerialLinkM -- USB serial to I2C bridge for BlinkM, w/ a LinkM-like protocol
// Lets BlinkM Sequencer talk to a BlinkM via any Arduino w/ Wire and Serial.
// See README.md for the protocol.

#include <Wire.h>

// Uncomment if BlinkM is plugged directly into Uno pins A2-A5
//#define BLINKM_POWER_PINS

// Force Wire1 on (1) or off (0) if the autodetect below gets it wrong
//#define HAS_WIRE1 1

#ifndef HAS_WIRE1
#if (defined(WIRE_INTERFACES_COUNT) && WIRE_INTERFACES_COUNT > 1) || \
    (defined(WIRE_HOWMANY) && WIRE_HOWMANY > 1) || \
    defined(ARDUINO_ARCH_RP2040) || \
    (defined(ARDUINO_ARCH_ESP32) && SOC_HP_I2C_NUM > 1) || \
    defined(WIRE_IMPLEMENT_WIRE1)
#define HAS_WIRE1 1
#else
#define HAS_WIRE1 0
#endif
#endif

#if !defined(PIN_I2C_POWER) && defined(TFT_I2C_POWER)
#define PIN_I2C_POWER TFT_I2C_POWER
#endif

const uint8_t VERSION = 1;
const uint8_t START_BYTE = 0xDA;
const uint8_t BLINKM_ADDR = 0x09;
const uint8_t BUF_LEN = 16;  // max bytes to send or receive

// Same numbers as linkm-lib.h
enum { CMD_I2CTRANS = 1, CMD_VERSIONGET = 100 };
enum { ERR_NONE = 0, ERR_BADARGS = 102, ERR_I2C = 103, ERR_I2CREAD = 104 };

TwoWire* const buses[] = {
  &Wire,
#if HAS_WIRE1
  &Wire1,
#endif
};

TwoWire* bus = nullptr;  // bus that busAddr was last found on
uint8_t busAddr;

void setup() {
#ifdef BLINKM_POWER_PINS
  pinMode(A2, OUTPUT);
  digitalWrite(A2, LOW);
  pinMode(A3, OUTPUT);
  digitalWrite(A3, HIGH);
  delay(100);
#endif

#ifdef PIN_I2C_POWER
  pinMode(PIN_I2C_POWER, OUTPUT);
  digitalWrite(PIN_I2C_POWER, HIGH);
  delay(10);
#endif

#ifdef LED_BUILTIN
  pinMode(LED_BUILTIN, OUTPUT);
#endif

  for (TwoWire* w : buses) {
    w->begin();
#if defined(WIRE_HAS_TIMEOUT) || defined(ARDUINO_ARCH_AVR)
    // an unconnected bus w/o pullups can otherwise hang forever
    w->setWireTimeout(25000, true);
#endif
  }

  // binary protocol only, nothing else may be printed
  Serial.begin(115200);
  Serial.setTimeout(50);
}

void loop() {
  if (!Serial.available() || Serial.read() != START_BYTE) {
    return;
  }
  uint8_t hdr[3];  // cmd, nsend, nrecv
  if (Serial.readBytes((char*)hdr, 3) != 3) {
    return;
  }
  uint8_t cmd = hdr[0], nsend = hdr[1], nrecv = hdr[2];
  uint8_t buf[BUF_LEN];
  uint8_t resp[BUF_LEN] = {0};
  uint8_t status = ERR_BADARGS;

  if (nsend <= BUF_LEN && nrecv <= BUF_LEN) {
    if (Serial.readBytes((char*)buf, nsend) != nsend) {
      return;
    }
    setLED(HIGH);
    if (cmd == CMD_I2CTRANS) {
      status = i2cTrans(buf, nsend, resp, nrecv);
    } else if (cmd == CMD_VERSIONGET) {
      status = versionGet(resp, nrecv);
    }
    setLED(LOW);
  }

  // always reply w/ exactly nrecv data bytes, host relies on it for framing
  Serial.write(START_BYTE);
  Serial.write(status);
  for (uint8_t i = 0; i < nrecv; i++) {
    Serial.write(i < BUF_LEN ? resp[i] : 0);
  }
}

// buf = [addr, bytes...]
uint8_t i2cTrans(const uint8_t* buf, uint8_t nsend, uint8_t* resp, uint8_t nrecv) {
  if (nsend < 1) {
    return ERR_BADARGS;
  }
  uint8_t addr = buf[0];
  TwoWire* w = findBus(addr);
  if (!w) {
    return ERR_I2C;
  }
  w->beginTransmission(addr);
  w->write(buf + 1, nsend - 1);
  if (w->endTransmission() != 0) {
    bus = nullptr;  // look again next time, BlinkM may have moved buses
    return ERR_I2C;
  }
  if (nrecv > 0) {
    if (w->requestFrom(addr, nrecv) != nrecv) {
      return ERR_I2CREAD;
    }
    for (uint8_t i = 0; i < nrecv; i++) {
      resp[i] = w->read();
    }
  }
  return ERR_NONE;
}

// resp = ['B','M','C', version, bus], bus: 0=Wire, 1=Wire1, 0xFF=no BlinkM
uint8_t versionGet(uint8_t* resp, uint8_t nrecv) {
  bus = nullptr;
  TwoWire* w = findBus(BLINKM_ADDR);
  uint8_t info[] = {'B', 'M', 'C', VERSION, uint8_t(w ? (w == &Wire ? 0 : 1) : 0xFF)};
  memcpy(resp, info, min(nrecv, (uint8_t)sizeof(info)));
  return ERR_NONE;
}

// First bus w/ a device at addr, or nullptr
TwoWire* findBus(uint8_t addr) {
  if (bus && busAddr == addr) {
    return bus;
  }
  bus = nullptr;
  for (TwoWire* w : buses) {
    w->beginTransmission(addr);
    if (w->endTransmission() == 0) {
      bus = w;
      busAddr = addr;
      break;
    }
  }
  return bus;
}

void setLED(uint8_t state) {
#ifdef LED_BUILTIN
  digitalWrite(LED_BUILTIN, state);
#endif
}
