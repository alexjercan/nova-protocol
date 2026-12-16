#!/usr/bin/env bash
# Isolated capture of the carve_asteroids gate: private Xvfb, Lavapipe, null ALSA, muted.
o=/tmp/claude-1000/vp/runs/carve-gate
cd "$o/cap"
exec env -i HOME="$o/home" PATH="$PATH" LD_LIBRARY_PATH="$LD_LIBRARY_PATH" DISPLAY=:147 \
  XDG_RUNTIME_DIR="$o/run" XDG_CONFIG_HOME="$o/cfg" XDG_DATA_HOME="$o/data" \
  NOVA_CONFIG_ROOT="$o/nova" NOVA_MODDING_CACHE_ROOT="$o/modcache" \
  BEVY_ASSET_ROOT=/home/alex/personal/nova-protocol NOVA_MUTE=1 \
  ALSA_CONFIG_PATH=/tmp/claude-1000/vp/kit/alsa-null.conf PULSE_SERVER=unix:/nonexistent PIPEWIRE_REMOTE=/nonexistent \
  VK_DRIVER_FILES=/nix/store/g30agk6fz47x0kyfpvapm8ddhp8fvn4y-mesa-26.1.4/share/vulkan/icd.d/lvp_icd.x86_64.json WGPU_BACKEND=vulkan \
  RUST_LOG="info,nova_scenario=debug,wgpu_core=warn,wgpu_hal=warn,naga=warn" \
  NOVA_AUTOPILOT=1 NOVA_CAPTURE=1 NOVA_AUTOPILOT_DEADLINE=600 \
  /tmp/claude-1000/vp/bin/carve_asteroids
