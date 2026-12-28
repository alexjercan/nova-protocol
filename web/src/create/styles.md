# Ship skin styles for mods

A `Style` defines the plate materials and decoration for a ship's derived cladding. A [ship](../ships/) spawn selects a style by id in its `look` field, or through a start role or faction profile role.

Create a new style id to add a look, or reuse a base style id to replace that look on every ship that references it. Ship custom decoration models as `.glb` files in your bundle and reference them with `self://`.

This page is the field-by-field style reference. For general RON spelling rules such as double parentheses, `Some(...)`, and asset schemes, see [RON spelling rules](../reference/#ron-spelling).

<a id="what-a-style-can-and-cannot-change"></a>
## What a style can and cannot change

The game derives plate shapes from the ship's hull structure (see [Cladding](../base-content/#cladding-not-a-prototype)). A style cannot change plate shapes. It sets:

- the surface material of each cladding plate, and
- the decoration pieces placed on top, such as vents, ribbing, blisters, and masts.

Each decoration piece has its own health and collision box. Shots hit it and destroy it, leaving the plate behind it bare. Decoration does not grant ship abilities; use a [section](../sections/) for any functional part.

<figure class="figure">
    <!-- Capture: assets/greeble-catalog-industrial.png -->
    <div class="figure__placeholder">
        <span class="figure__placeholder-tag"
            >Screenshot</span
        >
        <span class="figure__placeholder-name"
            >assets/greeble-catalog-industrial.png</span
        >
        <span class="figure__placeholder-note"
            >The base styles laid out a row per style, each
            piece on its own pedestal under its id, its box
            in meters and its health - the industrial row
            read close, with armoured and civilian behind
            it.</span
        >
    </div>
    <figcaption class="figure__caption">
        Base style decoration fixtures arranged by style. Magenta marks the parts that take the hull color in the game.
    </figcaption>
</figure>

## The Style item

```ron
[
    Style((
        id: "my_raider_look",
        name: "Raider",
        palette: (
            top: (
                color: Srgba((red: 0.4, green: 0.3, blue: 0.25, alpha: 1.0)),
                roughness: 0.8,
                metallic: 0.1,
            ),
            wall: (
                color: Srgba((red: 0.2, green: 0.15, blue: 0.12, alpha: 1.0)),
                roughness: 0.9,
                metallic: 0.1,
            ),
        ),
        fixtures: [
            (
                id: "antenna",
                model: "self://gltf/greebles/antenna.glb#Scene0",
                health: 8.0,
                collider: (0.12, 0.38, 0.12),
                tint: Baked,
            ),
        ],
        greeble_rules: (
            link_types: [
                (id: "any", connects: ["any", "empty"]),
                (id: "empty", connects: ["any", "empty", "spaced"]),
                (id: "spaced", connects: ["empty"]),
            ],
            greebles: [
                (
                    id: "empty",
                    fixture: None,
                    weight: 6.0,
                    rotate: r#None,
                    link_points: (up: "empty", right: "empty", down: "empty", left: "empty"),
                ),
                (
                    id: "antenna",
                    fixture: Some("antenna"),
                    weight: 0.3,
                    rotate: r#None,
                    link_points: (up: "spaced", right: "spaced", down: "spaced", left: "spaced"),
                    near: [(greebles: ["antenna"], radius: 4, factor: 0.0)],
                    max_count: Some(2),
                ),
            ],
        ),
    )),
]
```

| field | type | default | meaning |
|---|---|---|---|
| `id` | string | required | Style id referenced by a spawn, start role, or faction profile. Reusing a base id replaces that style. |
| `name` | string | required | Display name. |
| `palette` | palette | required | Surface materials for cladding plates. |
| `fixtures` | list | `[]` | Decoration pieces: model, health, collider, and tint mode. |
| `greeble_rules` | rules | required | Placement rules for decoration pieces. See [Greeble rules](#greeble-rules). |

### `palette`

Both surface finishes are required:

| field | meaning |
|---|---|
| `top` | Outer face of the cladding plate exposed to space. |
| `wall` | Side face of the cladding plate, visible at slopes, gaps, and outer edges. |

The inner plate face against the hull section uses the engine's built-in finish and is not authored.

Each finish sets three properties:

| field | type | meaning |
|---|---|---|
| `color` | color | Base color as `Srgba((red: .., green: .., blue: .., alpha: ..))` or `LinearRgba((..))`. Base styles use `LinearRgba`. |
| `roughness` | float | `0` (mirror) to `1` (matte). |
| `metallic` | float | `0` (non-metal) to `1` (metal). |

`top` covers most of the visible hull because neighboring plates hide their shared walls. `wall` appears only at outer rims and where a plate rises above a lower neighbor (roughly one twentieth of the hull). A dark `wall` adds edge thickness to the silhouette rather than drawing panel lines between every plate. Use geometry or livery for panel lines.

### `fixtures`

| field | type | default | meaning |
|---|---|---|---|
| `id` | string | required | Fixture id within this style, referenced by greebles. |
| `model` | asset ref | required | Schemed `.glb` scene reference. See [Greeble model axes and collider footprint](#the-frame-a-greeble-is-authored-in). |
| `health` | float | required | Damage the fixture can take before it is destroyed. |
| `collider` | `(x, y, z)` | required | Collision box in build cells, resting on the mounting face. |
| `tint` | `Baked` or `Hull` | required | `Hull` replaces the model's magenta key color with the hull's `top` finish. `Baked` keeps the model's own colors. See [Greeble tint](../palettes/#greeble-tint-the-key-colour). |

Every decoration fixture uses the engine's `DECOR_DENSITY` of `0.25` (the same density as cladding). The physics engine derives fixture mass from that density and the authored `collider` volume.

`health` controls how much damage destroys the fixture, and `collider` defines its collision box so headless simulations can run without loading the 3D model.

## Greeble rules

The game treats a ship's cladding as a grid of cells, one cell per plate, with four edges on each cell. The solver assigns one greeble to every cell. Each greeble places a fixture or leaves the cell empty and exposes a link type on each of its four edges. Adjacent cells must expose link types that connect. Every plate is treated as one cell, and the solver checks that the chosen fixture fits the plate's flat top (see [Greeble model axes and collider footprint](#the-frame-a-greeble-is-authored-in)).

| field | type | default | meaning |
|---|---|---|---|
| `link_types` | list | required | All link types used by the greebles, up to 64. |
| `greebles` | list | required | All greebles, with at least one `fixture: None`. An empty list places no decoration. |

### `link_types`

| field | type | meaning |
|---|---|---|
| `id` | string | Name referenced by greeble `link_points`. |
| `connects` | list of ids | Link types allowed across a shared edge. Must be symmetric: if `a` lists `b`, `b` must list `a`. |

If a link type does not connect to any link type of an empty greeble, it forces the neighboring cell to contain a fixture. A line link type that connects only to itself is the common example.

### `greebles`

| field | type | default | meaning |
|---|---|---|---|
| `id` | string | required | Greeble id referenced by `near` terms. |
| `fixture` | `Option` string | required | Fixture id to place, or `None` for an empty cell. |
| `weight` | float | required | Positive relative weight among the greebles allowed on that cell. Shared across all allowed rotations. |
| `rotate` | `All`, `Half`, or `r#None` | required | Allowed quarter turns: all four (`All`), 0 and 180 degrees (`Half`), or none (`r#None`, escaped so RON does not read it as `Option::None`). |
| `link_points` | `(up, right, down, left)` | required | Link type on each edge. |
| `near` | list | `[]` | Distance-based weight modifiers, described below. |
| `max_count` | `Option` integer | `None` | Maximum number of cells this greeble can occupy on one ship. |

### `near`

| field | type | meaning |
|---|---|---|
| `greebles` | list of ids | Target greeble ids checked within range. |
| `radius` | integer | Grid distance in cells, at least 1. |
| `factor` | float | Multiplier applied to this greeble's weight when a target greeble is in range. `0` bans both greebles from appearing within `radius` of each other. |

<a id="what-fails"></a>
### Validation rules

`content lint` and the game loader validate every rule set. An invalid rule set is an error and the style is dropped, leaving ships that name it with bare cladding. Validation rejects:

- a duplicate link type or greeble id, or more than 64 link types;
- a `connects`, `link_points`, or `near` reference to an unknown id;
- a non-symmetric `connects` relation;
- a `weight` that is not a finite number above 0, a `factor` that is not a finite number of at least 0, or a `radius` of 0;
- a rule set with no `fixture: None` greeble;
- a greeble whose `fixture` id does not exist in `fixtures`;
- a fixture whose `collider` exceeds 1 cell in `x` or `z`;
- a `factor: 0` ban on a greeble that a forcing link type can require;
- a `factor: 0` ban or `max_count` on an empty greeble.

<a id="when-a-hull-contradicts-the-rules"></a>
### Solver fallback

Some player-built hull shapes cannot satisfy every constraint (for example, a forced line with no valid end cell, or an exhausted `max_count`). The solver retries with a different hash up to eight times. If all attempts fail, it logs a warning, solves once more without greebles that use forcing link types, and leaves any remaining contradictory cell empty.

<a id="the-solve-is-deterministic"></a>
## Deterministic greeble placement

The solver hashes the style id and each plate cell instead of using random numbers:

- the same hull structure and style always receive the same decoration;
- the build view updates decoration live while the player edits a hull;
- two identical ships receive identical decoration.

Editing a hull changes cells and edges near the edit, so most distant plates keep their fixtures. A few distant plates can still change because the solver uses a global placement order.

When cladding is rebuilt after combat damage, surviving plates keep their existing fixtures and only new plates are solved. Links across the repair boundary are not checked against surviving fixtures.

`spawn_ship_skin` and the build view log fixture counts at debug level:

```text
decoration mast 2, vent 7, block 11, blister 9
```

If a fixture logs `0` on a large hull, check its weight, `max_count`, and link types.

<a id="the-frame-a-greeble-is-authored-in"></a>
## Greeble model axes and collider footprint

A cladding plate is one build cell with `+Y` pointing outward. Author decoration models in the same coordinate frame:

- `+Y` points outward from the plate and `y = 0` is the mounting face. Keep the whole model at `y >= 0`.
- Center the footprint on the origin and keep it within half a cell along X and Z so it does not cross onto neighboring plates. Tall pieces such as masts can extend further along `+Y`.
- The plate reshapes its flat top to cover the `collider` footprint while keeping its bottom and corners aligned with neighboring plates. If a footprint reaches too close to a sloped edge and would exceed the maximum slope, the solver skips that fixture on that plate.
- `+Z` points toward the greeble's `up` link point, so a line greeble with `line` on `up` and `down` runs along `+Z`.
- Keep models flat-shaded, low-poly, untextured, one primitive per flat color, and under 200 triangles.

The base game generates its greeble meshes from JSON recipes (`scripts/gen-greebles.py`, `scripts/greeble-recipes/`). A mod can supply `.glb` files built with any tool.

<a id="using-a-style"></a>
## Assign a skin style to a ship

Ship blueprints do not name a style. Set the style in a spawn's `look` field, in a [start role](../start-roles/), or in a [faction profile](../palettes/) role:

```nova
spawn_scenario_object(
  base = { id = "raider", name = "My Raider", position = (0, 0, 0), rotation = (0, 0, 0, 1) },
  kind = spaceship(
    design = prototype(id = "my_mod/raider"),
    look = { style = "my_raider_look" },
    controller = none,
    initial_velocity = (0, 0, 0),
    inventory = {},
    lootable = false,
    credits = 0,
  ),
)
```

Different scenarios can spawn the same ship hull with different styles. Referencing an undefined style fails with `unknown_style` instead of substituting another style.

The base game ships seven skin styles:

| id | description |
|---|---|
| `base/industrial` | Exposed services, cranes, stacks, radiator clusters, yellow hazard bands, and duct lines. |
| `base/armoured` | Flat plate, applique clusters, strake lines, sensor blisters, and masts. |
| `base/civilian` | Pale satin plates, cobalt stripes, cabin window lines, dishes, fins, and fairings. |
| `base/salvage` | Rusted plates, patch clusters, weld seams, chains, hoses, a drum, and a whip antenna. |
| `base/scrap` | Dark red-brown plates, steel patches, chain and weld seam lines, a whip antenna, applique tiles, magazines, and tally marks. |
| `base/patrol` | Slate plates, cobalt stripe and strake lines, a sensor blister, an antenna, red beacons, a registry mark, and approach chevrons. |
| `base/station` | Station plates, antennas, beacons, radiator clusters, hatches, markings, and window lines. |

`base/scrap` and `base/patrol` reuse fixture ids and model paths from other base kits under their own palettes and placement rules.

A ship spawned without a style uses built-in plate colors and no decoration. In the Mod Editor build view, the preview uses the first available style until you select one. Every merged style appears automatically in the editor's cladding style selector.

<a id="patterns-the-base-kits-use"></a>
## Base greeble placement patterns

The base kits combine five placement patterns (see `crates/nova_authoring/src/base_content/styles.rs`):

- **Empty space.** One `fixture: None` greeble with `empty` on all four edges and the highest weight in the kit. Raising its weight makes the hull sparser.
- **Filler.** `any` on all four edges and `rotate: r#None`. Can sit next to anything except a spaced piece. Used for hatches, vents, and stencils.
- **Spaced piece.** `spaced` on all four edges, connecting only to `empty`, so adjacent cells stay bare. Add a `near` ban on itself and a `max_count` for masts, dishes, and cranes.
- **Cluster.** A filler with a `near` rule targeting itself at radius 1 with a factor above 1, encouraging adjacent radiators, applique tiles, or patches.
- **Line.** A `line` link type that connects only to itself, paired with a body greeble (`line` on `up` and `down`, `any` on the sides, `rotate: Half`) and an end greeble (`line` on `up` only, `rotate: All`). Both place the same fixture. Because `line` forces its neighbor, a started line continues until an end greeble closes it. Use a second link type such as `line_2` for a separate line fixture that should not join the first.

```ron
link_types: [
    (id: "any", connects: ["any", "empty"]),
    (id: "empty", connects: ["any", "empty", "spaced"]),
    (id: "spaced", connects: ["empty"]),
    (id: "line", connects: ["line"]),
],
greebles: [
    // ... the empty greeble ...
    (
        id: "stripe",
        fixture: Some("stripe"),
        weight: 1.2,
        rotate: Half,
        link_points: (up: "line", right: "any", down: "line", left: "any"),
    ),
    (
        id: "stripe_end",
        fixture: Some("stripe"),
        weight: 0.3,
        rotate: All,
        link_points: (up: "line", right: "any", down: "any", left: "any"),
    ),
],
```

A line model fills its cell along `+Z` so neighboring pieces meet end to end while staying centered on their own plate.

To make a hull look irregular without randomness, combine clustered patches in multiple materials, separate line types, and models placed slightly off-center within their cell footprint (as in `base/salvage`).
