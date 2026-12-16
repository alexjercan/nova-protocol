"""Real-game Save -> Load proof for a marked and mined asteroid.

Usage: python3 -I drive3.py <bin> <out-dir> <stage> [role]
Stages:
  explore  new world, report the ship, its sections and the terrain contacts.
  load     new world, park before the nearest rock, fire and mine it, leave
           (leave save), copy the save, load the world, hold, leave again,
           copy the save. Frames are recorded for both sessions.
The env is built from scratch: private Xvfb, Lavapipe, null ALSA, NOVA_MUTE,
isolated profile. The owner's display, audio and profile are never named.
"""
import json, math, os, shutil, subprocess, sys, time

bin_path, out, stage = sys.argv[1:4]
role = sys.argv[4] if len(sys.argv) > 4 else "industrial"
kit = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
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
    "BEVY_ASSET_ROOT": os.environ["VP_ASSET_ROOT"],
    "NOVA_MUTE": "1",
    "ALSA_CONFIG_PATH": os.path.join(kit, "alsa-null.conf"),
    "PULSE_SERVER": "unix:/nonexistent",
    "PIPEWIRE_REMOTE": "/nonexistent",
    "VK_DRIVER_FILES": os.environ["VP_ICD"],
    "WGPU_BACKEND": "vulkan",
    "RUST_LOG": "info,nova_scenario=debug,wgpu_core=warn,wgpu_hal=warn,naga=warn,bevy_shader=debug",
}
cmd = [bin_path, "--norender", "--channel", "step", "--cheats",
       "--record", os.path.join(out, "rec")]
log = open(os.path.join(out, "game.log"), "w")
game = subprocess.Popen(cmd, env=env, stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                        stderr=log, text=True, bufsize=1)
open(os.path.join(out, "game.pid"), "w").write(str(game.pid))
snaps = open(os.path.join(out, "snapshots.jsonl"), "w")
notes = open(os.path.join(out, "drive.txt"), "w")
tick = 0
WORLD = "VP Load"


def note(text):
    notes.write(text + "\n")
    notes.flush()
    print(text, flush=True)


def audit():
    peers = subprocess.run(["ss", "-xp"], capture_output=True, text=True).stdout
    mine = [l for l in peers.splitlines() if f"pid={game.pid}," in l]
    dump = subprocess.run(["pw-dump"], capture_output=True, text=True).stdout
    owner = dump.count(f'"application.process.id": {game.pid}') + dump.count(f'"application.process.id": "{game.pid}"')
    with open(os.path.join(out, "audio-audit.txt"), "a") as f:
        f.write(f"--- {time.strftime('%T')} tick {tick} unix peers of game pid: {len(mine)}\n")
        for l in mine:
            f.write("    " + " ".join(l.split()[4:6]) + "\n")
        f.write(f"owner pipewire clients with game pid: {owner}\n")


def step(to, lines=(), dump=None):
    global tick
    tick = to
    for line in lines:
        game.stdin.write(json.dumps(dict(line, tick=to)) + "\n")
    game.stdin.write(json.dumps({"tick": to}) + "\n")
    game.stdin.flush()
    raw = game.stdout.readline()
    if not raw:
        raise SystemExit(f"game closed before tick {to}")
    snap = json.loads(raw)
    player = snap.get("player") or {}
    ship = player.get("ship") or {}
    snaps.write(json.dumps({"tick": to, "frame": snap.get("frame"), "game_state": player.get("game_state"),
                            "pause": (player.get("ui") or {}).get("pause"), "applied": snap.get("applied"),
                            "ship_position": ship.get("position"), "cargo": (ship.get("cargo") or {}).get("items")}) + "\n")
    snaps.flush()
    if dump:
        open(os.path.join(out, f"snapshot-{dump}-{to}.json"), "w").write(json.dumps(snap, indent=1))
    return snap


def command(text, wait=4):
    snap = step(tick + 1, [{"command": text}])
    acks = [a for a in snap.get("applied") or [] if a.get("command")]
    for _ in range(wait):
        if acks:
            break
        snap = step(tick + 1)
        acks = [a for a in snap.get("applied") or [] if a.get("command")]
    for ack in acks:
        note(f"tick {tick} `{text}` -> {ack.get('state')}: {ack.get('detail')}")
        for row in ack.get("rows") or []:
            note(f"    {row}")
    return snap, acks


def advance(to, every=60, dump=None):
    snap = None
    while tick < to:
        snap = step(min(tick + every, to), dump=dump)
    return snap


def state(snap):
    return (snap.get("player") or {}).get("game_state")


def wait_for(want, limit, every=30):
    snap = step(tick + 1)
    while state(snap) != want and tick < limit:
        snap = step(tick + every)
    note(f"tick {tick} game_state {state(snap)} (wanted {want})")
    if state(snap) != want:
        game.kill()
        raise SystemExit(f"never reached {want}")
    return snap


def rotate(q, v):
    x, y, z, w = q
    ux, uy, uz = v
    # v' = v + 2w(u x v) + 2(q x (q x v)) with u = (x, y, z)
    cx, cy, cz = y * uz - z * uy, z * ux - x * uz, x * uy - y * ux
    ccx, ccy, ccz = y * cz - z * cy, z * cx - x * cz, x * cy - y * cx
    return [ux + 2 * (w * cx + ccx), uy + 2 * (w * cy + ccy), uz + 2 * (w * cz + ccz)]


def save_files():
    root = os.path.join(out, "nova")
    found = []
    for base, _, files in os.walk(root):
        for name in files:
            found.append(os.path.join(base, name))
    return sorted(found)


def keep_saves(label):
    dest = os.path.join(out, f"saves-{label}")
    if os.path.exists(dest):
        shutil.rmtree(dest)
    shutil.copytree(os.path.join(out, "nova"), dest)
    for path in save_files():
        note(f"{label}: {os.path.relpath(path, out)} {os.path.getsize(path)} bytes")


def leave(label):
    step(tick + 1, [{"key": "Escape"}])
    step(tick + 10)
    step(tick + 1, [{"pointer": {"to": "Back To Menu Button"}}])
    step(tick + 2, [{"pointer": {"press": "left"}}])
    step(tick + 2, [{"pointer": {"release": "left"}}])
    snap = wait_for("MainMenu", tick + 600)
    keep_saves(label)
    return snap


audit()
snap = wait_for("MainMenu", 2400)
command(f"world new 424242 {role} " + WORLD)
snap = wait_for("Playing", 2400)
snap = advance(tick + 120, dump="start")
audit()
player = snap["player"]
ship = player["ship"]
note(f"ship {ship['id']} at {ship['position']} rot {ship['rotation']}")
note("sections: " + ", ".join(f"{s['id']}:{s['class']}" for s in ship["sections"]))
rocks = sorted((c for c in player["contacts"] if c["kind"] == "terrain"), key=lambda c: c["range_m"])
for c in rocks[:8]:
    note(f"terrain {c['code']} {c['name']} at {c['position']} range {c['range_m']:.0f} m radius {c['radius_m']:.1f} m")
_, acks = command("where")

if stage == "load":
    command("cheats enable")
    command("undock @player")
    snap = advance(tick + 60)
    ship = snap["player"]["ship"]
    _, acks = command("where")
    rock = next(c for c in rocks if c["radius_m"] < 150)
    teleport = next(r for a in acks for r in a["rows"] if r.startswith("TELEPORT"))
    slug, *offset = teleport.split()[2:]
    centre = [p * 10 - float(o) for p, o in zip(ship["position"], offset)]
    forward = rotate(ship["rotation"], [0.0, 0.0, -1.0])
    stand = rock["radius_m"] + 70.0
    spot = [p * 10 - f * stand - c for p, f, c in zip(rock["position"], forward, centre)]
    note(f"target {rock['code']} radius {rock['radius_m']:.1f} m; forward {forward}; stand-off {stand:.0f} m")
    command(f"teleport @player to {slug} {spot[0]:.0f} {spot[1]:.0f} {spot[2]:.0f}")
    snap = advance(tick + 120, dump="parked")
    weapons = [s["id"] for s in snap["player"]["ship"]["sections"] if s.get("weapon")]
    miners = [s["id"] for s in snap["player"]["ship"]["sections"] if "Mining" in s["class"]]
    note(f"weapons {weapons} miners {miners}")
    if weapons:
        step(tick + 1, [{"input": "targeting.combat_stance", "phase": "start"}])
        step(tick + 5, [{"input": f"section.{weapons[0]}", "phase": "start"}])
        advance(tick + 120, every=30)
        step(tick + 1, [{"input": f"section.{weapons[0]}", "phase": "stop"},
                        {"input": "targeting.combat_stance", "phase": "stop"}])
    if miners:
        step(tick + 5, [{"input": f"section.{miners[0]}", "phase": "start"}])
        advance(tick + 360, every=30)
        step(tick + 1, [{"input": f"section.{miners[0]}", "phase": "stop"}])
    snap = advance(tick + 120, dump="marked")
    audit()
    leave("first")
    command("world load " + WORLD)
    snap = wait_for("Playing", tick + 2400)
    snap = advance(tick + 240, dump="loaded")
    audit()
    leave("second")

game.stdin.close()
code = game.wait(timeout=600)
log.write(f"\nexit={code}\n")
log.close()
note(f"exit={code}")
