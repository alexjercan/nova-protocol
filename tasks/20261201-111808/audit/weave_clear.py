"""Disposable: which WEAVE_LOOP marks sit inside a rock's planner clearance.

Usage: weave_clear.py <obstacle-dump-line-file>
Reads the LAST `WEAVEPROBE obstacles` line (largest list). Units: engine u (10 m).
"""
import re, sys, math

LOOP_M = [
    (1000, -380, 0), (733, -500, 823), (33, -420, 1331), (-833, -550, 1331),
    (-1533, -350, 823), (-1800, -480, 0), (-1533, -400, -823), (-833, -520, -1331),
    (33, -360, -1331), (733, -460, -823),
]
if len(sys.argv) > 2:
    LOOP_M = [tuple(map(float, p.split(','))) for p in sys.argv[2].split(';')]

line = [l for l in open(sys.argv[1]) if 'WEAVEPROBE obstacles' in l][-1]
clear = float(re.search(r'clear_clearance=([\d.]+)', line).group(1))
rocks = [(tuple(map(float, m[:3])), float(m[3])) for m in
         re.findall(r'Vec3\(([-\d.e]+), ([-\d.e]+), ([-\d.e]+)\), ([\d.e]+)\)', line)]
print(f'rocks={len(rocks)} clear_clearance={clear:.2f} u')
worst = 1e9
for i, p in enumerate(LOOP_M):
    pu = tuple(c / 10 for c in p)
    slack = min((math.dist(pu, c) - (r + clear), c, r) for c, r in rocks)
    worst = min(worst, slack[0])
    tag = 'BURIED' if slack[0] < 0 else 'clear'
    print(f'{i}: {p} m  margin {slack[0]*10:7.1f} m  {tag}  nearest rock r={slack[2]*10:.0f} m at {tuple(round(c*10) for c in slack[1])} m')
print(f'worst margin {worst*10:.1f} m')
