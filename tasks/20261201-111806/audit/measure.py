"""Offline loudness audit for Nova sound assets.

Mirrors crates/nova_sound/src/loudness.rs: K-weighting, 400 ms blocks every
100 ms, clip looped to >= 4 s, -70 abs gate, -10 LU rel gate. Also reports
sample peak, 4x true peak, RMS, duration, crest, and max momentary loudness
of the clip padded once (not looped), which shows the transient level.
"""
import hashlib, json, math, sys, wave
import numpy as np
from scipy import signal

def kweight(rate):
    f0, g, q = 1681.974450955533, 3.999843853973347, 0.7071752369554196
    k = math.tan(math.pi * f0 / rate); vh = 10 ** (g / 20); vb = vh ** 0.4996667741545416
    a0 = 1 + k / q + k * k
    b1 = [(vh + vb * k / q + k * k) / a0, 2 * (k * k - vh) / a0, (vh - vb * k / q + k * k) / a0]
    a1 = [1, 2 * (k * k - 1) / a0, (1 - k / q + k * k) / a0]
    f0, q = 38.13547087602444, 0.5003270373238773
    k = math.tan(math.pi * f0 / rate); a0 = 1 + k / q + k * k
    b2 = [1, -2, 1]; a2 = [1, 2 * (k * k - 1) / a0, (1 - k / q + k * k) / a0]
    return (b1, a1), (b2, a2)

def blocks(x, rate):
    (b1, a1), (b2, a2) = kweight(rate)
    y = signal.lfilter(b2, a2, signal.lfilter(b1, a1, x))
    e = y * y
    blk, stp = round(0.4 * rate), round(0.1 * rate)
    c = np.concatenate([[0], np.cumsum(e)])
    starts = np.arange(0, len(e) - blk + 1, stp)
    return (c[starts + blk] - c[starts]) / blk

def lufs(ms):
    return -0.691 + 10 * np.log10(np.maximum(ms, 1e-30))

def gated(bl):
    a = bl[lufs(bl) > -70]
    if len(a) == 0: return None
    rg = lufs(a.mean()) - 10
    g = a[lufs(a) > rg]
    return float(lufs(g.mean()))

def read(path):
    if path.endswith('.wav'):
        with wave.open(path) as w:
            ch, sw, rate, n = w.getnchannels(), w.getsampwidth(), w.getframerate(), w.getnframes()
            raw = w.readframes(n)
        assert sw == 2, path
        x = np.frombuffer(raw, '<i2').astype(np.float64) / 32768.0
        x = x.reshape(-1, ch).mean(axis=1) if ch > 1 else x
        return x, rate, ch
    import subprocess
    out = subprocess.run(['ffmpeg', '-v', 'error', '-i', path, '-f', 'f32le', '-ac', '1', '-ar', '44100', '-'], capture_output=True, check=True).stdout
    return np.frombuffer(out, '<f4').astype(np.float64), 44100, 0

def measure(path):
    x, rate, ch = read(path)
    n = len(x)
    reps = max(1, math.ceil(math.ceil(4.0 * rate) / n))
    looped = gated(blocks(np.tile(x, reps), rate))
    padded = np.concatenate([x, np.zeros(round(0.4 * rate))])
    mom = blocks(padded, rate)
    (b1, a1), (b2, a2) = kweight(rate)
    kw = signal.lfilter(b2, a2, signal.lfilter(b1, a1, padded))
    w = round(0.05 * rate)
    c = np.concatenate([[0], np.cumsum(kw * kw)])
    k50 = float(lufs(((c[w:] - c[:-w]) / w).max())) if len(kw) > w else None
    spec = np.abs(np.fft.rfft(x)) ** 2
    fr = np.fft.rfftfreq(n, 1 / rate)
    centroid = float((spec * fr).sum() / spec.sum())
    harsh = float(10 * np.log10(spec[(fr >= 2000) & (fr < 6000)].sum() / spec.sum()))
    low = float(10 * np.log10(spec[fr < 250].sum() / spec.sum()))
    env = np.abs(signal.hilbert(x)); pk_i = int(np.argmax(env))
    above = np.where(env > env.max() * 10 ** (-20 / 20))[0]
    peak = float(np.max(np.abs(x)))
    tp = float(np.max(np.abs(signal.resample_poly(x, 4, 1))))
    rms = float(np.sqrt(np.mean(x * x)))
    db = lambda v: 20 * math.log10(v) if v > 0 else -999
    return dict(file=path, sha256=hashlib.sha256(open(path, 'rb').read()).hexdigest()[:16],
                dur_s=round(n / rate, 3), ch=ch, peak_dbfs=round(db(peak), 2), true_peak_dbtp=round(db(tp), 2),
                rms_dbfs=round(db(rms), 2), crest_db=round(db(peak) - db(rms), 2),
                looped_lufs=None if looped is None else round(looped, 2),
                k50_lufs=None if k50 is None else round(k50, 2), centroid_hz=round(centroid),
                band_2k6k_db=round(harsh, 1), band_lt250_db=round(low, 1),
                attack_ms=round(pk_i / rate * 1000, 1), above_m20db_ms=round((above[-1] - above[0]) / rate * 1000),
                max_momentary_lufs=round(float(lufs(mom.max())), 2) if len(mom) else None)

if __name__ == '__main__':
    rows = [measure(p) for p in sys.argv[1:]]
    json.dump(rows, sys.stdout, indent=1)
