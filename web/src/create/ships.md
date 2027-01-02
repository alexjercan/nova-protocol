# Ships for mods

Declare a reusable `ship` design once in `.nova` and spawn it by ID. A `ship` defines the section layout, while a `ship_presentation` with the same ID defines its pilot feedback sounds and hull warning threshold. Every ship collapses when its integrity reaches 10% or less of its starting integrity; to react at another threshold in a scenario, check `hp_fraction` in `on OnDamage`. A [Spaceship](../objects/#spaceship) spawn sets per-spawn fields such as position, pilot, allegiance, and allowed controls.

Use a new ID to add a ship design, or reuse a base ID to replace that design in every scenario that references it.

This page lists all ship and presentation fields. For syntax rules and asset schemes, see [`*.content.nova` syntax](../reference/#content-file-syntax).

<a id="why-a-ship-is-content"></a>
## Reusable ship designs

Declaring a ship's section layout once as a `ship` lets every scenario spawn it by ID. Any mod that overlays that ID updates every scenario that uses it.

## The ship declaration

```nova
ship my_mod/corvette {
  name = "My Corvette"
  sections = [
    { id = "fuselage", section = base/basic_controller_section, pos = (0, 0, 0) },
    { id = "aft", section = base/light_hull_section, pos = (0, 0, 1) },
    { id = "drive", section = base/basic_thruster_section, pos = (0, 0, 2), rot = (0, 180, 0) },
  ]
}
```

| field | type | meaning |
|---|---|---|
| id | `<namespace>/<name>` | Ship design ID referenced by spawns. Reusing a base ID replaces that design everywhere. |
| `name` | string | Display name shown in pickers (spawned ships take their in-game name from the scenario object). |
| `prop` | bool | `true` makes the design an object and not a ship. Omit it for a ship. See [Props](#props). |
| `sections` | list | Section layout: each entry has a ship-local `id`, a `section` ID, a `pos` in build cells (10 m per cell), and an optional `rot` in degrees, relative to the ship root. |

Both `name` and `sections` are required. `prop` is optional. A `ship` declaration does not set a style; the spawn, start role, or faction profile sets its [style](../styles/).

### Props

A prop is an object that is made of sections, such as a buoy, a sign, or a work rig. Set `prop = true` in its `ship` declaration:

```nova
ship my_mod/marker {
  name = "Marker"
  prop = true
  sections = [
    { id = "lamp_up", section = base/beacon_light_section, pos = (0, 0, 0) },
    { id = "lamp_down", section = base/beacon_light_section, pos = (0, -1, 0), rot = (180, 0, 0) },
  ]
}
```

- A prop has no team triangle. Radar, target lock, `ShipScan`, and the Map do not show it.
- Ships hit it and shots damage it, the same as any hull.
- An objective marker can still point to it.
- A prop can contain only hull sections. Lint reports an error for any other section.
- Spawn a prop with `controller = none` and no `allegiance`. Lint reports an error for a controller or an allegiance.

In the Mod Editor, set **Prop** in the **Inspector** of the ship.

<a id="the-presentation"></a>
### Ship and station presentations

Each `ship` needs a `ship_presentation` with the same ID, and each `station` needs a `station_presentation` with the same ID. Declare them in a `*.content.nova` file. Both kinds have the same fields and set the sounds and the hull warning threshold:

```nova
ship_presentation {
  id = "my_mod/corvette",
  warn_hull_fraction = 0.3,
  collapse_sound = "dep://base/sounds/destroy_ship.wav",
}

station_presentation { id = "my_mod/outpost", warn_hull_fraction = 0.3 }
```

| field | type | default | meaning |
|---|---|---|---|
| `id` | string | required | ID of the `ship` or `station`. |
| `warn_hull_fraction` | number | required | Integrity fraction at which the critical hull alarm plays once while dropping (`0` disables the alarm). |
| `collapse_sound` | optional asset ref | `none` | Optional sound played once when the ship collapses. If omitted, individual section sounds play. |
| Pilot feedback sounds | optional asset refs | `none` | `lock_on_sound`, `lock_off_sound`, `radar_deny_sound`, `radar_retarget_sound`, `safety_on_sound`, `warn_lock_sound`, `ammo_dry_sound`, `warn_hull_sound`, `kill_confirm_sound` (plays once per ship defeated by the player's fire), `torpedo_closing_sound` (ticks faster from 8 s out), `rcs_loop_sound`. Omitted sounds are silent. |

The hull warning belongs to the ship design, so a ship still plays its warning even after losing all controller sections.

Presentations resolve in dependency order like [section presentations](../sections/#nova-sections). If a `ship` and a `station` share an ID, each needs its own presentation. Lint and load reject `missing_ship_presentation`, `orphan_ship_presentation`, `duplicate_ship_presentation`, `foreign_ship_presentation`, and `ship_presentation_collision`. The codes for a station have `station` in place of `ship`, such as `missing_station_presentation`.

See [section prototypes](../base-content/#section-prototypes) for base section IDs.

<a id="spawning-one"></a>
## Spawn a ship design by ID

```nova
spawn_scenario_object(
  base = { id = "raider_1", name = "Raider", position = (0, 0, -30000), rotation = (0, 0, 0, 1) },
  kind = spaceship(
    design = prototype(id = "my_mod/corvette"),
    look = { style = "base/armoured" },
    controller = ai(engage_delay = 8),
    initial_velocity = (0, 0, 0),
    inventory = {},
    lootable = false,
    credits = 2000,
  ),
)
```

<a id="changing-one-design-for-one-spawn"></a>
## Patch ship sections for one spawn

Use `section_patches` on a spawn to override specific sections (such as integrity or magazine size) without creating a new ship design. Spawn patches apply after any design patches:

```nova
design = prototype(
  id = "base/interceptor",
  section_patches = {
    bridge = { config = { integrity = 500 } },
    pdc_port = { config = { kind = turret(ammunition = limited(900)) } },
  },
),
look = { style = "base/armoured" },
```

Lint reports an error for an unknown section ID or a patch targeting the wrong section kind (at runtime, unknown IDs are skipped). See [the sections list](../objects/#the-sections-list) for all patchable fields.

Create a separate ship ID when the layout or loadout defines a distinct ship (for example, `base/light_freighter` vs. `base/freighter_derelict`, or The Ledger's `cargob` vs. `cargob_lance` with different torpedo types).

<a id="one-off-designs"></a>
## Inline ship designs

For a one-off hull used in a single spawn (such as a scripted battery or small derelict), declare it inline:

```nova
kind = spaceship(
  design = inline(
    sections = [
      {
        id = "bay",
        position = (0, 0, 0),
        rotation = (0, 0, 0, 1),
        source = prototype(id = "base/torpedo_section"),
      },
    ],
    voice = { warn_hull_fraction = 0.0 },
  ),
  controller = none,
  initial_velocity = (0, 0, 0),
  inventory = {},
  lootable = false,
  credits = 2000,
)
```

`inline(..)` holds the section list and requires `voice` with `warn_hull_fraction` (`0.0` disables the hull alarm; omitted sounds are silent). Place optional `look` on `spaceship(..)` beside `design` (for example, `look = { style = "base/armoured" }`). Without `look`, the hull uses default plate colors with no decoration. Inline designs do not support `section_patches`.

## Overlay and lint

- Reusing a base ship ID replaces that design for every scenario referencing it.
- Declaring the same ID twice in one mod causes a `duplicate_id` error.
- Lint checks section prototypes, design patches, overlapping colliders, and link-point connectivity on the `ship` declaration, and checks spawn `section_patches` on the spawn.
- A spawn referencing an unknown ship ID is a lint error (at runtime it logs an error and spawns an empty root).

## Base ships

Base ship designs are built from sections on the build grid, clad by derived skin plates, and styled by the start role or spawn (defined in `assets/base/ships/base.nova` with presentations in `assets/base/ships/base.content.nova`). Spawns without a style use default plate colors with no decoration.

| id | description |
|---|---|
| `base/mining_tug` | Mining Tug (Industrial start): four-cell bow boom with a mining beam (`mining_beam`), cargo intake (`cargo_intake`) on top, rear controller, and three thrusters. |
| `base/salvage_hauler` | Salvage Hauler (Scavenger start): forked bow with a mining beam (`mining_beam`), cargo intake, one PDC turret, and five thrusters. Largest cargo capacity among start ships. |
| `base/light_freighter` | Light Freighter (Transport start): unarmed freighter with a cargo intake on top and five thrusters (two on each side pod, one at the rear). |
| `base/freighter_derelict` | Light Freighter: Derelict: damaged older freighter built from reinforced hull, cargo, tank, and solar sections, missing its thrusters, rear hull, rear tank, and outer starboard solar panel. |
| `base/interceptor` | Interceptor (Bounty Hunter start): arrowhead hull with two wingtip PDC turrets (`pdc_port`, `pdc_starboard`), a cargo intake, and five thrusters. |
| `base/raider` | Raider (Pirate start): wide bow with two PDC turrets (`pdc_port`, `pdc_starboard`), a cargo intake between them, and four thrusters including a starboard outrigger (`drive_outrigger`). |
| `base/patrol_picket` | Patrol Picket (Military start): two PDC turrets, a keel torpedo bay (`torpedo_keel`), a cargo intake, two docking ports (`port_collar`, `starboard_collar`), and three thrusters. |
| `base/training_picket` | Training Picket: scenario-only ship used by the trainer and drones, with one front PDC turret, two thrusters, and no cargo intake. |
| `base/line_warship` | Line Warship: armored capital hull with six PDC turrets, a bow railgun, two torpedo bays, a rear cargo intake (`cargo_intake`), and two docking ports (`port_collar`, `starboard_collar`). |
| `base/convoy_transport` | Convoy Transport: scenario-only unarmed civilian transport with battle damage. Long passenger hull with a cargo intake (`cargo_intake`) on top, two docking ports (`port_collar`, `starboard_collar`), and four thrusters. |
| `base/convoy_wreck_bow` | Convoy Transport: Broken Bow: front half of a destroyed transport, with no controller and no thrusters. |
| `base/convoy_wreck_stern` | Convoy Transport: Broken Stern: rear half of a destroyed transport, with two thrusters and no controller. |
| `base/bulk_hauler_wreck` | Bulk Hauler: Derelict: scenario-only wreck of an open-bed freighter, with a docking port (`port_collar`), some freight left on its bed, and two thrusters. |
| `base/debris_plate` | Debris Plate: small hull piece used in debris fields. |
| `base/debris_frame` | Debris Frame: bare frame piece that was torn out of a transport. |
| `base/debris_hold` | Debris Hold: torn piece of a cargo hold. |
| `base/derelict_solar_array` | Solar Array: Derelict: dead solar array, 170 m wide and 170 m long, with torn panels and one open bay that a ship can fly through. No controller, thrusters, or weapons. |
| `base/derelict_station_frame` | Station Frame: Derelict: three broken square girder frames in a row, 110 m across and 90 m open inside, that a ship can fly through. No controller, thrusters, or weapons. |

Every crewed base ship carries a port-side docking port (`port_collar`).

The two derelict structures are ships without a controller. Spawn one with `controller = none`. Their broken parts have no recipe, so a station cannot rebuild them, and the player gets no parts from them. The whole panels, trusses, and hull cells give parts as usual.

Each of them has about 150 sections, so keep the number in one scene low: 4 to 6 in a busy scene, 8 to 10 in an empty one. A wreck that turns costs more than twice as much as one at rest. Let at most three of them turn at the same time.

Mods can also assemble ships from custom GLB parts (as The Ledger does for `racer`, `cargoa`, `cargoa_raider`, `cargob`, and `cargob_lance` under `gltf/parts/`).

### Base props

These designs have `prop = true`. Their lamps glow, but they do not light up other objects.

| id | description |
|---|---|
| `base/lane_light` | Lane Light: two amber warning lights, foot to foot. The smallest marker for a lane. |
| `base/light_line` | Light Line: three light bars in a row with a warning light at each end, 50 m long. |
| `base/space_buoy` | Space Buoy: a hull cell with two solar panels, and a warning light at the top, at the bottom and on each panel. |
| `base/direction_buoy` | Direction Buoy: a hull cell with a direction sign on two faces and a warning light on top. The arrows point to the warning light, so turn the buoy to point the way. |
| `base/work_mast` | Work Mast: floodlights on a girder mast, with a work rack. |
| `base/drill_rig` | Drill Rig: a rock drill, a robotic arm, floodlights, and a work rack. The drill does not mine. |
| `base/pump_line` | Pump Line: a tank between two pumps, with a work rack and two warning lights. |
