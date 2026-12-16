"""Drive the real game binary over the step channel from a JSON plan.

Usage: python3 -I drive2.py <bin> <plan.json> <out-dir> [scenario-id]
Plan: [{"tick": N, "lines": [lane objects], "dump": bool}]. Without a
scenario the game boots to the main menu.
The env is built from scratch: private Xvfb, Lavapipe, null ALSA, NOVA_MUTE,
isolated profile. The owner's display, audio and profile are never named.
"""
import json, os, subprocess, sys, time

bin_path, plan_path, out = sys.argv[1:4]
scenario = sys.argv[4] if len(sys.argv) > 4 else None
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
cmd = [bin_path, "--norender", "--channel", "step", "--record", record]
if scenario:
    cmd += ["--scenario-file", os.path.join(kit, "visual_proof.content.ron"), "--scenario", scenario]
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

def run_to(tick, lines=(), dump=False):
    for line in lines:
        send(dict(line, tick=tick))
    send({"tick": tick})
    line = game.stdout.readline()
    if not line:
        raise SystemExit(f"game closed before tick {tick}")
    snap = json.loads(line)
    player = snap.get("player") or {}
    ship = player.get("ship") or {}
    keep = {"tick": tick, "frame": snap.get("frame"), "applied": snap.get("applied"),
            "game_state": player.get("game_state"), "scenario": player.get("scenario"),
            "ship_position": ship.get("position"), "cargo": (ship.get("cargo") or {}).get("items"),
            "canisters": player.get("canisters")}
    snaps.write(json.dumps(keep) + "\n")
    snaps.flush()
    if dump:
        open(os.path.join(out, f"snapshot-{tick}.json"), "w").write(json.dumps(snap, indent=1))
    return snap

audit()
for step in json.load(open(plan_path)):
    run_to(step["tick"], step.get("lines", []), step.get("dump", False))
    audit()
game.stdin.close()
code = game.wait(timeout=600)
log.write(f"\nexit={code}\n")
log.close()
print(f"exit={code}")
