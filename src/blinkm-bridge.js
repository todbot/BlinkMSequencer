// SPDX-FileCopyrightText: Copyright (c) 2026 Tod Kurt / ThingM
// SPDX-License-Identifier: GPL-3.0-or-later
//
// window.blinkm.* API for renderer.js, wraps the Tauri commands in main.rs
'use strict';

{
  const { invoke } = window.__TAURI__.core;
  const { listen } = window.__TAURI__.event;

  // renderer.js expects { ok, error } objects instead of rejected promises
  const call = async (cmd, args) => {
    try {
      return { ok: true, value: await invoke(cmd, args) };
    } catch (e) {
      return { ok: false, error: String(e) };
    }
  };

  window.blinkm = {
    connect:        ()                    => call('blinkm_connect'),
    serialPorts:    ()                    => call('blinkm_serial_ports'),
    connectSerial:  (path)                => call('blinkm_connect_serial', { path }),
    disconnect:     ()                    => call('blinkm_disconnect'),
    status:         ()                    => invoke('blinkm_status'),
    sendColor:      (r, g, b)             => call('blinkm_send_color', { color: { r, g, b } }),
    preparePreview: (ticks)               => call('blinkm_prepare_preview', { ticks }),
    burn:           (colors, ticks, loop) => call('blinkm_burn', { colors, ticks, repeat: loop }),
    download:       ()                    => call('blinkm_download').then(r => ({ ...r, ...r.value })),
    save:           (data)                => call('seq_save', { data }),
    open:           ()                    => call('seq_open'),
    appVersion:     ()                    => window.__TAURI__.app.getVersion(),
    openWebsite:    ()                    => call('open_website'),

    onStatus:       (fn) => listen('blinkm-status',        e => fn(e.payload)),
    onBurnProgress: (fn) => listen('blinkm-burn-progress', e => fn(e.payload)),
  };
}
