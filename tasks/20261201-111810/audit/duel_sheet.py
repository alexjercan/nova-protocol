"""Disposable: per run, 4 frames from 3.5 s before to 1.5 s after the rival defeat (t_real), cropped to the game window."""
import json, os, subprocess, sys
rows = []
for run in sys.argv[2:]:
    D = f'/tmp/claude-1000/nova-menu-runs/{run}'
    t = next(json.loads(l)['t_real'] for l in open(f'{D}/timeline.jsonl')
             if '"ondefeated"' in l and 'duel_rival' in l)
    frames = sorted(os.listdir(f'{D}/frames'))
    ms = [(int(f[1:8]) / 1000 + 0.9, f) for f in frames]
    for target in (t - 3.5, t - 2.0, t - 0.5, t + 1.5):
        rows.append(f'{D}/frames/' + min(ms, key=lambda m: abs(m[0] - target))[1])
subprocess.run(['montage', *rows, '-crop', '1000x520+100+0', '-tile', '4x', '-geometry', '480x250+2+2', sys.argv[1]], check=True)
print(sys.argv[1], len(rows))
