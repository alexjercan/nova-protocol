"""Disposable: judge WEAVEPROBE advances by the real ship position against the new marks."""
import re, math, sys, datetime
LOOP=[(1000,100,0),(733,-1050,823),(33,100,1331),(-833,-1050,1331),(-1533,100,823),(-1800,-1050,0),(-1533,100,-823),(-833,-1050,-1331),(33,100,-1331),(733,-1050,-823)]
t0=None
for l in open(sys.argv[1]):
    if 'advance' not in l: continue
    ts=datetime.datetime.fromisoformat(l.split()[0].replace('Z','+00:00')); t0=t0 or ts
    to=int(re.search(r'to=(\d+)',l).group(1)); pos=[float(x)*10 for x in re.search(r'pos=\[([^\]]+)\]',l).group(1).split(',')]
    r=(to-1)%10
    print(f'+{(ts-t0).total_seconds():6.1f}s advance to {to}: pos {tuple(round(p) for p in pos)} m, {math.dist(pos,LOOP[r]):.0f} m from mark {r}')
