#!/usr/bin/env python3
"""Run the soak drills (examples/drills/) strictly one at a time, and report.

    nix develop --command python3 scripts/run-drills.py run [NAME ...]
    python3 scripts/run-drills.py report

`run` plays every drill of the Cargo catalog, or the named ones, from the
binaries `cargo build --profile drill --features debug --example NAME` built.
It never builds, so a compiler can not share a run. Each drill writes to
`<out>/<name>/`; one that already has a `result.json` is skipped, so a stopped
sweep resumes where it was (`--again` plays it again).

Drills play on a private Xvfb and draw to a GPU image (see
`examples/shared/drill/screen.rs`): nothing opens on the desktop, and the
virtual server's slow present is not part of the frame.

It waits while a compiler runs, while other programs keep more than
`QUIET_CORES` cores busy, or while `<out>/HOLD` exists, always between two
drills: these numbers are only worth having from a quiet machine. A result says
how many cores other programs used beside the drill (`cores_busy_beside`). `--patience
SECS` plays on a busy machine after that long: for its checks and crashes, never
its times. `--bin DIR`
plays binaries kept from an earlier build, for a before and after of one set.
"""

from __future__ import annotations

import argparse
import json
import os
import re
import resource
import signal
import subprocess
import sys
import time
from contextlib import contextmanager
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
PATH = re.compile(r'^path = "examples/drills/(\w+)\.rs"$', re.M)
# A drill ends itself: its own deadline is its timeline plus six minutes. This
# is the backstop for a process that no longer runs its own clock.
HUNG_SECS = 1500
# A failed sound device makes the audio stream log an error in a tight loop: one
# run wrote 22 GB in four minutes and took the machine's memory with it.
FLOOD_BYTES = 200_000_000
# The most cores other programs may keep busy when a drill starts.
QUIET_CORES = 3.0
NOISY = re.compile(r"rustc|rust-lld|ld\.lld|mold|clang(\+\+)?(-\d+)?|cc1(plus)?")


def noisy() -> list[str]:
    """The compilers running right now, by process name."""
    found = []
    for comm in Path("/proc").glob("[0-9]*/comm"):
        try:
            name = comm.read_text().strip()
        except OSError:
            continue
        if NOISY.fullmatch(name):
            found.append(name)
    return found


def cpu_seconds() -> float:
    """The CPU seconds the machine has spent busy since boot."""
    ticks = [int(tick) for tick in Path("/proc/stat").read_text().split("\n")[0].split()[1:9]]
    return (sum(ticks) - ticks[3] - ticks[4]) / os.sysconf("SC_CLK_TCK")


def cores_busy(secs: float = 10.0) -> float:
    """How many cores the machine keeps busy over the next `secs`."""
    busy = cpu_seconds()
    began = time.time()
    time.sleep(secs)
    return round((cpu_seconds() - busy) / (time.time() - began), 1)


def game_cpu_seconds() -> float:
    """The CPU seconds of every drill this process has waited for."""
    spent = resource.getrusage(resource.RUSAGE_CHILDREN)
    return spent.ru_utime + spent.ru_stime


@contextmanager
def hidden_display():
    """A private X server, so no drill ever opens on the desktop."""
    read, write = os.pipe()
    server = subprocess.Popen(
        ["Xvfb", "-displayfd", str(write), "-screen", "0", "1920x1080x24",
         "-nolisten", "tcp"],
        pass_fds=[write], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
    )
    os.close(write)
    try:
        with os.fdopen(read) as pipe:
            number = pipe.readline().strip()
        if not number:
            sys.exit("Xvfb did not start")
        yield f":{number}"
    finally:
        server.terminate()
        server.wait()


def play(name: str, args: argparse.Namespace, display: str) -> None:
    out = args.out / name
    if (out / "result.json").exists() and not args.again:
        print(f"{name}: already played", flush=True)
        return
    binary = args.bin / name
    if not binary.exists():
        print(f"{name}: not built ({binary})", flush=True)
        return
    patience = time.monotonic() + args.patience
    while busy := noisy() * (time.monotonic() < patience) + ["HOLD"] * (
        args.out / "HOLD"
    ).exists():
        print(f"{name}: waiting for {', '.join(sorted(set(busy)))}", flush=True)
        time.sleep(15)
    # What the rest of the machine does: a mean from a busy one does not compare.
    while (load := cores_busy()) > QUIET_CORES and time.monotonic() < patience:
        print(f"{name}: waiting for a quiet machine, {load} cores busy", flush=True)
        time.sleep(20)
    out.mkdir(parents=True, exist_ok=True)
    # A silent sound device: nothing is heard on the desktop, and a real one
    # that drops out makes the game log errors without end.
    silent = args.out.resolve() / "silent.conf"
    silent.write_text("pcm.!default { type null }\nctl.!default { type null }\n")
    env = {key: value for key, value in os.environ.items() if key != "WAYLAND_DISPLAY"}
    env |= {
        "DISPLAY": display,
        "NOVA_AUTOPILOT": "1",
        "NOVA_DRILL_OUT": str(out),
        "ALSA_CONFIG_PATH": str(silent),
        "BEVY_ASSET_ROOT": str(args.assets.resolve()),
        "RUST_BACKTRACE": "1",
    }
    began = time.time()
    busy_at_start, game_at_start = cpu_seconds(), game_cpu_seconds()
    code = None
    with open(out / "run.log", "wb") as log:
        game = subprocess.Popen(
            [binary], cwd=ROOT, env=env, stdout=log, stderr=subprocess.STDOUT
        )
        try:
            while code is None:
                try:
                    code = game.wait(timeout=1)
                except subprocess.TimeoutExpired:
                    if time.time() - began > HUNG_SECS:
                        code = "hung"
                    elif os.fstat(log.fileno()).st_size > FLOOD_BYTES:
                        code = "flood"
        finally:
            if game.poll() is None:
                game.kill()
                game.wait()
    if code == "flood":
        # No result: the next `run` plays it again.
        os.truncate(out / "run.log", 1_000_000)
        print(f"{name}: exit flood, its log passed {FLOOD_BYTES} bytes", flush=True)
        return
    wall = time.time() - began
    others = (cpu_seconds() - busy_at_start - (game_cpu_seconds() - game_at_start)) / wall
    text = re.sub(r"\x1b\[[0-9;]*m", "", (out / "run.log").read_text(errors="replace"))
    result = {
        "drill": name,
        "exit": code,
        "cores_busy_before": load,
        "cores_busy_beside": round(others, 1),
        "wall_secs": round(wall, 1),
        "panics": re.findall(r"^thread .* panicked at .*(?:\n.*)?", text, re.M)[:5],
        "errors": len(re.findall(r"^\S+ +ERROR ", text, re.M)),
        "warnings": len(re.findall(r"^\S+ +WARN ", text, re.M)),
    }
    (out / "result.json").write_text(json.dumps(result, indent=2))
    print(f"{name}: {load} cores busy before, {others:.1f} beside, exit {code} after {result['wall_secs']} s, "
          f"{result['errors']} errors, {len(result['panics'])} panics", flush=True)


def report(args: argparse.Namespace) -> None:
    rows, faults, loads = [], [], []
    for path in sorted(args.out.glob("*/result.json")):
        result = json.loads(path.read_text())
        name = result["drill"]
        loads.append((max(result["cores_busy_before"], result.get("cores_busy_beside", 0)), name))
        if result["exit"] != 0 or result["panics"]:
            faults.append(f"{name}: exit {result['exit']} {' '.join(result['panics'][:1])}")
        summary = path.parent / "summary.json"
        if not summary.exists():
            faults.append(f"{name}: no summary, the run did not finish")
            continue
        drill = json.loads(summary.read_text())
        faults += [
            f"{name}: FAILED {check['slug']}: {check['read']}"
            for check in drill["checks"] if not check["held"]
        ]
        rows += [(name, act) for act in drill["acts"][1:]]
    print(f"{'drill':34}{'act':34}{'mean':>7}{'p50':>7}{'p99':>8}{'max':>8}"
          f"{'>16.7':>7}{'>33':>6}{'>100':>6}{'fps':>7}")
    key = {"mean": "mean_ms", "p99": "p99_ms", "max": "max_ms"}.get(args.sort)
    if key:
        rows.sort(key=lambda row: -row[1][key])
    for name, act in rows:
        fps = 1000 / act["mean_ms"] if act["mean_ms"] else 0
        print(f"{name.removeprefix('drill_'):34.33}{act['act']:34.33}{act['mean_ms']:7.2f}"
              f"{act['p50_ms']:7.2f}{act['p99_ms']:8.2f}{act['max_ms']:8.1f}"
              f"{act['over_16ms']:7}{act['over_33ms']:6}{act['over_100ms']:6}{fps:7.0f}")
    print("\nbusiest machines (cores busy before or beside the drill): "
          + ", ".join(f"{name} {load}" for load, name in sorted(loads, reverse=True)[:8]))
    print("\n".join(["", "faults:"] + (faults or ["none"])))


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("verb", choices=["run", "report"])
    parser.add_argument("names", nargs="*")
    parser.add_argument("--out", type=Path, default=ROOT / "target/drills")
    parser.add_argument("--bin", type=Path, default=ROOT / "target/drill/examples")
    # The folder that holds `assets/`. Drills read it as they run, so a copy
    # keeps a long pass whole while content changes in the checkout.
    parser.add_argument("--assets", type=Path, default=ROOT)
    parser.add_argument("--again", action="store_true")
    parser.add_argument("--patience", type=float, default=float("inf"))
    parser.add_argument("--sort", choices=["name", "mean", "p99", "max"], default="name")
    args = parser.parse_args()
    args.out, args.bin = args.out.absolute(), args.bin.absolute()
    if args.verb == "report":
        report(args)
        return
    catalog = PATH.findall((ROOT / "Cargo.toml").read_text())
    if unknown := set(args.names) - set(catalog):
        sys.exit(f"no such drill: {', '.join(sorted(unknown))}")
    # A plain `kill` of the runner must still take the game and the X server.
    signal.signal(signal.SIGTERM, lambda *_: sys.exit("stopped"))
    with hidden_display() as display:
        for name in args.names or catalog:
            play(name, args, display)


if __name__ == "__main__":
    main()
