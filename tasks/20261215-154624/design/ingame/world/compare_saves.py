"""Compare the asteroid records of two world saves.

Usage: python3 -I compare_saves.py <state-a.ron> <state-b.ron>
Each `body:Asteroid((...))` record is cut out with balanced brackets and keyed
by its seed. Reports, per save, how many rocks are marked or carved, and for
every rock that is marked or carved in either save whether the two records are
byte-equal; when not, the first differing field path.
"""
import hashlib, re, sys


def records(path):
    text = open(path).read()
    out = {}
    for m in re.finditer(r"body:Asteroid\(\(", text):
        start = m.end() - 1
        depth = 0
        for i in range(start, len(text)):
            c = text[i]
            if c in "([{":
                depth += 1
            elif c in ")]}":
                depth -= 1
                if depth == 0:
                    break
        body = text[start:i + 1]
        seed = re.search(r"seed:(\d+)", body).group(1)
        out[seed] = body
    return out


def summary(body):
    marks = re.search(r"damage_marks:\((\[.*?\])\)", body).group(1)
    count = 0 if marks == "[]" else marks.count("at:")
    carved = "carved:Some(" in body
    landed = "landed:Some(" in body
    drawn = "drawn:Some(" in body
    mined = re.search(r"mined_ore:([^,]+)", body).group(1)
    return f"marks {count} carved {carved} landed {landed} drawn {drawn} mined_ore {mined} bytes {len(body)}"


def first_difference(a, b):
    for i, (x, y) in enumerate(zip(a, b)):
        if x != y:
            keys = re.findall(r"([a-z_]+):", a[max(0, i - 400):i])
            return f"at byte {i} after key `{keys[-1] if keys else '?'}`: {a[i:i + 60]!r} vs {b[i:i + 60]!r}"
    return f"one is a prefix of the other ({len(a)} vs {len(b)} bytes)"


a, b = records(sys.argv[1]), records(sys.argv[2])
print(f"A {sys.argv[1]}: {len(a)} rocks")
print(f"B {sys.argv[2]}: {len(b)} rocks")
touched = sorted(s for s in set(a) | set(b)
                 if any(r.get(s) and ("carved:Some(" in r[s] or "damage_marks:([])" not in r[s]) for r in (a, b)))
for seed in touched:
    ra, rb = a.get(seed), b.get(seed)
    print(f"rock {seed}")
    print(f"  A: {summary(ra) if ra else 'absent'}")
    print(f"  B: {summary(rb) if rb else 'absent'}")
    if ra and rb:
        same = ra == rb
        print(f"  byte-equal: {same}; sha256 A {hashlib.sha256(ra.encode()).hexdigest()[:16]} B {hashlib.sha256(rb.encode()).hexdigest()[:16]}")
        if not same:
            print("  first difference " + first_difference(ra, rb))
untouched_same = sum(1 for s in set(a) & set(b) if s not in touched and a[s] == b[s])
print(f"untouched rocks present in both and byte-equal: {untouched_same} of {len((set(a) & set(b)) - set(touched))}")
