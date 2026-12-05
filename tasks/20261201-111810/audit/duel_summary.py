"""Disposable: first rival plate loss, rival defeat, victor fate per duel run (scenario_elapsed, first duel only)."""
import json, sys
for d in sys.argv[1:]:
    first = defeat = victor = None; starts = 0
    for l in open(f'/tmp/claude-1000/nova-menu-runs/{d}/timeline.jsonl'):
        try: e = json.loads(l)
        except Exception: continue
        if e.get('name') == 'onstart': starts += 1
        if starts != 1: continue
        se, nm, data = e.get('scenario_elapsed'), e.get('name'), e.get('data') or {}
        if nm == 'ondestroyed' and first is None and str(data.get('id','')).startswith('plate'): first = se
        if nm == 'ondefeated' and data.get('id') == 'duel_rival' and defeat is None: defeat = se
        if nm == 'ondefeated' and data.get('id') == 'duel_victor' and victor is None: victor = se
    print(f'{d}: first_plate={first} rival_defeated={defeat} victor_defeated={victor}')
