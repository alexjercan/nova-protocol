# Ship sections for mods

A section is a reusable ship part. Its gameplay is a `section` declaration in
a mod's `.nova` file, and its look and sound are a `SectionPresentation` of the
same id in a RON content file. Declare a new id to add a part to the editor
palette, or reuse a base id to replace that part everywhere. The nine kinds are
`hull`, `thruster`, `controller`, `turret`, `torpedo`, `railgun`, `docking`,
`cargo_intake`, and `mining`.

Start with the two sections in `assets/mods/example/example.nova` and their
presentations in `example.content.ron`: one replaces
`base/reinforced_hull_section`, and one adds `example/plated_hull_section`. Use
the [base content catalog](../base-content/#section-prototypes) to find
prototype ids and reusable `dep://base/` assets. See [Mod files](../mod-files/)
for the bundle structure and [Publish a mod](../publish-a-mod/) when the part
is ready for release.

This page is the field-by-field section reference. The `.nova` spelling is in
[Scenario files](../scenarios/#file-shape); the RON spelling of a
presentation, such as `Some(...)` and asset schemes, is in
[RON spelling rules](../reference/#ron-spelling).

**Units.** Every reach, blast and speed on this page is authored in meters and
meters per second - `blast_radius_m = 300` is 300 m, and there is no conversion
to do. A section's own GEOMETRY is the exception, because a section is built on
a grid: its `collider`, its `link_points`, a turret joint's `offset`, a bay's
`spawn_offset` and `spawn_recess`, a railgun's `muzzle_offset` and a thruster's
exhaust cone are all counted in BUILD CELLS, and one cell is 10 m on a side.
Each field below says which it is.

## The section declaration

A `.nova` file holds declarations. Each section is one `section` block with the
shared fields and one `kind`:

```nova
section my_mod/thruster {
  name = "Compact Thruster"
  description = "A light engine for small ships."
  integrity = 70
  density = 1
  collider = cuboid(1, 1, 1)
  link_points = [
    socket(id = "base", pos = (0, 0, -0.5), normal = (0, 0, -1)),
  ]
  kind = thruster(magnitude = 1)
}
```

Its presentation, in a RON content file the bundle lists:

```ron
[
    SectionPresentation((
        id: "my_mod/thruster",
        kind: Thruster((
            mesh: (
                render_mesh: Some("dep://base/gltf/shell_bell.glb#Scene0"),
            ),
        )),
    )),
]
```

### Common fields

In the `.nova` declaration:

| field | type | default | meaning |
|---|---|---|---|
| id | namespaced id | required | Prototype key used by `source = prototype(id = "<id>")`. A new id adds a part; a matching id replaces the earlier part. Use your mod namespace for a new id. |
| `name` | string | required | Display name in the editor palette and ship UI. |
| `description` | string | required | Editor and tooltip description. |
| `integrity` | number | required | Hit points before the section is destroyed. The game shows it as **Integrity**. Positive and finite. |
| `density` | number | required | Tonnes per cubic cell of the collider. The section's mass is the collider volume times this value; at `1` a 1 x 1 x 1 cell weighs 1 t. Content lint and the load refuse a value that is not finite and above 0, and a collider whose mass at it is not finite and above 0. |
| `collider` | collider | required | Physics shape. |
| `link_points` | socket list or `all_six_faces()` | required | Structural sockets. Multi-section ships must derive one connected graph from their mates. |
| `strip_yield` | number | world default | Fraction of each assembly input a whole strip returns before rounding. Must be in `(0, 1]`. |
| `strip_keep` | item id | none | Assembly input with a minimum return of one before damage and rounding. |
| `kind` | section kind | required | `hull()`, `thruster(..)`, `controller(..)`, `turret(..)`, `torpedo(..)`, `railgun(..)`, `docking(..)`, `cargo_intake(..)` or `mining(..)`. |

In the RON `SectionPresentation`:

| field | type | default | meaning |
|---|---|---|---|
| `id` | string | required | The id of the `.nova` section it dresses. |
| `destroy_sound` | `Option` asset ref | `None` | Sound played when this section is destroyed. Omitted means silent. |
| `hide_in_editor` | bool | `false` | `true` hides the prototype from the editor palette. Ships can still reference it. |
| `damage_effects` | effect list | `([Cracks])` | The damage looks this section wears. Omitted means its surface cracks, which is what every section does unless it says otherwise. |
| `animations` | track list | `[]` | Art the section moves when a gameplay cue calls for it - a bay's iris, a turret's stow. Omitted means the section has no moving parts. |
| `kind` | presentation kind | required | The art of the section's kind, such as `Hull((render_mesh: ..))`. It must be the `.nova` kind. |

Collider forms:

```nova
collider = cuboid(1, 0.5, 1.5)
collider = sphere(0.5)
collider = capsule(radius = 0.4, length = 1)
collider = cylinder(radius = 0.5, height = 1)
```

`cuboid` takes the full size on each axis. Capsules and cylinders extend
along local Y. The collider and `density` set what the section WEIGHS: its
mass is the volume of this shape times the density, so a bigger box or a higher
density is a heavier part. The render mesh never counts.

An integral cuboid of at least one cell on every axis is also the section's cell
footprint. For example, `cuboid(3, 3, 2)` occupies 18 cells as one machine.
Skin and clearance read every occupied cell. Put mounting sockets at the
centres of the cells on each face that can attach; collider contact alone
never creates structure. Non-integral cuboids and non-cuboid shapes remain
one-cell footprints.

Every collider size, radius, length and height must be positive and finite.

### Build recipe

A `.nova` `recipe` with a `section` output defines the inputs a station
spends to add or rebuild that prototype. A section with no assembly recipe
has no station build or recipe salvage. A destroyed section drops no canister:
its salvage waits on its hull until the hull's next payout.

```nova
recipe my_mod/assemble_thruster {
  inputs {
    base/Nozzle = 1
    base/Frame = 1
    base/Panel = 1
  }
  outputs {
    section my_mod/thruster = 1
  }
}
```

A strip is the Inventory pane's salvage of a whole docked wreck (a derelict
or a neutralized ship). It takes the sections off one at a time, the port
that holds the dock last, and each part of a section's recipe goes into the
player's cargo as `count * strip_yield * health share`, rounded down. The
`strip_keep` part goes in as `max(count * strip_yield, 1) * health share`,
rounded down: a whole section gives at least one, and damage may still round it
to zero. Without `strip_keep` there is no minimum: a recipe may give nothing
back even when whole, and damage may round any part to zero. The player's
Salvage Recovery research adds back a share of what the strip's sections
lose, per part over the whole strip (see
[Research effects](../research/#effects)); **Remove** and destruction never
add it. When a removal
gives nothing back, the Hull page's **Remove** shows no recipe card. Each
section takes 1 s per recipe part, at least 3 s, and fires `OnStripped` (see
[Hold events](../events/#hold-events)). When the port comes off, the wreck is
gone.

A rebuild takes the parts from the ship's cargo first and buys the rest from
the station's stock at ask. The ship pays only for the
bought parts; see [Rebuild](../stations/#rebuild). An add pays the new part's
recipe the same way; see [Add](../stations/#add).

Content lint rejects a recipe that names an unknown item or an item outside
`Parts` (a `Material` such as `base/Steel` is not a build part), a count of 0,
or a `strip_yield` outside `(0, 1]`. Lint, then load, also refuse
a `strip_keep` that is not a known assembly input. A section with no assembly
recipe cannot name a kept part. The yielded parts at bid must be worth less
than all assembly inputs at ask.

An assembly recipe is available if no research node unlocks it, or if any
one of its unlockers is complete. Sections without assembly recipes cannot
be placed by the player. A generated civilization can build a section once
its advancement reaches the earliest unlocker's normalized prerequisite depth.

Base assembly recipes:

<!-- assets/base/recipes/base.nova, from
     crates/nova_authoring/src/base_content/sections/. -->

| section | parts | strip_yield | strip_keep |
|---|---|---|---|
| light hull | 1 Frame, 1 Panel | 0.5 | Panel |
| truss | 2 Frame | 0.5 | - |
| reinforced, cargo and tank hull | 1 Frame, 2 Panel, 1 ArmorPlate | 0.5 | - |
| solar panel | 2 Circuit, 1 Frame, 1 Composite | 0.5 | - |
| basic thruster | 1 Nozzle, 1 Frame, 1 Panel | 0.5 | Nozzle |
| vector thruster | 4 Nozzle, 2 Frame, 2 Panel, 1 ArmorPlate | 0.3 | - |
| capital thruster | 10 Nozzle, 6 Frame, 4 Panel, 2 Composite | 0.3 | - |
| basic controller | 2 Circuit, 1 Panel | 0.5 | - |
| armoured controller | 2 Circuit, 1 Panel, 1 ArmorPlate | 0.5 | - |
| PDC turret (Kinetic) | 2 Mechanism, 1 Frame, 1 Panel | 0.5 | - |
| twin PDC turret (Kinetic) | 3 Mechanism, 1 Frame, 1 Panel | 0.5 | - |
| PDC turret (Pierce) | 2 Mechanism, 1 Frame, 1 Panel, 1 ArmorPlate | 0.5 | - |
| twin PDC turret (Pierce) | 3 Mechanism, 1 Frame, 1 Panel, 1 ArmorPlate | 0.5 | - |
| Serpent and Lance torpedo bay | 1 Mechanism, 1 Circuit, 2 Frame, 2 Panel | 0.5 | - |
| Dart torpedo bay | 1 Mechanism, 1 Circuit, 2 Frame, 2 Panel, 1 ArmorPlate | 0.5 | - |
| railgun lance | 3 Capacitor, 2 Frame, 2 Panel, 1 Composite | 0.5 | - |
| heavy lance | 3 Capacitor, 2 Frame, 2 Panel, 2 Composite | 0.5 | - |
| docking port | 2 Mechanism, 1 Frame, 1 Panel | 0.5 | - |
| wide-gate docking port | 2 Mechanism, 1 Frame, 1 Panel, 1 ArmorPlate | 0.5 | - |
| cargo intake | 2 Mechanism, 1 Frame, 2 Panel | 0.5 | - |
| wide intake | 2 Mechanism, 1 Frame, 2 Panel, 1 ArmorPlate | 0.5 | - |
| mining beam | 1 Capacitor, 1 Mechanism, 1 Panel | 0.5 | Capacitor |
| long mining beam | 1 Capacitor, 1 Mechanism, 1 Panel, 1 ArmorPlate | 0.5 | Capacitor |

### Stats that content lint checks

`content lint` checks each mod's full section catalog: base, every mod it
depends on, and the mod itself. It rejects a section whose `integrity`, collider
dimension, thruster `magnitude`, controller `torque`, turret `damage` or
muzzle `rpm`, torpedo `blast_damage` or `rpm`, railgun `damage`, or intake
aperture is not positive and finite, and a railgun `charge` that is negative
or not finite. It also rejects one
section id defined by two mods in that catalog when neither depends on the
other; replace a section only from a mod that depends on the one you replace.
The catalog must also keep, at civilization advancement zero, at least one structural
cube hull (one cell with a socket on every face), controller, thruster, cargo
intake and docking port that a procedurally generated ship can use. A
generated ship does not use a part without link points or a part that cannot
stand on the one-part-per-cell build grid. Such a part still loads and still
works on authored ships. A weapon or thruster that
otherwise stands on the grid must fire straight out of one of its own faces and
carry no socket on that face. A cargo intake's door face is its `-Z` face, and
it must carry no socket either. Content lint rejects a part that breaks either
rule, and the editor's Generate refuses a plan that names it.

### `.nova` sections

A `section` joins this catalog as part of the mod whose declaration wins its
id. A mod declares a section only in `.nova`: a RON `Section` refuses the mod
at load, and `content migrate --target <mod>` moves an old mod once (see
[Migrate an old mod](../mod-files/#migrate-an-old-mod)).

Every `kind` argument is required unless marked optional, and named once:

```text
kind = hull()
kind = thruster(magnitude = 25)
kind = controller(torque = 9760, steering_lag = 0.5s)
kind = turret(
  ammo = base/PdcRound,
  muzzle_speed_mps = 1000,
  range_m = 2000,
  damage = 4,
  damage_type = kinetic,  // or pierce
  magazine = limited(capacity = 500, reload = batch(delay = 3s, amount = 200)),
  pivots = [
    pivot(role = "yaw", speed_deg_s = 180),
    pivot(role = "pitch", speed_deg_s = 180, min_deg = -10, max_deg = 90),
  ],
  muzzles = [muzzle(id = "main", rpm = 6000)],
)
kind = torpedo(ammo, rpm, launch_speed_mps, range_m, max_speed_mps, arm_time,
  arm_distance_m, ignition_delay, nav_constant, linear_damping,
  blast_radius_m, blast_damage, health, weave_angle_deg, weave_rate_deg_s,
  magazine)
kind = railgun(ammo, charge, speed_mps, range_m, damage, power,
  rake_radius_m (optional), recoil, magazine)
kind = docking(capture_radius_m, capture_angle_deg, max_speed_mps,
  max_angular_speed_deg_s)
kind = cargo_intake(reach_m, pull_speed_mps, capture_gap_m, aperture_width_m,
  aperture_height_m, eject_speed_mps)
kind = mining(range_m, pulse_interval, carve_radius_cells)
```

`arm_time`, `ignition_delay`, `charge` and `pulse_interval` are durations
(`0.5s`). `magazine` is `unlimited`, or `limited(capacity = N, reload = none)`,
or `limited(capacity = N, reload = batch(delay = 3s, amount = N))`. A
projectile's lifetime is `range_m` over its speed: `muzzle_speed_mps` for a
turret, `max_speed_mps` for a torpedo, `speed_mps` for a railgun.

The look comes from a RON `SectionPresentation` with the same id: the meshes,
sounds, effects, `destroy_sound`, `damage_effects`, `animations` and, for a
turret, the joint `rig`. Its `kind` payload must be the `.nova` kind. A rig
joint that turns names a pivot `role` and its `axis`; a muzzle joint names its
muzzle `id`. Each `.nova` `pivot` and `muzzle` must meet exactly one rig joint
with that role or id, and each rig role and id must meet one `.nova` entry:

```ron
SectionPresentation((
    id: "my_mod/turret",
    kind: Turret((
        rig: (
            offset: (0.0, -0.5, 0.0),
            render_mesh: Some("dep://base/gltf/pdc_housing.glb#Scene0"),
            children: [(
                offset: (0.0, 0.1, 0.0),
                pivot: Some((role: "yaw", axis: (0.0, 1.0, 0.0))),
                children: [(
                    offset: (0.0, 0.2, 0.0),
                    pivot: Some((role: "pitch", axis: (1.0, 0.0, 0.0))),
                    children: [(offset: (0.1, 0.2, -0.5), muzzle: Some((id: "main")))],
                )],
            )],
        ),
        fire_sound: Some("dep://base/sounds/turret_fire.wav"),
    )),
)),
```

A presentation resolves in dependency order: of the mods that dress one id,
the one that depends on all the others wins. Every section rule on this page
applies to the composed section. These fail `content lint` and refuse the mod
at load:

- `missing_section_presentation`: a `.nova` section has no presentation.
- `orphan_section_presentation`: no `.nova` section has the presentation's id.
- `duplicate_section_presentation`: one mod dresses an id twice.
- `foreign_section_presentation`: a mod dresses an id in a namespace that is
  neither its own nor a dependency's.
- `section_presentation_collision`: no mod that dresses the id depends on all
  the others.
- A presentation of another kind, or a rig role or muzzle id with no `.nova`
  match, in either direction.

Each `.nova` socket needs a non-empty string `id`, as in
`socket(id = "positive_z", pos = (0, 0, 0.5), normal = (0, 0, 1))`. Two sockets
with one id in a section fail (`duplicate_socket_id`). `all_six_faces()` names
the six faces `positive_x` to `negative_z`. A `.nova` section with a socket
on the face it fires, opens or docks through refuses its mod at load, and the
error names the section. That face is `+Y` for a turret, `+Z`
for a thruster, and `-Z` for a railgun, docking port, cargo intake or mining
beam. So do not give these kinds `link_points = all_six_faces()`; list their
sockets and leave that face out.

### Damage effects

What a section LOOKS like as it takes damage, authored in its presentation as
a list:

```ron
damage_effects: ([Cracks, Sparks, Plume]),
```

| effect | what it does |
|---|---|
| `Cracks` | The section's surface fractures where it is failing, glows through the cracks when it is critical, and burns out cold when it dies. |
| `Sparks` | The section throws sparks, faster the worse it is. |
| `Plume` | The section's exhaust guts and flickers. Thrusters only - it grades the exhaust cone, so a section with none shows nothing. |

`Cracks` grades in EIGHT steps from painted to burnt, so the first fractures
show once about a fourteenth of the section's own health is gone and every step
after that is a seventh. Stepping it is what keeps a fleet's damage off the
frame rate - a continuous value per section put every section mesh in a draw bin
of its own. `Sparks` and `Plume` both start once the section is properly hurt -
past 35 percent of its own health gone - so a scratch does not make a part read
as broken.

<!-- Numbers verified against crates/nova_ship/src/sections/damage_cracks.rs (SECTION_CRACK_BUCKETS 8 :90, crack_bucket rounds to nearest :98-102). -->


Omitting the field means `([Cracks])`. Author `([])` for a section that should
never show damage at all - saying "none" and saying nothing are different.

The rule the list is kept honest by: NO SECTION LOSES GEOMETRY. Every effect is
a material or a particle, and the only thing that changes a ship's shape is a
whole piece leaving - a cladding plate shot off, a section destroyed. Where a
section carries expendable material it wears cladding, and the cladding comes
off first (see [ships](../ships/)).

There was a `Carve` effect that cut a real crater out of a section's drawn mesh.
It is GONE, and mods authoring it will fail to load. It read well in a gallery
and badly in a fight: reading a solid out of authored art costs 6-15 ms per
mesh, a ship's marks belong to its root, and so a single round anywhere on a
hull turned every drawn mesh under it into a solid in one frame - measured at
325 meshes and 2.0 seconds. Asteroids still carve, because a rock's solid comes
from the same noise its mesh does and never has to be read out of art.

Effects compose freely and none of them changes what the section DOES: a
damaged thruster delivers exactly the thrust it authored.

### Structural link points

Structural attachment is explicit and independent of the collider. Two points
mate when their transformed positions coincide and their outward unit normals
oppose. The point `id` is unique within its section and is used for diagnostics
and UI; IDs do not have to match.

Author normals on an AXIS, and positions at face centres, unless the part really
needs otherwise. A socket's roll zero is derived from its normal, so two parts
that were never drawn together still mate square; an off-axis normal instead
tilts everything mated onto it by exactly its own angle. Size is free: a part
authored at its own size mates one of any other size - a 0.3 mount sits on a 1.0
hull face - so a small mount does not have to pretend to be a cube.

A one-unit cube normally authors six face-center points, which
`link_points = all_six_faces()` writes. Example pair:

```nova
link_points = [
  socket(id = "positive_x", pos = (0.5, 0, 0), normal = (1, 0, 0)),
  socket(id = "negative_x", pos = (-0.5, 0, 0), normal = (-1, 0, 0)),
  // Add positive_y, negative_y, positive_z, and negative_z as needed.
]
```

Rules:

- Positions and normals are section-local.
- Normals must be finite, nonzero, and unit length.
- One point cannot mate with multiple points.
- Unused exterior points are valid.
- A skinned hull clads open socket faces unless a section exit keeps the space clear.
- A multi-section ship must form one connected mate graph.
- Omitted `link_points` means no sockets. Collider contact and one-unit spacing
  do not provide compatibility behavior.
- A section override replaces the complete prototype. Repeat its link points or
  author new ones; it does not inherit sockets from the replaced section.

Error-level graph findings prevent the scenario from starting.

Link points are also how a part is PLACED. The editor mates the socket nearest
the pointer with one of the placed part's own, so a prototype with no sockets
can be spawned by a ship but never built by hand, and a part with a single
socket only attaches that way round. The builder chooses which of the part's
sockets does the mating and how far it is rolled about the mating axis;
everything else follows from the pair. A placement is refused - and says why -
when the target socket is already mated, when it would leave a socket with two
suitors, or when the part would sit inside a section it does not mate with.

### Assets and visual transforms

Asset fields use namespaced strings:

- `self://models/my-part.glb#Scene0` - art listed in your own bundle.
- `dep://base/gltf/hull-01.glb#Scene0` - art from the base content catalog.

Never use a bare path. Most mesh, sound, and effect fields are optional. Omit
them for the built-in visual or silent audio behavior described below.

A sound field names the file only. See [How sounds play](#how-sounds-play).

A presentation can move a hull, thruster, controller, torpedo, railgun,
docking, cargo intake or mining render mesh without moving the collider:

```ron
render_mesh_transform: Some((
    position: (0.0, 0.1, 0.0),
    rotation: (0.0, 0.0, 0.0, 1.0),
    scale: (0.5, 0.5, 0.5),
)),
```

All three fields default independently: omit `position` for zero, `rotation`
for identity and `scale` for the size the art was modelled at. Turrets place
this transform on each joint instead.

`scale` resizes the ART, not the section. The collider, the link points and the
mass stay exactly as authored, so shrinking a mesh does not shrink what the part
occupies - set the collider and its sockets to match if you want them to agree.
Resizing a whole ASSEMBLY (a turret's joint tree) takes both halves: scale every
joint's mesh AND every joint offset by the same factor, or the parts stay spaced
for the size they used to be.

### How sounds play

No sound field or action takes a volume. Three things set what the player
hears:

- **Loudness.** The engine measures each file as it loads and evens it out to
  one loudness. A quiet or loud file does not make a quiet or loud cue.
- **Category.** Each sound is one kind of sound: a gun report, a door, a drive
  hum, a click. The kind sets the level, the reach, the voice count and the
  repeat rate. A section field has a fixed kind. A scenario `PlaySound` names
  its kind in `category`.
- **Track.** A world sound plays at the section or body that makes it, on your
  own ship too, and fades with its distance from the player's ship. The
  Effects slider scales it. An interface sound plays flat and the Interface
  slider scales it: the controller's lock, safety and alarm tones, the menus,
  the HUD notices and the terminal. Interface sounds sit under the world.

### Animation tracks

A presentation's `animations` is what makes a section's art MOVE. It is a list of TRACKS,
and one track binds a gameplay CUE to a set of named nodes and says what their
travelled pose is:

```ron
animations: [
    (
        cue: MuzzleDoor,
        node_prefix: "door_petal_",
        motion: RotateX(degrees: 105.0),
        open_seconds: 0.25,
        close_seconds: 0.7,
    ),
],
```

That is the shipped torpedo bay, whole: the six iris petals modelled into
`bay_tube.glb` as `door_petal_0..5`, folding 105 degrees out of the muzzle in a
quarter second and closing again over 0.7.

The runtime holds one PROGRESS number per track, 0 at rest and 1 fully
travelled, and every frame it composes `motion` at that progress onto the pose
the node was modelled at. Content owns WHAT moves; the section kind's own
systems own WHEN, by steering the cue.

- `cue` - the gameplay moment that drives this track. The set is closed
  (`MuzzleDoor`, `StowLift`, `StowDoors`, `Charge`, `DockTube`, `IntakeDoor` -
  see the table below); a
  mod picks from it rather than inventing one. Several tracks may share a cue, and a cue
  no system on this section steers simply rests at 0.
- `node_prefix` - which nodes move, by NAME PREFIX: `"door_petal_"` takes
  `door_petal_0` through `door_petal_5`. A prefix and not a list, so art can
  change the part count without the track being re-authored. The match runs
  over every named node under the section, which is why a turret joint given a
  `name` is steered by exactly the same track machinery as a node modelled
  inside a glb.
- `motion` - the pose at full progress, one of three:
  - `RotateX(degrees: N)` turns each node about its own LOCAL X axis. Local X
    is the hinge convention: the part is modelled with its origin ON the hinge
    line and X along it, and its placement transform aims the hinge. That is
    how ONE track swings the bay's six petals on six different hinges.
  - `Translate(offset: (x, y, z))` slides each node by `offset`, measured in
    that node's own rest frame. Same one-track-many-nodes rule: the PDC's two
    housing lids are modelled mirror-rotated, so one signed travel closes both
    toward each other.
  - `Fold(degrees: N, slat_width: W, slat_thickness: T)` folds an accordion
    of slats aside into two pockets. Each node name must end, after the
    prefix, in `l<index>` or `r<index>`: `l` folds toward the parent's +X,
    `r` toward -X, and the index counts from that pocket's wall, from 0. A
    slat turns `degrees` about its local X, even indices one way and odd the
    other, and slides along the parent's X so each fold meets the next at an
    edge. `slat_width` and `slat_thickness` are the slat box in cells,
    measured off the art. A node under the prefix with any other suffix
    panics the rig at spawn: the art and the track disagree.
- `open_seconds` - seconds progress takes to run 0 -> 1.
- `close_seconds` - seconds progress takes to run 1 -> 0. Either value at zero
  or below SNAPS that direction instead of travelling it.

Which direction reads as "opening" is yours to choose, because progress 1 is
whatever the track says it is. The bay's 1 is an open iris, so it opens in
`open_seconds`. The PDC's 1 is a STOWED gun, so `close_seconds` is the number
that matters in a fight: it sinks lazily over 0.9 s and comes back up in 0.35.

Who raises each cue:

| cue | steered by | progress 1 is |
|---|---|---|
| `MuzzleDoor` | The torpedo bay's fire path, on the HELD trigger - and only while the bay could genuinely fire, so weapons safety or an empty magazine keeps the iris shut. A launched round holds it open across the cold coast, so a tapped trigger closes the doors behind the torpedo rather than on it. | open |
| `StowLift` | The turret's stow machine, or a mining emitter's sequence. | sunk into the housing |
| `StowDoors` | The turret's stow machine or a mining emitter's sequence, against the lift: it shuts the lids only once the gun or tip is fully in, and parts them before moving it out. | shut over the sunk gun or tip |
| `Charge` | The railgun's charge system, from the committed trigger to the shot. It writes the charge fraction straight in, so `open_seconds` and `close_seconds` are unread on this cue: the travel is the authored `charge_seconds`, and the snap back to 0 is the shot leaving. | fully charged, the instant before firing |
| `DockTube` | The docking port's sleeve, once the dock's fixed joint EXISTS - never before it, so the tube can never be what holds the two hulls together. It stows again the moment the dock is released. | the sleeve fully out, 0.5 cells past the port face |
| `IntakeDoor` | The cargo intake, while a canister with an item that fits the cargo is in its detection volume or a jettison waits on it. It drops a canister only at progress 1. | the door fully folded open |

Authoring a `StowLift` track is what MAKES a turret retractable - the stow
machine is armed on turrets that have one and on no others. Such a turret
spawns stowed, deploys when its ship goes weapons hot, tracks a body, or is
assigned to point defense, and folds away again after four quiet seconds. It
cannot track or fire until it is fully up, which is the cost the mount pays for
being a smaller target. A ship that manages no weapons safety of its own reads
as hot, so a bare test rig deploys at spawn and stays up; an editor preview
carries no stow machine at all and shows the deployed gun, which is the pose
the art is modelled at.

Tracks move ART. A section's collider, its link points and its mass stay where
they were authored whatever a track is doing, so a bay with a shut iris weighs
the same and occupies the same cells as an open one, and its launch point does
not budge. A track that moves a turret JOINT is the one case that carries
gameplay geometry with it - the joints above it swing down too, muzzles
included - which is exactly why a stowed mount is held off tracking and firing
until it is back up.

<!-- Grammar verified against crates/nova_ship/src/sections/section_animation.rs (cues :35-49, motions :55-97, fields :105-118, prefix match :267, travel + snap :303-321) and crates/nova_ship/src/sections/turret_section/stow.rs (armed on StowLift :101, live turrets only :82-92, spawns stowed :104-105, deploy gate :72-74, demand and unmanaged fail-open :169-172, settle 4.0 s :21, sequencing :190-231) and crates/nova_ship/src/sections/torpedo_section/bay.rs (held trigger :551-568). Values from the bay and PDC rows of assets/base/sections/base.content.ron. -->

## Hull

Passive structure. `kind = hull()` takes no argument:

```nova
section base/reinforced_hull_section {
  name = "Reinforced Hull Section"
  description = "A reinforced hull section for spaceships."
  integrity = 200
  density = 1
  collider = cuboid(1, 1, 1)
  link_points = all_six_faces()
  kind = hull()
}
```

Its presentation:

```ron
SectionPresentation((
    id: "base/reinforced_hull_section",
    kind: Hull((
        render_mesh: Some("dep://base/gltf/hull-01.glb#Scene0"),
    )),
)),
```

- `render_mesh` (optional) - the hull mesh; omit for a default 1x1x1 cuboid.
- `render_mesh_transform` (optional) - visual-only position, rotation and
  scale; does not move or resize the collider.
- every presentation also takes `destroy_sound` (optional) - the
  sound THIS section's destruction plays, an asset ref like the meshes
  (`dep://base/sounds/explosion.wav` is the base voice); an omitted sound is
  silent.
- what a HIT sounds like is not authored at all. A hit has two halves - the
  round and what it struck - and both are closed engine vocabularies: every
  section is ship plate, every rock is stone, and the damage type does the rest.
  A mod that wants a different bang replaces the base sound file; it cannot add
  a category, because a category nothing can be made of would never play.

## Thruster

Forward thrust.

```nova
kind = thruster(magnitude = 1)
```

```ron
kind: Thruster((
    mesh: (render_mesh: Some("dep://base/gltf/shell_bell.glb#Scene0")),
    loop_sound: Some("dep://base/sounds/thruster_loop.wav"),
)),
```

- `magnitude` - impulse applied at full throttle on each fixed simulation tick.
  Larger values accelerate the same ship faster; compare against the base
  prototypes when balancing.
The rest are presentation fields:

- `mesh.render_mesh` (optional) - custom mesh; omit for the default thruster
  body.
- `mesh.render_mesh_transform` (optional) - visual-only position, rotation and
  scale.
- `loop_sound` (optional) - the engine hum this thruster contributes to
  (`dep://base/sounds/thruster_loop.wav` is the base drone); one ship's
  thrusters that share a sound share one voice, held by the thruster at the
  highest throttle, and its level follows that throttle. A thruster hums only
  while its plume is lit. An omitted sound hums nothing.
- `exhaust` (optional) - custom flame placement and shape. `None` uses the
  standard cone. Write `Some((...))` when fitting exhaust to custom art.

`exhaust` fields:

| field | type | default | meaning |
|---|---|---|---|
| `offset` | 3-tuple | `(0.0, 0.0, 0.3)` | Flame origin relative to the section. |
| `rotation` | 4-tuple | standard rear-facing rotation | Rotates the flame, which is built along local +Y. |
| `shape.geometry` | `Cone` or `Rect` | `Cone` | Round or rectangular flame cross-section. |
| `shape.width`, `shape.height` | number | `0.8`, `0.8` | Full rectangular nozzle size; ignored by `Cone`. |
| `shape.exhaust_height`, `shape.exhaust_radius` | number | `0.1`, `0.4` | Outer flame length and base radius. |
| `shape.exhaust_max` | number | `1.0` | Outer flame peak intensity. |
| `shape.exhaust_inner_height`, `shape.exhaust_inner_radius` | number | `0.05`, `0.1` | Inner core length and radius. |
| `shape.exhaust_inner_max` | number | `0.5` | Inner core peak intensity. |
| `shape.emissive_color`, `shape.emissive_inner_color` | linear color | cyan, blue | Outer and inner glow colors. |

The cone is MESH geometry, sized in cells inside the section that carries it,
not a distance out in the world: `offset`, the nozzle size and both flame
lengths are all fractions of a 10 m cell. Every nested exhaust field has a
default, so a mod can override only the values it needs. Copy a drive from
`assets/base/sections/base.content.ron` for a complete rectangular example.

## Controller

The steering PD controller; a ship needs a live one to fly.

```nova
kind = controller(torque = 9760, steering_lag = 0.5s)
```

- `steering_lag` - a duration: approximate time that the hull trails a
  continuously moving steering command. Larger values make the computer feel
  laggier and brake earlier; smaller values track more tightly. The value must
  be positive and finite. Very small values are allowed but can make the
  fixed-step controller unstable. This is not a startup delay or total turn
  time: the computer reacts immediately, and the hull's turn ceiling still
  limits large turns.
- `torque` - how hard this computer's reaction wheels twist the hull, in
  torque units. Every shipped controller carries `9760`, which is pinned so
  that the largest hull the base game ships is structure-bound with all ten of
  its computers alive and torque-bound once it loses one. Controllers on one
  hull ADD: two are twice the torque, with no cap and no stacking curve.
- `render_mesh` and `render_mesh_transform` (optional, in the presentation) -
  custom mesh and its visual-only transform; omit for the default body.

The cockpit voice - the lock, radar, safety and alarm tones and
`warn_hull_fraction` - belongs to the ship, not the computer: it is in the
ship's [`ShipPresentation`](../ships/).

### What a hull does with the torque

A hull may mount several controllers, but they do NOT each steer it: the ship
derives ONE attitude loop and shares it out. The turn ceiling it derives is
never authored:

<!-- Numbers verified against crates/nova_ship/src/physics/attitude.rs (envelope :75-90, arm in meters :75, structural_arm measured in world units :149, sustained rate :111, vector load :124-130), crates/nova_events/src/scale.rs (LOAD_LIMIT 8 * 9.81 :17), crates/nova_ship/src/sections/controller_section.rs (the one arm conversion, Meters::from_engine :490, linear torque sum :385-388, STACK_PRECISION_LIMIT 1.5 :259, stack_curve :267-269, smallest steering_lag :379-383) and crates/nova_authoring/src/base_content/sections/controller.rs (steering_lag 0.5, max_torque 9760.0). -->

```text
ceiling = min( sum(torque) / I , 78.48 / r )   rad/s2
```

- `I` - the hull's largest principal moment of angular inertia, measured by the
  physics engine from the live section colliders and their densities. An engine
  number, and `torque` is one too: torque over inertia is a rate whatever
  scale the two are measured in, as long as it is the same scale.
- `r` - the structural arm in METERS: the distance from the hull's centre of
  mass to the outer FACE of its furthest live section. It is the one figure here
  the engine measures for itself - off the live colliders, in world units - and
  it crosses into meters once, where the envelope is built.
- `78.48` m/s2 is 8 G, the load hull metal takes. One global constant, the same
  for every ship and every mod.

So `torque` is the only handling number you author, and it binds only on a
hull heavy enough that its computers give up before its metal does. Small hulls
are all on the second term: the metal would tear first, so fitting more
computers buys them no turn rate at all. Capital hulls can sit near the crossover. The development carrier fixture is
on the structural term with all computers alive and on the torque term after it
loses one. Size and shape set the rest.
A long hull has a long arm and a low ceiling; a short one is sharp. Author a
bigger `torque` for a capital-scale hull that reads sluggish, not for a small
one - a small one is already at its limit.

Four consequences to author around:

- **Damage sharpens a hull.** Losing sections shortens `r`, which raises the
  ceiling. A wreck turns harder than it did intact.
- **A hard turn spends the margin.** The turning load `alpha * r` and the
  centripetal load `omega^2 * r` add as a vector, and that sum is what must stay
  under 8 G. So a hull holds `sqrt(78.48 / r)` rad/s indefinitely and has no
  authority left to tighten past it.
- **A capital's computers are worth losing.** On a hull near the crossover,
  every computer shot off the bridge costs real turn rate, because the torque
  term falls while the structural one does not. On a small hull it costs
  nothing until the last one dies and the ship stops steering at all.
- **Stacking buys precision, not authority.** A stack starts arresting a turn
  earlier and lands on the commanded attitude instead of swinging past. That
  gain approaches x1.5 from below: x1.25 at two computers, x1.375 at four,
  x1.45 at ten. A mixed stack takes its response from the smallest live
  `steering_lag`.

## Turret

An articulated gun that aims with intercept lead and fires bullets. The
`.nova` declaration holds what the gun DOES: its round, reach, damage,
magazine, the turn speed and arc of each `pivot`, and the rate of each
`muzzle`. The presentation holds what it LOOKS like: the `rig`, an arbitrary
tree of joints. Each joint sits at an `offset` from its parent, optionally
turns as a `pivot` about an `axis` (a hinge the aim solver drives), optionally
carries a `render_mesh`, optionally is a `muzzle` (a fire point), and hangs
`children` joints off itself. Today's turret is one specific tree -
housing(fixed) -> stow lift(fixed, named) -> yaw -> pitch -> barrel(fixed) ->
muzzle - but you can build twin barrels, extra hinges, or a turret whose
elevation lives two joints down. The shipped `base/pdc_kinetic_turret_section`
is the reference. A 0.5 mount box with ONE socket on its underside is why the
same gun bolts to any hull face, and the two stow tracks are why it sinks out
of sight between fights:

```nova
section base/pdc_kinetic_turret_section {
  name = "PDC Turret (Kinetic)"
  description = "A compact point-defense mount that fits any hull face."
  integrity = 130
  density = 1
  collider = cuboid(0.5, 0.5, 0.5)
  link_points = [
    socket(id = "base", pos = (0, -0.25, 0), normal = (0, -1, 0)),
  ]
  kind = turret(
    ammo = base/PdcRound,
    muzzle_speed_mps = 1000,
    range_m = 2000,
    damage = 4,
    damage_type = kinetic,
    magazine = limited(capacity = 500, reload = batch(delay = 3s, amount = 200)),
    pivots = [
      pivot(role = "yaw", speed_deg_s = 180),
      pivot(role = "pitch", speed_deg_s = 180, min_deg = -10, max_deg = 90),
    ],
    muzzles = [muzzle(id = "main", rpm = 6000)],
  )
}
```

```ron
SectionPresentation((
    id: "base/pdc_kinetic_turret_section",
    damage_effects: ([Cracks, Sparks]),
    animations: [
        (
            cue: StowLift,
            node_prefix: "stow_lift",
            motion: Translate(offset: (0.0, -0.8, 0.0)),              // sink the column
            open_seconds: 0.9,
            close_seconds: 0.35,
        ),
        (
            cue: StowDoors,
            node_prefix: "stow_lid_",
            motion: Translate(offset: (-0.24, 0.0, 0.0)),             // slide both lids shut
            open_seconds: 0.5,
            close_seconds: 0.25,
        ),
    ],
    kind: Turret((
        rig: (
            offset: (0.0, -0.25, 0.0),                                // housing (fixed)
            render_mesh: Some("dep://base/gltf/pdc_housing.glb#Scene0"),
            children: [(
                offset: (0.0, 0.0, 0.0),                              // stow elevator (fixed)
                name: Some("stow_lift"),
                render_mesh_transform: Some((position: (0.0, 0.33, 0.0), scale: (0.44, 0.44, 0.44))),
                children: [(
                    offset: (0.0, 0.4, 0.0),
                    pivot: Some((role: "yaw", axis: (0.0, 1.0, 0.0))), // yaw hinge (Y)
                    render_mesh: Some("dep://base/gltf/pdc_gatling_yaw.glb#Scene0"),
                    render_mesh_transform: Some((scale: (0.5, 0.5, 0.5))),
                    children: [(
                        offset: (0.0, 0.2, 0.0),
                        pivot: Some((role: "pitch", axis: (1.0, 0.0, 0.0))), // pitch hinge (X)
                        render_mesh: Some("dep://base/gltf/pdc_gatling_pitch.glb#Scene0"),
                        render_mesh_transform: Some((scale: (0.5, 0.5, 0.5))),
                        children: [(
                            offset: (0.0, 0.01, -0.05),               // barrel (fixed)
                            render_mesh: Some("dep://base/gltf/pdc_gatling_barrel.glb#Scene0"),
                            render_mesh_transform: Some((scale: (0.5, 0.5, 0.5))),
                            children: [(
                                offset: (0.0, 0.0, -0.475),           // muzzle (fixed)
                                muzzle: Some((id: "main")),
                            )],
                        )],
                    )],
                )],
            )],
        ),
        fire_sound: Some("dep://base/sounds/turret_fire.wav"),
        dry_fire_sound: Some("dep://base/sounds/dry_fire.wav"),
    )),
)),
```

Rig joint fields, in the presentation (on the `rig` node and every `children` node):

- `offset` - `Vec3` local translation from the parent joint (the section origin
  for `rig`), a bare 3-tuple. A joint's `children` are placed in its ROTATED
  frame, so they swing with it.
- `pivot` (optional) - `Some((role: "yaw", axis: (0.0, 1.0, 0.0)))` makes the
  joint a hinge the aim solver steers about the local `axis`. Omit for a FIXED
  node (offsets and can still carry a mesh/muzzle, never rotates). The `role`
  meets the `.nova` `pivot` of that role, which holds the hinge's turn speed
  and arc. A muzzle's forward is its local `-Z`; the solver distributes the
  aim across every hinge above it.
- `render_mesh` (optional) - this joint's mesh; omit for a plain default
  primitive. Shipped turrets author a GLB per visible joint.
- `render_mesh_transform` (optional) - re-seats or resizes this joint's render
  mesh visually without moving the hinge or the collider. It also sizes the
  DEFAULT primitive an unmeshed joint gets, which is a full unit across - scale
  it with the rest, or a small turret wears a hull-sized base plate. The PDC's
  elevator joint is that primitive put to work: no mesh of its own, shrunk and
  lifted into the disc the gun stands on.
- `name` (optional) - names this joint so a section
  [animation track](#animation-tracks) can steer it, exactly as a track matches
  a named node inside a scene mesh (the shipped PDC names its elevator joint
  `stow_lift`, and the `StowLift` track above targets that name). Omit it on a
  joint no track touches.
- `muzzle` (optional) - marks this joint a fire point: `Some((id: "main"))` -
  an id unique within the turret (`main` on a single barrel, `left` and `right`
  on a twin) - plus an optional `muzzle_effect` flash asset ref. The id meets
  the `.nova` `muzzle` of that id, which holds its rate in rounds per minute. The id is the handle a
  [patch](../objects/#the-sections-list) and an editor row address the barrel
  by, so re-parenting one never moves an authored rate onto the other gun; two
  muzzles sharing an id is a lint error. A turret aims and fires ALL of its
  muzzles: hang two off one barrel for a twin PDC, or give each its own arm.
  Every muzzle fires at its own `rpm` but draws from the ONE shared
  section magazine (`magazine`), so a twin barrel empties the same mag twice
  as fast rather than carrying a pool per gun.
- `children` (optional) - joints hanging off this one; omit for a leaf.

`.nova` `pivot` and `muzzle` arguments:

- `pivot(role, speed_deg_s, min_deg, max_deg)` - `role` names the rig joint it
  tunes; `speed_deg_s` is its traverse speed in degrees per second;
  `min_deg` and `max_deg` (optional) limit its arc, and an omitted limit turns
  freely on that side.
- `muzzle(id, rpm)` - `id` names the rig muzzle; `rpm` is its rate of fire in
  rounds per minute.

Section-wide fields (sounds and meshes in the presentation, the rest in `.nova`):

- `fire_sound` (optional) - the sound each fired round plays, an asset ref like
  the meshes (`self://` a wav your mod ships, or `dep://base/sounds/
  turret_fire.wav` for the base cue); omit and the turret fires SILENTLY (the
  base turrets author it, so copy their line if you want the stock sound). Your
  turret can sound like its own gun.
- `dry_fire_sound` (optional) - the click when the trigger is pulled on an
  empty magazine; same asset-ref rules (`dep://base/sounds/dry_fire.wav` is the
  base click), omit for a silent dry pull.
- `stow_open_sound`, `stow_close_sound` (both optional) - the lids over a
  retractable mount, played when the stow state machine commands the doors open
  and shut (`dep://base/sounds/pdc_stow_open.wav` and `pdc_stow_close.wav` are
  the base servos). Two files, because a housing lifting does not sound like one
  sinking. A mount that authors no `StowLift`
  [animation track](#animation-tracks) never stows, so these two mean nothing on
  a fixed gun; omit either for a silent half.
- `muzzle_speed_mps` - projectile launch speed in METERS PER SECOND (shared by
  all muzzles; `rpm` is per-muzzle, see above).
- `range_m` - the reach in meters (the stock PDC reaches 2 km). A round lives
  `range_m / muzzle_speed_mps` seconds. An AI ship holds fire past 90% of that and settles
  into a fight at ~1 km, so a gun authored with much less reach than that
  belongs on a player ship - an AI carrying it orbits outside its own range and
  never fires.
- `damage` - authored damage per hit, before the closing-speed curve. It
  is the SAME number against every section: there is no resistance table, so a
  damage type never multiplies what a round deals.
- `damage_type` - the damage type of the loaded round (`kinetic` or
  `pierce`). A type decides how the round TRAVELS, not how much it deals:
  - `kinetic` is the punch. `damage` doubles as its budget: it continues
    only through what it DESTROYS, spending the target's health out of that
    budget, and stops at anything it fails to kill. Closing speed scales its
    damage (clamped 0.25x..2.0x).
  - `pierce` is the rake. It deals `damage` in full to EVERY section it
    crosses, alive or dead, undiminished by depth, so its total legitimately
    exceeds one round's worth. It pays for travel out of a separate power
    budget: crossing a section costs that section's `integrity` RATING (not
    its remaining health), and closing speed divides that cost (clamped
    0.5x..3.0x). POWER IS THE ONLY BOUND - there is no layer cap. An
    `integrity` of zero or less fails lint, so every crossing costs power.
  - A torpedo blast is explosive and uses the pressure rule described below.

  Both curves read exactly 1.0 when the round closes at 1,000 m/s, a stock PDC's
  `muzzle_speed_mps`, so author `damage` for a station-keeping engagement
  and speed does the rest. Nothing of any type gets through a collider with no
  health of its own - an asteroid or a planetoid is a wall.
- `projectile_render_mesh` (optional) - custom bullet mesh. Omit it and the
  round is drawn from the built-in set, which is keyed by the FIRED round's
  damage type rather than by the turret: a Kinetic slug is stubby, a Pierce
  round a long thin dart, an Explosive shell squat and wide, each in that
  type's HUD colour. Setting this field overrides all three - one mesh,
  whatever the turret has loaded.
- `magazine` - the magazine, as a decision rather than a missing number:
  `unlimited` (fires without a limit and never reloads) or
  `limited(capacity = n, reload = ...)` for an ammo slot of `n` rounds.
- `ammo` - required item ID for each turret, torpedo bay, and railgun. The item
  must exist even if the weapon does not reload.
- `reload` - how spent rounds come back: `none` (a spent magazine stays empty)
  or `batch(delay = 3s, amount = n)`. Every successful shot resets the timer;
  after `delay` quiet seconds, `amount` rounds move from the
  ship's own [inventory](../objects/#inventory) into the magazine. The batch
  draws the `ammo` item and is clamped to the least of the magazine's
  missing rounds, `amount`, and what the ship carries. With none of that item
  in the ship's inventory the delay does not advance, so an empty magazine
  stays empty until the ship is restocked. Batches repeat while the weapon
  stays idle, and an empty trigger pull does not reset the timer. Only a
  `limited` magazine takes a reload; the section's parent ship must carry a
  `ShipInventory` or the reload panics.

## Torpedo

A bay that launches guided, proportional-navigation torpedoes dealing blast
damage. The shipped `base/torpedo_section`:

```nova
kind = torpedo(
  ammo = base/Torpedo,
  rpm = 60,
  launch_speed_mps = 80,
  range_m = 32000,
  max_speed_mps = 320,
  arm_time = 0.5s,
  arm_distance_m = 50,
  ignition_delay = 0.6s,
  nav_constant = 3,
  linear_damping = 0.8,
  blast_radius_m = 300,
  blast_damage = 750,
  health = 10,
  weave_angle_deg = 25.2,
  weave_rate_deg_s = 80.2,
  magazine = limited(capacity = 6, reload = batch(delay = 10s, amount = 1)),
)
```

```ron
kind: Torpedo((
    mesh: (render_mesh: Some("dep://base/gltf/bay_tube.glb#Scene0")),
    spawn_offset: (0.0, 0.0, -1.0),
    spawn_rotation: (-0.70710677, 0.0, 0.0, 0.70710677),
    spawn_recess: 1.0,
    torpedo_name: "Serpent",
    torpedo_tint: Srgba((red: 0.95, green: 0.45, blue: 0.1, alpha: 1.0)),
    launch_sound: Some("dep://base/sounds/torpedo_launch.wav"),
)),
```

Presentation fields:


- `launch_sound` (optional) - the sound a departing torpedo plays
  (`dep://base/sounds/torpedo_launch.wav` is the base whoosh); omit for a
  silent launch.
- `ignition_sound` (optional) - the sound the drive makes as it lights at the
  end of the cold coast (`dep://base/sounds/torpedo_ignite.wav` is the base
  burn); omit for a silent ignition.
- `detonation_sound` (optional) - the sound the warhead plays when it blasts,
  heard at the blast. Omit for a silent detonation.
- `dud_sound` (optional) - the sound a torpedo plays when it strikes a hull or a
  rock and breaks up with its warhead unfired
  (`dep://base/sounds/torpedo_dud.wav` is the base clank); omit for a silent
  dud.
- `intercept_sound` (optional) - the sound a torpedo plays when a round or a
  blast destroys it before it fuzes (`dep://base/sounds/torpedo_intercept.wav`
  is the base pop); omit for a silent intercept. A dud and an intercept never
  play `detonation_sound`.
- `reload_sound` (optional) - the rack clunk, played once each time a reload
  batch lands in the bay (`dep://base/sounds/torpedo_rack.wav` is the base
  one). A bay with no `reload` never plays it; omit for a silent rack.
- `door_sound` (optional) - the muzzle iris servo
  (`dep://base/sounds/bay_door.wav` is the base one), played on BOTH edges of
  its travel: one servo, two directions, one file. A bay that authors no
  `MuzzleDoor` [animation track](#animation-tracks) has no iris and stays silent
  whatever this says - the cue answers the door moving, and a doorless bay's
  door never moves.
- `mesh.render_mesh`, `projectile_render_mesh` (both optional) - the bay mesh
  and the torpedo mesh. Omit `projectile_render_mesh` and the warhead flies as the
  built-in coned body, nose along its direction of travel. The shipped tube
  carries the `door_petal_*` iris nodes its `MuzzleDoor`
  [animation track](#animation-tracks) folds open; a bay drawn with other art
  simply has no doors to move.
- `mesh.render_mesh_transform` (optional) - visual-only bay mesh position,
  rotation and scale. It does not move the launch point.
- `spawn_offset` (`Vec3`), `spawn_rotation` (`Quat`, a bare 4-tuple) - the
  MUZZLE point, relative to the section: where the torpedo crosses the hull
  line, and where the launch flash and sound play.
- `spawn_recess` (`f32`, default `0.0`) - how far back along the launch axis
  the torpedo is BORN. The shipped bay recesses a full cell, so the round
  starts inside the tube and slides its whole length out past the muzzle.
  `0.0` births it at the muzzle point itself, and any depth is safe: the cold
  coast means the torpedo has no colliders until its drive lights.
- `torpedo_name` - the ordnance's player-facing name (`"Lance"`, `"Serpent"`,
  `"Dart"`). It names the launched projectile, so a log line or a probe
  snapshot says WHICH torpedo is in the air.
- `torpedo_tint` - the warhead's colour in flight, as
  `Srgba((red: .., green: .., blue: .., alpha: 1.0))`. Two types a player is
  meant to tell apart want different colours: it is the only difference
  visible before the flight paths have diverged.
- `blast_effect`, `launch_effect` (both optional) - custom particle effects;
  omit for the built-in bursts.

`.nova` arguments:

- `rpm` - launches per minute. The value must be positive and finite;
  lint rejects anything else, and a bay that reaches the game with a bad rate
  is built with no launcher at all rather than a guessed cadence.
- `launch_speed_mps` - the ejection charge, in meters per second. A torpedo is not
  fired, it is dropped: this is the cold kick that pushes it clear of the hull,
  not the speed it flies at. That comes from the drive, once it lights.
- `range_m` - the reach in meters. A torpedo lives `range_m / max_speed_mps`
  seconds.
- `arm_time`, `arm_distance_m` - the torpedo may detonate only after this long
  (a duration) OR this many METERS from the muzzle (arms on whichever comes first).
  This is the WARHEAD's condition and it is not the only one: the torpedo must
  ALSO be clear of the hull that launched it plus the full `blast_radius_m`, a
  distance snapshotted at launch and not authorable from here. That second
  condition is what actually sets the bay's minimum range - about 324 m off a
  small boat with a 300 m warhead, or 494 m off the 194 m development carrier
  fixture - so authoring a shorter `arm_distance_m` buys nothing below it.
- `ignition_delay` - how long (a duration) the torpedo coasts INERT before its drive lights.
  For that whole window it has no thrust, no guidance, no fuze and no colliders:
  it can neither be shot down nor touch the ship it is leaving. Size it against
  `launch_speed_mps` so the motor catches once the torpedo is clear of the hull.
  `0s` lights it on the first tick, which is the old launch-under-power
  behavior.
- `nav_constant` - the proportional-navigation constant `N` (typically 3-5;
  higher leads a moving target harder).
- `linear_damping` - drag on the torpedo body (gives a real terminal velocity so
  the flight path follows guidance).
- `blast_radius_m`, `blast_damage` - damage radius in meters and peak centre
  pressure.
  `blast_radius_m` no longer decides WHERE a torpedo goes off against a locked
  body (see [the fuze](#the-fuze-is-not-a-bay-field)); it is the reach of the
  pressure and the band the weave fades over. The visible sphere is the damage radius; pressure falls
  linearly to zero at its edge, measured from each collider's world centre. Ship
  sections shield sections behind them along a centre ray. A surviving section
  stops pressure; a destroyed section transmits 65 percent. Existing holes
  transmit freely. This transmission is one global Explosive rule, not an
  authored bay field. Structural sections can shield cladding and fixtures
  behind them, but those non-structural targets do not consume penetration
  themselves. Health is charged PER COLLIDER, but a blast cuts one crater PER
  BODY: a warhead over forty sections of one hull is one crater, not forty.
- `health` - hit points on each of the torpedo's two collider sections; either reaching zero shoots it down
  (silently, no blast). The shipped `10` sits above the hardest single round a stock
  PDC can land (4.0 authored x the 2.0 kinetic speed ceiling), so an intercept
  costs a short burst rather than one lucky tap; author far more for armored
  ordnance point defense has to chew through across the closing window.
- **What the bay loads**, as opposed to the tube it loads into, is DATA, not
  an enum: base authors three (the straight-running Lance, the weaving Serpent
  and the Dart, a faster Lance), and a mod authors its own with the
  presentation's `torpedo_name` and `torpedo_tint` and these three arguments:
  - `max_speed_mps` (`350` on the Lance, `320` on the Serpent, `450` on
    the Dart) `350.0` on the Lance, `320.0` on the Serpent, `450.0` on
    the Dart) - cruise speed cap. The thruster tapers off over the last
    **15 percent** of it, so every type gets the same run-up in its own terms
    and a slow one is not stranded inside its own taper. It decides time to
    target.
    **This is where an evasive type pays for its weave**, and it has to be
    authored: see the note below. The torpedo's drive holds about 365 m/s
    along the line against the shipped `linear_damping`, so a cap above 450
    buys almost nothing.
  - `weave_angle_deg` (~25 degrees on the Serpent) - the terminal
    weave: how far off the guidance solution an armed torpedo corkscrews. It
    PERTURBS the solution rather than replacing it and fades linearly to nothing
    between three blast radii and HALF a blast radius of the target, so a weaving
    torpedo still arrives on the aim point. The band is measured off
    `blast_radius_m`, never off the fuze: the terminal sprint has to start out at
    point-defense range, not a unit from the hull. `0` flies the bare
    intercept, which is what the Lance authors.
  - `weave_rate_deg_s` (~80 deg/s on the Serpent, `0` on the two straight
    types) -
    how fast the weave spins
    about the guidance command. A defender's lead solution follows the
    torpedo's acceleration, but the weave keeps turning it; the lateral
    acceleration that lead has to chase scales with
    `max_speed * sin(weave_angle) * weave_rate` (the rate in rad/s), while the
    helix radius (`max_speed * sin(weave_angle) / weave_rate`) shrinks with it -
    keep that radius comfortably inside the terminal band,
    `blast_radius_m * 0.5`, or the
    torpedo is still swinging when the weave is meant to be gone. Unread at zero
    amplitude.

  The ANGLE is the exchange: measured against one stock PDC across the shipped
  1,500 m point-defense envelope, a Serpent costs ~370 rounds to stop and is only
  killed ~400 m out, where a Lance costs ~120 and dies ~1,150 m out. The RATE is
  the picture, not the price - the intercept cost barely moves with it, while the
  visible swing runs 240 m at 40 deg/s down to 60 m at 126 deg/s.

  A weave does NOT pay for itself, which is why the shipped Serpent authors a
  lower `max_speed_mps`. A corkscrew is a longer path, but only by ~1.5% as the real
  body flies it, and thrust is capped on the ALONG-NOSE speed - so a torpedo
  holding its nose off its own velocity never reaches the taper band, keeps its
  engine lit, and settles FASTER than a straight one. Author a weave without
  dropping the cap and you get evasion for free. Do not try to fix it by capping
  total speed instead: a total-speed cap leaves the torpedo ballistic at cruise
  and unable to steer at all.
- `magazine` - the magazine in torpedoes: `unlimited` or
  `limited(capacity = n, reload = ...)`, with the same `reload` a turret uses,
  drawing `base/Torpedo` items from the ship's inventory. The shipped bay restores
  one torpedo after ten seconds without a launch, taking one `base/Torpedo` item
  from the ship's stock to do it; with none left the ten seconds does not
  start. Another launch resets that timer. Ammunition is a rate limit, not a
  permanent budget, but a bay must win through its six-round salvo rather than
  by outwaiting one PDC.

### The fuze is not a bay field

Where a torpedo goes off is engine behaviour, not an authored number. An armed
torpedo that locked an ENTITY fuzes 30 m from the nearest point of any collider
linked to that body, or at the distance the torpedo covers in one frame,
whichever is larger. The margin clears the torpedo's own body and the
next physics step while keeping the pressure and crater on the target. Two other
cases:

- a torpedo holding a target POSITION but no entity - a scripted launch, or one
  whose target died in flight - fuzes at `blast_radius_m * 0.5`, which is the only
  sense "arrived" has at a bare point;
- a torpedo launched with NO lock never fuzes at all. It flies its
  `range_m`, deals a contact ding and is deleted, and the bay still
  spends the round. That is what
  [`ForceTorpedoFire`](../actions/#forcetorpedofire) produces when its target
  dies between the order and the launch, and what an unlocked player launch
  produces.

## Railgun

A spinal railgun with no traverse of its own: the HULL
aims it, and tapping the trigger COMMITS the shot. One ships:
`base/railgun_lance_section`, the balanced lance every buildable hull can mount.

```nova
kind = railgun(
  ammo = base/RailSlug,
  charge = 1.5s,
  speed_mps = 15000,
  range_m = 18000,
  damage = 300,
  power = 1800,
  rake_radius_m = 10,
  recoil = 45,
  magazine = limited(capacity = 1, reload = batch(delay = 12s, amount = 1)),
)
```

```ron
kind: Railgun((
    mesh: (render_mesh: Some("dep://base/gltf/railgun_lance.glb#Scene0")),
    muzzle_offset: (0.0, 0.0, -1.5),
    fire_sound: Some("dep://base/sounds/railgun_fire.wav"),
    charge_sound: Some("dep://base/sounds/railgun_charge.wav"),
    reload_sound: Some("dep://base/sounds/railgun_reload.wav"),
    impact_sound: Some("dep://base/sounds/railgun_impact.wav"),
)),
```

The mesh, `muzzle_offset` and the sounds are presentation fields; the rest are
`.nova` arguments.

- `mesh.render_mesh`, `mesh.render_mesh_transform` (both optional) - the railgun mesh and a
  visual-only transform for it. The transform never moves the collider and
  never moves the bore, so a mesh nudged for looks still fires down the
  authored line. Omit the mesh and the gun draws as a unit cuboid.
- `muzzle_offset` (`Vec3`) - the bore exit in the section's own frame: where the
  slug is born, where the flash and the shot play, and the point the recoil is
  applied AT. Author it on the muzzle face. The recoil lever arm is measured
  from this point, so a muzzle left at the section origin shoves a three-cell
  gun as if it were a one-cell one.
- `charge` - a duration: the time from the trigger to the shot. It cannot be
  aborted: this is AIMING time, not a hold. The gun does not re-check the nose
  when the charge ends, so a target that slid off the line in that window is
  simply missed.
- `speed_mps`, `range_m` - muzzle speed in meters per second, and how
  long the slug lives. Their product is the reach: the shipped railgun is
  15,000 m/s for 1.2 s, so 18 km. No Pierce round has a layer cap, so the
  lifetime is also what stops a miss travelling forever.
- `damage` - Pierce damage dealt to EVERY layer the slug rakes. Flat: it
  is not scaled by closing speed and it does not decay with depth, so the tenth
  section in the line takes what the first did.
- `power` - the pierce budget, spent in the MAX health of each section
  the shot takes. This is the ONLY bound; the layer count is deliberately
  unlimited, so a slug stops when it runs out of material to spend rather than
  at an arbitrary layer. A crossing costs that section's max health divided by
  the pierce speed curve, which a slug at 15,000 m/s pins at its 3.0 ceiling, so the
  shipped 1800 buys twenty-seven crossings of 200 hp reinforced hull.
- `rake_radius_m` (optional) - how wide a corridor the shot cuts, in meters. Omit
  it and the slug is a needle: it cuts exactly the column its bore crossed,
  which is what every railgun did before this field existed.
  Author it and a sphere of that radius TRAILS the tip, its front tangent to
  the slug, sweeping a cylinder out of everything the tip has already reached.
  Three rules make it a rake and not a blast:
  - **The tip has to hit first.** A body the narrow slug only passed near is
    never opened, however far inside the radius it sits, and each separate
    body needs its own direct hit. A widened near miss is still a miss.
  - **It never reaches ahead.** The sphere trails, so a section the slug has
    not arrived at yet cannot be damaged by the shot that is about to arrive.
    It keeps sweeping after the tip leaves the far side, which is what opens
    an exit as wide as the corridor instead of a bore-sized one.
  - **It spends the same budget.** Every section in the corridor takes the
    flat `damage` once and pays out of the same `power`. There is no
    second damage number, no falloff and no blast.
  Wider is not more, unless the budget can pay for it. Against dense material
  the budget usually binds either way, so a big radius removes the same total
  and spends it sideways on the entry face instead of forward through the hull:
  the standard lance's 10 m bores three cells wide through a four-deep wall and
  out the back, while 40 m on the same 1800 power strips the front layer and
  stops one cell in. Widen only when the power is no longer the constraint.
  Pick the radius for the SHAPE you want, then let the power decide how much of
  it you get.
- `recoil` - impulse applied backwards along the bore at the muzzle
  point on the tick the slug leaves. Raw impulse with no `dt`, in the units a
  thruster's magnitude carries. Because it lands at the muzzle and not at the
  centre of mass, an off-axis railgun YAWS the ship every time it fires, which is
  the price a wing mount pays over a nose one.
- `fire_sound` (optional) - the shot, at the muzzle.
- `charge_sound` (optional) - the capacitor bank filling. A LOOP held for the
  whole charge, played back faster as the charge runs, so the gun sounds like
  it is arriving at something. A loop and not a one-shot because
  `charge` is a number a mod may set to anything, and a fixed-length
  file would either end early or be cut off.
- `reload_sound` (optional) - a shell going back into the breech, played each
  time a reload batch lands. For a one-shell railgun that IS the whole of its
  cadence: the reload is the silence, and this is the silence ending. A gun
  with a larger magazine plays it once per batch, not only when full.
- `impact_sound` (optional) - the slug landing, played once where it met the
  first body in its line, in place of the impact table's Pierce row. Omit it
  and the hit keeps the table's voice; every hit has one. An empty path is a
  lint error.
- `magazine` - shells carried: `limited(capacity = n, reload = ...)`, or
  `unlimited`. The `reload` is the same `none` / `batch(delay, amount)` a turret
  and a bay use, drawing the `ammo` item from the ship's inventory; with none left the
  wait does not start. For a one-shell magazine it IS the cadence: the shipped
  railgun is one shot every twelve quiet seconds, and the section's ammo gauge is the
  countdown.

The scope below is the walk the game runs, on the block the range measures
the gun with: drag `rake_radius_m` and read what a shot takes, what it spends and
where it stops. The other faders are the slug's power and the block, so a
mod's own gun and hull can be approximated - a 60 hp cell is light plating,
480 a vector drive.

<div class="widget" data-widget="lance-corridor">
<p>Against a wall of 200 hp cells five across, five tall and four deep - a cell is 10 m on a side - the shipped 10 m radius takes nine cells a layer: the bore column, its four face neighbours and its four diagonals, through all four layers and one cell out the back. That is 28 cells for 1867 of 1800 power, the last crossing landing because the budget was still above zero when it began. A radius of 40 m takes the same 28 as the whole entry face and three of the next layer, and stops there. A radius of 0 is the needle: four cells in a line.</p>
</div>

A scenario fires a railgun with
[`ForceRailgunFire`](../actions/#forcerailgunfire), naming the section id. It
does not aim: pair it with [`ForceAlign`](../actions/#forcealign) to put the
hull's nose on the target and hold it there while the charge runs.

Author a [`Charge` animation track](#animation-tracks) to give the gun a tell.
The shipped railgun walks a `charge_bolt` node the length of the bore, so how far
the bolt has travelled is how much charge is left to run - readable by the
firing player on their own hull and by an enemy across the gap. Without the
track the gun still charges; it just charges invisibly.

<!-- Grammar verified against crates/nova_ship/src/sections/railgun_section/mod.rs (config :61-147 including rake_radius, commit :179-185, charge state :187-193) and firing.rs (Pierce :207, authored-or-narrow rake :215). Rake rules: crates/nova_gameplay/src/rounds.rs sweep_raking. Values from the railgun sections of assets/base/sections/base.nova. Radius comparison measured in examples/systems/system_railgun_lance.rs's stand bank. -->

## Docking

A docking port: a cylindrical, rotationally symmetric
collar that holds this hull to another one. One ship,
`base/docking_port_section`, carried on the port flank of every crewed base hull
and on both flanks of the line warship; build a hull with one in the editor, or author your own port on a
modded craft.

```nova
kind = docking(
  capture_radius_m = 10,
  capture_angle_deg = 15,
  max_speed_mps = 5,
  max_angular_speed_deg_s = 5,
)
```

```ron
kind: Docking((
    mesh: (render_mesh: Some("dep://base/gltf/dock_flush.glb#Scene0")),
    clamp_sound: Some("dep://base/sounds/dock_clamp.wav"),
    release_sound: Some("dep://base/sounds/dock_release.wav"),
)),
```

- `mesh.render_mesh`, `mesh.render_mesh_transform` (both optional, in the presentation) - the port mesh and a
  visual-only transform for it. Omit the mesh and the port draws as a unit
  cuboid, and still docks.
- `clamp_sound` (optional) - the clamp closing
  (`dep://base/sounds/dock_clamp.wav` is the base latch), played once per
  capture at the port of the hull that pressed `DOCK`, the instant the joint
  holds. A dock a Load or a sector thaw rebuilds plays nothing. Omit for a
  silent clamp.
- `release_sound` (optional) - the clamp letting go
  (`dep://base/sounds/dock_release.wav` is the base one), played once at the
  port of the hull that asked: `DOCK` again, or an AI release. A dock a
  destroyed port or a lost hull takes apart plays nothing. Omit for a silent
  release. Either sound set to an empty path fails lint.
- `capture_radius_m` (meters) - the widest FACE GAP a dock is offered at,
  measured between the two ports' retracted outer faces and not between their
  section origins. The shipped 10.0 is one build cell.
- `capture_angle_deg` (degrees) - how far the two ports' outward axes may be from
  directly opposed. Roll about the docking axis is NOT read: the ports are
  cylinders, so a twist is not a misalignment, and the dock simply holds
  whatever roll the two hulls met at.
- `max_speed_mps` (meters per second) - the fastest the two HULLS may
  be closing. It is relative, so two ships holding formation at 2 km/s are
  stationary to each other and may dock.
- `max_angular_speed_deg_s` (degrees per second) - the same ceiling for
  their relative spin.

A pair is graded on the STRICTER of its two ports' numbers, so a lax port
cannot loosen the rules of the hull it meets. Author a
[`DockTube` animation track](#animation-tracks) to give the port its sleeve: the
shipped one slides `dock_tube*` nodes 0.5 cells out along the section's own
`-Z`, so two facing ports bridge up to a full cell of gap. The travel is fixed
and never fitted to the actual gap - at a smaller gap the two sleeves overlap on
purpose, which a rotationally symmetric port reads as one tunnel. The track
moves ART only: the collider does not grow, so an extended sleeve never touches
the other hull.

A port takes ONE connection at a time, and offers no link point on its own
outward face - that face is the hatch. Docking is spent through the `DOCK`
verb, which the ship must also be PERMITTED to use: see the `dock`
[capability](../objects/#capabilities).

A docked pair flies as one body, driven by ONE hull. A dock with a living
ship starts NEUTRAL: the partner's autopilot and orders fly the pair and the
player's hull stands down. `HELM` hands the pair to the player and pauses the
partner's orders until the helm goes back. A derelict or neutralized partner
has nobody at its helm, so the player holds it from the capture. The hull that is not driving makes no thrust, no RCS
trim and no attitude torque, on a player hull and an AI one alike, because the
gate is read at the forces rather than at the input. `DOCK` again from either
hull is the way out, and it is ungated - a capability withdrawn mid-dock can
never strand a hull clamped to something. A maneuver (ORBIT, GOTO, STOP) flies
the pair and leaves the dock in place. A [station](../stations/#docking-at-a-station)
is the exception to the helm rule: a living one owns the pair's helm and
refuses `HELM`, a dead one (derelict or neutralized) hands the helm to the docked player at capture, and
a living station on the Enemy side, or one hostile to the ship, refuses the
dock with a line on the HUD, unless the player owns it.

<!-- Grammar verified against crates/nova_ship/src/sections/docking_section/mod.rs (config and defaults) and port.rs (the envelope and its strictest-of-two grading). Values from assets/base/sections/base.nova docking_port_section. -->

## Cargo intake

A cargo intake: a cargo mouth behind a door on the
section's local `-Z` face. The door opens for a nearby canister that fits the
cargo, the intake takes one, at any speed, into the ship's
[inventory](../objects/#inventory), and the Inventory pane's Jettison drops
canisters out through it. Two ship: `base/cargo_intake_section`, a 3x2x1 box on
the top deck of the mining tug, the salvage hauler and the line warship, door
up, and `base/wide_intake_section`, the same box with a 160 m pull at 10 m/s and
a 28 x 18 m opening. The base intake pulls
120 m at 8 m/s.

```nova
kind = cargo_intake(
  reach_m = 120,
  pull_speed_mps = 8,
  capture_gap_m = 1,
  aperture_width_m = 22.2,
  aperture_height_m = 15.3,
  eject_speed_mps = 3,
)
```

```ron
kind: CargoIntake((
    render_mesh: "dep://base/gltf/intake_accordion_3x2x1.glb#Scene0",
    canister_mesh: "dep://base/gltf/cargo_canister_cuboid.glb#Scene0",
    door_sound: "dep://base/sounds/bay_door.wav",
    eject_sound: "dep://base/sounds/cargo_eject.wav",
    take_sound: "dep://base/sounds/salvage_pickup.wav",
)),
```

The meshes and sounds are presentation fields; the rest are `.nova` arguments.

- `render_mesh` - the intake's scene: its frame and the slat nodes its door
  track folds. `render_mesh_transform` (optional) moves the mesh only.
- `canister_mesh` - the scene of each canister this intake drops.
- `door_sound` - the door servo, played when the door starts to open (quieter)
  and to close. Required.
- `eject_sound` - played as a canister leaves the door. Required.
- `take_sound` - played as a canister is taken into the cargo. Required.
- `capture_gap_m` (meters) - the depth, out from the face plane, of the intake's
  trigger: a box a canister's collider must touch to be taken. Less than
  `reach_m`.
- `aperture_width_m`, `aperture_height_m` (meters) - the trigger's width and
  height, across the face along the section's local X and Y. At most the
  collider face.
- `eject_speed_mps` (meters per second) - how fast a dropped canister leaves the
  face, relative to the intake's own point velocity.
- `reach_m` (meters) - the intake's reach. A canister centre in front of
  the face and within this distance of the face centre, with an item the cargo
  has room for, is pulled to the trigger and opens the door; the pull does not
  wait for the door. The HUD tags every canister in reach and draws a pickup
  line to it. More than `capture_gap_m`. Required.
- `pull_speed_mps` (meters per second) - the top speed the pull draws a canister
  at toward the trigger centre, relative to the intake's own point velocity.
  The pull is a tractor beam: it changes that relative velocity by at most
  4 m/s each second, the same for every intake and every canister, slows the
  canister near the trigger, and drags off any other drift. A ship that pulls
  away faster leaves the canister behind, out of reach. A pulled canister
  passes through hulls and keeps its spin. Required.

The trigger is measured from the `-Z` face of the section's `Cuboid`
collider, so an intake must author one; it is a detached sensor, not a child
of the ship body, so weapons and sight lines pass through it. A take moves
every whole item that fits the cargo's free mass, in item id order, and leaves
the rest in the same canister with the same id; an intake whose cargo has no room for any
of its items takes nothing, pulls nothing and keeps the door shut. A canister touching two
triggers goes to the first intake, and the next sees only what is left. A
canister can hold several item types up to 1,000 kg total; hull plates weigh
10 kg each, and lint refuses an item heavier than one canister. A canister has 20 HP;
at zero it and its contents are lost. A wreck drop packs its stacks together
into mixed canisters, filled in item id order up to 1,000 kg while that fits
the ship's budget: three canisters over its life for its neutralize and
destruction drops together, at least one a drop. A heavier drop makes exactly
the budget's count, sharing its mass, each over 1,000 kg. A jettison fills
canisters with whole items, topping up the last waiting one first, and queues
them on the intake; the intake drops the front one once the door is fully open
and no canister centre is within 12.5 m of the birth point. Waiting canisters
are lost with the intake. The canister is born 1.5 m clear of the face,
outside the trigger and moving away, so any intake takes it back only once it
turns and closes on the trigger again. No intake pulls a dropped canister, or
opens its door for one, until its centre has been out of every intake's
`reach_m`; a save keeps that. A
canister in two intakes' pull goes to the nearer face centre. Author an
[`IntakeDoor` track](#animation-tracks) with a `Fold` motion to give the door
its slats. Lint rejects an intake without a `Cuboid` collider, a
`reach_m`, gap, aperture or speed that is not finite and positive, a
`capture_gap_m` not less than `reach_m`, an aperture wider than the collider
face, or no `IntakeDoor` track. A missing sound, `reach_m` or `pull_speed_mps`
field, or an unknown field such as the removed `detection_range`, fails the
parse. Offer no link point
on the `-Z` face: that face is the door.

<!-- Grammar verified against crates/nova_ship/src/sections/cargo_intake_section.rs (config, trigger, run_cargo_intakes, in_pull_reach, pull_canisters_to_intakes) and crates/nova_scenario/src/lint/ship.rs check_cargo_intake_config. Values from assets/base/sections/base.nova cargo_intake_section. -->

## Mining

A mining emitter: a beam out of the section's local
`-Z` face that cuts ore from the nearest asteroid it meets within reach, without a travel lock. Two ship:
`base/mining_beam_section`, a 1x1x1 emitter at the tip of the mining tug's bow
boom, and `base/long_mining_beam_section`, the same emitter reaching 160 m every
0.8 s.

```nova
kind = mining(range_m = 100, pulse_interval = 1s, carve_radius_cells = 1.5)
```

```ron
kind: Mining((
    render_mesh: "dep://base/gltf/mining_beam_compact.glb#Scene0",
    pulse_sound: "dep://base/sounds/mining_pulse.wav",
    refusal_sound: "dep://base/sounds/radar_deny.wav",
    door_open_sound: "dep://base/sounds/mining_door_open.wav",
    door_close_sound: "dep://base/sounds/mining_door_close.wav",
)),
```

The mesh and sounds are presentation fields; the rest are `.nova` arguments.

- `render_mesh` - the emitter's scene: its casing, the doors its `StowDoors`
  track slides and the tip its `StowLift` track retracts.
  `render_mesh_transform` (optional) moves the mesh only.
- `pulse_sound` - played at the hit on every pulse that passes its checks.
  Base content ships `mining_pulse.wav`.
- `refusal_sound` - played at the emitter face on every refused pulse, so a
  held key plays it once a pulse. Base content ships `radar_deny.wav`.
- `door_open_sound` and `door_close_sound` - played at the section when its
  doors start to part and start to shut. Base content ships
  `mining_door_open.wav` and `mining_door_close.wav`.
- `range_m` (meters) - the rock must be within this distance of the emitter face,
  and the beam must meet it within this distance.
- `pulse_interval` - a duration: the game time between the pulses of one deployed
  emitter. The first pulse comes at once.
- `carve_radius_cells` - the radius of the sphere one pulse cuts, in cells of
  the rock's own field.

Each emitter has its own key in the player's `input_mapping`; lint and load
refuse a player ship with a mining section that has no entry or an empty one,
or two mining sections that share a button.
Hold that key and only that emitter opens its doors, then extends its tip.
Release it and the tip goes in before the doors shut. Only a
fully deployed emitter pulses, and each one pulses on its own clock. A pulse
needs a travel-locked asteroid of a kind that yields ore, within `range_m`, and a
straight line out of the face that meets it. A pulse that fails any check
changes nothing, is logged and plays `refusal_sound`. A pulse pays one ore per cell corner it empties,
once the rock is redrawn, so material already shot away pays nothing. The ore
leaves the rock as canisters, one at a time, when the space by the surface is
clear. The emitter costs no power and no ammunition.

The beam draws from the face to the hit only while the emitter is deployed and
its last pulse found the rock. Each passed pulse flares the beam and throws a
short spray of sparks off the hit. The glow and the sparks are art only: they
never change what a pulse cuts or pays.

The beam is measured from the `-Z` face of the section's `Cuboid` collider,
so an emitter must author one. Author a
[`StowDoors` and a `StowLift` track](#animation-tracks); progress 1 of each is
stowed. Lint rejects an emitter without a `Cuboid` collider, a stat that is not
finite and positive, or a missing track. A missing sound field fails the
parse. Offer no link point on the `-Z` face: that face is the emitter.

<!-- Grammar verified against crates/nova_ship/src/sections/mining_section.rs (config, validate, drive_mining_emitters), crates/nova_scenario/src/mining.rs (pulse_mining_beams, aim_beam, carve) and crates/nova_scenario/src/lint/ship.rs check_mining_config. Values from assets/base/sections/base.nova mining_beam_section. -->

## A section in a mod

The example mod (`assets/mods/example/example.nova`) overlays the base
`base/reinforced_hull_section` - same id, so it REPLACES the base part everywhere
(editor palette, ships) with more integrity and a renamed label:

```nova
section base/reinforced_hull_section {
  name = "Reinforced Hull Section (Example Mod)"
  description = "Base hull, up-armored by the example mod to show section overlay by id."
  integrity = 400
  density = 1
  collider = cuboid(1, 1, 1)
  link_points = all_six_faces()
  kind = hull()
}
```

Its presentation in `example.content.ron` comes with it, because a `.nova`
section with no presentation fails lint and load.

To build a section without writing `.nova`, open your mod in the **Sandbox** and
press **+** in the Assets tab and pick **Sections**. Start from a loaded prototype or a
plain hull: a new kind is code, so the bench copies one and edits it. The Viewport
shows the section alone, the Hierarchy lists its collider, mesh and sockets, and
the Inspector edits their fields. Click a socket and move or turn it with W and
E on a 5 m grid; **Add Socket** adds one and Del removes it. A section with no
sockets has none. On the Mesh row pick a file, or press **Import .glb** to copy a
model into the mod and write its `self://` ref. A missing or unreadable model, a
lint fault and a ship-part fault show in Problems, and an Error there stops Play,
Package and Save. The section is in the parts gallery's Mod category at once,
saved or not. A rename updates the ships that use it; a delete is refused while one does.

Reuse a base id to REBALANCE or re-skin that part; give a NEW id to ADD a part
alongside the base catalog. Either way, a ship references the section by id via
`section = <id>` in its `sections` list. To ship the section, package
the file as a mod - [Publish a mod](../publish-a-mod/) is the release flow.

Base ships a whole catalog of GENERIC prototypes - hull cells, drives, mounts,
bays - and every base hull is built out of them rather than out of parts cut for
one craft. A mod does not have to inline a big ship or
carry any mesh paths: build one as a compact list of
`(id, position, rotation, source: Prototype(id: "<base-part-id>"))` entries, and each
prototype resolves the base's meshes and sounds for you. A mod that brings
MODELLED craft brings their part prototypes with it, the way The Ledger does. Vary a ship by grade
with a per-spawn `integrity` [patch](../ships/) on the parts you want
weaker - a scavenger flies the same `base/pdc_kinetic_turret_section` at 60 mount
integrity - rather than re-authoring the parts. `SectionSource` is `Inline`
(the full config, for a one-off part) or `Prototype` (a catalog reference, the
compact reusable form). Every prototype id base ships - with its kind, so you
can tell structure from a gun - is tabled in the
[base content catalog](../base-content/).
