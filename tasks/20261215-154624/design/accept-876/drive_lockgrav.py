"""#876: drive one game binary over the step channel through a matched radar
lock and gravity plan, and log the lock, well and body state at each stop.

Usage: python3 -I drive_lockgrav.py <bin> <asset-root> <scenario-id> <out-dir> <scenario-file> [plan]
The pre-port binary loads lockgrav.content.ron; the current one lockgrav.nova.
Env: VP_DISPLAY (private Xvfb), VP_ICD (Lavapipe ICD JSON).
The env is built from scratch: private Xvfb, Lavapipe, null ALSA, NOVA_MUTE,
unreachable Pulse and PipeWire, isolated profile. The owner's display, audio
and profile are never named.

Plan `lock` (default, both lock scenes): no input to tick 240; hold targeting.radar_hold from 240
to 420; no input to 720. Stops every 10 ticks to 240, every 5 ticks in the
hold, every 30 ticks after it. Plan `hold` (frame captures): no input, stops
every 30 ticks to 300.
"""
import json, os, subprocess, sys, time

bin_path, asset_root, scenario, out, scenario_file = sys.argv[1:6]
plan = sys.argv[6] if len(sys.argv) > 6 else "lock"
kit = os.path.dirname(os.path.abspath(__file__))
os.makedirs(out, exist_ok=True)
for sub in ("cfg", "data", "run", "modcache", "nova", "home"):
    os.makedirs(os.path.join(out, sub), exist_ok=True)
os.chmod(os.path.join(out, "run"), 0o700)
env = {
    "HOME": os.path.join(out, "home"),
    "PATH": os.environ["PATH"],
    "LD_LIBRARY_PATH": os.environ.get("LD_LIBRARY_PATH", ""),
    "DISPLAY": os.environ["VP_DISPLAY"],
    "XDG_RUNTIME_DIR": os.path.join(out, "run"),
    "XDG_CONFIG_HOME": os.path.join(out, "cfg"),
    "XDG_DATA_HOME": os.path.join(out, "data"),
    "NOVA_CONFIG_ROOT": os.path.join(out, "nova"),
    "NOVA_MODDING_CACHE_ROOT": os.path.join(out, "modcache"),
    "BEVY_ASSET_ROOT": asset_root,
    "NOVA_MUTE": "1",
    "ALSA_CONFIG_PATH": os.path.join(kit, "alsa-null.conf"),
    "PULSE_SERVER": "unix:/nonexistent",
    "PIPEWIRE_REMOTE": "/nonexistent",
    "VK_DRIVER_FILES": os.environ["VP_ICD"],
    "WGPU_BACKEND": "vulkan",
    "RUST_LOG": "info,wgpu_core=warn,wgpu_hal=warn,naga=warn,bevy_shader=debug",
}
record = os.path.join(out, "rec")
cmd = [bin_path, "--norender", "--channel", "step", "--record", record,
       "--scenario-file", os.path.join(kit, scenario_file),
       "--scenario", scenario]
log = open(os.path.join(out, "game.log"), "w")
game = subprocess.Popen(cmd, env=env, stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                        stderr=log, text=True, bufsize=1)
open(os.path.join(out, "game.pid"), "w").write(str(game.pid))
trace = open(os.path.join(out, "trace.jsonl"), "w")


def audit():
    peers = subprocess.run(["ss", "-xp"], capture_output=True, text=True).stdout
    mine = [l for l in peers.splitlines() if f"pid={game.pid}," in l]
    dump = subprocess.run(["pw-dump"], capture_output=True, text=True).stdout
    owner = dump.count(f'"application.process.id": {game.pid}') + dump.count(
        f'"application.process.id": "{game.pid}"')
    with open(os.path.join(out, "audio-audit.txt"), "a") as f:
        f.write(f"--- {time.strftime('%T')} unix peers of game pid: {len(mine)}\n")
        for l in mine:
            f.write("    " + " ".join(l.split()[4:6]) + "\n")
        f.write(f"owner pipewire clients with game pid: {owner}\n")


def send(obj):
    game.stdin.write(json.dumps(obj) + "\n")
    game.stdin.flush()


def run_to(tick, actions=()):
    for a in actions:
        send(dict(a, tick=tick))
    send({"tick": tick})
    line = game.stdout.readline()
    if not line:
        raise SystemExit(f"game closed before tick {tick}")
    snap = json.loads(line)
    player = snap.get("player") or {}
    ship = player.get("ship") or {}
    keep = {
        "tick": tick, "frame": snap.get("frame"), "t_game": snap.get("t_game"),
        "applied": snap.get("applied"),
        "ship_pos": ship.get("position"), "ship_vel": ship.get("linear_velocity"),
        "ship_rot": ship.get("rotation"),
        "gravity_well": ship.get("gravity_well"),
        "travel_lock": ship.get("travel_lock"), "combat_lock": ship.get("combat_lock"),
        "lock": player.get("lock"), "radar": ship.get("radar"),
        "camera": player.get("camera"),
        "contacts": [{k: c.get(k) for k in ("code", "name", "kind", "position", "range_m",
                                             "radius_m", "closing_mps")}
                     for c in player.get("contacts") or []],
    }
    if tick in (1, 240, 300, 420, 720):
        open(os.path.join(out, f"snapshot-{tick}.json"), "w").write(json.dumps(snap, indent=1))
    trace.write(json.dumps(keep) + "\n")
    trace.flush()
    return snap


if plan == "lock":
    stops = [(t, []) for t in range(10, 240, 10)]
    stops.append((240, [{"input": "targeting.radar_hold", "phase": "start"}]))
    stops += [(t, []) for t in range(245, 420, 5)]
    stops.append((420, [{"input": "targeting.radar_hold", "phase": "stop"}]))
    stops += [(t, []) for t in range(450, 721, 30)]
elif plan == "hold":
    stops = [(t, []) for t in range(30, 301, 30)]
else:
    raise SystemExit(f"unknown plan {plan}")

audit()
run_to(1)
for n, (tick, actions) in enumerate(stops):
    run_to(tick, actions)
    if n % 12 == 0:
        audit()
audit()
game.stdin.close()
code = game.wait(timeout=600)
log.write(f"\nexit={code}\n")
log.close()
print(f"exit={code}")
