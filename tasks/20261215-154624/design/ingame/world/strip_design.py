import re, sys, hashlib
sys.path.insert(0, sys.argv[3])
exec(open(sys.argv[3] + "/compare_saves.py").read().split("a, b = records")[0])
a, b = records(sys.argv[1]), records(sys.argv[2])
same = 0; diff = []
for s in sorted(set(a) & set(b)):
    ra = a[s]; rb = re.sub(r'design:"[^"]*",', '', b[s], count=1)
    if ra == rb: same += 1
    else: diff.append(s)
print(f"rocks {len(a)} vs {len(b)}; equal after dropping B's design field: {same}; differ: {len(diff)}")
for s in diff[:3]:
    ra = a[s]; rb = re.sub(r'design:"[^"]*",', '', b[s], count=1)
    i = next((k for k,(x,y) in enumerate(zip(ra,rb)) if x!=y), min(len(ra),len(rb)))
    keys = re.findall(r"([a-z_]+):", ra[max(0,i-400):i])
    print(s, len(ra), len(rb), "first diff", i, "after", keys[-1] if keys else "?", repr(ra[i:i+80]), "|", repr(rb[i:i+80]))
