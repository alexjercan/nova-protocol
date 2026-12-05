"""Disposable: camera grid scored by its WORST open share over 4 layouts."""
import sys
sys.path.insert(0, '/tmp/nova-sound-audit')
import importlib.util, io, contextlib
spec = importlib.util.spec_from_file_location('m', '/tmp/nova-sound-audit/cam_eval2.py')
with contextlib.redirect_stdout(io.StringIO()):
    m = importlib.util.module_from_spec(spec); spec.loader.exec_module(m)
from cam_proj import proj
pts = [p for _, p in m.route(20)]
L = [(W, H, pan) for W, H in [(1024, 768), (1280, 720)] for pan in m.layouts(W, H).values()]
def score(C):
    worst = 1; off = 0
    for W, H, pan in L:
        ws = [m.where(proj(p, C, 45, W, H), W, H, pan) for p in pts]
        worst = min(worst, ws.count('open') / len(ws)); off = max(off, ws.count('off') / len(ws))
    med = sorted(m.px_per_100m(p, C, 1024, 768) for p in pts)[len(pts) // 2]
    return worst, off, med
rows = []
for x in range(-2000, 1201, 200):
    for y in range(-600, 2401, 200):
        for z in range(2000, 6001, 200):
            w, off, med = score((x, y, z))
            if off == 0: rows.append((w, med, (x, y, z)))
for floor in (25.0, 20.0, 17.0, 15.0):
    best = max((r for r in rows if r[1] >= floor), default=None)
    print(f'scale >= {floor} px/100m: {best}')
for C in [(0, 1010, 3380), (1200, 1900, 4400)]:
    print(C, score(C))
