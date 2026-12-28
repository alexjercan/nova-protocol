#!/usr/bin/env python3
"""Tiered test runner for Nova Protocol (always uses --features debug).

Tiers:
  smoke1  (~5% of tests)  Fast per-PR / per-merge gate covering core invariants.
  smoke2  (~20% of tests) End-of-sprint gate across all major subsystems.
  full    (100% of tests) Full CI/release suite (or fallback if smoke2 fails).

Usage:
  nix develop --command python3 scripts/test-tier.py smoke1
  nix develop --command python3 scripts/test-tier.py smoke2
  nix develop --command python3 scripts/test-tier.py full
  python3 scripts/test-tier.py smoke1 --dry-run
"""

from __future__ import annotations

import argparse
import os
import re
import resource
import shutil
import subprocess
import sys
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent

# Every command includes `-p nova-protocol --features debug` so Cargo reuses
# the single warm Bevy/avian feature graph without recompiling dependencies.
SMOKE1_STEPS: list[tuple[str, list[str]]] = [
    ("nova_events (lib)", ["cargo", "test", "-p", "nova-protocol", "-p", "nova_events", "--lib", "--features", "debug"]),
    ("nova_gameplay (jobs)", ["cargo", "test", "-p", "nova-protocol", "-p", "nova_gameplay", "--lib", "--features", "debug", "--", "jobs::"]),
    ("nova_gameplay (rounds)", ["cargo", "test", "-p", "nova-protocol", "-p", "nova_gameplay", "--lib", "--features", "debug", "--", "rounds::"]),
    ("nova_gameplay (inventory)", ["cargo", "test", "-p", "nova-protocol", "-p", "nova_gameplay", "--lib", "--features", "debug", "--", "inventory::"]),
    ("nova_ship (flight::dock)", ["cargo", "test", "-p", "nova-protocol", "-p", "nova_ship", "--lib", "--features", "debug", "--", "flight::tests::dock::"]),
    ("nova_ship (integrity)", ["cargo", "test", "-p", "nova-protocol", "-p", "nova_ship", "--lib", "--features", "debug", "--", "sections::integrity::"]),
    ("nova_world_base (save)", ["cargo", "test", "-p", "nova-protocol", "-p", "nova_world_base", "--lib", "--features", "debug", "--", "save::tests::"]),
    ("nova_core (integration smoke)", ["cargo", "test", "-p", "nova-protocol", "-p", "nova_core", "--test", "integration", "--features", "debug", "--", "cubemap_meta_app_config"]),
]

SMOKE2_STEPS: list[tuple[str, list[str]]] = [
    ("nova_events (lib)", ["cargo", "test", "-p", "nova-protocol", "-p", "nova_events", "--lib", "--features", "debug"]),
    ("nova_gameplay (lib)", ["cargo", "test", "-p", "nova-protocol", "-p", "nova_gameplay", "--lib", "--features", "debug"]),
    ("nova_ship (flight::dock)", ["cargo", "test", "-p", "nova-protocol", "-p", "nova_ship", "--lib", "--features", "debug", "--", "flight::tests::dock::"]),
    ("nova_ship (integrity)", ["cargo", "test", "-p", "nova-protocol", "-p", "nova_ship", "--lib", "--features", "debug", "--", "sections::integrity::"]),
    ("nova_world (lib)", ["cargo", "test", "-p", "nova-protocol", "-p", "nova_world", "--lib", "--features", "debug"]),
    ("nova_world_base (save)", ["cargo", "test", "-p", "nova-protocol", "-p", "nova_world_base", "--lib", "--features", "debug", "--", "save::tests::"]),
    ("nova_scenario (loader::lifecycle)", ["cargo", "test", "-p", "nova-protocol", "-p", "nova_scenario", "--lib", "--features", "debug", "--", "loader::lifecycle::"]),
    ("nova_scenario (actions::spawn)", ["cargo", "test", "-p", "nova-protocol", "-p", "nova_scenario", "--lib", "--features", "debug", "--", "actions::spawn::"]),
    ("nova_hud (lib)", ["cargo", "test", "-p", "nova-protocol", "-p", "nova_hud", "--lib", "--features", "debug"]),
    ("nova_interface (lib)", ["cargo", "test", "-p", "nova-protocol", "-p", "nova_interface", "--lib", "--features", "debug"]),
    ("nova_ui (lib)", ["cargo", "test", "-p", "nova-protocol", "-p", "nova_ui", "--lib", "--features", "debug"]),
    ("nova_menu (lib)", ["cargo", "test", "-p", "nova-protocol", "-p", "nova_menu", "--lib", "--features", "debug"]),
    ("nova_core (integration)", ["cargo", "test", "-p", "nova-protocol", "-p", "nova_core", "--test", "integration", "--features", "debug"]),
]

FULL_STEPS: list[tuple[str, list[str]]] = [
    ("workspace (lib + bins + tests)", ["cargo", "test", "--workspace", "--features", "debug", "--lib", "--bins", "--tests"]),
    ("workspace (doc)", ["cargo", "test", "--workspace", "--features", "debug", "--doc"]),
    ("wfc_arena (example tests)", ["cargo", "test", "-p", "nova-protocol", "--features", "debug", "--example", "wfc_arena"]),
]

TIERS = {
    "smoke1": SMOKE1_STEPS,
    "smoke2": SMOKE2_STEPS,
    "full": FULL_STEPS,
}

RESULT_RE = re.compile(r"test result: ok\. (\d+) passed; (\d+) failed; (\d+) ignored")


def main() -> int:
    parser = argparse.ArgumentParser(description="Run tiered Nova Protocol test suites.")
    parser.add_argument("tier", choices=["smoke1", "smoke2", "full"], help="Test tier to run")
    parser.add_argument("--dry-run", action="store_true", help="Print commands without executing")
    args = parser.parse_args()

    steps = TIERS[args.tier]
    if args.dry_run:
        for label, cmd in steps:
            print(f"# {label}\n{' '.join(cmd)}")
        return 0

    # Lower CPU/IO priority for test runs so background suites yield cleanly
    # to the interactive desktop and game (set NOVA_BUILD_NICE=0 to opt out).
    nice_env = os.environ.get("NOVA_BUILD_NICE", "19")
    if nice_env != "0":
        if hasattr(os, "nice"):
            try:
                os.nice(int(nice_env))
            except (OSError, ValueError):
                pass
        if shutil.which("ionice"):
            subprocess.run(
                ["ionice", "-c", "3", "-p", str(os.getpid())],
                stdout=subprocess.DEVNULL,
                stderr=subprocess.DEVNULL,
                check=False,
            )

    t_start = time.monotonic()
    total_passed = 0
    total_failed = 0
    total_ignored = 0

    for label, cmd in steps:
        t0 = time.monotonic()
        print(f"==> [{args.tier}] {label}", flush=True)
        proc = subprocess.run(cmd, cwd=ROOT, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True)
        dt = time.monotonic() - t0
        step_passed = 0
        for m in RESULT_RE.finditer(proc.stdout):
            p, f, ig = int(m.group(1)), int(m.group(2)), int(m.group(3))
            step_passed += p
            total_passed += p
            total_failed += f
            total_ignored += ig
        if proc.returncode != 0:
            print(proc.stdout[-4000:], file=sys.stderr)
            print(f"FAIL [{args.tier}] {label} ({dt:.2f}s, rc={proc.returncode})", file=sys.stderr)
            return proc.returncode
        print(f"    ok: {step_passed} passed ({dt:.2f}s)", flush=True)

    wall = time.monotonic() - t_start
    peak_rss_mib = resource.getrusage(resource.RUSAGE_CHILDREN).ru_maxrss / 1024.0
    print(
        f"\nSUMMARY [{args.tier}]: {total_passed} passed, {total_failed} failed, "
        f"{total_ignored} ignored in {wall:.2f}s (peak RSS {peak_rss_mib:.1f} MiB)",
        flush=True,
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
