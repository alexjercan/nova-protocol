"""Disposable: project the weave route for a menu camera position and score visibility.

Calibrated: fov 45 deg vertical, 1024x768 window, look_at origin (fit to 3 NAV
beacons within 1 px in weave-ship-1 frames). Panels measured from the same frames.
"""
import math, sys
sys.path.insert(0, '/tmp/nova-sound-audit')
from cam_proj import proj
W, H = 1024, 768
PANELS = {'menu': (704, 213, 986, 727), 'cards': (39, 508, 450, 728)}
LOOP = [(1000,100,0),(733,-1050,823),(33,100,1331),(-833,-1050,1331),(-1533,100,823),
        (-1800,-1050,0),(-1533,100,-823),(-833,-1050,-1331),(33,100,-1331),(733,-1050,-823)]
def where(p):
    x, y = p
    if not (0 <= x < W and 0 <= y < H): return 'off'
    for k, (a, b, c, d) in PANELS.items():
        if a <= x <= c and b <= y <= d: return k
    return 'open'
def route(n=40):
    for i in range(10):
        a, b = LOOP[i], LOOP[(i + 1) % 10]
        for s in range(n):
            t = s / n
            yield i, tuple(a[k] + (b[k] - a[k]) * t for k in range(3))
def score(C, fov=45):
    pts = [(i, where(proj(p, C, fov, W, H))) for i, p in route()]
    return sum(1 for _, w in pts if w == 'open') / len(pts), pts
def bounds(C, fov=45):
    xs = [proj(p, C, fov, W, H) for _, p in route()]
    return (round(min(x for x, _ in xs)), round(min(y for _, y in xs)), round(max(x for x, _ in xs)), round(max(y for _, y in xs)))
if __name__ == '__main__':
    C = tuple(map(float, sys.argv[1].split(','))) if len(sys.argv) > 1 else (0, 1010, 3380)
    s, pts = score(C)
    print(f'camera {C}: open {s:.0%}; route bounds px {bounds(C)}')
    for i, m in enumerate(LOOP):
        print(f'  mark {i} {m}: px {tuple(round(v) for v in proj(m, C, 45, W, H))} {where(proj(m, C, 45, W, H))}')
    from collections import Counter
    print('  route samples:', dict(Counter(w for _, w in pts)))
