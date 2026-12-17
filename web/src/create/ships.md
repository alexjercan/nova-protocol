# Ships for mods

A `ship` is a whole DESIGN, declared once in `.nova` and spawned by id. It
owns the section layout. A RON `ShipPresentation` of the same id gives the
voice it speaks to its pilot with. Every ship collapses at the engine default: at or below 10% of the
integrity it was built with, what is left comes apart and the ship is destroyed.
A scenario that needs another break point reacts to `on OnDamage` with
`hp_fraction`. A
[Spaceship](../objects/#spaceship) spawn names it and adds everything that
differs per spawn: where it sits, who flies it, which side it is on, what it is
permitted to do.

Ships are content like sections, scenarios and styles. Create a new id to add a
design, or reuse a base id to rebuild every scenario's corvette at once.

This page is the field-by-field ship reference. For the presentation's RON
spelling, such as `Some(...)` and asset schemes, see
[RON spelling rules](../reference/#ron-spelling).

## Why a ship is content

A full loadout runs to hundreds of lines. Inlining one in every scenario that
spawns it means editing a corvette in eleven places and getting eleven slightly
different corvettes. A ship id is the fix: one definition, one edit, and a mod
can replace it for every scenario that names it.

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
| id | `<namespace>/<name>` | what a spawn names this design by. A mod reusing a base id REPLACES that design everywhere |
| `name` | string | the name a picker shows. Not used at spawn - a spawned ship is named by the scenario object that placed it |
| `sections` | list | the hull/thruster/gun/controller layout: one entry per section, each with a ship-local `id`, a `section` id, a `pos` in BUILD CELLS (one cell is 10 m) and an optional `rot` in degrees, both relative to the ship root |

Both fields are required. A ship names no style: the spawn, start role or
faction profile names the [style](../styles/) it wears.

### The presentation

A `.nova` `ship` or `station` takes its voice from a RON `ShipPresentation`
with the same id:

```ron
ShipPresentation((
    id: "my_mod/corvette",
    warn_hull_fraction: 0.3,
    collapse_sound: Some("dep://base/sounds/destroy_ship.wav"),
)),
```

| field | type | default | meaning |
|---|---|---|---|
| `id` | string | required | the `.nova` ship or station it dresses |
| `warn_hull_fraction` | number | required | the hull fraction the critical alarm fires at, once, on the way down. `0.0` never warns |
| `collapse_sound` | `Option` asset ref | `None` | the sound the design makes when it COLLAPSES - the moment it stops being a ship and becomes wreckage, which is ONE event however many frames the sections then take to peel away. Omitted, the ship comes apart to the sound of its own sections |
| the cockpit voice | `Option` asset refs | `None` | `lock_on_sound`, `lock_off_sound`, `radar_deny_sound`, `radar_retarget_sound`, `safety_on_sound`, `warn_lock_sound`, `ammo_dry_sound`, `warn_hull_sound`, `kill_confirm_sound`, `torpedo_closing_sound`, `rcs_loop_sound` - the feedback the hull gives its pilot (`kill_confirm_sound` plays once per hull the player's torpedo blast defeated; `torpedo_closing_sound` ticks faster as the player's torpedo nears the locked hull, from 8 s out). Authored-or-silent: a sound nobody names plays nothing |

The voice is the DESIGN's, not its flight computer's: a hull that loses every
controller section still knows how to warn about its own structure.

The presentation resolves in dependency order like a
[section presentation](../sections/#nova-sections). An id that is both a
`.nova` ship and a `.nova` station takes one presentation for both. These
faults refuse the mod at lint and at load:
`missing_ship_presentation`, `orphan_ship_presentation`,
`duplicate_ship_presentation`, `foreign_ship_presentation` and
`ship_presentation_collision`.

See [section prototypes](../base-content/#section-prototypes) for the
section ids the base game ships.

## Spawning one

A scenario handler spawns a ship by id and names its style:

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

## Changing one design for one spawn

A scenario that wants a harder flight computer or a fixed magazine does NOT need
its own ship. `section_patches` on the spawn aims the same typed deltas a
section reference carries at a section of the resolved design, and they are
applied after the design's own, so the spawn wins:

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

A `section_patches` key the design does not carry does nothing at runtime, so
the content lint reports it as an error, and so does a patch that argues with
the section's kind. The full patch surface is in
[the sections list](../objects/#the-sections-list).

Reach for a second ship id instead when the difference is what the design IS -
the base game ships `base/light_freighter` and `base/freighter_derelict` as separate
hulls because a missing drive, transom and wing are a different ship to fly,
not a tweak. The Ledger does the same with its two hauler loads, `cargob`
and `cargob_lance`: which torpedo TYPE the pods carry decides whether a
defender's point defense can answer the salvo at all, and that is the ship, not
a tweak to it.

## One-off designs

A design nothing else will ever spawn can stay on the spawn:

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

`inline(..)` holds the section list and requires a `voice` with a
`warn_hull_fraction`. `0.0` disables the hull alarm. Omitted sound fields
are silent. The optional `look` belongs on `spaceship(..)`, next to `design`;
for example, `look = { style = "base/armoured" }`. With no `look`, the hull
is bare.

Use an inline design for a scripted battery that is a single tube or a
derelict that is five plates. Anything a second scenario would spawn belongs
in the catalog. An inline design takes no `section_patches`.

## Overlay and lint

- A mod ship with a base id REPLACES the base design, so every scenario naming
  it flies the mod's - the same last-wins overlay sections and styles follow.
- The same id twice in one mod is a `duplicate_id` fault that refuses the mod.
- A design is linted where it is AUTHORED, not where it is spawned: its section
  prototypes must resolve, its own patches must apply, its sections must not
  interpenetrate, and its link-point graph must be connected. A spawn's
  `section_patches` are linted where the spawn is.
- A spawn naming a ship no bundle provides is a lint error, and at runtime it
  spawns an empty root and logs rather than crashing.

## Base ships

Every base design is BUILT: cells on a build grid, clad by the derived skin and
painted by a [style](../styles/). Nothing in the base game is a modelled mesh.
The base ships are `.nova` ships in `assets/base/ships/base.nova`, voiced by
`assets/base/ships/base.content.ron`. They carry no style: each start role
names the style of its hull, and a spawn of a base ship may name one. A spawn
that names none wears no decoration.

| id | what it is |
|---|---|
| `base/mining_tug` | Mining Tug - the industrial start, a pusher of light plate: a four-cell boom off the bow with a mining emitter at its tip (`mining_beam`), a three-wide body with a cargo intake on its fore deck (`cargo_intake`), a cab aft and three bell drives in a triangle |
| `base/salvage_hauler` | Salvage Hauler - the scavenger start: a forked bow of two prongs of light plate with a mining emitter in the crossbar between them (`mining_beam`), a work deck with a cargo intake on it, and a tall block aft with the bridge, one point-defense mount on its roof and five bell drives, one at each corner of the transom and one in the centre. The biggest cargo space of the start hulls |
| `base/light_freighter` | Light Freighter - the transport start: a one-cell nose and a neck one cell wide and two decks high of light plate with the cab on its fore end, a three-wide box of cargo space with a cargo intake on its roof, and a drive pod on each quarter. Five bell drives: two on each pod and one on the cargo space's transom. Unarmed |
| `base/freighter_derelict` | Light Freighter: Derelict - a yard-fitted freighter (reinforced plate, freight cubes, a tank pod, solar wings) after a raid took its stern: no drive, no transom, the aft tank cube and the starboard wing's outer panel gone. It is an older pattern than the `base/light_freighter`, a flat spine with a stack on it and a pod on the starboard flank, and its port collar stands where the freighter's does |
| `base/interceptor` | Interceptor - the bounty hunter start: a one-deck arrowhead of light plate that steps out from a one-cell tip to the wing tips, with a point-defense mount on each tip (`pdc_port`, `pdc_starboard`), the bridge, a cargo intake and a dorsal plate on the deck, and five bell drives: one on each wing tip, one on each of the two stern tails and one raised on the dorsal plate behind the intake |
| `base/raider` | Raider - the pirate start: a hammerhead of light plate, a wide two-deck head forward with a point-defense mount on each end (`pdc_port`, `pdc_starboard`) and a cargo intake between them, a spine one cell wide and two decks high, and four bell drives: one on the upper deck of the spine, two stacked on its port side and one on an outrigger pod to starboard (`drive_outrigger`) |
| `base/patrol_picket` | Patrol Picket - the military start: a low bow of light plate that widens aft, with a point-defense mount on the nose face, a torpedo bay under the nose (`torpedo_keel`), a cargo intake on the fore deck, a tower aft of midships, over the bridge, with the second mount on its roof, a docking collar off each flank, hatch outboard (`port_collar`, `starboard_collar`), a short strake behind each collar, and three bell drives in a triangle |
| `base/training_picket` | Training Picket - the tutorial range's hull, flown by the trainer and the drones: a slim dart of light plate with one point-defense mount on the nose face and two bell drives. Scenario-only, with no cargo intake |
| `base/line_warship` | Line Warship - the military goal: a long armoured body with six PDC mounts, a railgun on the bow, a torpedo bay on each shoulder, a cargo intake on the aft deck (`cargo_intake`) and a docking collar off each shoulder, hatch outboard (`port_collar`, `starboard_collar`) |
| `base/debris_plate` | Debris Plate - loose plating: the small pieces, and most of what a debris field is |

Every crewed base hull carries a docking collar on the port flank, `port_collar`.

A mod may ship MODELLED craft instead, and The Ledger does: its `racer`,
`cargoa`, `cargoa_raider`, `cargob` and `cargob_lance` are assembled from GLB
parts the mod carries under its own `gltf/parts/`.
