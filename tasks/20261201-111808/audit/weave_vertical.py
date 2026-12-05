"""Disposable: vertical-only clear height for each WEAVE_LOOP mark (xz kept).

Usage: weave_vertical.py <dump> <margin_m>
For each mark: the nearest y above and below its authored y that leaves every
rock's planner clearance by margin_m.
"""
import re, sys, math
LOOP_M = [
    (1000, -380, 0), (733, -500, 823), (33, -420, 1331), (-833, -550, 1331),
    (-1533, -350, 823), (-1800, -480, 0), (-1533, -400, -823), (-833, -520, -1331),
    (33, -360, -1331), (733, -460, -823),
]
line = [l for l in open(sys.argv[1]) if 'WEAVEPROBE obstacles' in l][-1]
margin = float(sys.argv[2])
clear = float(re.search(r'clear_clearance=([\d.]+)', line).group(1)) * 10
rocks = [((float(a) * 10, float(b) * 10, float(c) * 10), float(r) * 10) for a, b, c, r in
         re.findall(r'Vec3\(([-\d.e]+), ([-\d.e]+), ([-\d.e]+)\), ([\d.e]+)\)', line)]
def slack(p): return min(math.dist(p, c) - (r + clear) for c, r in rocks)
for i, (x, y0, z) in enumerate(LOOP_M):
    up = next(y for y in range(int(y0), 2000, 10) if slack((x, y, z)) >= margin)
    dn = next(y for y in range(int(y0), -3000, -10) if slack((x, y, z)) >= margin)
    print(f'{i}: y0 {y0}: up {up} (+{up - y0}), down {dn} ({dn - y0})')
