# Base content catalog

Every id and asset the base game ships, so your mod can reference them
instead of guessing. Six registries matter to a mod author: **section
prototype ids** (what `source = prototype(id = "<id>")` can name), **ship ids**
(what `design = prototype(id = "<id>")` can name - tabled in
[Ships](../ships/#base-ships)), **style ids** (what a spawn's `style` can
name), **scenario ids** (what `NextScenario` and campaigns can target), **UI
theme ids** (what a theme's `inherit:` can name), and
**base asset paths** (what `dep://base/<path>` can reach). All of it is generated from the Rust builders
by `cargo run content gen` into `assets/base/**/*.nova` (items, sections,
recipes, research, repairs, ships, stations, faction palettes, jobs, start
roles, encounters, ship and station cargo, and global handlers) and
`assets/base/**/*.content.ron` (presentations and the rest). The generated
files are the shipped truth, and `content -- lint` checks your references
against them.

`base` is the IMPLICIT universal dependency: every mod may reference base
content and `dep://base/` assets without listing `base` in
`meta.dependencies`. Declaring it explicitly is allowed and also resolves -
the shipped portal mods do - but it is never required.

## Section prototypes

Lengths are in METERS and speeds in meters per second: the number in the file is
the number in the world, and there is nothing to convert. World units survive
in one place a creator ever touches - the BUILD GRID a ship is assembled on,
whose cell is 10 m on a side. A section's `collider`, its `link_points` and its
`position` in a ship's `sections` list are counted in cells, and so is a
thruster's exhaust cone; everything else on this page is metric.

A prototype id is used three ways: a `ship` or `station` blueprint places it
(`{ id = "plate_0", section = base/light_hull_section, pos = (0, 0, -5) }`), a
scenario's inline hull names it (`source = prototype(id = "<id>")`, with an
optional `patch` over it), and a mod `section` declaration that reuses the id
REPLACES that part everywhere. See [Ship sections for mods](../sections/) for
the `section` grammar and the overlay flow.

Ids are lowercase snake_case, in the `<variant>_<kind>_section` form. Every
base prototype is GENERIC - a hull cell, a drive, a mount, a bay - so the same
part serves every hull. Section kinds are `hull`, `thruster`, `controller`,
`turret`, `torpedo`, `railgun`, `docking`, `cargo_intake` and `mining`.

### Core sections (the editor palette)

| id | kind | display name | `integrity` | notes |
|---|---|---|---|---|
| `base/reinforced_hull_section` | Hull | Reinforced Hull Section | 200 | the structural workhorse |
| `base/basic_thruster_section` | Thruster | Basic Thruster Section | 70 | magnitude 1.0; authored 1x1 shell bell; one socket on the `-Z` mounting face; cone plume starts at `Z = 0.51` with radius 0.24 and exits `+Z` |
| `base/vector_thruster_section` | Thruster | Vector Thruster Section | 480 | 3x3x2 collider and footprint; magnitude 9; nine `-Z` mounting sockets; one vectoring bell and plume |
| `base/capital_thruster_section` | Thruster | Capital Thruster Section | 1250 | 5x5x3 collider and footprint; magnitude 75; 25 `-Z` mounting sockets; one capital bell and plume |
| `base/basic_controller_section` | Controller | Basic Controller Section | 100 | steering lag 0.5 s, max torque 9760.0; the hull derives its own turn ceiling from that torque, its inertia and its length |
| `base/armoured_controller_section` | Controller | Armoured Controller Section | 160 | the same core in an armoured cell: steering lag 0.7 s, max torque 11000.0; one ArmorPlate on the recipe |
| `base/light_hull_section` | Hull | Light Hull Section | 60 | scavenger-grade hull |
| `base/cargo_hull_section` | Hull | Cargo Hull Section | 200 | the reinforced cell's stats under caged freight; a visual choice until real hull types arrive |
| `base/tank_hull_section` | Hull | Tank Hull Section | 200 | the reinforced cell's stats around a pressure vessel in open frame rails |
| `base/truss_hull_section` | Hull | Truss Section | 120 | an open girder cell for station spokes and rings; it mates only at its two Z ends |
| `base/capital_bulkhead_section` | Hull | Capital Bulkhead | 300 | the reinforced art at `density` 1.5, so 1.5 t; every other base section has `density` 1.0 |
| `base/solar_panel_section` | Hull | Solar Panel Section | 40 | a 1 x 0.1 x 1 panel that mates only side to side along X, so panels chain into a wing |
| `base/pdc_kinetic_turret_section` | Turret | PDC Turret (Kinetic) | 130 | the gatling every craft mounts, on a 0.5 mount box; fits any hull face. Kinetic 4.0/hit at 100 rps, ammo 500, +200 after 3 s idle |
| `base/pdc_pierce_turret_section` | Turret | PDC Turret (Pierce) | 130 | the same 500-round, +200 after 3 s idle gatling loading penetrators: Pierce 2.0/hit, dealt to every section it rakes through |
| `base/pdc_twin_kinetic_turret_section` | Turret | Twin PDC Turret (Kinetic) | 130 | the same slugs from the two-barrel mount: each tube at half the gatling's cadence, so two offset streams at the same total rate and magazine drain |
| `base/pdc_twin_pierce_turret_section` | Turret | Twin PDC Turret (Pierce) | 130 | penetrators from the two-barrel mount - half per-hit damage through every layer, split across two offset streams |
| `base/torpedo_section` | Torpedo | Torpedo Bay (Serpent) | 100 | blast 750 dmg over a radius of 300 m, ordnance 10 hp, ammo 6 restoring +1 after 10 s idle; loads the WEAVING Serpent - cruise 320 m/s, ~390 PDC rounds an intercept, killed ~400 m out |
| `base/lance_torpedo_section` | Torpedo | Torpedo Bay (Lance) | 100 | the same six-round, +1 after 10 s idle bay and warhead loading the straight-running Lance: no weave, cruise 350 m/s, ~116 PDC rounds an intercept, killed ~1.14 km out |
| `base/dart_torpedo_section` | Torpedo | Torpedo Bay (Dart) | 100 | the same bay and warhead loading the straight-running Dart: no weave, cruise 450 m/s, ~110 PDC rounds an intercept, killed ~1.08 km out; one ArmorPlate on the recipe |
| `base/railgun_lance_section` | Railgun | Railgun Lance | 180 | the spinal lance: no traverse, so the HULL aims it. A 1.5 s charge you can see walk the bore, then Pierce 300 to every layer it rakes until 1800 slug power runs out; a slug at 15,000 m/s for 1.2 s, rake radius 10 m, recoil 45 at the muzzle, one round reloading over 12 s |
| `base/heavy_railgun_section` | Railgun | Heavy Lance | 180 | the same lance with a 2 s charge: Pierce 450 to every layer until 2700 slug power runs out; same slug, rake, recoil and one-round 12 s reload |
| `base/docking_port_section` | Docking | Docking Port Section | 90 | the sealed-hatch port: DOCK holds the hull to the ship it has locked, port face to port face, within 10 m of gap, 15 deg of opposed and 5 m/s of closing speed. Its sleeve reaches 5 m out once the dock holds and is art alone. Every crewed base hull carries one on the port flank, and the line warship a second on the starboard flank |
| `base/wide_docking_port_section` | Docking | Wide-Gate Docking Port Section | 110 | the same hatch with a wider gate: 15 m of gap, 25 deg of opposed, 8 m/s of closing speed and 8 deg/s of spin |
| `base/cargo_intake_section` | Cargo intake | Cargo Intake Section | 90 | a 3x2x1 cargo mouth behind an accordion door on its -Z face: the intake pulls a canister within 120 m in front of it with at least one item that fits the cargo in at 8 m/s and opens the door for it, and takes every whole item that fits, at any speed, once the canister touches the 1 m deep trigger in front of the 22.2 x 15.3 m opening; the rest stays in the canister. One jettison may queue several canisters; each drops out at 3 m/s. The mining tug, the salvage hauler and the line warship carry one on the top deck |
| `base/wide_intake_section` | Cargo intake | Wide Intake Section | 120 | the same 3x2x1 box and door with a wider trigger: the door opens for a canister within 60 m, and the take reaches 1.5 m out over a 28 x 18 m opening |
| `base/mining_beam_section` | Mining | Mining Beam Section | 90 | a 1x1x1 emitter behind sliding doors on its -Z face: while its own `input_mapping` key is held the doors part, the tip runs out, and once a second the beam cuts a 1.5-cell sphere from the nearest asteroid in its path within 100 m, without a travel lock. The mining tug carries one at the tip of its bow boom |
| `base/long_mining_beam_section` | Mining | Long Mining Beam Section | 110 | the same 1x1x1 emitter with a longer, faster beam: it cuts the same 1.5-cell sphere within 160 m, every 0.8 s |

Every shipped prototype authors its [damage
effects](../sections/#damage-effects) by kind, and the whole catalog follows one
rule: Hull wears `([Cracks])` (the default, so it is omitted), Controller,
Turret, Torpedo, Railgun, Docking, Cargo intake and Mining wear `([Cracks, Sparks])`, and Thruster wears
`([Cracks, Sparks, Plume])`.
No shipped mod authors the field at all, so base is the worked example.

### Cladding (not a prototype)

A ship's outer SKIN is DERIVED from the structure it wraps, as a pure function
of it: nothing places a plate, no id names one, and none is saved. Build the
structure and the skin follows. There is nothing here for a mod to reference.

Ships and stations derive cladding at spawn.
carries its own health and mass, comes off when it is shot out, and leaves the
hull behind it bare. Build the hull out of the unit-cell sections above;
modelled parts a mod brings are shapes of their own sizes and are not on the
lattice the derivation reads.

What the cladding LOOKS like is a [style](../styles/), which IS content and does
have an id.

### Skin styles

| id | what it is |
|---|---|
| `base/industrial` | a working hull: exposed services, corrugation, radiators, safety-yellow paint on its edges |
| `base/armoured` | flat plate, a belt down every straight edge, sensor blisters |
| `base/civilian` | a private yacht's: pale satin paint, a cobalt livery rail, lit cabin windows |
| `base/salvage` | rusted plate, mismatched patches, weld beads, a lashed drum, a whip antenna |
| `base/scrap` | dark red-brown plate, steel patches, chains, armour tiles and tally marks, built from `base/salvage` and `base/armoured` pieces. The Raider wears it |
| `base/patrol` | slate plate, a cobalt stripe, a belt, a sensor blister and red beacons, built from `base/armoured`, `base/civilian` and `base/station` pieces. The Patrol Picket wears it |
| `base/station` | a pale enamelled habitat with navigation red: antennas, lit windows, radiators, beacons by the guns and collars, hatches and approach chevrons. The ring station wears it |

A ship or station blueprint names no style. A spawn can set
`look = { style = "base/industrial" }`. A start role or faction profile role
names a style with `style = <id>`. A mod declaring a `Style` with the same id
replaces that look everywhere; a new id is a new look. See
[Ship skin styles](../styles/).

Open-world ships wear the style their faction profile names for their role,
intact or wrecked. Every base profile names civilian `base/civilian`,
industrial `base/industrial`, scavenger `base/salvage`, armored
`base/armoured` and station `base/station`. Overlay the id to restyle them.
The open world does not start if a profile names a style that no content
declares.

### Modelled ship parts (not base content)

Base ships NO parts cut for one craft. Every base hull is built out of the
generic prototypes above, on the build grid, and clad by the derived skin.

A mod that brings modelled craft brings their part prototypes and their meshes
with it. [The Ledger](../publish-a-mod/) is the worked example: its `racer`,
`cargoa`, `cargoa_raider`, `cargob` and `cargob_lance` are assembled from
`racer_*`, `cargoa_*` and `cargob_*` prototypes it declares itself, over GLBs it
carries under its own `gltf/parts/`. Those ids resolve only where The Ledger is
installed; nothing in base references them.

Turret MOUNTS are not prototypes either, in base or in a mod. A hull names where
a gun goes; the gun is `base/pdc_kinetic_turret_section`, seated on the face it stands
on, and a scavenger-grade craft flies the SAME gun with a
`patch = { integrity = 60 }` on the mount.

## Scenario ids

What `next_scenario(scenario_id = ...)`, a `Campaign` member list, and the
Scenarios picker can target. Only a [`role = chapter`](../scenarios/#roles)
scenario is a picker row; a backdrop or a practice range stays off it but is
still launchable by id.

| id | display name | in the picker | what it is |
|---|---|---|---|
| `base/open_world` | Open World | no | the New Game start (`world = generated(seed = none, bounds = none, extent = unbounded)`): the picked [start role](../start-roles/)'s ship, spawned by `spawn_start_role` docked at the starting station - the nearest allied station to the origin of the world generated from the seed the player picks |
| `base/tutorial` | Basic Training | yes | the first-flight course: the Fleet gunnery range, a qualification card read over the radio |
| `base/season_one_chapter_one` | A Useful Job | yes | Season 1, chapter one: thread a working lane on RCS, come about on a stranded ship, and dock to take three people off |
| `base/menu_waystation` | Waystation Traffic | no | menu backdrop: hauler convoy; done after a 150 s rotation limit |
| `base/menu_gauntlet` | Torpedo Gauntlet | no | menu backdrop: a doomed point-defense stand; done when the stand falls |
| `base/menu_weave` | Asteroid Weave | no | menu backdrop: waypoint run through a dense rock band; done after a 150 s rotation limit |
| `base/menu_duel` | Duel Cycle | no | menu backdrop: a duel ended by a siege torpedo; done when the victor is erased |
| `base/drill_momentum` | Momentum Range | no | practice range: two marks and no flight computer |
| `base/drill_stop` | STOP Range | no | practice range: one mark, and room to overshoot it |
| `base/drill_autopilot` | Autopilot Range | no | practice range: a rock to fly out to, and a mark to come home to |
| `base/drill_gunnery` | Gunnery Range | no | practice range: five hulks on the line, and none of them answer |

The four `drill_*` ranges belong to the handbook: each is reached from the
Practice button of the [lessons](../lessons/) that name it, and from nowhere
else.

The base bundle ships ONE campaign, in
`assets/base/campaigns/base.content.ron`:

| id | header | chapters |
|---|---|---|
| `season_one` | Season 1 | `base/season_one_chapter_one` |

A campaign is a list, not a container: every chapter it names is also an
ordinary picker row that can be launched on its own, and what the campaign adds
is the order they are meant to be flown in and the header the Scenarios board
draws them under. A mod may add its own campaigns, or replace `season_one` by
reusing its id - see [Campaigns](../campaigns/).

There are no other content kinds. A `.nova` file holds the gameplay
declarations listed in [Mod files](../mod-files/#content-files); a
`*.content.ron` file holds `SectionPresentation`, `AsteroidPresentation`,
`ShipPresentation`, `Style`, `Campaign`, `Lesson`, `UiTheme` and `MusicTrack`
items only (the base songs are in
[Mod files](../mod-files/#music-tracks), the research fields in
[Research for mods](../research/#the-research-declaration) and the base tree in the
[player wiki](../../wiki/research/#the-base-tree));
factions are not content, and neither is impact audio, a comms channel or the
table a generated hull is drawn from - all three are engine-owned. The base
ship ids are tabled in [Ships](../ships/#base-ships), the start role ids in
[Start roles](../start-roles/#base-start-roles), the style ids
[above](#skin-styles), the theme ids [below](#ui-theme-ids).

New Game is base-owned: `new_game_scenario: Some("base/open_world")` in
`assets/base/base.bundle.ron` is honored only from the base bundle; a mod
declaring it is warned and ignored. Basic Training is base-owned the same way:
`training_scenario: Some("base/tutorial")`.

Asteroid selection is base-owned too. `rock_designs.default` names the editor's
stock asteroid. `rock_designs.natural` is an ordered list of entries, each with a
`design` ID, positive `weight`, nonnegative `boost`, `influence`, and
`belt_weight`. Open World picks from the list with weight `weight + boost * a * b`.
`DryMaterial` uses material density and one minus volatiles; `QuietVolatiles`
uses volatiles and one minus human activity; `VolatileMaterial` uses volatiles
and material density. Editor range belts use `belt_weight` instead.

Each ID must resolve to a compiled `.nova` asteroid. Look presets do not limit
pool membership, and more than one design may use the same preset. A mod can
add designs for explicit spawns or override a selected dependency design under
the usual namespace rules. An ordinary mod's own selection block is ignored.

## UI theme ids

What a [UI theme](../ui-themes/)'s `inherit:` can name, and what declaring the
same id RESTYLES. Both are root themes, so either is a complete parent.

| id | display name | what it is |
|---|---|---|
| `base/phosphor` | Phosphor | the shipped default: the CLI-drawn terminal - flat phosphor-on-black fills, square corners on every box, a block-meter slider and bare tags |
| `base/hardware` | Hardware | the moulded casing: case-gradient faces, drop-shadow bevels, amber selection, one small 2 px corner on every box, a solid slider fill and chip tags |

A player whose selected theme stops resolving - they disabled the mod that
declared it - falls back to `base/phosphor`, so a mod must never leave that id
unpaintable.

## Assets: what dep://base/ can reach

`dep://base/<path>` resolves against the base bundle's own folder
(`assets/base/<path>`), gated on `<path>` being in the base bundle's declared
`resources` list - an undeclared path is a lint/merge Error, not a silent
404. A `#Scene0`-style gltf label is stripped before the membership check,
so `dep://base/gltf/hull-01.glb#Scene0` is fine.

Every declared sound file (`wav`, `ogg`, `oga`, `spx`, `flac`, `mp3`) is also
decoded and measured: one the game cannot decode, or one that is silent, is a
lint Error.

The editor reads this same list. A row holding an image, a sound or a model
opens a picker of the files the installed bundles declare, writes the `dep://`
ref for the one you pick (with the `#Scene0` label where a mesh needs it), and
marks a `dep://` path no bundle ships - so you never type one of these paths
from memory.

The declared list, complete:

### Meshes (27 glb)

Named meshes (all use label `#Scene0`). First the thruster bells:

- `gltf/shell_bell.glb`, `gltf/shell_vector.glb`, `gltf/shell_capital.glb` -
  the three thruster bells

Then the generated section parts the catalog renders
(`scripts/gen-section-parts.py`, committed under `gltf/`):

- `gltf/hull_personnel.glb`, `gltf/hull_cargo.glb`, `gltf/hull_tank.glb` -
  the three hull cell looks (reinforced, cargo, tank)
- `gltf/hull_truss.glb`, `gltf/hull_solar_panel.glb` - the open truss frame
  and the solar panel the armed stations are built from
- `gltf/core_wires.glb` - the controller core
- `gltf/pdc_gatling_yaw.glb`, `gltf/pdc_gatling_pitch.glb`,
  `gltf/pdc_gatling_barrel.glb` - the gatling PDC joint meshes
- `gltf/pdc_twin_yaw.glb`, `gltf/pdc_twin_pitch.glb`,
  `gltf/pdc_twin_barrel.glb` - the twin PDC joint meshes
- `gltf/pdc_housing.glb` - the stow housing both PDC mounts sink into,
  with its animatable `stow_lid_*` nodes
- `gltf/bay_tube.glb` - the two-cell torpedo bay, with its animatable
  `door_petal_*` iris nodes
- `gltf/railgun_lance.glb` - the three-cell spinal lance, with its animatable
  `charge_bolt` node
- `gltf/dock_flush.glb` - the docking port, with its animatable `dock_tube`
  sleeve
- `gltf/intake_accordion_3x2x1.glb` - the cargo intake, with its animatable
  `intake_slat_*` door nodes
- `gltf/cargo_canister_cuboid.glb` - the cargo canister an intake drops and a
  mined rock sheds
- `gltf/mining_beam_compact.glb` - the mining beam, with its animatable
  `stow_lid_*` doors and `beam_tip`

The retired first-pass art stays in the bundle so old refs resolve, but no
base section renders it: `gltf/hull-01.glb`, `gltf/turret-yaw-01.glb`,
`gltf/turret-pitch-01.glb`, `gltf/turret-barrel-01.glb`,
`gltf/torpedo-bay-01.glb`.

Base ships no per-craft part meshes. A mod that brings modelled craft carries
them itself, under its own `gltf/parts/`.

Cladding ships no meshes and never will: a ship's skin is derived from its
structure and built at run time - see [Cladding](#cladding-not-a-prototype).

### Greebles (60 glb)

The decoration models the base [styles](../styles/) place, under
`dep://base/gltf/greebles/`, named `<kit>_<piece>.glb`: the five authored
kits - `armoured_*` (10), `civilian_*` (12), `industrial_*` (14),
`salvage_*` (14), `station_*` (6) - plus four magenta `placeholder_*` pieces no base style uses.
All are generated from committed JSON recipes (`scripts/gen-greebles.py`,
`scripts/greeble-recipes/`), and a mod can ship its own `.glb` the same way.

### Sounds (41 wav)

All under `dep://base/sounds/`: `ammo_dry.wav`, `bay_door.wav`,
`cargo_eject.wav`, `destroy_rock.wav`, `destroy_ship.wav`, `dry_fire.wav`,
`explosion.wav`, `impact.wav`, `impact_explosive.wav`, `impact_pierce.wav`,
`impact_rock.wav`, `kill_confirm.wav`, `lock_off.wav`, `lock_on.wav`,
`mining_door_close.wav`, `mining_door_open.wav`, `mining_pulse.wav`,
`pdc_stow_close.wav`, `pdc_stow_open.wav`, `pdc_twin_fire.wav`,
`radar_deny.wav`, `radar_retarget.wav`, `railgun_charge.wav`,
`railgun_fire.wav`, `railgun_reload.wav`, `rcs_loop.wav`, `safety_on.wav`,
`salvage_pickup.wav`, `thruster_capital_loop.wav`, `thruster_loop.wav`,
`thruster_vector_loop.wav`, `torpedo_closing.wav`, `torpedo_detonate.wav`,
`torpedo_dud.wav`, `torpedo_ignite.wav`, `torpedo_intercept.wav`,
`torpedo_launch.wav`, `torpedo_rack.wav`, `turret_fire.wav`, `warn_hull.wav`,
`warn_lock.wav`.

(UI chrome sounds - menu clicks, objective chimes - are engine assets, not
base bundle resources, and are NOT dep-referenceable.)

### Images (7)

- `textures/cubemap.png` - the stock skybox, and the sky the training range is
  flown under
- `textures/cubemap_alt.png` - the alternate skybox: a `SetSkybox` swap target
  and what the editor sandbox loads
- `textures/asteroid.png` - the asteroid surface texture
- `thumbnails/tutorial.png` - the picker plate
- `banner.png` - the base mod's banner
- `portraits/*.png` - the faces a
  [`NarrativeCue`](../actions/#narrativecue) puts on the comms card:
  `player.png`, the player's own label, and `range-control.png`, the training
  range's voice, both in the HUD's own green; and season one's crew -
  `jonah.png`, `leila.png`, `tomas.png`, `rina.png`, `samir.png`, `nadia.png`
  and `elena.png` - drawn from the story's character palettes. Reusable by any
  mod - a portrait is just an image ref, and a mod that wants a face of its own
  ships it under its own tree

Skybox `.png.meta` sidecars ride along with their image automatically and are
never listed or referenced directly, but a sky needs one: it is what makes the
stack a cube. Both cubemaps above carry the same two settings, and
`assets/mods/example/textures/nebula.png.meta` is the copy a mod of your own
starts from. `array_layout: Some(RowCount(rows: 6))` cuts the stacked PNG into
six array layers at load time, before the renderer uploads it.
`asset_usage: ("MAIN_WORLD | RENDER_WORLD")` keeps the decoded pixels in main
memory after the upload as well, which is why a sky costs its size twice - once
on the card and once in main memory - and why
[Scenarios](../scenarios/) asks you to size the faces for both.

Ship a sky with no sidecar and the stack uploads as one tall 2D texture. A
later reinterpret still rescues the binding, but not the upload, and 4096 px
faces are 24576 px stacked: over the 16384 texture limit of smaller GPUs, where
the upload itself is fatal.

## The overlay rule

A mod overrides a base gameplay declaration by declaring the same
`base/<name>` id and kind in `.nova`; base counts as a dependency of every
mod. The override replaces the whole declaration: it is not a field-level
patch, so restate every field you want to keep. A new id in your own
namespace adds alongside the catalog. The full rule and its faults are in
[Mod files](../mod-files/#overlay-behavior) (`compile_world` in
`crates/nova_lang`, which `crates/nova_assets/src/merge.rs` runs at load).

A RON asset item (a presentation, style, campaign, lesson, UI theme or music
track) with a base id replaces that whole item. A section, asteroid or ship
presentation resolves in dependency order
(`crates/nova_assets/src/merge/overrides.rs`).

## See the source

The builders behind this page live under
`crates/nova_authoring/src/base_content/`: `sections/` owns the section
prototypes, one module per family (`hull`, `controller`, `thruster`, `turret`,
`torpedo_bay`, `railgun`, `docking_port`), `styles.rs` the
skin styles, `ships/` owns the block hulls,
`scenarios/` groups the training range and the main-menu backdrops
(generated into `assets/base/scenarios/*.nova`),
`lessons.rs` owns the handbook screens, `start_roles.rs` owns the New Game
start roles (generated into `assets/base/roles/base.nova`), and
`items.rs` owns the item catalog (generated into
`assets/base/items/base.nova`), `events.rs` owns the global handlers
(generated into `assets/base/events/base.nova`), and the recipes, research
tree, Hull pane repair and repair kit are generated into
`assets/base/{recipes,research,repairs}/base.nova`. A section's gameplay is
generated into `assets/base/sections/base.nova` and its meshes, sounds and
rig into the `SectionPresentation` rows of
`assets/base/sections/base.content.ron`. The two UI themes are
built one level down, in `crates/nova_ui/src/theme/base.rs`, beside their
format. If this page and the generated files ever disagree, the files are
the truth and this page has a bug - the `content_ron_parity` test pins them to
the builders.
