// SPDX-FileCopyrightText: Copyright (c) 2026 Tod Kurt / ThingM
// SPDX-License-Identifier: GPL-3.0-or-later
//
// window.linkm.* API for renderer.js, wraps the Tauri commands in main.rs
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

  window.linkm = {
    connect:        ()                    => call('linkm_connect'),
    disconnect:     ()                    => call('linkm_disconnect'),
    status:         ()                    => invoke('linkm_status'),
    sendColor:      (r, g, b)             => call('linkm_send_color', { color: { r, g, b } }),
    preparePreview: (ticks)               => call('linkm_prepare_preview', { ticks }),
    burn:           (colors, ticks, loop) => call('linkm_burn', { colors, ticks, repeat: loop }),
    download:       ()                    => call('linkm_download').then(r => ({ ...r, ...r.value })),
    save:           (data)                => call('seq_save', { data }),
    open:           ()                    => call('seq_open'),
    appVersion:     ()                    => window.__TAURI__.app.getVersion(),

    onStatus:       (fn) => listen('linkm-status',        e => fn(e.payload)),
    onBurnProgress: (fn) => listen('linkm-burn-progress', e => fn(e.payload)),
  };
}
