# Ship sections for mods

A section is a ship part that you can use many times. A `section` declaration in a `.nova` file contains its
gameplay values. A `SectionPresentation` with the same id in a RON content file contains its art and sounds.
Use a new id to add a part to the editor, or use a base id to replace that part everywhere. There are nine
kinds: `hull`, `thruster`, `controller`, `turret`, `torpedo`, `railgun`, `docking`, `cargo_intake` and
`mining`.

Start with the two sections in `assets/mods/example/example.nova` and their presentations in
`example.content.ron`. One replaces `base/reinforced_hull_section`, and one adds
`example/plated_hull_section`. [Base content](../base-content/#section-prototypes) lists the prototype ids
and the `dep://base/` assets that you can use. See [Mod files](../mod-files/) for the bundle structure and
[Publish a mod](../publish-a-mod/) for the release.

This page is the reference for all fields of a section. [Scenario files](../scenarios/#file-shape) explains the
`.nova` syntax. [RON spelling rules](../reference/#ron-spelling) explains the RON syntax of a presentation, such
as `Some(...)` and asset paths.

**Units.** Distances and speeds on this page are in meters and meters per second. For example,
`blast_radius_m = 300` is 300 m. The geometry of a section uses build cells, and one cell is 10 m wide. These
fields use build cells: `collider`, `link_points`, the `offset` of a turret joint, the `spawn_offset` and
`spawn_recess` of a torpedo bay, the `muzzle_offset` of a railgun, and the exhaust of a thruster. The
description of each field names its unit.

## The section declaration

A `.nova` file contains declarations. Each section is one `section` block with the common fields and one `kind`:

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

This is its presentation, in a RON content file that the bundle lists:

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

Fields of the `.nova` declaration:

| field | type | default | meaning |
|---|---|---|---|
| id | namespaced id | required | The id for `source = prototype(id = "<id>")`. A new id adds a part. An existing id replaces that part. Use your mod namespace for a new id. |
| `name` | string | required | The name in the editor and in the ship interface. |
| `description` | string | required | The description in the editor and in tooltips. |
| `integrity` | number | required | The HP of the section. The game shows it as **Integrity**. It must be finite and above 0. |
| `density` | number | required | The mass in tonnes for each cubic cell of the collider. The mass of the section is the volume of the collider times this value. With `1`, a cell of 1 x 1 x 1 has a mass of 1 t. The density and the mass must be finite and above 0. If not, lint and load report an error. |
| `collider` | collider | required | The shape for collisions and hits. |
| `link_points` | socket list or `all_six_faces()` | required | The sockets that connect this section to other sections. All sections of a ship must be connected through their sockets. |
| `strip_yield` | number | world default | The share of each recipe part that the player gets when they strip an undamaged section, before rounding. It must be in `(0, 1]`. |
| `strip_keep` | item id | none | A recipe part of which the player gets at least one, before damage and rounding. |
| `kind` | section kind | required | `hull()`, `thruster(..)`, `controller(..)`, `turret(..)`, `torpedo(..)`, `railgun(..)`, `docking(..)`, `cargo_intake(..)` or `mining(..)`. |

Fields of the RON `SectionPresentation`:

| field | type | default | meaning |
|---|---|---|---|
| `id` | string | required | The id of the `.nova` section that this presentation belongs to. |
| `destroy_sound` | `Option` asset ref | `None` | The sound when this section is destroyed. If you omit it, there is no sound. |
| `hide_in_editor` | bool | `false` | With `true`, the editor does not show this section in its parts list. Ships can still use it. |
| `damage_effects` | effect list | `([Cracks])` | The visual effects of damage. If you omit it, the surface of the section shows cracks. |
| `animations` | track list | `[]` | The moving parts of the section, such as the door of a torpedo bay or the lift of a turret. If you omit it, no parts move. |
| `kind` | presentation kind | required | The art for the kind of the section, such as `Hull((render_mesh: ..))`. It must be the same kind as in the `.nova` declaration. |

Forms of the collider:

```nova
collider = cuboid(1, 0.5, 1.5)
collider = sphere(0.5)
collider = capsule(radius = 0.4, length = 1)
collider = cylinder(radius = 0.5, height = 1)
```

`cuboid` contains the full size on each axis. Capsules and cylinders are parallel to the local Y axis. The mass
of the section is the volume of the collider times the `density`. A larger collider or a higher density makes a
heavier section. The render mesh has no effect on the mass.

A cuboid with whole numbers of at least 1 on each axis also sets the cells that the section uses. For example,
`cuboid(3, 3, 2)` uses 18 cells. The cladding and the clearance checks use all these cells. Put a socket at the
center of each cell on each face where other sections can connect. Two sections do not connect if only their
colliders touch. All other colliders use one cell.

Each size, radius, length and height of a collider must be finite and above 0.

### Build recipe

A `.nova` `recipe` with a `section` output sets the parts that a station needs to add or rebuild this section. If a
section has no recipe, a station cannot build it, and the player gets no parts from it. A destroyed section does
not drop a canister immediately. The game adds its parts to the next canisters that its ship drops.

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

Strip removes all sections of a docked wreck. The wreck is a derelict or a neutralized ship. Use Strip in the
Inventory tab. The game removes one section after the other, and removes the docked port last. The player gets
each part of the recipe in this quantity, rounded down:

- Normal parts: `count * strip_yield * health share`.
- The `strip_keep` part: `max(count * strip_yield, 1) * health share`.

An undamaged section always gives at least one `strip_keep` part. A damaged section can give no parts. Without
`strip_keep`, also an undamaged section can give no parts.

The Salvage Recovery research of the player returns a part of the loss from Strip. The game calculates it for each
item over the complete wreck. See [Research effects](../research/#effects). This research has no effect on
**Remove** and on destroyed sections. If a section gives no parts, **Remove** in the Hull tab shows no recipe.

Strip needs 1 s for each part of the recipe, and at least 3 s for each section. Each section fires `OnStripped`. See
[Hold events](../events/#hold-events). When the last port is removed, the wreck disappears.

A rebuild takes the parts from the cargo of the ship first and buys the missing parts from the station at the ask
price. The ship pays only for the parts that it buys. See [Rebuild](../stations/#rebuild). A new section uses the
same rules. See [Add](../stations/#add).

Lint reports an error for these recipes:

- It contains an unknown item or an item that is not in the category `Parts`. For example, `base/Steel` is a
  `Material`.
- It has a count of 0.
- Its section has a `strip_yield` outside `(0, 1]`.
- Its section has a `strip_keep` that is not a part of the recipe. Load also reports this error. A section without a
  recipe cannot have `strip_keep`.
- The parts from Strip are worth as much as the recipe or more. The game compares the bid price of the parts from
  Strip with the ask price of all recipe parts.

The player can use the recipe of a section if no research node unlocks it, or if the player has completed one of the
nodes that unlock it. The player cannot place a section without a recipe. A generated civilization can use a section
when its advancement is high enough for the first node that unlocks it. The position of the node in the research
tree sets this advancement.

Recipes of the base sections:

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

<a id="stats-that-content-lint-checks"></a>
### Values that lint checks

`content lint` checks all sections that your mod uses: the sections of the base game, of each mod that it depends on,
and of the mod itself. Lint reports an error in these cases:

- One of these values is not finite or not above 0: `integrity`, a collider size, the `magnitude` of a thruster, the
  `torque` of a controller, the `damage` of a turret, the `rpm` of a muzzle, the `blast_damage` or `rpm` of a torpedo
  bay, the `damage` of a railgun, or the aperture of a cargo intake.
- The `charge` of a railgun is negative or not finite.
- Two mods define the same section id, and neither mod depends on the other. To replace a section, your mod must
  depend on the mod that defines it.
- For advancement 0, there is no hull cube (one cell with a socket on each face), controller, thruster, cargo intake
  or docking port that a generated ship can use.
- A weapon or a thruster on the build grid does not fire straight out of one of its faces, or has a socket on this
  face.
- A cargo intake has a socket on its `-Z` face. This face is the door.

Generated ships do not use a section without link points or a section that does not fit on the build grid with one
part for each cell. Ships that you design can still use these sections. Generate in the editor does not use a part that breaks one
of the last two rules.

### `.nova` sections

The section list contains the declaration of the mod that loads last for each id. Declare sections only in `.nova`. The
game does not load a mod with a RON `Section`. To convert an old mod, run `content migrate --target <mod>` one time. See
[Migrate an old mod](../mod-files/#migrate-an-old-mod).

All arguments of `kind` are required, unless this list marks them as optional. Write each argument only once:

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

`arm_time`, `ignition_delay`, `charge` and `pulse_interval` are durations, such as `0.5s`. `magazine` is `unlimited`,
`limited(capacity = N, reload = none)` or `limited(capacity = N, reload = batch(delay = 3s, amount = N))`. The
lifetime of a projectile is `range_m` divided by its speed. The speed is `muzzle_speed_mps` for a turret,
`max_speed_mps` for a torpedo and `speed_mps` for a railgun.

The art and the sounds come from a RON `SectionPresentation` with the same id. It contains the meshes, sounds and
effects, `destroy_sound`, `damage_effects`, `animations`, and the joint `rig` of a turret. Its `kind` must be the same
as in `.nova`. A rig joint that turns has a pivot `role` and an `axis`. A muzzle joint has the `id` of the muzzle. Each
`.nova` `pivot` and `muzzle` needs exactly one rig joint with the same role or id, and each role and id in the rig needs
one `.nova` entry:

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

If several mods have a presentation for the same id, the game uses the presentation of the mod that depends on all the
others. All rules on this page apply to the section together with its presentation. `content lint` reports these errors,
and the game does not load the mod:

- `missing_section_presentation`: a `.nova` section has no presentation.
- `orphan_section_presentation`: no `.nova` section has the presentation's id.
- `duplicate_section_presentation`: one mod has two presentations for the same id.
- `foreign_section_presentation`: a mod has a presentation for an id in another namespace, and it does not depend on the
  mod that owns this namespace.
- `section_presentation_collision`: several mods have a presentation for this id, and none of them depends on all the
  others.
- The presentation has another kind than the section, or a rig role or muzzle id exists only in the rig or only in the
  `.nova` file.

Each `.nova` socket needs an `id` that is not empty, as in
`socket(id = "positive_z", pos = (0, 0, 0.5), normal = (0, 0, 1))`. If two sockets of a section have the same id, the
error is `duplicate_socket_id`. `all_six_faces()` makes six sockets with the names `positive_x` to `negative_z`.

A section must not have a socket on the face where it fires, opens or docks. If it does, the game does not load the mod,
and the error names the section. This face is `+Y` for a turret, `+Z` for a thruster, and `-Z` for a railgun, docking
port, cargo intake or mining beam. For these kinds, do not use `link_points = all_six_faces()`. List the sockets of the
other faces.

### Damage effects

`damage_effects` sets the visual effects when the section takes damage. It is a list in the presentation:

```ron
damage_effects: ([Cracks, Sparks, Plume]),
```

| effect | description |
|---|---|
| `Cracks` | The surface shows cracks where the section is damaged. The cracks glow when the damage is critical. A destroyed section is dark. |
| `Sparks` | The section makes sparks. More damage makes more sparks. |
| `Plume` | The exhaust becomes weaker and flickers. This works only for thrusters, because other sections have no exhaust. |

`Cracks` has eight steps. The first cracks appear when the section has lost about 7% of its HP. `Sparks` and `Plume`
start when the section has lost more than 35% of its HP.

<!-- Numbers verified against crates/nova_ship/src/sections/damage_cracks.rs (SECTION_CRACK_BUCKETS 8 :90, crack_bucket rounds to nearest :98-102). -->

If you omit the field, the section uses `([Cracks])`. Write `([])` for a section that shows no damage.

These effects change only the material or add particles. They do not change the shape of the section. The shape of a ship
changes only when a cladding plate is shot off or a section is destroyed. Weapons remove the cladding before they damage
the section below it. See [ships](../ships/).

The effect `Carve` no longer exists. A mod that uses it does not load.

You can combine the effects. They do not change the function of the section. For example, a damaged thruster keeps its
full thrust.

### Structural link points

Sections connect through their link points. The collider has no effect on this. Two link points connect when they are at the
same position and their normals point in opposite directions. The `id` of a link point must be unique in its section. Error
messages and the interface use it. The ids of two connected points can be different.

Use normals along an axis and positions at the center of a face, unless the part needs something else. Parts then connect
straight. If a normal is not parallel to an axis, the connected part is tilted by the same angle. The size of a part does
not matter. For example, a turret mount of 0.3 cells can connect to a hull face of 1.0 cell.

A cube of one cell normally has six link points, one at the center of each face. `link_points = all_six_faces()` creates
them. This example shows two of them:

```nova
link_points = [
  socket(id = "positive_x", pos = (0.5, 0, 0), normal = (1, 0, 0)),
  socket(id = "negative_x", pos = (-0.5, 0, 0), normal = (-1, 0, 0)),
  // Add positive_y, negative_y, positive_z, and negative_z as needed.
]
```

Rules for link points:

- Positions and normals are relative to the section.
- A normal must be finite and have a length of 1.
- A link point can connect to only one other link point.
- A link point on the outside of the ship can stay unused.
- The cladding covers faces with an unused socket, unless this space must stay free for an exit of a section.
- All sections of a ship must be connected through their link points.
- A section without `link_points` has no sockets and cannot connect, even if its collider touches another section.
- If you replace a section, the new declaration replaces all its values. Write the link points again.

If lint finds an error in the connections, the scenario does not start.

The editor also uses link points to place a part. It connects the socket nearest to the pointer with a socket of the new
part. A part without sockets can be in a ship design, but the player cannot place it. A part with one socket can connect
only in one direction. The player selects the socket of the new part and turns the part around the connection. The editor
does not place the part, and shows the reason, in these cases: the target socket is in use, two parts would use the same
socket, or the part overlaps a section that it does not connect to.

<a id="assets-and-visual-transforms"></a>
### Assets and mesh position

Asset fields use paths with a prefix:

- `self://models/my-part.glb#Scene0` is a file from your own bundle.
- `dep://base/gltf/hull-01.glb#Scene0` is a file from the base game.

A path without a prefix is not valid. Most fields for meshes, sounds and effects are optional. If you omit one, the game
uses the default look or plays no sound, as described below.

A sound field contains only the file. See [How sounds play](#how-sounds-play).

A presentation can move the render mesh of a section without a change to the collider. This works for all kinds except the
turret:

```ron
render_mesh_transform: Some((
    position: (0.0, 0.1, 0.0),
    rotation: (0.0, 0.0, 0.0, 1.0),
    scale: (0.5, 0.5, 0.5),
)),
```

You can omit each field. The default `position` is zero, the default `rotation` is no rotation, and the default `scale` is
the original size of the model. A turret has this transform on each joint.

`scale` changes only the visible model. The collider, the link points and the mass do not change. To change the real size of
the part, change the collider and the sockets too. To change the size of a complete turret, multiply the mesh scale and the
`offset` of each joint by the same factor.

### How sounds play

Sound fields and sound actions have no volume. These three things set the volume and the sound that the player hears:

- **Loudness.** The game measures each file when it loads and plays all files with the same loudness.
- **Category.** Each sound has a category, such as a weapon shot, a door, a thruster or an interface click. The category sets
  the volume, the range, how many of these sounds can play at the same time, and how often they can repeat. Each section field
  has a fixed category. The scenario action `PlaySound` sets it with `category`.
- **Track.** A sound in the world plays at the position of the section or body, also on your own ship. It becomes quieter with
  the distance from the player's ship, and the Effects slider sets its volume. Interface sounds have no position, and the
  Interface slider sets their volume. They are the lock, safety and alarm sounds of the controller, the menus, the HUD notices
  and the terminal. They are quieter than the sounds in the world.

<a id="animation-tracks"></a>
### Animations

`animations` in a presentation moves parts of the model. It is a list of tracks. Each track connects a game event, called a
cue, with one or more nodes of the model and describes their movement:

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

This is the animation of the base torpedo bay. The model `bay_tube.glb` has six door parts, `door_petal_0` to `door_petal_5`.
They turn by 105 degrees to open the door in 0.25 s and close it in 0.7 s.

Each track has a progress value from 0 to 1. At 0, the part is in its original position. At 1, the movement is complete. The
content sets which parts move and how. The game sets the progress from the cue.

- `cue` is the game event that moves this track: `MuzzleDoor`, `StowLift`, `StowDoors`, `Charge`, `DockTube` or `IntakeDoor`. See
  the table below. A mod cannot add a new cue. Several tracks can use the same cue. If the section does not use this cue, the
  progress stays at 0.
- `node_prefix` is the start of the names of the nodes that move. For example, `"door_petal_"` moves `door_petal_0` to
  `door_petal_5`. The game checks all nodes with a name in the section. This includes nodes in the `.glb` file and turret joints
  with a `name`.
- `motion` is the movement at full progress. It has one of three forms:
  - `RotateX(degrees: N)` turns each node around its own local X axis. In the model, put the origin of the part on the hinge and
    point X along the hinge. One track can then move several parts with different hinges.
  - `Translate(offset: (x, y, z))` moves each node by `offset`, relative to the rotation of the node. One track can also move
    several nodes. For example, the two lids of the PDC turret are mirrored in the model, so the same offset moves them toward
    each other.
  - `Fold(degrees: N, slat_width: W, slat_thickness: T)` folds a door with several slats to two sides. After the prefix, the name
    of each node must end in `l<index>` or `r<index>`. `l` folds to the +X side of the parent and `r` to the -X side. The index
    starts with 0 at the wall. Each slat turns by `degrees` around its local X axis, and the direction changes from one slat to the
    next. The slats also move along the X axis of the parent, so that their edges stay together. `slat_width` and
    `slat_thickness` are the size of one slat in cells. If the name of a node has another ending, the spawn fails.
- `open_seconds` is the time in seconds from progress 0 to 1.
- `close_seconds` is the time in seconds from progress 1 to 0. If one of these values is zero or less, the movement in this
  direction is immediate.

You decide what progress 1 means. For the torpedo bay, 1 is an open door, so the door opens in `open_seconds`. For the PDC turret,
1 is a stowed turret. It moves into the housing in 0.9 s (`open_seconds`) and out in 0.35 s (`close_seconds`).

The game uses the cues in this way:

| cue | when it moves | progress 1 |
|---|---|---|
| `MuzzleDoor` | While the player holds the trigger of a torpedo bay and the bay can fire. With weapons safety on or with an empty magazine, the door stays closed. After a launch, the door stays open until the torpedo has left the bay. | open |
| `StowLift` | When a turret or a mining emitter moves into or out of its housing. | inside the housing |
| `StowDoors` | When a turret or a mining emitter is stowed. The lids close after the turret or the tip is inside, and they open before it moves out. | closed |
| `Charge` | While a railgun charges, from the trigger to the shot. The game sets the progress directly from the charge time, so `open_seconds` and `close_seconds` have no effect. At the shot, the progress returns to 0. | fully charged, immediately before the shot |
| `DockTube` | When a docking port is connected. The tube moves out after the connection is complete, and moves back when the ship undocks. | the tube is fully out, 0.5 cells in front of the port |
| `IntakeDoor` | When a canister with an item that fits in the cargo is in range of the cargo intake, or when a canister waits for a jettison. The intake drops a canister only at progress 1. | the door is fully open |

A turret can move into its housing only if it has a `StowLift` track. It spawns stowed. It moves out when the ship turns its
weapons on, when the turret tracks a target, or when it has a point defense task. After four seconds without one of these, it
moves in again. A stowed turret cannot track or fire until it is fully out. A ship without a weapons safety always counts as
ready to fire, so its turrets move out at spawn. The editor preview always shows the turret in its open position.

Animations move only the model. The collider, the link points, the mass and the launch point of the section do not change. A
track that moves a turret joint is the exception. It also moves the muzzles on this joint. For this reason, a stowed turret
cannot track or fire.

<!-- Grammar verified against crates/nova_ship/src/sections/section_animation.rs (cues :35-49, motions :55-97, fields :105-118, prefix match :267, travel + snap :303-321) and crates/nova_ship/src/sections/turret_section/stow.rs (armed on StowLift :101, live turrets only :82-92, spawns stowed :104-105, deploy gate :72-74, demand and unmanaged fail-open :169-172, settle 4.0 s :21, sequencing :190-231) and crates/nova_ship/src/sections/torpedo_section/bay.rs (held trigger :551-568). Values from the bay and PDC rows of assets/base/sections/base.content.ron. -->

## Hull

A hull section is a structural part without a function of its own. `kind = hull()` has no arguments:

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

This is its presentation:

```ron
SectionPresentation((
    id: "base/reinforced_hull_section",
    kind: Hull((
        render_mesh: Some("dep://base/gltf/hull-01.glb#Scene0"),
    )),
)),
```

- `render_mesh` (optional) is the mesh of the hull. If you omit it, the game shows a cuboid of 1x1x1.
- `render_mesh_transform` (optional) sets the position, rotation and scale of the mesh. It does not change the collider.
- `destroy_sound` (optional) is the sound when this section is destroyed. All kinds of sections have this field. The base sound is
  `dep://base/sounds/explosion.wav`. If you omit it, there is no sound.
- You cannot set the sound of a hit. The game selects it from the damage type and from the target. All sections use the sound of a
  ship plate, and all asteroids use the sound of stone. A mod can replace the base sound file, but it cannot add a new category.

## Thruster

A thruster pushes the ship forward.

```nova
kind = thruster(magnitude = 1)
```

```ron
kind: Thruster((
    mesh: (render_mesh: Some("dep://base/gltf/shell_bell.glb#Scene0")),
    loop_sound: Some("dep://base/sounds/thruster_loop.wav"),
)),
```

- `magnitude` is the impulse at full throttle in each physics step. A larger value accelerates the ship faster. Compare it with the
  base sections when you balance your part.

These are the fields of the presentation:

- `mesh.render_mesh` (optional) is the mesh of the thruster. If you omit it, the game shows a default thruster.
- `mesh.render_mesh_transform` (optional) sets the position, rotation and scale of the mesh.
- `loop_sound` (optional) is the engine sound. The base sound is `dep://base/sounds/thruster_loop.wav`. Thrusters of one ship with
  the same sound play it only one time, from the thruster with the highest throttle. The volume follows this throttle. The sound
  plays only while the exhaust is visible. If you omit it, there is no sound.
- `exhaust` (optional) sets the position and the shape of the exhaust flame. With `None`, the game uses the standard cone. Write
  `Some((...))` for your own values.

`exhaust` fields:

| field | type | default | meaning |
|---|---|---|---|
| `offset` | 3-tuple | `(0.0, 0.0, 0.3)` | The start of the flame relative to the section. |
| `rotation` | 4-tuple | standard rear-facing rotation | The rotation of the flame. Without a rotation, the flame points along the local +Y axis. |
| `shape.geometry` | `Cone` or `Rect` | `Cone` | A round or a rectangular flame. |
| `shape.width`, `shape.height` | number | `0.8`, `0.8` | The full size of a rectangular nozzle. `Cone` ignores it. |
| `shape.exhaust_height`, `shape.exhaust_radius` | number | `0.1`, `0.4` | The length and the radius of the outer flame. |
| `shape.exhaust_max` | number | `1.0` | The maximum brightness of the outer flame. |
| `shape.exhaust_inner_height`, `shape.exhaust_inner_radius` | number | `0.05`, `0.1` | The length and the radius of the inner flame. |
| `shape.exhaust_inner_max` | number | `0.5` | The maximum brightness of the inner flame. |
| `shape.emissive_color`, `shape.emissive_inner_color` | linear color | cyan, blue | The colours of the outer and the inner flame. |

All sizes of the exhaust are in build cells of 10 m. Each field has a default, so you can set only the values that you want to
change. For a complete example with a rectangular nozzle, copy a thruster from `assets/base/sections/base.content.ron`.

## Controller

A controller is the flight computer that turns the ship. A ship needs a working controller to fly.

```nova
kind = controller(torque = 9760, steering_lag = 0.5s)
```

- `steering_lag` is a duration. It is the approximate time that the ship needs to follow a continuous steering input. With a larger
  value, the ship follows more slowly and starts to brake earlier. With a smaller value, it follows more exactly. The value must be
  finite and above 0. A very small value can make the ship unstable. The ship starts to turn immediately with each value. The maximum
  turn rate of the ship still limits large turns.
- `torque` sets how strongly the controller turns the ship. It uses an engine unit. The Basic Controller has `9760`, and the Armoured Controller has `11000`. The torque of
  all working controllers on a ship is added without a cap.
- `render_mesh` and `render_mesh_transform` (optional, in the presentation) set the mesh and its position, rotation and scale. If you
  omit the mesh, the game shows a default controller.

The sounds for lock, radar, safety and alarm and the value `warn_hull_fraction` are fields of the ship. See
[`ShipPresentation`](../ships/).

<a id="what-a-hull-does-with-the-torque"></a>
### How torque sets the turn rate

All controllers of a ship work together. The game calculates the maximum turn acceleration of the ship from their total torque:

<!-- Numbers verified against crates/nova_ship/src/physics/attitude.rs (envelope :75-90, arm in meters :75, structural_arm measured in world units :149, sustained rate :111, vector load :124-130), crates/nova_events/src/scale.rs (LOAD_LIMIT 8 * 9.81 :17), crates/nova_ship/src/sections/controller_section.rs (the one arm conversion, Meters::from_engine :490, linear torque sum :385-388, STACK_PRECISION_LIMIT 1.5 :259, stack_curve :267-269, smallest steering_lag :379-383) and crates/nova_authoring/src/base_content/sections/controller.rs (steering_lag 0.5, max_torque 9760.0). -->

```text
ceiling = min( sum(torque) / I , 78.48 / r )   rad/s2
```

- `I` is the largest moment of inertia of the ship. The physics engine calculates it from the colliders and densities of the working
  sections. `I` and `torque` use the same engine units.
- `r` is the distance in meters from the center of mass to the outer face of the farthest working section.
- `78.48` m/s2 is 8 G. This is the maximum load on the structure of a ship. It is the same for all ships and all mods.

`torque` is the only value for the turn rate that you set. It changes the turn rate only on large and heavy ships. The structural limit
`78.48 / r` already limits small ships, so more controllers do not make a small ship turn faster. A very large ship can be near both
limits. It can then become slower when it loses a controller. The size and shape also have an effect: a long ship turns slowly, and a
short ship turns fast. Use a larger `torque` only if a very large ship turns too slowly.

This has four effects:

- **A damaged ship can turn faster.** When a ship loses its outer sections, `r` is smaller and the limit is higher.
- **A fast turn uses the load limit.** The turn acceleration (`alpha * r`) and the turn speed (`omega^2 * r`) both cause a load. The
  game adds them as vectors, and the sum must stay below 8 G. For this reason, the maximum continuous turn speed is `sqrt(78.48 / r)`
  rad/s.
- **Controllers are important on very large ships.** If such a ship loses a controller, it can turn more slowly. On a small ship, this
  has no effect until the last controller is destroyed. Then the ship cannot turn.
- **More controllers make a turn more exact.** The ship starts to brake earlier and stops at the correct angle. The factor is 1.25 with
  two controllers, 1.375 with four and 1.45 with ten. It stays below 1.5. If the controllers are different, the ship uses the smallest
  `steering_lag`.

## Turret

A turret aims at a target, calculates the lead and fires bullets. The `.nova` declaration contains the gameplay values: the ammunition,
range, damage and magazine, the turn speed and angles of each `pivot`, and the fire rate of each `muzzle`.

The presentation contains the `rig`. The rig is a tree of joints. Each joint has an `offset` from its parent. It can also have these
fields:

- a `pivot` with an `axis`, around which the joint turns;
- a `render_mesh`;
- a `muzzle`, the point where the bullets start;
- `children`, the joints that are attached to it.

The base turret has the joints housing (fixed), stow lift (fixed, with a name), yaw, pitch, barrel (fixed) and muzzle. You can also
make a turret with two barrels or more hinges. Use `base/pdc_kinetic_turret_section` as an example. Its collider has a size of 0.5 cells
and one socket at the bottom, so it fits on each hull face. Its two animation tracks move the turret into the housing:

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

Fields of a rig joint, in the presentation (for `rig` and for each joint in `children`):

- `offset` is the position relative to the parent joint. For `rig`, it is relative to the origin of the section. If a joint turns, its
  `children` turn with it.
- `pivot` (optional), such as `Some((role: "yaw", axis: (0.0, 1.0, 0.0)))`, makes the joint turn around the local `axis`. Without it, the
  joint is fixed. The `.nova` `pivot` with the same `role` sets the turn speed and the angles. A muzzle points along its local `-Z` axis.
  The game uses all pivots above the muzzle to aim it.
- `render_mesh` (optional) is the mesh of this joint. If you omit it, the game shows a simple default shape.
- `render_mesh_transform` (optional) moves or scales the mesh of this joint. It does not change the hinge or the collider. It also scales
  the default shape of a joint without a mesh. This shape is one cell wide, so make it smaller for a small turret. The lift joint of the
  PDC turret uses this shape as the disc below the turret.
- `name` (optional) is the name of the joint. An [animation track](#animation-tracks) uses it to find the joint. For example, the
  `StowLift` track of the PDC turret moves the joint `stow_lift`. Omit it if no track moves the joint.
- `muzzle` (optional) makes the joint a point where bullets start: `Some((id: "main"))`. The id must be unique in the turret. Use `main`
  for one barrel, and `left` and `right` for two. You can also set `muzzle_effect` for the flash. The `.nova` `muzzle` with the same id
  sets the fire rate. A [patch](../objects/#the-sections-list) and the editor also use this id. If two muzzles have the same id, lint
  reports an error. A turret fires all its muzzles, and all muzzles draw from the same `magazine`. The total fire rate is the sum of the muzzles' `rpm` values.
- `children` (optional) is the list of joints that are attached to this joint.

Arguments of the `.nova` `pivot` and `muzzle`:

- `pivot(role, speed_deg_s, min_deg, max_deg)`: `role` is the name of the rig joint, and `speed_deg_s` is its turn speed in degrees per
  second. `min_deg` and `max_deg` (optional) limit the angle. Without a limit, the joint turns freely in this direction.
- `muzzle(id, rpm)`: `id` is the name of the muzzle in the rig, and `rpm` is its fire rate in rounds per minute.

Fields for the complete section (sounds and meshes in the presentation, the other fields in `.nova`):

- `fire_sound` (optional) is the sound of each shot. Use a `self://` file from your mod or the base sound
  `dep://base/sounds/turret_fire.wav`. If you omit it, there is no sound.
- `dry_fire_sound` (optional) is the sound when the player fires with an empty magazine. The base sound is
  `dep://base/sounds/dry_fire.wav`. If you omit it, there is no sound.
- `stow_open_sound` and `stow_close_sound` (optional) are the sounds when the lids of the turret open and close. The base sounds are
  `dep://base/sounds/pdc_stow_open.wav` and `pdc_stow_close.wav`. They play only on a turret with a `StowLift`
  [animation track](#animation-tracks). If you omit one of them, this movement has no sound.
- `muzzle_speed_mps` is the speed of the bullets in meters per second. All muzzles use the same speed.
- `range_m` is the range in meters. The base PDC turret has a range of 2 km. A bullet exists for `range_m / muzzle_speed_mps` seconds. An
  AI ship fires only within 90% of this range and keeps a distance of about 1 km in a fight. An AI ship with a much shorter range does not
  fire, so use such a turret only on a ship of the player.
- `damage` is the damage of one hit before the effect of speed. It is the same against all sections. The damage type does not change it.
- `damage_type` is `kinetic` or `pierce`. It sets how a round goes through a ship:
  - `kinetic`: a round continues only if it destroys its target. It then has less damage left, because the HP of the target are
    subtracted. If the target survives, the round stops. The speed between the round and the target multiplies the damage by 0.25 to 2.0.
  - `pierce`: a round deals its full `damage` to each section on its path, also behind other sections. It has a separate power value.
    Each section uses power equal to its `integrity`, also if the section is already damaged. The speed between the round and the target
    divides this cost by 0.5 to 3.0. The round stops when it has no power left. The number of sections has no limit. Lint reports an
    error for an `integrity` of zero or less.
  - Torpedoes deal explosive damage. See [Torpedo](#torpedo).

  Both speed factors are 1.0 at 1,000 m/s, which is the `muzzle_speed_mps` of the base PDC turret. Set `damage` for a fight in which both
  ships do not move. Rounds cannot go through a body without HP, such as an asteroid or a planet.
- `projectile_render_mesh` (optional) is the mesh of the bullet. If you omit it, the game uses a default mesh for the damage type, in the
  HUD colour of this type. Kinetic rounds are short, Pierce rounds are long and thin, and Explosive rounds are short and wide. If you set
  the field, all rounds use your mesh.
- `magazine` is `unlimited` or `limited(capacity = n, reload = ...)`. An `unlimited` magazine does not need a reload. A `limited` magazine
  contains `n` rounds.
- `ammo` is the id of the ammunition item. It is required for each turret, torpedo bay and railgun. The item must exist, also if the weapon
  does not reload.
- `reload` is `none` or `batch(delay = 3s, amount = n)`. With `none`, an empty magazine stays empty. With `batch`, the weapon reloads `amount`
  rounds when it has not fired for the time in `delay`. The rounds are `ammo` items from the [inventory](../objects/#inventory) of the ship.
  The weapon does not take more rounds than fit in the magazine or than the ship has. The reload repeats until the magazine is full or the
  weapon fires. A trigger pull with an empty magazine does not restart the delay. If the ship has no `ammo` items, the delay does not run and
  the magazine stays empty. Only a `limited` magazine can reload. The ship must have an inventory, or the reload stops the game with an error.

## Torpedo

A torpedo bay launches guided torpedoes. A torpedo damages all targets in the radius of its explosion. This is the base section
`base/torpedo_section`:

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

Fields of the presentation:

- `launch_sound` (optional) is the sound of a launch. The base sound is `dep://base/sounds/torpedo_launch.wav`. If you omit it, there is no
  sound.
- `ignition_sound` (optional) is the sound when the engine of the torpedo starts. The base sound is `dep://base/sounds/torpedo_ignite.wav`. If
  you omit it, there is no sound.
- `detonation_sound` (optional) is the sound of the explosion, at the position of the explosion. If you omit it, there is no sound.
- `dud_sound` (optional) is the sound when a torpedo hits a ship or an asteroid and breaks without an explosion. The base sound is
  `dep://base/sounds/torpedo_dud.wav`. If you omit it, there is no sound.
- `intercept_sound` (optional) is the sound when a round or an explosion destroys the torpedo before it explodes. The base sound is
  `dep://base/sounds/torpedo_intercept.wav`. If you omit it, there is no sound. In these two cases, `detonation_sound` does not play.
- `reload_sound` (optional) is the sound of each reload. The base sound is `dep://base/sounds/torpedo_rack.wav`. A bay without `reload` does not
  play it. If you omit it, there is no sound.
- `door_sound` (optional) is the sound when the door opens and when it closes. The base sound is `dep://base/sounds/bay_door.wav`. It plays only on a
  bay with a `MuzzleDoor` [animation track](#animation-tracks).
- `mesh.render_mesh` and `projectile_render_mesh` (optional) are the meshes of the bay and of the torpedo. If you omit
  `projectile_render_mesh`, the game shows a default torpedo. The base model has the nodes `door_petal_*`, which its `MuzzleDoor`
  [animation track](#animation-tracks) moves. If your model has no such nodes, the bay has no moving door.
- `mesh.render_mesh_transform` (optional) sets the position, rotation and scale of the bay mesh. It does not move the launch point.
- `spawn_offset` and `spawn_rotation` (a 4-tuple) set the muzzle point relative to the section. The torpedo leaves the bay at this point, and the
  launch flash and sound play there.
- `spawn_recess` (default `0.0`, in cells) sets how far behind the muzzle point the torpedo spawns. The base bay uses one cell, so the torpedo
  starts inside the tube and moves out. With `0.0`, it spawns at the muzzle point. Each depth is safe, because the torpedo has no colliders until its
  engine starts.
- `torpedo_name` is the name of the torpedo that the player sees, such as `"Lance"`, `"Serpent"` or `"Dart"`.
- `torpedo_tint` is the colour of the torpedo in flight: `Srgba((red: .., green: .., blue: .., alpha: 1.0))`. Use different colours for different
  types, so that the player can recognize them early.
- `blast_effect` and `launch_effect` (optional) are particle effects. If you omit them, the game uses the default effects.

Arguments in `.nova`:

- `rpm` is the number of launches per minute. It must be finite and above 0. If not, lint reports an error, and the bay cannot launch torpedoes.
- `launch_speed_mps` is the speed in meters per second at which the torpedo leaves the bay. After that, its engine starts and accelerates it.
- `range_m` is the range in meters. A torpedo exists for `range_m / max_speed_mps` seconds.
- `arm_time` and `arm_distance_m` set when the torpedo can explode: after this time (a duration) or at this distance in meters from the muzzle. The
  first of the two counts. There is also a second condition. The torpedo must be farther from its own ship than the size of the ship plus
  `blast_radius_m`. You cannot change this distance. It sets the minimum range of the bay. With a blast radius of 300 m, this is about 324 m for a
  small ship and 494 m for a ship with a length of 194 m. A smaller `arm_distance_m` does not reduce this range.
- `ignition_delay` is the time (a duration) before the engine of the torpedo starts. During this time, the torpedo has no thrust, no guidance and no
  colliders, and it cannot explode. It cannot be shot down and cannot hit its own ship. Choose the time so that the torpedo has left the ship when the
  engine starts. With `0s`, the engine starts immediately.
- `nav_constant` sets how strongly the torpedo turns toward the future position of a moving target. Typical values are 3 to 5.
- `linear_damping` is the drag on the torpedo. It limits the speed and helps the torpedo to follow its guidance.
- `blast_radius_m` and `blast_damage` are the radius of the explosion in meters and the damage at its center. The damage falls linearly to zero at the
  edge of the radius. The visible explosion has the same size. The game measures the distance to the center of each collider. A ship section protects
  the sections behind it. If it survives, the damage stops there. If it is destroyed, 65 percent of the damage continues. Existing holes do not stop
  the damage. You cannot change this rule. Sections can also protect cladding and decoration, but cladding and decoration do not protect other parts.
  Each collider takes its own damage, but one explosion makes only one crater in a body. For the point where the torpedo explodes, see
  [the fuze](#the-fuze-is-not-a-bay-field).
- `health` is the HP of each of the two colliders of the torpedo. If one of them has 0 HP, the torpedo is shot down and does not explode. The base value
  `10` is higher than the maximum damage of one PDC round (4.0 times 2.0), so point defense needs more than one hit. Use a much higher value for an
  armored torpedo.
- The type of the torpedo is a set of values. The base game has three types: the Lance flies straight, the Serpent flies in curves, and the Dart is a
  faster Lance. To make your own type, set `torpedo_name` and `torpedo_tint` in the presentation and these three arguments:
  - `max_speed_mps` is the maximum speed: `350` for the Lance, `320` for the Serpent and `450` for the Dart. The thrust gets weaker over the last
    **15 percent** of this speed. With the base `linear_damping`, the engine reaches about 365 m/s, so a value above 450 has almost no effect. Set a
    lower speed for a torpedo that flies in curves (see the note below).
  - `weave_angle_deg` is the angle between the flight direction and the direct path when the torpedo flies in curves near the target. The Serpent uses
    about 25 degrees. The angle gets smaller between a distance of 3 times `blast_radius_m` and 0.5 times `blast_radius_m`, so the torpedo still hits the
    target. With `0`, as for the Lance, the torpedo flies on the direct path.
  - `weave_rate_deg_s` is how fast the torpedo turns around the direct path. The Serpent uses about 80 deg/s, and the other two types use `0`. A higher
    rate makes the torpedo harder to hit, in proportion to `max_speed * sin(weave_angle) * weave_rate` (the rate in rad/s). It also makes the curve
    smaller: the radius is `max_speed * sin(weave_angle) / weave_rate`. Keep this radius below `blast_radius_m * 0.5`, or the torpedo can miss. The
    value has no effect if `weave_angle_deg` is `0`.

  The angle has the largest effect on point defense. In a test against one base PDC turret with a range of 1,500 m, the turret needed about 370 rounds for
  a Serpent and stopped it at about 400 m. For a Lance, it needed about 120 rounds and stopped it at about 1,150 m. The rate mainly changes the look. The
  width of the curve is 240 m at 40 deg/s and 60 m at 126 deg/s.

  The curves make the path only about 1.5% longer. The game limits the thrust by the speed along the nose of the torpedo, so a torpedo that flies in curves
  can become faster than one that flies straight. Set a lower `max_speed_mps` to balance this, as the Serpent does.
- `magazine` is the number of torpedoes in the bay: `unlimited` or `limited(capacity = n, reload = ...)`. The `reload` works as for a turret and uses
  `base/Torpedo` items from the inventory of the ship. The base bay contains six torpedoes and reloads one after ten seconds without a launch. Each launch
  starts this time again. If the ship has no torpedo items, the bay does not reload.

<a id="the-fuze-is-not-a-bay-field"></a>
### Where a torpedo explodes

You cannot set the distance at which a torpedo explodes. An armed torpedo with a locked target explodes 30 m from the nearest collider of the target. If the
torpedo flies more than 30 m in one frame, it explodes at that distance. There are two other cases:

- A torpedo can have a target position without a target object, for example after a scripted launch or when the target was destroyed. It then explodes at
  `blast_radius_m * 0.5` from this position.
- A torpedo without a lock does not explode. It flies for its `range_m`. If it hits something, it deals a small amount of damage and is removed. The bay still
  uses one torpedo. This happens when the player launches without a lock, or when the target of
  [`ForceTorpedoFire`](../actions/#forcetorpedofire) is destroyed before the launch.

## Railgun

A railgun is fixed in the ship and cannot turn. The player turns the ship to aim. One press of the trigger starts the shot, and the player cannot stop it. The base
game has `base/railgun_lance_section` and a heavy lance. This is the first one:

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

The mesh, `muzzle_offset` and the sounds are fields of the presentation. The other fields are `.nova` arguments.

- `mesh.render_mesh` and `mesh.render_mesh_transform` (optional) set the mesh and its position, rotation and scale. They do not change the collider or the direction of
  the shot. If you omit the mesh, the game shows a cuboid of one cell.
- `muzzle_offset` is the end of the barrel relative to the section. The slug, the flash and the shot sound start there. The recoil also acts at this point, so put
  it on the front face of the barrel.
- `charge` is a duration: the time from the trigger to the shot. The player cannot stop it. The game does not check the aim again, so the shot misses if the target
  has moved.
- `speed_mps` and `range_m` are the speed of the slug in meters per second and its range in meters. The base railgun fires at 15,000 m/s and has a range of 18 km, so
  the slug exists for 1.2 s.
- `damage` is the damage to each section on the path of the slug. The speed does not change it, and it is the same for the first and the last section.
- `power` sets how many sections the slug can go through. Each section uses power equal to its maximum HP divided by the speed factor. This factor is 3.0 at 15,000
  m/s. With the base value 1800, the slug can go through 27 reinforced hull sections with 200 HP. The number of sections has no other limit.
- `rake_radius_m` (optional) is the radius of the path that the shot cuts, in meters. If you omit it, the slug damages only the sections that it hits directly. If you set
  it, the shot also damages the sections within this radius around its path. These rules apply:
  - **The slug must hit a body directly.** If the slug misses a body, the body takes no damage, even if it is inside the radius.
  - **The damage follows the slug.** Sections in front of the slug take no damage before the slug reaches them. The damage continues behind the slug until it has left the
    body on the other side.
  - **All sections use the same power.** Each section in the radius takes the full `damage` one time and uses `power`. The damage does not get smaller with the distance from
    the center.

  A larger radius does not remove more material if the power is the limit. For example, the base railgun with 10 m cuts a path of three cells through a wall of four layers.
  With 40 m and the same power, it removes the front layer and stops after one cell. Choose the radius for the shape of the hole, and increase `power` if the shot must go deeper.
- `recoil` is the impulse that pushes the ship backward when the slug leaves the barrel. It uses the same unit as the `magnitude` of a thruster. It acts at the muzzle, so a
  railgun that is not on the center line of the ship also turns the ship.
- `fire_sound` (optional) is the sound of the shot at the muzzle.
- `charge_sound` (optional) is the sound while the railgun charges. The game repeats it until the shot and plays it faster toward the end. This works for each `charge` time.
- `reload_sound` (optional) is the sound of each reload.
- `impact_sound` (optional) is the sound at the first body that the slug hits. It replaces the standard Pierce sound. If you omit it, the standard sound plays. An empty path is a
  lint error.
- `magazine` is `limited(capacity = n, reload = ...)` or `unlimited`. The `reload` works as for a turret and a torpedo bay and uses the `ammo` item from the inventory of the ship. The
  base railgun contains one shot and reloads after twelve seconds. The ammunition display of the section shows this time. If the ship has no `ammo` items, the railgun does not
  reload.

The widget below uses the calculation of the game. Move `rake_radius_m` to see which cells a shot destroys, how much power it uses and where it stops. You can also change the
power of the slug and the HP of the cells. For example, light plating has 60 HP and a vector thruster has 480 HP.

<div class="widget" data-widget="lance-corridor">
<p>This example uses a wall of cells with 200 HP each. The wall is five cells wide, five cells high and four cells deep, and a cell is 10 m wide. With the base radius of 10 m, the shot destroys nine cells in each layer, goes through all four layers and leaves the wall. It uses 1867 power, although the slug has only 1800, because the slug can always finish the last cell. With a radius of 40 m, the shot destroys all cells of the first layer and three cells of the second layer, and stops there. With a radius of 0, the shot destroys four cells in one line.</p>
</div>

A scenario fires a railgun with [`ForceRailgunFire`](../actions/#forcerailgunfire) and the id of the section. This action does not turn the ship. Use
[`ForceAlign`](../actions/#forcealign) to point the ship at the target while the railgun charges.

Use a [`Charge` animation track](#animation-tracks) to show the charge on the model. The base railgun moves the node `charge_bolt` along the barrel. The player and the enemy can see how
much charge time is left. Without this track, the railgun still charges, but the model does not show it.

<!-- Grammar verified against crates/nova_ship/src/sections/railgun_section/mod.rs (config :61-147 including rake_radius, commit :179-185, charge state :187-193) and firing.rs (Pierce :207, authored-or-narrow rake :215). Rake rules: crates/nova_gameplay/src/rounds.rs sweep_raking. Values from the railgun sections of assets/base/sections/base.nova. Radius comparison measured in examples/systems/system_railgun_lance.rs's stand bank. -->

## Docking

A docking port connects a ship to another ship or to a station. The base game has `base/docking_port_section` and a wide-gate docking port. All base ships with a crew have the first one on
the port side, and the line warship has one on each side. You can add a docking port to a ship in the editor, or define your own.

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

- `mesh.render_mesh` and `mesh.render_mesh_transform` (optional, in the presentation) set the mesh and its position, rotation and scale. If you omit the mesh, the port is a cuboid of one
  cell and still works.
- `clamp_sound` (optional) is the sound when two ships dock. The base sound is `dep://base/sounds/dock_clamp.wav`. It plays one time, at the port of the ship that used `DOCK`. It does not play
  when a dock is restored after a Load or when a sector loads. If you omit it, there is no sound.
- `release_sound` (optional) is the sound when a ship undocks. The base sound is `dep://base/sounds/dock_release.wav`. It plays one time, at the port of the ship that undocks. It does not play when
  a destroyed port or a destroyed ship ends the dock. If you omit it, there is no sound. For both sounds, an empty path is a lint error.
- `capture_radius_m` (meters) is the maximum distance between the outer faces of the two ports for docking. The base value 10.0 is one build cell.
- `capture_angle_deg` (degrees) is the maximum angle between the two ports. At 0 degrees, they point directly at each other. The rotation around the docking axis does not matter, and the ships
  keep this rotation while they are docked.
- `max_speed_mps` (meters per second) is the maximum speed between the two ships for docking. Two ships that fly side by side at the same speed can dock.
- `max_angular_speed_deg_s` (degrees per second) is the maximum difference between the turn speeds of the two ships.

If the two ports have different values, the game uses the stricter value. Use a [`DockTube` animation track](#animation-tracks) to show a tube between the ports. The tube of the base port moves out
by 0.5 cells along the local `-Z` axis, so two ports can close a gap of one cell. If the gap is smaller, the two tubes overlap. The tube has no collider and cannot touch the other ship.

A port can have only one connection at a time. It must not have a link point on its outer face, because this face is the door. The ship also needs the `dock` capability. See
[capabilities](../objects/#capabilities).

Two docked ships move as one body, and one of them has the helm. The other ship has no thrust and no RCS and cannot turn. These rules set who has the helm:

- **An active ship:** the other ship keeps the helm, and its autopilot flies both ships. The player can use `HELM` to take the helm. The orders of the other ship then pause until the player gives the
  helm back.
- **A derelict or a neutralized ship:** the player has the helm immediately.
- **An active [station](../stations/#docking-at-a-station):** the station has the helm, and the player cannot use `HELM`. A station on the Enemy side, or a station that is hostile to the ship, refuses docking and
  shows a message in the HUD, unless the player owns it.
- **A derelict or neutralized station:** the docked player has the helm.

The maneuvers ORBIT, GOTO and STOP move both ships and do not end the dock. Each of the two ships can use `DOCK` again to undock. This also works if a scenario has disabled the capability in the meantime.

<!-- Grammar verified against crates/nova_ship/src/sections/docking_section/mod.rs (config and defaults) and port.rs (the envelope and its strictest-of-two grading). Values from assets/base/sections/base.nova docking_port_section. -->

## Cargo intake

A cargo intake collects canisters through a door on its local `-Z` face and puts their items in the [inventory](../objects/#inventory) of the ship. The door opens when a canister with an item that fits in the
cargo is near. Jettison in the Inventory tab drops canisters through the same door. The base game has two cargo intakes:

- `base/cargo_intake_section` has a size of 3x2x1 cells. It pulls canisters from 120 m at 8 m/s. The mining tug, the salvage hauler and the line warship have it on the top deck.
- `base/wide_intake_section` has the same size. It pulls canisters from 160 m at 10 m/s, and its opening is 28 x 18 m.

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

The meshes and sounds are fields of the presentation. The other fields are `.nova` arguments.

- `render_mesh` is the model of the cargo intake with its frame and the slats of its door. `render_mesh_transform` (optional) moves only the model.
- `canister_mesh` is the model of the canisters that this intake drops.
- `door_sound` (required) is the sound of the door. It plays when the door starts to open (quieter) and when it starts to close.
- `eject_sound` (required) is the sound when a canister leaves the door.
- `take_sound` (required) is the sound when the intake collects a canister.
- `capture_gap_m` (meters) is the depth of the trigger area in front of the door. The intake collects a canister when its collider touches this area. The value must be less than `reach_m`.
- `aperture_width_m` and `aperture_height_m` (meters) are the width and the height of the trigger area, along the local X and Y axes. They must not be larger than the face of the collider.
- `eject_speed_mps` (meters per second) is the speed of a dropped canister relative to the intake.
- `reach_m` (meters, required) is the distance at which the intake starts to pull a canister. The canister must be in front of the door, and an item in it must fit in the cargo. The door opens at the same time. The
  HUD marks each canister in range and shows a line to it. The value must be more than `capture_gap_m`.
- `pull_speed_mps` (meters per second, required) is the maximum speed at which the intake pulls a canister, relative to the intake. The pull changes the speed of the canister by at most 4 m/s in each second. This is the
  same for all intakes. The canister slows down near the door. If the ship flies away too fast, the canister stays behind. A canister that is pulled moves through ships and keeps its rotation.

These rules apply to a cargo intake:

- **Trigger area:** it starts at the `-Z` face of the collider, so the section must have a `Cuboid` collider. Weapons and lines of sight go through it.
- **Collect a canister:** the intake takes all complete items that fit in the free cargo, in the order of the item ids. The other items stay in the same canister. If no item fits, the intake does not pull the canister
  and its door stays closed. If a canister touches two intakes, the first intake takes its items first. If two intakes can pull a canister, the intake with the nearer door pulls it.
- **Canisters:** a canister can contain several kinds of items, up to 1,000 kg. Lint reports an error for an item that is heavier than this. A canister has 20 HP. If it is destroyed, its items are lost.
- **Canisters from a wreck:** a ship drops at most three canisters when it is neutralized and destroyed, and at least one for each of the two drops. If the items are too heavy for these canisters, the game divides them, and
  each canister can have more than 1,000 kg.
- **Jettison:** the game puts complete items into canisters, and the canisters wait in the intake. The intake drops the next canister when its door is fully open and no other canister is within 12.5 m of the drop position.
  If the intake is destroyed, the waiting canisters are lost.
- **Dropped canisters:** a dropped canister starts 1.5 m in front of the door and moves away. Intakes do not pull it and do not open for it until it has been outside the `reach_m` of all intakes. The save also stores this. An
  intake can still collect the canister if the ship turns and touches it with the trigger area.
- **Door:** use an [`IntakeDoor` track](#animation-tracks) with a `Fold` motion.
- **Link points:** do not put a link point on the `-Z` face, because this face is the door.

Lint reports an error if the intake has no `Cuboid` collider or no `IntakeDoor` track, if `reach_m`, the gap, the aperture or a speed is not finite and above 0, if `capture_gap_m` is not less than `reach_m`, or if the aperture
is wider than the face of the collider. A missing sound, `reach_m` or `pull_speed_mps` and an unknown field are load errors.

<!-- Grammar verified against crates/nova_ship/src/sections/cargo_intake_section.rs (config, trigger, run_cargo_intakes, in_pull_reach, pull_canisters_to_intakes) and crates/nova_scenario/src/lint/ship.rs check_cargo_intake_config. Values from assets/base/sections/base.nova cargo_intake_section. -->

## Mining

A mining emitter makes a mining beam from its local `-Z` face. The beam cuts ore from the nearest asteroid that it hits in its range. The base game has two:

- `base/mining_beam_section` has a size of 1x1x1 cells. It is at the front of the mining tug.
- `base/long_mining_beam_section` has the same size, a range of 160 m and a pulse every 0.8 s.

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

The mesh and the sounds are fields of the presentation. The other fields are `.nova` arguments.

- `render_mesh` is the model of the emitter with its housing, the doors for the `StowDoors` track and the tip for the `StowLift` track. `render_mesh_transform` (optional) moves only the model.
- `pulse_sound` is the sound at the hit point of each successful pulse. The base sound is `mining_pulse.wav`.
- `refusal_sound` is the sound at the emitter when a pulse has no effect. It plays for each such pulse while the player holds the key. The base sound is `radar_deny.wav`.
- `door_open_sound` and `door_close_sound` are the sounds when the doors start to open and start to close. The base sounds are `mining_door_open.wav` and `mining_door_close.wav`.
- `range_m` (meters) is the maximum distance between the emitter and the point where the beam hits the asteroid.
- `pulse_interval` is a duration: the time between two pulses. The first pulse starts immediately when the emitter is ready.
- `carve_radius_cells` is the radius of the material that one pulse removes. It uses the cells of the asteroid.

In the `input_mapping` of a player ship, each emitter needs its own key. If an emitter has no key, or if two emitters use the same key, lint reports an error and the ship does not load.

While the player holds the key, the emitter opens its doors and moves its tip out. It then sends pulses. When the player releases the key, the tip moves in and the doors close. Each emitter has its own pulse
timer.

A pulse checks for an asteroid along its firing line within `range_m` and does not need a travel lock. If no asteroid is in range, the pulse has no effect, the game writes a line to the log, and `refusal_sound` plays. A cut removes geometry even when the asteroid has no ore reward rule. When a reward rule matches, each removed cell corner rolls for ore (material removed earlier gives no ore). Whole items move into the mining ship's cargo up to its available capacity, and excess ore leaves the asteroid in canisters, each at the nearest free place back along the beam. The emitter needs no energy and no ammunition.

The beam is visible only while the emitter is out and its last pulse hit an asteroid. Each successful pulse makes the beam brighter and shows sparks at the hit point. These effects do not change the quantity of ore.

The beam starts at the `-Z` face of the collider, so the section must have a `Cuboid` collider. It also needs a [`StowDoors` track and a `StowLift` track](#animation-tracks). For both tracks, progress 1 is the closed position.
Lint reports an error for a missing collider or track and for a value that is not finite and above 0. A missing sound is a load error. Do not put a link point on the `-Z` face, because the beam starts there.

<!-- Grammar verified against crates/nova_ship/src/sections/mining_section.rs (config, validate, drive_mining_emitters), crates/nova_scenario/src/mining.rs (pulse_mining_beams, aim_beam, carve) and crates/nova_scenario/src/lint/ship.rs check_mining_config. Values from assets/base/sections/base.nova mining_beam_section. -->

<a id="a-section-in-a-mod"></a>
## Replace or add a section in a mod

The example mod (`assets/mods/example/example.nova`) replaces the base section `base/reinforced_hull_section`. It uses the same id, so the new section replaces the base section in the editor and on all ships. The new section has a
higher integrity and another name:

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

Its presentation is in `example.content.ron`. A `.nova` section without a presentation is an error at lint and at load.

You can also make a section in the Mod Editor. Open your mod in the **Sandbox**, press **+** in the Assets tab and select **Sections**. Start from a loaded section or from a simple hull. You cannot create a new kind of section.

- The Viewport shows the section. The Hierarchy lists its collider, mesh and sockets. The Inspector changes their fields.
- Select a socket to move it with W or turn it with E. It moves on a grid of 5 m. **Add Socket** adds a socket, and Del removes it.
- In the Mesh row, select a file, or press **Import .glb** to copy a model into the mod. The editor writes the `self://` path.
- Problems lists missing models and lint errors. You cannot use Play, Package or Save until you fix all errors.
- The new section is immediately in the category Mod of the parts gallery, also before you save. If you rename it, the editor updates the ships that use it. You cannot delete a section that a ship uses.

Use a base id to change a base part, or use a new id to add a part. A ship uses the section by its id, with `section = <id>` in its `sections` list. To release the section, see [Publish a mod](../publish-a-mod/).

The base game has many general sections, such as hulls, thrusters, turrets and torpedo bays. All base ships use them. In your mod, build a ship as a list of these sections by id. You then do not need your own meshes and sounds. If your
mod has ships with their own models, it also needs its own sections.

To make a weaker or stronger version of a ship, use a [patch](../ships/) for the `integrity` of its sections in the spawn. For example, the scavenger uses `base/pdc_kinetic_turret_section` with an integrity of 60. The `source` of a section in a
ship is `prototype(..)`, which uses a catalog section by id, or `inline(..)`, which contains all values of a section. [Base content](../base-content/) lists all prototype ids with their kind.
