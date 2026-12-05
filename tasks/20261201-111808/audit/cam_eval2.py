"""Disposable: weave route visibility per camera, window size and menu state.

Panels at 1024x768 fresh are measured from weave-ship-1 frames. Others are
derived from nova_menu layout code (card 282 px wide at right/bottom 40;
aside at left/bottom 40, width min(520, 40% W)); returning-player card height
adds the Continue group (40 + 4 + ~15 caption + 8 gap = ~67 px, ESTIMATE);
returning aside holds only the field note (offer answered), note height 96 px
as measured at 1024 (text rotates, so ESTIMATE).
"""
import sys, math
from collections import Counter
sys.path.insert(0, '/tmp/nova-sound-audit')
from cam_proj import proj
LOOP = [(1000,100,0),(733,-1050,823),(33,100,1331),(-833,-1050,1331),(-1533,100,823),
        (-1800,-1050,0),(-1533,100,-823),(-833,-1050,-1331),(33,100,-1331),(733,-1050,-823)]
def layouts(W, H):
    cx1 = W - 41; cx0 = cx1 - 282; cy1 = H - 41
    ax1 = 40 + min(520, 0.4 * W)
    return {
        'fresh': {'menu': (cx0, cy1 - 514, cx1, cy1), 'cards': (39, H - 40 - 220, ax1, H - 40)},
        'returning': {'menu': (cx0, cy1 - 581, cx1, cy1), 'cards': (39, H - 40 - 96, ax1, H - 40)},
    }
def where(p, W, H, panels):
    x, y = p
    if not (0 <= x < W and 0 <= y < H): return 'off'
    for k, (a, b, c, d) in panels.items():
        if a <= x <= c and b <= y <= d: return k
    return 'open'
def route(n=40):
    for i in range(10):
        a, b = LOOP[i], LOOP[(i + 1) % 10]
        for s in range(n):
            t = s / n
            yield i, tuple(a[k] + (b[k] - a[k]) * t for k in range(3))
def px_per_100m(P, C, W, H):
    a = proj(P, C, 45, W, H); b = proj((P[0] + 100, P[1], P[2]), C, 45, W, H)
    c = proj((P[0], P[1] + 100, P[2]), C, 45, W, H)
    return max(math.dist(a, b), math.dist(a, c))
CAMS = {'current': (0, 1010, 3380), 'A': (600, 2400, 3000), 'B': (-1000, 1600, 4200), 'C': (1200, 1900, 4400)}
for (W, H) in [(1024, 768), (1280, 720)]:
    for state, panels in layouts(W, H).items():
        print(f'== {W}x{H} {state}: menu {tuple(round(v) for v in panels["menu"])} cards {tuple(round(v) for v in panels["cards"])}')
        for name, C in CAMS.items():
            pts = [(i, where(proj(p, C, 45, W, H), W, H, panels)) for i, p in route()]
            cnt = Counter(w for _, w in pts)
            low = Counter(w for i, w in pts if LOOP[i][1] < 0 or LOOP[(i + 1) % 10][1] < 0)
            xy = [proj(p, C, 45, W, H) for _, p in route()]
            box = tuple(round(v) for v in (min(x for x, _ in xy), min(y for _, y in xy), max(x for x, _ in xy), max(y for _, y in xy)))
            tag = {'open': '.', 'off': 'X', 'menu': 'M', 'cards': 'C'}
            marks = ' '.join(str(i) + ':' + tag[where(proj(m, C, 45, W, H), W, H, panels)] for i, m in enumerate(LOOP))
            scale = sorted(px_per_100m(p, C, W, H) for _, p in route())
            print(f'  {name:7} open {cnt["open"]/len(pts):4.0%} off {cnt["off"]/len(pts):4.0%} menu {cnt["menu"]/len(pts):4.0%} cards {cnt["cards"]/len(pts):4.0%} '
                  f'| box {box} | marks(.=open X=off M=menu C=cards) {marks} | px/100m med {scale[len(scale)//2]:.1f} min {scale[0]:.1f}')
