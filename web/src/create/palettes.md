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

A palette defines the plate finishes for a civilization and the style each
generated ship role wears. In a New Game world
the generator gives every civilization one
palette from the catalog. Its civilians, industrials, scavengers, armored
ships, wrecks and stations all wear it, so a ship's colour says whose it is.

A palette changes the plate finish and names a [style](../styles/) per ship
role and one for its stations. The style controls which greebles a hull
carries and where they go. A generated station of every archetype wears the
palette's station style.

A palette is a `.nova` `faction_profile`. The base palettes are in
`assets/base/palettes/base.nova`. A profile with no `name_variants` and empty
role `blueprints` is a palette: each role holds `colors` (a `top` and a `wall`
finish, each `("<hex sRGB>", roughness, metallic)`), a `style` and a `cargo`
pool.

## How the world picks a palette

Civilizations stand on a lattice. A civilization at node `(x, y, z)` takes

```text
order[(x + 2y + 4z) mod N]
```

where `N` is the number of palettes in the catalog and `order` is the catalog
shuffled by the world seed. For any neighbour node the step `dx + 2dy + 4dz` is
between -7 and 7 and never 0, so with 8 or more palettes no two neighbouring
civilizations share one. The catalog needs at least 8: with fewer the world
refuses to start, and lint names the catalog. The base game ships 15: maroon,
rust, crimson, ochre, bone, olive, moss, emerald, teal, sky, steel blue,
cobalt, indigo, plum and slate.

The shuffle can make any two palettes neighbours, so a new palette must read
apart from every other one, not only from the next hue. Two near hues can still
read apart by saturation or lightness: the base maroon is a dark red and
crimson a bright one.

The pick is a function of the seed and the node, so a save stores nothing new
for it. A generated hull writes its palette id into its design, so a hull you
buy keeps the colours of the station that sold it, and a wreck keeps its
builder's colours.

Ships that are not generated name no palette: start hulls, scenario ships and
editor builds wear their style's own palette.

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
| id | `<namespace>/<name>` | what a generated design names this palette by. A base id REPLACES that palette |
| `name` | string | display name |
| `roles` | block | one entry per ship role and one for stations, all five required |

Each role entry holds:

| field | type | meaning |
|---|---|---|
| `colors` | finish pair | the `top` and `wall` plate finish, each `("<hex sRGB>", roughness, metallic)` |
| `style` | style id | the style the role wears |
| `blueprints` | list | empty for a palette |
| `cargo` | list of [cargo table](../cargo/) ids | the pool a generated hull of the role draws one table from |

Every field is required. There is no default palette and no default finish.

### Role cargo

A generated ship or station draws one table from its role's `cargo` pool with
the world seed. The table sets its opening stock and credits and, for a
station, its trade targets. A role with an empty pool gives its hulls no
stock, no credits and no targets, so a station with an empty pool has nothing
to trade. The base profiles name one table per ship role and
`base/station_ring`, `base/station_spire` and `base/station_yard` for stations.
The Mod Editor keeps a palette's pools as written; it has no control for them.

### Role colors

`civilian`, `industrial`, `scavenger`, `armored` and `station`. Each
`colors` is a finish pair like a style's `palette` - see
[Ship skin styles](../styles/#palette). A generated ship wears the finish of
its role; a generated station wears `station`.

The base palettes keep one tone per role in every hue, so the hue says whose
hull it is and the tone says what it does: civilian light and smooth,
industrial matte, scavenger dull, armored dark and metallic, station mid-grey
of the hue. A few base palettes (maroon, plum, bone, emerald, sky)
make every tone darker or lighter by one factor and keep the role order. A mod
palette may break that order, but a player reads the role by it.

### Role styles

For `civilian`, `industrial`, `scavenger` and `armored`, `style` is the id
of a loaded style. A generated ship and its wreck wear the style of their role. The
base palettes all name the base styles shown above.

`station` is the style id every station the palette's civilization
generates wears, ring, spire or yard. Every base palette names
`base/station`.

A `faction_profile` may not yet list role `blueprints` or
`name_variants`: the compiler refuses either at the profile. Generated hulls
are built shape first, and civilization names come from the world seed.

## Greeble tint: the key colour

A greeble model may leave part of itself for the hull to colour. Paint that
part of the `.glb` the KEY colour, pure magenta `(1, 0, 1)`, and give the
style's fixture `tint: Hull`. When the model spawns, every keyed material is
replaced by the hull's top finish: the palette's top for the ship's role, or
the style's own top when the ship names no palette. A stripe or a fin then
matches the plate it stands on in every palette.

A fixture with `tint: Baked` keeps every colour of its model.

## Lint

Lint refuses a palette, and the load drops it with an error, when:

- a `top` or `wall` colour has a hue within 20 degrees of the key magenta
  (hue 300): a piece that missed its tint must still show.

A grey colour, with a saturation under 0.15, has no hue and passes the hue
check. Reds are allowed. Keep a red or a purple well clear of magenta, so a
missed tint still stands out on the hull.

Lint also refuses:

- a palette whose role `style` names a style that no visible content authors,
  its station style included;
- a fixture with `tint: Hull` whose model has no key colour, and a fixture
  with `tint: Baked` whose model has one: the first would never tint, and the
  second would show magenta;
- a catalog with fewer than 8 palettes.

A keyed piece that is spawned with no tint shows magenta. That is a bug to
report, not a look.

## Using a palette

A mod adds a palette by writing a new id, or recolours a base one by reusing
its id. Generated ships pick from the whole merged catalog, so a new palette
can change which palette a civilization selects. Editing the catalog does
not itself block Load; the save must still resolve its references and pass
validation. See [Saved worlds](../mod-files/#saved-worlds).

A [ship](../ships/) declaration names no palette. Its spawn, start role or
faction names the style it wears, and it wears that style's own palette.
