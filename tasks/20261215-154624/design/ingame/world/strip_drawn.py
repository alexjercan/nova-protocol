"""Cut one rock record from two saves, drop its `drawn` value, compare the rest."""
import sys, hashlib
def record(path, seed):
    s = open(path).read()
    key = f"seed:{seed},"
    i = s.index(key)
    start = s.rindex("Asteroid((", 0, i)
    depth = 0
    for j in range(start + len("Asteroid"), len(s)):
        c = s[j]
        if c in "([{": depth += 1
        elif c in ")]}":
            depth -= 1
            if depth == 0: return s[start:j + 1]
def drop_drawn(r):
    k = r.index("drawn:")
    j = k + len("drawn:")
    if r.startswith("None", j): return r[:k] + r[j + 4:], "None"
    depth = 0
    for m in range(j, len(r)):
        c = r[m]
        if c in "([{": depth += 1
        elif c in ")]}":
            depth -= 1
            if depth == 0: return r[:k] + r[m + 1:], f"Some(... {m + 1 - j} bytes)"
a, b, seed = sys.argv[1], sys.argv[2], sys.argv[3]
ra, rb = record(a, seed), record(b, seed)
sa, da = drop_drawn(ra); sb, db = drop_drawn(rb)
print(f"A drawn {da}; B drawn {db}")
print(f"without drawn: A {len(sa)} bytes sha {hashlib.sha256(sa.encode()).hexdigest()[:16]}; B {len(sb)} bytes sha {hashlib.sha256(sb.encode()).hexdigest()[:16]}; equal {sa == sb}")
if sa != sb:
    n = next(i for i in range(min(len(sa), len(sb))) if sa[i] != sb[i])
    print("first diff at", n, repr(sa[max(0,n-60):n+60]), "vs", repr(sb[max(0,n-60):n+60]))
