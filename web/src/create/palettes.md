# Faction palettes for mods

<!-- Source: crates/nova_ship/src/sections/faction_palette.rs
     (`FactionPaletteConfig`, `PaletteRoleStylesConfig`,
     `FactionPaletteConfig::faults`, DECOR_KEY_COLOR). Pick per civilization:
     crates/nova_world_base/src/ship_parts.rs `ShipPartSnapshot::palette`,
     `ShipPartSnapshot::role_style`, `ShipPartSnapshot::station_style`.
     Style lint:
     crates/nova_authoring/src/lint_walk.rs.
     Key tint: crates/nova_ship/src/sections/skin_decor.rs `tint_decor_keys`.
     Base palettes: crates/nova_authoring/src/base_content/palettes.rs.
     Role cargo pools: crates/nova_authoring/src/base_content/cargo.rs
     `faction_role_cargo`; roll: crates/nova_world_base/src/layered.rs
     `CargoInput::select`. -->

A faction palette defines the plate finishes and [styles](../styles/) for a civilization's generated ships, wrecks, and stations. In New Game, the world generator assigns one palette from the catalog to each civilization so its hulls share a recognizable color scheme.

Each palette sets plate finishes and names a style for every ship role plus one style for all station archetypes. The style controls which greebles appear and where they are placed.

A palette is a `.nova` `faction_profile` (base palettes live in `assets/base/palettes/base.nova`). A profile with no `name_variants` and empty role `blueprints` acts as a palette: each role defines `colors` (`top` and `wall` finishes as `("<hex sRGB>", roughness, metallic)`), a `style`, and a `cargo` pool.

<a id="how-the-world-picks-a-palette"></a>
## How the game selects a palette

Civilizations sit on a 3D lattice. A civilization at node `(x, y, z)` receives:

```text
order[(x + 2y + 4z) mod N]
```

Here `N` is the number of palettes in the catalog and `order` is the catalog shuffled by the world seed. For any neighboring node, `dx + 2dy + 4dz` ranges from -7 to 7 and is never 0, so with at least 8 palettes no two neighboring civilizations share one. Lint reports an error if the catalog has fewer than 8 palettes. The base catalog ships 15: maroon, rust, crimson, ochre, bone, olive, moss, emerald, teal, sky, steel blue, cobalt, indigo, plum, and slate.

Because the shuffle can place any two palettes next to each other, keep new palettes visually distinct in hue, lightness, or saturation (for example, base maroon is dark red while crimson is bright red).

The palette assignment is derived from the world seed and lattice node. Each generated hull records its palette ID in its design, so a refurbished wreck or derelict keeps its builder's colors.

Start ships, scenario ships, and editor builds do not use faction palettes; they use the palette of their assigned style.

## The faction_profile declaration

```nova
faction_profile my_mod/rust_belt {
  name = "Rust Belt"
  roles {
    armored = {
      colors = { top = ("#47402A", 0.6, 0.5), wall = ("#17140D", 0.65, 0.5) }
      style = base/armoured
      blueprints = []
      cargo = [base/ship_armored]
    }
    civilian = {
      colors = { top = ("#9E8C66", 0.45, 0.1), wall = ("#362E21", 0.50, 0.1) }
      style = base/civilian
      blueprints = []
      cargo = [base/ship_civilian]
    }
    industrial = {
      colors = { top = ("#7A663D", 0.9, 0.15), wall = ("#292114", 0.95, 0.15) }
      style = base/industrial
      blueprints = []
      cargo = [base/ship_industrial]
    }
    scavenger = {
      colors = { top = ("#544D3D", 0.95, 0.2), wall = ("#1C1A14", 1.00, 0.2) }
      style = base/salvage
      blueprints = []
      cargo = [base/ship_scavenger]
    }
    station = {
      colors = { top = ("#80735C", 0.7, 0.3), wall = ("#2B261F", 0.75, 0.3) }
      style = base/station
      blueprints = []
      cargo = [base/station_ring, base/station_spire, base/station_yard]
    }
  }
}
```

| field | type | meaning |
|---|---|---|
| id | `<namespace>/<name>` | Palette ID stored by generated designs. Reusing a base ID replaces that palette. |
| `name` | string | Display name. |
| `roles` | block | Entries for all four ship roles plus `station` (all five required). |

Each role entry contains:

| field | type | meaning |
|---|---|---|
| `colors` | finish pair | `top` and `wall` plate finishes as `("<hex sRGB>", roughness, metallic)`. |
| `style` | style id | Style applied to hulls of this role. |
| `blueprints` | list | Must be empty for a palette. |
| `cargo` | list of [cargo table](../cargo/) ids | Pool from which generated hulls of this role select one cargo table. |

Every field is required; there is no default palette or finish.

### Role cargo

Each generated ship or station uses the world seed to select one table from its role's `cargo` pool, setting starting stock, credits, and (for stations) trade targets. An empty pool leaves all three empty. Base profiles name one table per ship role and `base/station_ring`, `base/station_spire`, and `base/station_yard` for stations. The Mod Editor preserves these pools as written; edit them in the `.nova` file.

### Role colors

Profiles define `colors` for `civilian`, `industrial`, `scavenger`, `armored`, and `station`, using the same finish pair format as a style's `palette` (see [Ship skin styles](../styles/#palette)).

Base palettes share one hue per civilization while varying finish by role: civilian is light and smooth, industrial is matte, scavenger is dull, armored is dark metallic, and station is mid-tone. Darker or lighter palettes (maroon, plum, bone, emerald, sky) scale all tones together to keep those role differences clear.

### Role styles

Set `style` to a loaded style ID for `civilian`, `industrial`, `scavenger`, and `armored` (used by generated ships and their wrecks) and `station` (used by ring, spire, and yard stations; all base palettes use `base/station`).

Keep role `blueprints` empty and omit `name_variants` in `faction_profile`; the compiler currently rejects custom values for those fields because generated hulls are built procedurally and civilization names come from the world seed.

<a id="greeble-tint-the-key-colour"></a>
## Greeble tint and key colour

To tint part of a greeble model to match the hull, paint that material pure magenta `(1, 0, 1)` in the `.glb` and set the fixture's `tint: Hull`. At spawn, the game replaces every keyed material with the hull's top finish (the role palette's top finish, or the style's own top finish if no palette is set).

A fixture with `tint: Baked` keeps its model's original colors.

<a id="lint"></a>
## Lint errors for palettes

Lint rejects a palette (and the loader drops it) if:

- Any `top` or `wall` color has a hue within 20 degrees of key magenta (hue 300). Neutral greys with saturation below 0.15 pass this check. Keep reds and purples clear of magenta so untinted pieces remain visible.
- Any role `style` (including `station`) names an unknown style.
- A fixture with `tint: Hull` has no magenta key material, or a fixture with `tint: Baked` contains one.
- The merged catalog has fewer than 8 palettes.

Visible magenta on a spawned greeble indicates a missing tint bug.

<a id="using-a-palette"></a>
## Add or replace a palette

Use a new ID to add a palette, or reuse a base ID to replace it. Because world generation selects from the merged catalog, adding palettes can change which palette a civilization receives. Existing saves still load as long as all referenced IDs resolve and pass validation; see [Saved worlds](../mod-files/#saved-worlds).

An authored [ship](../ships/) declaration does not name a palette; its spawn, start role, or faction sets its style and finishes.
