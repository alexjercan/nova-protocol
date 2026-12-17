"""#876: summarize perf.sh runs (Lavapipe on Xvfb; CPU software, not GPU).

Usage: python3 -I parse_perf.py <perf-dir>
Reads <perf-dir>/<arm>-<scene>-<rep>/game.log and probe/census.json.
Prints per run: exit, census proxy, framecost split, frame time, fixed steps,
rock build ms per seed, and the sentinel brackets around each planet spawn.
A bracket is the time from sentinel i-1's build line to sentinel i's, minus
sentinel i's own build ms. It holds planet i's spawn plus any other work
flushed between the two. In practice one bracket per run holds a one-time
stall of about 1.4 to 1.8 s, on a different planet per binary, so brackets
are not a planet build time. The scene build window is the time from
hold_for_scenario_load to release_when_scenario_is_built: every spawn, the
ship and the preload together.
"""
import json, os, re, statistics, sys
from datetime import datetime

ANSI = re.compile(r"\x1b\[[0-9;]*m")
ROCK = re.compile(r"^(\S+) TRACE .*prepare_asteroid_geometry: seed (\d+) at radius ([\d.]+) m \w+ and hulled in ([\d.]+) ms")
PLANETS = ["p_tutorial 600 barren", "p_waystation 900 temperate", "p_ice 1350 ice",
           "p_barren 1900 barren", "p_greenhouse 2600 greenhouse"]


def ts(s):
    return datetime.fromisoformat(s.replace("Z", "+00:00")).timestamp()


def kv(line, key):
    m = re.search(rf"\b{key}=([\d.]+)", line)
    return float(m.group(1)) if m else None


root = sys.argv[1]
runs = sorted(d for d in os.listdir(root) if os.path.isdir(os.path.join(root, d)))
table = {}
for run in runs:
    arm, scene, rep = run.split("-")
    log = [ANSI.sub("", l) for l in open(os.path.join(root, run, "game.log"), errors="replace")]
    perf = next((l for l in log if "nova perf: label=" in l and " mean=" in l), "")
    steps = next((l for l in log if "fixed_steps" in l), "")
    cost = next((l for l in log if "nova framecost: frames=" in l), "")
    census = json.load(open(os.path.join(root, run, "probe", "census.json")))
    rocks = [(ts(m.group(1)), int(m.group(2)), float(m.group(3)), float(m.group(4)))
             for m in (ROCK.match(l) for l in log) if m]
    gate = [ts(l.split()[0]) for l in log
            if "hold_for_scenario_load" in l or "release_when_scenario_is_built" in l]
    errors = sum(1 for l in log if " ERROR " in l or "panicked" in l)
    row = dict(exit=log[-1].strip(), errors=errors,
               mean=kv(perf, "mean"), p50=kv(perf, "p50"), p95=kv(perf, "p95"),
               steps=re.search(r"buckets=(\S+)", steps).group(1) if steps else None,
               main=kv(cost, "main_world"), render=kv(cost, "render_world"), gpu=kv(cost, "gpu"),
               census={k: census[k] for k in ("mesh_instances", "distinct_meshes",
                                              "distinct_materials", "mesh_assets", "image_assets")},
               rocks={seed: ms for _, seed, _, ms in rocks},
               build_window=round((gate[-1] - gate[0]) * 1000, 1) if len(gate) >= 2 else None)
    sentinels = [r for r in rocks if 900 <= r[1] <= 905]
    if len(sentinels) == 6:
        row["brackets"] = [round((sentinels[i][0] - sentinels[i - 1][0]) * 1000 - sentinels[i][3], 1)
                           for i in range(1, 6)]
    table[run] = row
    print(f"== {run}: {row['exit']} errors={errors} steps={row['steps']}")
    print(f"   census {row['census']}")
    print(f"   frame mean {row['mean']} p50 {row['p50']} p95 {row['p95']} ms; "
          f"framecost main {row['main']} render {row['render']} gpu {row['gpu']} ms")
    print(f"   rock build ms by seed {row['rocks']}; scene build window {row['build_window']} ms")
    if "brackets" in row:
        print(f"   planet brackets ms {dict(zip(PLANETS, row['brackets']))}")

print("\n== Repeat sets (mean of per-run values; range)")
groups = {}
for run, row in table.items():
    arm, scene, _ = run.split("-")
    groups.setdefault((scene, arm), []).append(row)


def agg(values):
    values = [v for v in values if v is not None]
    if not values:
        return "n/a"
    return f"{statistics.mean(values):.1f} [{min(values):.1f}..{max(values):.1f}] n={len(values)}"


for (scene, arm), rows in sorted(groups.items()):
    print(f"-- {scene} {arm}")
    print(f"   frame mean ms {agg([r['mean'] for r in rows])}; p50 {agg([r['p50'] for r in rows])}")
    print(f"   framecost gpu ms {agg([r['gpu'] for r in rows])}; main {agg([r['main'] for r in rows])}")
    print(f"   scene build window ms {agg([r['build_window'] for r in rows])}")
    seeds = sorted({s for r in rows for s in r["rocks"]})
    for s in seeds:
        if s < 900:
            print(f"   rock seed {s} build ms {agg([r['rocks'].get(s) for r in rows])}")
    if all("brackets" in r for r in rows):
        for i, name in enumerate(PLANETS):
            print(f"   bracket {name} ms {agg([r['brackets'][i] for r in rows])}")
