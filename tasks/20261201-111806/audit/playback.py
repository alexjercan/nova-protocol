"""Predict the full-slider playback level of each clip at or inside its
category's reference distance: file level + engine gain (-23 - looped LUFS)
+ category level_db. Mapping file -> category is read from call sites;
rows marked ~ are approximate."""
import json, sys
LEVEL = dict(Collapse=-1, Explosion=-3, HeavyWeapon=-1, Launch=-9, Ignition=-12, Weapon=-14,
    Impact=-13, HeavyImpact=-8, TorpedoDeath=-10, Reload=-16, Machinery=-22, Pickup=-16, Mining=-14,
    DryFire=-20, Drive=-2, Rcs=-24, Charge=-6, Alarm=-5, Cockpit=-6, CockpitTick=-12, UiClick=-14,
    UiTick=-15, UiConfirm=-9, UiError=-9, Notice=-8, Objective=-5, Comms=-11, Editor=-9, Preview=-6,
    TerminalBed=-24, Music=-16)
if len(sys.argv) > 3:
    LEVEL.update(json.load(open(sys.argv[3])))
CAT = {
 'explosion':'Explosion','destroy_rock':'Explosion','torpedo_detonate':'Explosion','destroy_ship':'Collapse',
 'railgun_fire':'HeavyWeapon','railgun_impact':'HeavyImpact','turret_fire':'Weapon','pdc_twin_fire':'Weapon',
 'impact':'Impact','impact_pierce':'Impact','impact_explosive':'Impact','impact_rock':'Impact',
 'torpedo_launch':'Launch','torpedo_ignite':'Ignition','torpedo_dud':'TorpedoDeath','torpedo_intercept':'TorpedoDeath',
 'railgun_reload':'Reload','torpedo_rack':'Reload','thruster_loop':'Drive','thruster_vector_loop':'Drive',
 'thruster_capital_loop':'Drive','rcs_loop':'Rcs','railgun_charge':'Charge','dry_fire':'DryFire',
 'salvage_pickup':'Pickup','mining_pulse':'Mining','mining_door_open':'Machinery','mining_door_close':'Machinery',
 'bay_door':'Machinery','cargo_eject':'Machinery','dock_clamp':'Machinery','dock_release':'Machinery',
 'pdc_stow_open':'Machinery','pdc_stow_close':'Machinery',
 'warn_hull':'Alarm','warn_lock':'Alarm','lock_on':'Cockpit','lock_off':'Cockpit','safety_on':'Cockpit',
 'kill_confirm':'Cockpit','ammo_dry':'Cockpit','radar_deny':'Cockpit','radar_retarget':'CockpitTick','torpedo_closing':'CockpitTick',
 'menu_select':'UiClick~','ui_toggle':'UiClick~','menu_back':'UiClick~','nova_back':'UiClick~','menu_focus':'UiTick~',
 'ui_tick':'UiTick~','nova_tick':'UiTick~','nova_key':'UiTick~','nova_ok':'UiConfirm~','nova_enter':'UiConfirm~',
 'payout':'UiConfirm','nova_coil':'UiConfirm~','nova_powerup':'UiConfirm~','nova_powerdown':'UiConfirm~',
 'nova_error':'UiError~','editor_deny':'Editor~','editor_place':'Editor','editor_remove':'Editor','editor_rotate':'Editor',
 'hud_notice':'Notice','objective_new':'Objective','objective_complete':'Objective','objective_fail':'Objective',
 'comms_line':'Comms','nova_bed':'TerminalBed'}
rows = json.load(open(sys.argv[1]))
music = json.load(open(sys.argv[2]))
out = []
for r in rows:
    name = r['file'].rsplit('/', 1)[1][:-4]
    if name.startswith('music') or r['file'].endswith('.ogg'):
        cat = 'Music'
    else:
        cat = CAT[name]
    lv = LEVEL[cat.rstrip('~')]
    g = -23 - r['looped_lufs']
    out.append(dict(name=name, cat=cat, dur=r['dur_s'], level=lv, gain=round(g, 1),
        loop_out=round(-23 + lv, 1), k50_out=round(r['k50_lufs'] + g + lv, 1),
        mom_out=round(r['max_momentary_lufs'] + g + lv, 1), peak_out=round(r['peak_dbfs'] + g + lv, 1),
        tp_out=round(r['true_peak_dbtp'] + g + lv, 1)))
for m in music:
    g = -23 - m['looped_lufs']; lv = LEVEL['Music']
    out.append(dict(name=m['file'].rsplit('/',1)[1][:-4], cat='Music', dur=m['dur_s'], level=lv, gain=round(g,1),
        loop_out=round(-23+lv,1), k50_out=None, mom_out=round(m['max_momentary_lufs']+g+lv,1),
        peak_out=round(m['peak_dbfs']+g+lv,1), tp_out=round(m['true_peak_dbtp']+g+lv,1)))
json.dump(out, open(sys.argv[1].replace('.json', '.playback.json'), 'w'), indent=1)
print(f"{'cue':24s} {'category':13s} {'dur':>5s} {'lvl':>4s} {'gain':>5s} {'mean':>6s} {'k50':>6s} {'mom':>6s} {'tpOut':>6s}")
for o in sorted(out, key=lambda o: -(o['k50_out'] if o['k50_out'] is not None else o['mom_out'])):
    k = '' if o['k50_out'] is None else f"{o['k50_out']:6.1f}"
    print(f"{o['name']:24s} {o['cat']:13s} {o['dur']:5.2f} {o['level']:4.0f} {o['gain']:+5.1f} {o['loop_out']:6.1f} {k:>6s} {o['mom_out']:6.1f} {o['tp_out']:+6.1f}")
