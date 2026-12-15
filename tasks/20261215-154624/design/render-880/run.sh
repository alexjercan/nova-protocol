#!/usr/bin/env bash
# Usage: run.sh <example> <label>
# Runs one capture example on private Xvfb :97 with Lavapipe, null audio, and an
# isolated profile. Writes frames, log, and audio audit under /tmp/claude-1000/r880/<label>.
set -u
example="$1"
label="$2"
root=/tmp/claude-1000/r880
out="$root/$label"
mkdir -p "$out/shots" "$out/cfg" "$out/data" "$out/run" "$out/modcache" "$out/nova"
chmod 700 "$out/run"
bin=/home/alex/personal/nova-protocol/target/debug/examples/$example
sha256sum "$bin" > "$out/binary.sha256"
env -i \
  HOME="$out" PATH="$PATH" \
  DISPLAY=:97 \
  XDG_RUNTIME_DIR="$out/run" XDG_CONFIG_HOME="$out/cfg" XDG_DATA_HOME="$out/data" \
  NOVA_CONFIG_ROOT="$out/nova" NOVA_MODDING_CACHE_ROOT="$out/modcache" \
  BEVY_ASSET_ROOT=/home/alex/personal/nova-protocol \
  NOVA_MUTE=1 ALSA_CONFIG_PATH="$root/alsa-null.conf" \
  PULSE_SERVER=unix:/nonexistent PIPEWIRE_REMOTE=/nonexistent \
  VK_DRIVER_FILES=/nix/store/g30agk6fz47x0kyfpvapm8ddhp8fvn4y-mesa-26.1.4/share/vulkan/icd.d/lvp_icd.x86_64.json \
  WGPU_BACKEND=vulkan \
  NOVA_AUTOPILOT=1 NOVA_CAPTURE=1 NOVA_CAPTURE_DIR="$out/shots" \
  RUST_LOG="info,wgpu_core=warn,wgpu_hal=warn,naga=warn,bevy_render=info,bevy_shader=debug" \
  LD_LIBRARY_PATH="${LD_LIBRARY_PATH:-}" \
  "$bin" > "$out/game.log" 2>&1 &
pid=$!
echo "$pid" > "$out/game.pid"
# Audio audit: every 10 s record the game's unix socket peers and whether the
# owner's PipeWire/Pulse server lists a client with this PID.
while kill -0 "$pid" 2>/dev/null; do
  sleep 10
  { echo "--- $(date +%T)"; ss -xp 2>/dev/null | grep "pid=$pid," | awk '{print $5, $6}' | sort | uniq -c; } >> "$out/audio-audit.txt"
  n=$(pw-dump 2>/dev/null | grep -c "\"application.process.id\": \"\\?$pid\"\\?,")
  echo "owner pipewire clients with game pid: $n" >> "$out/audio-audit.txt"
done
wait "$pid"
echo "exit=$?" >> "$out/game.log"
