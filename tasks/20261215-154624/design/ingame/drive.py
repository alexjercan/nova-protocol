"""Drive the real game binary over the step channel and record frames.

Usage: python3 -I drive.py <bin> <scenario-id> <plan> <out-dir>
Plans: field (mine the quarry, then fire PDC at it), fire_then_mine (vp_mine: PDC first, then the beam), mine1 (one short mining burst), planet (hold still).
The env is built from scratch: private Xvfb, Lavapipe, null ALSA, NOVA_MUTE,
isolated profile. The owner's display, audio and profile are never named.
"""
import json, os, subprocess, sys, time

bin_path, scenario, plan, out = sys.argv[1:5]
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
    "BEVY_ASSET_ROOT": os.environ["VP_ASSET_ROOT"],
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
       "--scenario-file", os.path.join(kit, "visual_proof.content.ron"),
       "--scenario", scenario]
log = open(os.path.join(out, "game.log"), "w")
game = subprocess.Popen(cmd, env=env, stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                        stderr=log, text=True, bufsize=1)
open(os.path.join(out, "game.pid"), "w").write(str(game.pid))
snaps = open(os.path.join(out, "snapshots.jsonl"), "w")

def audit():
    peers = subprocess.run(["ss", "-xp"], capture_output=True, text=True).stdout
    mine = [l for l in peers.splitlines() if f"pid={game.pid}," in l]
    dump = subprocess.run(["pw-dump"], capture_output=True, text=True).stdout
    owner = dump.count(f'"application.process.id": {game.pid}') + dump.count(f'"application.process.id": "{game.pid}"')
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
    keep = {"tick": tick, "frame": snap.get("frame"), "t_game": snap.get("t_game"),
            "applied": snap.get("applied")}
    player = snap.get("player") or {}
    me = player.get("ship") or {}
    keep["cargo"] = me.get("cargo")
    keep["canisters"] = player.get("canisters")
    keep["inputs_live"] = (snap.get("input") or {}).get("live")
    if tick in (240, 600, 780, 1320, 2400):
        open(os.path.join(out, f"snapshot-{tick}.json"), "w").write(json.dumps(snap, indent=1))
    snaps.write(json.dumps(keep) + "\n")
    snaps.flush()
    return snap

if plan == "field":
    steps = [
        (240, []),
        (241, [{"input": "section.mining_beam", "phase": "start"}]),
        (360, []), (480, []),
        (600, [{"input": "section.mining_beam", "phase": "stop"}]),
        (655, [{"input": "targeting.combat_stance", "phase": "start"}]),
        (660, [{"input": "section.pdc_dorsal", "phase": "start"}]),
        (690, []), (720, []), (750, []),
        (780, [{"input": "section.pdc_dorsal", "phase": "stop"},
               {"input": "targeting.combat_stance", "phase": "stop"}]),
        (1080, []), (1320, []), (1800, []), (2400, []),
    ]
elif plan == "fire_then_mine":
    steps = [
        (236, [{"input": "targeting.combat_stance", "phase": "start"}]),
        (241, [{"input": "section.pdc_dorsal", "phase": "start"}]),
        (300, []), (330, []),
        (420, [{"input": "section.pdc_dorsal", "phase": "stop"},
               {"input": "targeting.combat_stance", "phase": "stop"}]),
        (481, [{"input": "section.mining_beam", "phase": "start"}]),
        (600, []), (720, []),
        (840, [{"input": "section.mining_beam", "phase": "stop"}]),
        (1080, []), (1320, []), (1800, []),
    ]
elif plan == "mine1":
    steps = [
        (240, []),
        (241, [{"input": "section.mining_beam", "phase": "start"}]),
        (450, [{"input": "section.mining_beam", "phase": "stop"}]),
        (600, []), (900, []), (1320, []),
    ]
elif plan == "planet":
    steps = [(240, []), (300, [])]
else:
    raise SystemExit(f"unknown plan {plan}")

audit()
first = run_to(1)
open(os.path.join(out, "first-snapshot.json"), "w").write(json.dumps(first, indent=1))
for tick, actions in steps:
    for t in range(max(2, tick - 0), tick):
        pass
    run_to(tick, actions)
    audit()
game.stdin.close()
code = game.wait(timeout=600)
log.write(f"\nexit={code}\n")
log.close()
audit_tail = f"exit={code}"
print(audit_tail)
