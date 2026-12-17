"""#876: compare two lock/gravity traces from drive_lockgrav.py.

Usage: python3 -I compare_lockgrav.py <before-run-dir> <after-run-dir>
Contacts are matched by name, not by map code (codes follow spawn order).
Positions are engine units (10 m); the report prints meters.
"""
import json, math, sys


def load(run):
    return {r["tick"]: r for r in map(json.loads, open(f"{run}/trace.jsonl"))}


def by_name(row):
    return {c["name"]: c for c in row["contacts"]}


def dist(a, b):
    return math.dist(a, b) * 10.0


def lock_name(row):
    travel = (row.get("lock") or {}).get("travel")
    return travel["name"] if travel else None


def first_lock(rows):
    for tick in sorted(rows):
        if lock_name(rows[tick]):
            return tick, lock_name(rows[tick])
    return None, None


a, b = load(sys.argv[1]), load(sys.argv[2])
ticks = sorted(set(a) & set(b))
print(f"before: {sys.argv[1]}\nafter:  {sys.argv[2]}\nmatched stops: {len(ticks)}")

print("\n== Bodies at tick 1 (meters; radius_m is BodyRadius)")
for name in sorted(by_name(a[1])):
    ca, cb = by_name(a[1])[name], by_name(b[1]).get(name)
    if cb is None:
        print(f"  {name}: missing after")
        continue
    print(f"  {name:12} {ca['kind']:8} pos before {[round(x * 10, 2) for x in ca['position']]} "
          f"after {[round(x * 10, 2) for x in cb['position']]}  radius_m {ca['radius_m']} / {cb['radius_m']}")

print("\n== Radar lock")
for label, rows in (("before", a), ("after", b)):
    tick, name = first_lock(rows)
    cand = next((rows[t]["radar"]["candidate"] for t in sorted(rows) if rows[t].get("radar")), None)
    dwell = next((rows[t]["radar"]["dwell_needed"] for t in sorted(rows)
                  if rows[t].get("radar") and rows[t]["radar"]["dwell_needed"]), None)
    held = sorted({lock_name(rows[t]) for t in rows if t >= (tick or 10**9)})
    print(f"  {label}: first travel lock at tick {tick} on {name}; dwell_needed {dwell}; "
          f"locks held after: {held}")

print("\n== Gravity: well owner and separation of each body, before vs after (m)")
worst = {}
for t in ticks:
    ra, rb = a[t], b[t]
    worst["ship"] = max(worst.get("ship", 0.0), dist(ra["ship_pos"], rb["ship_pos"]))
    for name, ca in by_name(ra).items():
        cb = by_name(rb).get(name)
        if cb:
            worst[name] = max(worst.get(name, 0.0), dist(ca["position"], cb["position"]))
wells = {(a[t]["gravity_well"] is not None, b[t]["gravity_well"] is not None) for t in ticks}
print(f"  well present (before, after) over stops: {sorted(wells)}")
for name, value in sorted(worst.items()):
    print(f"  max |before - after| position, {name}: {value:.3f} m")

print("\n== Ship motion (meters, m/s) at selected ticks")
for t in (10, 100, 230, 300, 420, 600, 720):
    if t in a and t in b:
        for label, r in (("before", a[t]), ("after", b[t])):
            v = [x * 10 for x in r["ship_vel"]]
            print(f"  t{t:4} {label:6} pos {[round(x * 10, 2) for x in r['ship_pos']]} "
                  f"|v| {math.hypot(*v):.3f} well {r['gravity_well']} lock {lock_name(r)}")
