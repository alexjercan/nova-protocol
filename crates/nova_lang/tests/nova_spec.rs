//! Integration tests pinning the v5 `.nova` modding language grammar,
//! pretty-printer round-trip fidelity, semantic compiler, derived indexes,
//! runtime pricing/advancement math, and fail-loud diagnostics.

use std::collections::{BTreeMap, BTreeSet};

use nova_lang::prelude::*;

const BASE_CONSTS_NOVA: &str = r#"
mod "base"

consts pricing {
  labor_rate_per_sec = 0.5
  bid_ask_spread = 0.08
  scarcity_curve = 0.8
  empty_stock_buffer = 0.25
  price_mult_range = 0.4..2.5
}

consts salvage {
  default_strip_yield = 0.5
}

consts cargo {
  hull_section_cargo_g = 100000
  canister_max_mass_g = 1000000
  credits_adv_scale = 1 + 3 * adv
  item_qty_adv_scale = 1 + 1 * adv
}

hull_repair * {
  item = base/iron_plate
  health = 35
  duration = 2s
}
"#;

const BASE_ITEMS_NOVA: &str = r#"
mod "base"

item base/iron_ore {
  name = "Iron Ore"
  description = "Unrefined ferric asteroid rock."
  category = material
  mass_g = 500
  target_price_cr = 18
}

item base/carbon {
  name = "Carbon"
  description = "Graphite and hydrocarbon dust."
  category = material
  mass_g = 400
  target_price_cr = 22
}

item base/iron_plate {
  name = "Iron Plate"
  description = "Rolled structural iron sheet."
  category = parts
  mass_g = 900
}

item base/steel {
  name = "Steel"
  description = "Alloyed iron-carbon hull plate."
  category = parts
  mass_g = 1100
}

item base/thruster_nozzle {
  name = "Thruster Nozzle"
  description = "Reaction-chamber bell forged from steel."
  category = parts
  mass_g = 4500
}

item base/research_pack {
  name = "Research Pack"
  description = "Standardized engineering telemetry cartridge."
  category = material
  mass_g = 1500
}

item base/repair_kit {
  name = "Repair Kit"
  description = "Emergency nanite hull patch."
  category = material
  mass_g = 2000
  target_price_cr = 120
}

item base/ammo_slug {
  name = "Autocannon Slug"
  description = "Tungsten-jacketed ballistic round."
  category = ammo
  mass_g = 150
  target_price_cr = 8
}
"#;

const BASE_SECTIONS_NOVA: &str = r#"
mod "base"

section base/hull {
  name = "Hull"
  description = "Reinforced structural cargo frame."
  integrity = 100
  density = 1.0
  collider = cuboid(1, 1, 1)
  link_points = all_six_faces()
  kind = hull()
}

section base/controller {
  name = "Flight Controller"
  description = "Avionics core and reaction wheel."
  integrity = 90
  density = 1.1
  collider = cuboid(1, 1, 1)
  link_points = all_six_faces()
  kind = controller(torque = 18, steering_lag = 0.5s)
}

section base/thruster {
  name = "Main Thruster"
  description = "Chemical reaction engine."
  integrity = 80
  density = 1.2
  collider = cylinder(radius = 0.45, height = 1.0)
  link_points = [
    socket(id = "positive_y", pos = (0, 0.5, 0), normal = (0, 1, 0)),
  ]
  strip_yield = 0.6
  strip_keep = base/thruster_nozzle
  kind = thruster(magnitude = 25)
}

section base/docking {
  name = "Docking Collar"
  description = "Standard magnetic clamp."
  integrity = 85
  density = 1.0
  collider = cuboid(1, 1, 1)
  link_points = [
    socket(id = "negative_y", pos = (0, -0.5, 0), normal = (0, -1, 0)),
  ]
  kind = docking(
    capture_radius_m = 45,
    capture_angle_deg = 30,
    max_speed_mps = 5,
    max_angular_speed_deg_s = 20,
  )
}

section base/mining_laser {
  name = "Mining Laser"
  description = "Industrial rock cutter."
  integrity = 70
  density = 1.0
  collider = cuboid(1, 1, 1)
  link_points = [
    socket(id = "negative_y", pos = (0, -0.5, 0), normal = (0, -1, 0)),
  ]
  kind = mining(range_m = 180, pulse_interval = 0.5s, carve_radius_cells = 1.5)
}

section base/cargo_scoop {
  name = "Cargo Intake"
  description = "Tractor scoop for free-floating canisters."
  integrity = 75
  density = 0.9
  collider = cuboid(1, 1, 1)
  link_points = [
    socket(id = "negative_y", pos = (0, -0.5, 0), normal = (0, -1, 0)),
  ]
  kind = cargo_intake(
    reach_m = 90,
    pull_speed_mps = 30,
    capture_gap_m = 2,
    aperture_width_m = 8,
    aperture_height_m = 6,
    eject_speed_mps = 15,
  )
}

section base/turret {
  name = "Point-Defense Turret"
  description = "Gimbaled ballistic turret."
  integrity = 75
  density = 1.15
  collider = cuboid(1, 1, 1)
  link_points = [
    socket(id = "negative_y", pos = (0, -0.5, 0), normal = (0, -1, 0)),
  ]
  kind = turret(
    ammo = base/ammo_slug,
    muzzle_speed_mps = 1000,
    range_m = 600,
    damage = 4,
    damage_type = kinetic,
    magazine = limited(capacity = 500, reload = batch(delay = 3s, amount = 200)),
    pivots = [
      pivot(role = "yaw", speed_deg_s = 180),
      pivot(role = "pitch", speed_deg_s = 180, min_deg = -10, max_deg = 90),
    ],
    muzzles = [muzzle(id = "main", rpm = 240)],
  )
}
"#;

const BASE_RECIPES_NOVA: &str = r#"
mod "base"

recipe base/iron_plate {
  inputs {
    base/iron_ore = 2
  }
  outputs {
    item base/iron_plate = 1
  }
  duration = 6s
}

recipe base/steel {
  inputs {
    base/iron_plate = 1
    base/carbon = 1
  }
  outputs {
    item base/steel = 1
  }
  duration = 12s
}

recipe base/thruster_nozzle {
  inputs {
    base/steel = 2
  }
  outputs {
    item base/thruster_nozzle = 1
  }
  duration = 18s
}

recipe base/research_pack {
  inputs {
    base/steel = 1
    base/iron_plate = 1
  }
  outputs {
    item base/research_pack = 1
  }
  duration = 10s
}

recipe base/assemble_hull {
  inputs {
    base/iron_plate = 4
  }
  outputs {
    section base/hull = 1
  }
}

recipe base/assemble_thruster {
  inputs {
    base/thruster_nozzle = 1
    base/steel = 2
  }
  outputs {
    section base/thruster = 1
  }
}
"#;

const BASE_RESEARCH_NOVA: &str = r#"
mod "base"

research base/metallurgy {
  name = "Metallurgy"
  description = "Alloy steel plates for heavy ship construction."
  cost {
    10 x base/iron_plate duration 6s
  }
  effects = [
    unlock_recipe(base/steel),
  ]
}

research base/propulsion {
  name = "Propulsion"
  description = "Forge high-impulse thruster nozzles."
  needs = [base/metallurgy]
  cost {
    12 x base/research_pack duration 20s
  }
  effects = [
    unlock_recipe(base/thruster_nozzle),
    unlock_recipe(base/assemble_thruster),
  ]
}

research base/drive_tuning {
  name = "Drive Tuning"
  description = "Repeatable thruster efficiency tuning."
  needs = [base/propulsion]
  repeats = true
  repeat_scale = 1.0 + 0.5 * level
  cost {
    10 x base/research_pack duration 15s
  }
  effects = [
    mod_stat(thruster_magnitude, 5%),
  ]
}
"#;

const BASE_CARGO_EVENTS_NOVA: &str = r#"
mod "base"

cargo base/station_trade {
  credits = 15000..30000
  rolls = 1
  items = [
    { item = base/iron_ore, qty = 40..80 },
    { item = base/carbon, qty = 30..60 },
    { item = base/iron_plate, qty = 20..40 },
    { item = base/steel, qty = 10..20 },
    { item = base/repair_kit, qty = 4..8, weight = 10 },
  ]
}

cargo base/raider_hold {
  credits = 400..900
  rolls = 1
  items = [
    { item = base/ammo_slug, qty = 40..80 },
    { item = base/iron_plate, qty = 4..8, weight = 10 },
  ]
}

cargo base/ore_drop {
  items = [
    { item = base/iron_ore, qty = 4..8 },
  ]
}

asteroid base/iron_rock {
  kind = metal
}

world {
  on OnItemUsed {
    filter item(id = base/repair_kit)
    consume_item(base/repair_kit, 1)
    repair_section(target = most_damaged, amount = 40)
  }
}
world {
  on OnAsteroidMined {
    filter asteroid(id = base/iron_rock)
    spawn_canister(cargo = base/ore_drop)
  }
  on OnDestroyed {
    filter entity(type = ship)
    spawn_canister(cargo = entity.cargo)
  }
}
"#;

const BASE_WORLD_NOVA: &str = r##"
mod "base"

ship base/courier {
  name = "Courier"
  sections = [
    { id = "bridge", section = base/controller, pos = (0, 0, 0) },
    { id = "hold_1", section = base/hull, pos = (0, 0, 1) },
    { id = "hold_2", section = base/hull, pos = (0, 0, 2) },
    { id = "drive", section = base/thruster, pos = (0, 0, 3) },
    { id = "collar", section = base/docking, pos = (1, 0, 1) },
    { id = "scoop", section = base/cargo_scoop, pos = (-1, 0, 1) },
  ]
}

ship base/raider {
  name = "Raider"
  sections = [
    { id = "bridge", section = base/controller, pos = (0, 0, 0) },
    { id = "gun", section = base/turret, pos = (0, 1, 0) },
    { id = "drive", section = base/thruster, pos = (0, 0, 1) },
  ]
}

station base/outpost {
  name = "Frontier Outpost"
  sections = [
    { id = "core", section = base/controller, pos = (0, 0, 0) },
    { id = "bay", section = base/hull, pos = (0, 0, 1) },
    { id = "port_a", section = base/docking, pos = (1, 0, 1) },
  ]
}

faction_profile base/guild {
  name = "Miners Guild"
  roles {
    civilian = {
      colors = { top = ("#7a663d", 0.65, 0.35), wall = ("#3a352c", 0.8, 0.25) }
      style = base/industrial
      cargo = [base/raider_hold]
    }
    station = {
      colors = { top = ("#5c6d7a", 0.55, 0.45), wall = ("#2c353a", 0.75, 0.3) }
      style = base/industrial
      cargo = [base/station_trade]
    }
  }
}

job base/ore_delivery {
  name = "Ore Delivery"
  kind = delivery
  weight = 10
  player_filter = any
  items = [base/iron_ore]
  qty = 10..25
  reward_cr = round(qty * item_ask_cr * 1.35)
}

job base/first_station {
  name = "Claim First Station"
  kind = own_station
  weight = 0
  reward_cr = 5000
}

start_role base/prospector {
  name = "Prospector"
  icon = drill
  difficulty = 1
  description = "Start with a light courier and basic ore cargo."
  lore = "Independent belt driller with a paid-off hull."
  ship = base/courier
  style = base/industrial
  cargo {
    credits = 1800
    items = [
      { item = base/iron_plate, qty = 8 },
      { item = base/repair_kit, qty = 2 },
    ]
  }
  goal {
    title = "Establish Operations"
    steps = [ore = 3 x base/ore_delivery, station = 1 x base/first_station]
  }
  grants = [grant_research(base/metallurgy)]
}

encounter base/raider_ambush {
  weight = 5
  player_filter = armed
  kind = ambush(ship = base/raider, style = base/industrial, cargo = base/raider_hold)
}

scenario base/skirmish {
  name = "Belt Skirmish"
  description = "Test combat scenario."
  role = chapter
  cubemap = "skyboxes/belt.ktx2"
  world = void(interface = [inventory, hull])
  on OnStart once start {
    spawn_ship(id = "raider_1", ship = base/raider, style = base/industrial, cargo = base/raider_hold, pos = (200, 0, 0))
  }
  on OnDamage {
    filter entity(id = "raider_1"), expr(hp_fraction < 0.25)
    retreat(id = "raider_1")
  }
}
"##;

const FRONTIER_MOD_NOVA: &str = r#"
mod "frontier"

item frontier/ion_core {
  name = "Ion Core"
  description = "Electrostatic propellant core."
  category = parts
  mass_g = 3200
  target_price_cr = 420
}

section frontier/ion_thruster {
  name = "Ion Thruster"
  description = "High-efficiency electrostatic drive."
  integrity = 70
  density = 1.05
  collider = cylinder(radius = 0.4, height = 1.1)
  link_points = [
    socket(id = "positive_y", pos = (0, 0.55, 0), normal = (0, 1, 0)),
  ]
  kind = thruster(magnitude = 42)
}

recipe frontier/assemble_ion_thruster {
  inputs {
    frontier/ion_core = 1
    base/steel = 2
  }
  outputs {
    section frontier/ion_thruster = 1
  }
}

research frontier/ion_drives {
  name = "Ion Drives"
  description = "Electrostatic propulsion."
  needs = [base/propulsion]
  cost {
    10 x base/research_pack duration 20s
    4 x frontier/ion_core duration 30s
  }
  effects = [
    unlock_recipe(frontier/assemble_ion_thruster),
    unlock_recipe(base/thruster_nozzle),
  ]
}

hull_repair frontier/* {
  item = base/steel
  health = 30
  duration = 3s
}

hull_repair frontier/ion_thruster {
  item = frontier/ion_core
  health = 70
  duration = 4s
}
"#;

/// RON style declarations a package brings: `.nova` style references
/// resolve against them.
fn ron_styles(ids: &[&str]) -> Vec<ExternalDeclaration> {
    ids.iter()
        .map(|id| ExternalDeclaration {
            kind: DeclarationType::Style,
            id: (*id).to_string(),
        })
        .collect()
}

fn parse_files(sources: &[&str]) -> Vec<NovaFile> {
    sources
        .iter()
        .map(|src| parse_nova(src).unwrap_or_else(|e| panic!("parse failed: {e}\nSource:\n{src}")))
        .collect()
}

fn compile_base_and_frontier() -> CompiledWorld {
    let base = ModPackage {
        id: "base".to_string(),
        namespace: "base".to_string(),
        dependencies: vec![],
        external: ron_styles(&["base/industrial"]),
        files: parse_files(&[
            BASE_CONSTS_NOVA,
            BASE_ITEMS_NOVA,
            BASE_SECTIONS_NOVA,
            BASE_RECIPES_NOVA,
            BASE_RESEARCH_NOVA,
            BASE_CARGO_EVENTS_NOVA,
            BASE_WORLD_NOVA,
        ]),
    };
    let frontier = ModPackage {
        id: "frontier".to_string(),
        namespace: "frontier".to_string(),
        dependencies: vec!["base".to_string()],
        external: Vec::new(),
        files: parse_files(&[FRONTIER_MOD_NOVA]),
    };
    compile_world(&[base, frontier]).unwrap_or_else(|errs| {
        panic!(
            "world compilation failed:\n{}",
            errs.iter()
                .map(|e| e.to_string())
                .collect::<Vec<_>>()
                .join("\n")
        )
    })
}

fn strip_spans_file(file: &NovaFile) -> NovaFile {
    let mut cloned = file.clone();
    let zero = Span {
        offset: 0,
        len: 0,
        line: 0,
        col: 0,
    };
    fn zero_call(c: &mut CallExpr, zero: Span) {
        c.span = zero;
        for a in &mut c.args {
            zero_val(&mut a.value, zero);
        }
    }
    fn zero_val(v: &mut CallArgValue, zero: Span) {
        match v {
            CallArgValue::Call(c) => zero_call(c, zero),
            CallArgValue::List(items) => {
                for i in items {
                    zero_val(i, zero);
                }
            }
            _ => {}
        }
    }
    fn zero_handler(h: &mut EventHandler, zero: Span) {
        h.span = zero;
        for f in &mut h.filters {
            zero_call(f, zero);
        }
        for a in &mut h.actions {
            zero_call(a, zero);
        }
    }
    if let Some(header) = &mut cloned.mod_header {
        header.span = zero;
    }
    for d in &mut cloned.decls {
        match d {
            Decl::Consts(_) => {}
            Decl::HullRepair(x) => x.span = zero,
            Decl::Item(x) => x.span = zero,
            Decl::Section(x) => x.span = zero,
            Decl::Recipe(x) => x.span = zero,
            Decl::Research(x) => {
                x.span = zero;
                for e in &mut x.effects {
                    zero_call(e, zero);
                }
            }
            Decl::Cargo(x) => x.span = zero,
            Decl::Asteroid(x) => x.span = zero,
            Decl::World(handlers) => {
                for handler in handlers {
                    zero_handler(handler, zero);
                }
            }
            Decl::FactionProfile(x) => x.span = zero,
            Decl::Ship(x) | Decl::Station(x) => x.span = zero,
            Decl::Job(x) => {
                x.span = zero;
                if let Some(pf) = &mut x.player_filter {
                    zero_val(pf, zero);
                }
            }
            Decl::StartRole(x) => {
                x.span = zero;
                for g in &mut x.grants {
                    zero_call(g, zero);
                }
            }
            Decl::Encounter(x) => {
                x.span = zero;
                zero_val(&mut x.player_filter, zero);
                zero_call(&mut x.kind, zero);
            }
            Decl::Scenario(x) => {
                x.span = zero;
                zero_call(&mut x.world, zero);
                for h in &mut x.handlers {
                    zero_handler(h, zero);
                }
            }
        }
    }
    cloned
}

#[test]
fn full_v5_world_parses_formats_round_trips_and_compiles() {
    let sources = [
        BASE_CONSTS_NOVA,
        BASE_ITEMS_NOVA,
        BASE_SECTIONS_NOVA,
        BASE_RECIPES_NOVA,
        BASE_RESEARCH_NOVA,
        BASE_CARGO_EVENTS_NOVA,
        BASE_WORLD_NOVA,
        FRONTIER_MOD_NOVA,
    ];
    for src in sources {
        let parsed = parse_nova(src).expect("initial parse");
        let formatted = format_nova(&parsed);
        let reparsed = parse_nova(&formatted)
            .unwrap_or_else(|e| panic!("round-trip parse failed: {e}\nFormatted:\n{formatted}"));
        assert_eq!(
            strip_spans_file(&parsed),
            strip_spans_file(&reparsed),
            "formatted output must round-trip to an identical AST:\n{formatted}"
        );
        let formatted_again = format_nova(&reparsed);
        assert_eq!(formatted, formatted_again, "formatter must be idempotent");
    }

    let world = compile_base_and_frontier();
    assert_eq!(world.items.len(), 9);
    assert_eq!(world.sections.len(), 8);
    assert_eq!(world.recipes.len(), 7);
    assert_eq!(world.research.len(), 4);
}

#[test]
fn anchor_prices_derive_from_unambiguous_single_output_recipes() {
    let world = compile_base_and_frontier();
    // iron_plate = round(2 * 18 + 6 * 0.5) = 39
    assert_eq!(
        world.anchor_prices.get(&SlashId::new("base/iron_plate")),
        Some(&39)
    );
    // steel = round(1 * 39 + 1 * 22 + 12 * 0.5) = 67
    assert_eq!(
        world.anchor_prices.get(&SlashId::new("base/steel")),
        Some(&67)
    );
    // thruster_nozzle = round(2 * 67 + 18 * 0.5) = 143
    assert_eq!(
        world
            .anchor_prices
            .get(&SlashId::new("base/thruster_nozzle")),
        Some(&143)
    );
    // research_pack = round(67 + 39 + 10 * 0.5) = 111
    assert_eq!(
        world.anchor_prices.get(&SlashId::new("base/research_pack")),
        Some(&111)
    );
    // Explicit target_price_cr is preserved verbatim
    assert_eq!(
        world.anchor_prices.get(&SlashId::new("base/iron_ore")),
        Some(&18)
    );
    assert_eq!(
        world.anchor_prices.get(&SlashId::new("frontier/ion_core")),
        Some(&420)
    );
}

/// Every item has a price, so the parser refuses the obsolete `craft_only`
/// key by name: content that still authors it fails loudly.
#[test]
fn an_item_with_the_removed_craft_only_key_fails_to_parse() {
    const PACK: &str = "  mass_g = 1500\n}";
    assert_eq!(BASE_ITEMS_NOVA.matches(PACK).count(), 1);
    let error =
        parse_nova(&BASE_ITEMS_NOVA.replace(PACK, "  mass_g = 1500\n  craft_only = true\n}"))
            .expect_err("`craft_only` must not parse");
    assert!(
        error
            .to_string()
            .contains("unknown `item` field `craft_only`"),
        "{error}"
    );
}

/// A section authors its hit point pool as `integrity`. The old key `health`
/// is refused by name, and the formatter writes only the new key.
#[test]
fn a_section_authors_integrity_and_refuses_the_old_health_key() {
    const POOL: &str = "  integrity = 100\n";
    assert_eq!(BASE_SECTIONS_NOVA.matches(POOL).count(), 1);
    let formatted = format_nova(&parse_nova(BASE_SECTIONS_NOVA).expect("parses"));
    assert!(formatted.contains(POOL), "{formatted}");
    assert!(!formatted.contains("\n  health = "), "{formatted}");

    let error = parse_nova(&BASE_SECTIONS_NOVA.replace(POOL, "  health = 100\n"))
        .expect_err("`health` must not parse");
    assert!(
        error
            .to_string()
            .contains("unknown `section` field `health`"),
        "{error}"
    );
}

/// A ship states that it is a prop, and the formatter writes the field only
/// then.
#[test]
fn a_prop_ship_round_trips_and_a_plain_ship_writes_no_prop_field() {
    let source = |field: &str| {
        format!(
            "mod \"base\"\n\nship base/post {{\n  name = \"Post\"\n{field}  \
             sections = [\n    {{ id = \"post\", section = base/light_hull_section, pos = (0, 0, \
             0) }},\n  ]\n}}\n"
        )
    };
    let prop = format_nova(&parse_nova(&source("  prop = true\n")).expect("parses"));
    assert!(prop.contains("\n  prop = true\n"), "{prop}");
    assert_eq!(format_nova(&parse_nova(&prop).expect("parses again")), prop);

    let plain = format_nova(&parse_nova(&source("")).expect("parses"));
    assert!(!plain.contains("prop"), "{plain}");
}

#[test]
fn two_sockets_with_one_id_in_a_section_are_refused() {
    let doubled = BASE_SECTIONS_NOVA.replace(
        r#"socket(id = "positive_y", pos = (0, 0.5, 0), normal = (0, 1, 0)),"#,
        r#"socket(id = "positive_y", pos = (0, 0.5, 0), normal = (0, 1, 0)),
    socket(id = "positive_y", pos = (0, -0.5, 0), normal = (0, -1, 0)),"#,
    );
    assert_ne!(doubled, BASE_SECTIONS_NOVA);
    let base = ModPackage {
        id: "base".to_string(),
        namespace: "base".to_string(),
        dependencies: vec![],
        external: ron_styles(&["base/industrial"]),
        files: parse_files(&[
            BASE_CONSTS_NOVA,
            BASE_ITEMS_NOVA,
            &doubled,
            BASE_RECIPES_NOVA,
            BASE_RESEARCH_NOVA,
            BASE_CARGO_EVENTS_NOVA,
            BASE_WORLD_NOVA,
        ]),
    };
    let errors = compile_world(&[base]).expect_err("refused");
    let codes: Vec<_> = errors.iter().map(|error| error.code).collect();
    assert_eq!(codes, ["duplicate_socket_id"], "{errors:?}");
    assert!(errors[0].to_string().contains("positive_y"));
}

#[test]
fn a_socket_without_an_id_fails_to_parse() {
    let error = parse_nova(&BASE_SECTIONS_NOVA.replace(r#"id = "positive_y", "#, ""))
        .expect_err("an unnamed socket must not parse");
    assert!(
        error.to_string().contains("non-empty string `id`"),
        "{error}"
    );
}

#[test]
fn research_advancement_derives_from_dag_depth() {
    let world = compile_base_and_frontier();

    // Normalized DAG advancement in [0.0, 1.0]
    assert_eq!(
        world.research_advancement[&SlashId::new("base/metallurgy")],
        0.0
    );
    assert_eq!(
        world.research_advancement[&SlashId::new("base/propulsion")],
        0.5
    );
    assert_eq!(
        world.research_advancement[&SlashId::new("base/drive_tuning")],
        1.0
    );
    assert_eq!(
        world.research_advancement[&SlashId::new("frontier/ion_drives")],
        1.0
    );
}

#[test]
fn item_recipes_require_strictly_positive_duration_while_section_recipes_forbid_it() {
    let world = compile_base_and_frontier();
    assert!(world.recipes[&SlashId::new("base/assemble_hull")]
        .duration_secs
        .is_none());
    assert_eq!(
        world.recipes[&SlashId::new("base/iron_plate")].duration_secs,
        Some(6.0)
    );

    let compile = |recipe_block: &str| {
        let src = format!(
            r#"
mod "base"
item base/ore {{
  name = "Ore"
  description = "Raw ore"
  category = material
  mass_g = 100
  target_price_cr = 10
}}
item base/plate {{
  name = "Plate"
  description = "Plate"
  category = material
  mass_g = 100
  target_price_cr = 20
}}
section base/hull {{
  name = "Hull"
  description = "Hull"
  integrity = 100
  density = 1.0
  collider = cuboid(1, 1, 1)
  link_points = all_six_faces()
  kind = hull()
}}
{recipe_block}
"#
        );
        compile_world(&[ModPackage {
            id: "base".to_string(),
            namespace: "base".to_string(),
            dependencies: vec![],
            external: Vec::new(),
            files: parse_files(&[src.as_str()]),
        }])
    };

    // Positive item recipe duration compiles.
    compile(
        r#"recipe base/make_plate { inputs { base/ore = 1 }, outputs { item base/plate = 1 }, duration = 0.5s }"#,
    )
    .expect("positive item recipe duration compiles");

    // Zero or omitted item recipe duration is rejected with invalid_duration.
    for (label, block) in [
        (
            "zero duration",
            r#"recipe base/make_plate { inputs { base/ore = 1 }, outputs { item base/plate = 1 }, duration = 0s }"#,
        ),
        (
            "omitted duration",
            r#"recipe base/make_plate { inputs { base/ore = 1 }, outputs { item base/plate = 1 } }"#,
        ),
    ] {
        let errs = compile(block).expect_err(label);
        assert!(
            errs.iter().any(|e| e.code == "invalid_duration"),
            "{label}: expected invalid_duration, got {errs:?}"
        );
    }

    // Section recipe rules are unchanged: untimed compiles, timed fails with timed_section_recipe.
    compile(
        r#"recipe base/assemble_hull { inputs { base/plate = 1 }, outputs { section base/hull = 1 } }"#,
    )
    .expect("untimed section recipe compiles");

    let errs = compile(
        r#"recipe base/assemble_hull { inputs { base/plate = 1 }, outputs { section base/hull = 1 }, duration = 0s }"#,
    )
    .expect_err("timed section recipe must fail");
    assert!(
        errs.iter().any(|e| e.code == "timed_section_recipe"),
        "expected timed_section_recipe, got {errs:?}"
    );
}

#[test]
fn usable_items_derive_from_global_on_item_used() {
    let world = compile_base_and_frontier();
    assert!(world
        .world_rules
        .item_uses
        .contains_key(&SlashId::new("base/repair_kit")));
    assert!(!world
        .world_rules
        .item_uses
        .contains_key(&SlashId::new("base/iron_ore")));
    assert!(!world
        .world_rules
        .item_uses
        .contains_key(&SlashId::new("base/steel")));
}

#[test]
fn item_use_rules_keep_the_later_packages_winner_and_refuse_invalid_repairs() {
    use nova_lang::compile::RepairOnUse;

    let pack = |id: &str, text: &str| ModPackage {
        id: id.into(),
        namespace: id.into(),
        dependencies: if id == "base" {
            vec![]
        } else {
            vec!["base".into()]
        },
        files: vec![parse_nova(text).expect("repair fixture parses")],
        external: vec![],
    };
    let rule = r#"world {
  on OnItemUsed {
    filter item(id = base/kit)
    repair_section(target = most_damaged, health = 40)
  }
}"#;
    let base = pack(
        "base",
        &format!("item base/kit {{ name = \"Kit\", description = \"Repair stock\", category = repair, mass_g = 100, target_price_cr = 10 }}\n{rule}"),
    );
    let baseline = compile_world(std::slice::from_ref(&base)).expect("base rule compiles");
    assert_eq!(
        baseline.world_rules.item_uses["base/kit"],
        RepairOnUse {
            health: 40.0,
            duration_secs: 1.0
        }
    );
    let later = rule.replace("health = 40", "health = 80, duration = 60s");
    let compiled = compile_world(&[base.clone(), pack("later", &later)]).expect("dependent wins");
    assert_eq!(
        compiled.world_rules.item_uses["base/kit"],
        RepairOnUse {
            health: 80.0,
            duration_secs: 60.0
        }
    );
    assert_eq!(compiled.global_events.len(), 2);
    assert_eq!(compiled.global_event_source(0).package, "base");
    assert_eq!(compiled.global_event_source(1).package, "later");
    for (text, code) in [
        (format!("{later}\n{later}"), "duplicate_item_use"),
        (later.replace("60s", "61s"), "unsupported_global_action"),
    ] {
        let errors = compile_world(&[base.clone(), pack("later", &text)]).unwrap_err();
        assert_eq!(errors.len(), 1, "{errors:?}");
        assert_eq!(errors[0].code, code);
        assert_eq!(errors[0].location().package, "later");
    }
}

#[test]
fn a_world_block_accepts_only_handlers_and_root_on_is_refused() {
    let root = parse_nova("\non OnDestroyed {}\n").unwrap_err();
    assert_eq!((root.span.line, root.span.col), (2, 1));
    assert!(root.message.contains("root-level `on`"));
    let body = parse_nova("world {\n  asteroid demo/rock { kind = rock }\n}").unwrap_err();
    assert_eq!((body.span.line, body.span.col), (2, 3));
    assert!(body.message.contains("only `on` handlers"));
}

#[test]
fn a_session_scenario_refuses_overlapping_world_rules_but_keeps_disjoint_rules() {
    let source = r#"
item demo/kit { name = "Kit", description = "Repair stock", category = repair, mass_g = 100, target_price_cr = 1 }
item demo/spare { name = "Spare", description = "Repair stock", category = repair, mass_g = 100, target_price_cr = 1 }
asteroid demo/rock { kind = rock }
asteroid demo/other { kind = rock }
cargo demo/drop { items = [{ item = demo/kit, qty = 1 }] }
world {
  on OnAsteroidMined {
    filter asteroid(id = demo/rock)
    spawn_canister(cargo = demo/drop)
  }
  on OnItemUsed {
    filter item(id = demo/kit)
    repair_section(target = most_damaged, health = 1, duration = 1s)
  }
  on OnDestroyed {
    filter entity(type = ship, id = "hauler")
    spawn_canister(cargo = entity.cargo)
  }
}
scenario demo/range {
  name = "Range"
  description = "Scope fixture."
  role = chapter
  cubemap = "skyboxes/test.ktx2"
  world = WORLD_SHAPE
  on OnAsteroidMined {
    ROCK_FILTER
    spawn_canister(cargo = demo/drop)
  }
  on OnItemUsed {
    filter item(id = LOCAL_KIT)
    repair_section(target = most_damaged, health = 2, duration = 1s)
  }
  on OnDestroyed {
    filter entity(type = ship, id = "LOCAL_SHIP")
    spawn_canister(cargo = entity.cargo)
  }
}
"#;
    let compile = |shape: &str, rock: &str, kit: &str, ship: &str| {
        let source = source
            .replace("WORLD_SHAPE", shape)
            .replace("ROCK_FILTER", rock)
            .replace("LOCAL_KIT", kit)
            .replace("LOCAL_SHIP", ship);
        compile_world(&[package("demo", &[], &[&source])])
    };
    let wildcard = "";
    let session = "generated(seed = none, bounds = none, extent = unbounded)";
    let errors = compile(session, wildcard, "demo/kit", "hauler").unwrap_err();
    assert_eq!(errors.len(), 3, "{errors:?}");
    for (error, event) in errors
        .iter()
        .zip(["OnAsteroidMined", "OnItemUsed", "OnDestroyed"])
    {
        assert_eq!(error.code, "scope_overlap");
        assert_eq!(error.location().package, "demo");
        assert!(error.message.contains(event) && error.message.contains("`world` handler"));
    }
    for shape in [
        "void(interface = [])",
        "generated(seed = 42, bounds = none, extent = unbounded)",
    ] {
        let world = compile(shape, wildcard, "demo/kit", "hauler").unwrap();
        let rules = world.engine_rules("demo/range", false);
        assert_eq!(rules.item_uses["demo/kit"].health, 2.0);
        assert_eq!(rules.asteroid_drops.len(), 1);
        assert!(rules.asteroid_drops[0].0.is_none());
    }
    let world = compile(
        session,
        "filter asteroid(id = demo/other)",
        "demo/spare",
        "scout",
    )
    .unwrap();
    let rules = world.engine_rules("demo/range", true);
    assert_eq!(rules.item_uses.len(), 2);
    assert_eq!(
        rules
            .asteroid_drops
            .iter()
            .map(|(id, _)| id.as_ref().unwrap().as_str())
            .collect::<Vec<_>>(),
        ["demo/rock", "demo/other"]
    );
    assert_eq!(rules.wreck_drops.len(), 2);
}

/// A dispatched `OnItemUsed` or `OnAsteroidMined` beside the engine form
/// runs in the dispatcher and changes nothing the engine form decides: the
/// usable items and the asteroid's cargo tables stay the engine form's own.
#[test]
fn dispatched_use_and_mined_handlers_ride_beside_the_engine_forms() {
    let mut files = parse_files(&[
        BASE_CONSTS_NOVA,
        BASE_ITEMS_NOVA,
        BASE_SECTIONS_NOVA,
        BASE_RECIPES_NOVA,
        BASE_RESEARCH_NOVA,
        BASE_CARGO_EVENTS_NOVA,
        BASE_WORLD_NOVA,
    ]);
    files.push(
        parse_nova(
            r#"
world {
  on OnItemUsed once base/first_patch {
    filter item(id = base/repair_kit)
    narrative_cue(text = "Patched.")
  }
  on OnAsteroidMined {
    filter asteroid(id = base/iron_rock)
    objective(id = "cut", text = "Cut the rock.")
  }
}
world {
  on OnAsteroidMined {
    narrative_cue(text = "Any rock.")
  }
}
"#,
        )
        .expect("the handlers parse"),
    );
    let world = compile_world(&[ModPackage {
        id: "base".to_string(),
        namespace: "base".to_string(),
        dependencies: vec![],
        external: ron_styles(&["base/industrial"]),
        files,
    }])
    .expect("dispatched use and mined handlers compile");

    let runners: Vec<_> = world
        .global_events
        .iter()
        .filter(|handler| matches!(handler.event.as_str(), "OnItemUsed" | "OnAsteroidMined"))
        .map(|handler| (handler.event.as_str(), global_handler_runner(handler)))
        .collect();
    assert_eq!(
        runners,
        [
            ("OnItemUsed", GlobalHandlerRunnerType::Engine),
            ("OnAsteroidMined", GlobalHandlerRunnerType::Engine),
            ("OnItemUsed", GlobalHandlerRunnerType::Dispatcher),
            ("OnAsteroidMined", GlobalHandlerRunnerType::Dispatcher),
            ("OnAsteroidMined", GlobalHandlerRunnerType::Dispatcher),
        ]
    );
    let ordered: Vec<_> = world
        .global_events
        .iter()
        .map(|handler| handler.actions[0].name.as_str())
        .collect();
    assert_eq!(
        ordered,
        [
            "consume_item",
            "spawn_canister",
            "spawn_canister",
            "narrative_cue",
            "objective",
            "narrative_cue"
        ]
    );
    assert_eq!(
        world
            .world_rules
            .item_uses
            .keys()
            .cloned()
            .collect::<BTreeSet<_>>(),
        BTreeSet::from([SlashId::new("base/repair_kit")])
    );
}

#[test]
fn scarcity_pricing_quotes_stay_bounded_with_bid_below_ask() {
    let world = compile_base_and_frontier();
    let plate = SlashId::new("base/iron_plate");
    let anchor = world.anchor_prices[&plate];

    let eq = quote_price_with_consts(anchor, 30.0, 30.0, &world.pricing);
    assert_eq!(eq.anchor_cr, 39);
    assert!((eq.multiplier - 1.0).abs() < 1e-9);
    assert!(eq.ask_cr > eq.bid_cr);

    let scarce = quote_price_with_consts(anchor, 0.0, 30.0, &world.pricing);
    let surplus = quote_price_with_consts(anchor, 120.0, 30.0, &world.pricing);
    assert!(scarce.ask_cr > eq.ask_cr);
    assert!(surplus.ask_cr < eq.ask_cr);
    assert!(scarce.multiplier <= 2.5 + 1e-9);
    assert!(surplus.multiplier >= 0.4 - 1e-9);
}

fn widget(header: &str, name: &str) -> String {
    format!(
        r#"
mod "{header}"
item shared/widget {{
  name = "{name}"
  description = "A widget"
  category = material
  mass_g = 100
  target_price_cr = 10
}}
"#
    )
}

fn package(id: &str, dependencies: &[&str], sources: &[&str]) -> ModPackage {
    ModPackage {
        id: id.to_owned(),
        namespace: id.to_owned(),
        dependencies: dependencies.iter().map(|dep| (*dep).to_owned()).collect(),
        external: Vec::new(),
        files: parse_files(sources),
    }
}

fn error_codes(packages: &[ModPackage]) -> Vec<&'static str> {
    compile_world(packages)
        .expect_err("the world must refuse")
        .iter()
        .map(|error| error.code)
        .collect()
}

#[test]
fn unrelated_mod_id_collision_fails_while_dependency_override_succeeds() {
    let shared = package("shared", &[], &[&widget("shared", "Widget")]);
    let item_a = widget("mod_a", "Widget A");
    let item_b = widget("mod_b", "Widget B");
    let pkg_a = package("mod_a", &["shared"], &[&item_a]);

    // Two overrides from mods that do not depend on each other compete.
    let pkg_b_unrelated = package("mod_b", &["shared"], &[&item_b]);
    assert_eq!(
        error_codes(&[shared.clone(), pkg_a.clone(), pkg_b_unrelated]),
        ["id_collision"]
    );

    // A dependency chain orders them: the dependent wins.
    let pkg_b_dep = package("mod_b", &["mod_a"], &[&item_b]);
    let merged = compile_world(&[shared, pkg_a, pkg_b_dep])
        .expect("override along a transitive dependency must succeed");
    assert_eq!(
        merged.items[&SlashId::new("shared/widget")].name,
        "Widget B"
    );
}

#[test]
fn a_declaration_outside_the_mod_namespace_must_override_a_dependency_declaration() {
    let shared = package("shared", &[], &[&widget("shared", "Widget")]);
    let overlay = widget("overlay", "Overlay");

    // A namespace that is not the mod and not a dependency.
    assert_eq!(
        error_codes(&[shared.clone(), package("overlay", &[], &[&overlay])]),
        ["foreign_namespace"]
    );
    assert_eq!(
        error_codes(&[package("overlay", &[], &[&overlay])]),
        ["foreign_namespace"]
    );

    // A dependency namespace without the target id.
    let ghost = overlay.replace("shared/widget", "shared/ghost");
    assert_eq!(
        error_codes(&[shared.clone(), package("overlay", &["shared"], &[&ghost])]),
        ["missing_override_target"]
    );

    // A dependency id of another kind.
    let as_cargo = r#"
mod "overlay"
cargo shared/widget {
  credits = 0..10
  rolls = 1
  items = [{ item = shared/widget, qty = 1..2 }]
}
"#;
    let codes = error_codes(&[shared, package("overlay", &["shared"], &[as_cargo])]);
    assert_eq!(codes, ["wrong_override_kind"]);
}

#[test]
fn an_override_targets_external_declarations_of_the_namespace_owner() {
    let target = |kind, id: &str| ExternalDeclaration {
        kind,
        id: id.to_owned(),
    };
    let base = ModPackage {
        id: "base".to_owned(),
        namespace: "base".to_owned(),
        dependencies: Vec::new(),
        external: vec![
            target(DeclarationType::Item, "base/widget"),
            target(DeclarationType::Section, "base/hull"),
            // A bare transitional id and a foreign id are not base targets.
            target(DeclarationType::Item, "gadget"),
            target(DeclarationType::Item, "other/thing"),
        ],
        files: Vec::new(),
    };
    // A RON-only mod between them still carries the dependency.
    let middle = package("middle", &["base"], &[]);
    let overlay = |id: &str| {
        let source = widget("overlay", "Overlay").replace("shared/widget", id);
        package("overlay", &["middle"], &[&source])
    };

    let world = compile_world(&[base.clone(), middle.clone(), overlay("base/widget")])
        .expect("an override of an external dependency item compiles");
    assert_eq!(world.items[&SlashId::new("base/widget")].name, "Overlay");

    assert_eq!(
        error_codes(&[base.clone(), middle.clone(), overlay("base/hull")]),
        ["wrong_override_kind"]
    );
    assert_eq!(
        error_codes(&[base.clone(), middle.clone(), overlay("base/gadget")]),
        ["missing_override_target"]
    );
    assert_eq!(
        error_codes(&[base, middle, overlay("other/thing")]),
        ["foreign_namespace"]
    );
}

#[test]
fn a_mod_header_that_names_another_mod_fails_loudly() {
    let source = widget("mod_b", "Widget").replace("shared/widget", "mod_a/widget");
    let errors = compile_world(&[package("mod_a", &[], &[&source])])
        .expect_err("the header names another mod");
    assert_eq!(
        errors.iter().map(|error| error.code).collect::<Vec<_>>(),
        ["mod_header_mismatch"]
    );
    let location = errors[0].location();
    assert_eq!(
        (location.package.as_str(), location.span.line),
        ("mod_a", 2)
    );
}

#[test]
fn duplicate_id_in_same_mod_fails_loudly() {
    let src = r#"
mod "base"
item base/dup {
  name = "First"
  description = "A"
  category = material
  mass_g = 100
}
item base/dup {
  name = "Second"
  description = "B"
  category = material
  mass_g = 100
}
"#;
    let pkg = ModPackage {
        id: "base".to_string(),
        namespace: "base".to_string(),
        dependencies: vec![],
        external: Vec::new(),
        files: parse_files(&[src]),
    };
    let errs = compile_world(&[pkg]).expect_err("duplicate id must fail");
    assert!(
        errs.iter().any(|e| e.code == "duplicate_id"),
        "got {errs:?}"
    );
}

#[test]
fn an_item_with_two_recipes_and_no_price_fails_loudly() {
    let src = r##"
mod "base"
item base/ore {
  name = "Ore"
  description = "Raw"
  category = material
  mass_g = 500
  target_price_cr = 10
}
item base/alloy {
  name = "Alloy"
  description = "Two recipes, no explicit target_price_cr"
  category = material
  mass_g = 500
}
recipe base/alloy_a {
  inputs { base/ore = 2 }
  outputs { item base/alloy = 1 }
  duration = 4s
}
recipe base/alloy_b {
  inputs { base/ore = 3 }
  outputs { item base/alloy = 1 }
  duration = 4s
}
cargo base/market {
  items = [{ item = base/alloy, qty = 5..10 }]
}
section base/core {
  name = "Core"
  description = "Core"
  integrity = 100
  density = 1.0
  collider = cuboid(1, 1, 1)
  link_points = all_six_faces()
  kind = controller(torque = 10, steering_lag = 0.5s)
}
section base/port {
  name = "Port"
  description = "Port"
  integrity = 100
  density = 1.0
  collider = cuboid(1, 1, 1)
  link_points = all_six_faces()
  kind = docking(capture_radius_m = 40, capture_angle_deg = 30, max_speed_mps = 5, max_angular_speed_deg_s = 20)
}
station base/st {
  name = "Station"
  sections = [
    { id = "c", section = base/core, pos = (0, 0, 0) },
    { id = "p", section = base/port, pos = (1, 0, 0) },
  ]
}
faction_profile base/f {
  name = "F"
  roles {
    station = {
      colors = { top = ("#aaaaaa", 0.5, 0.5), wall = ("#444444", 0.7, 0.2) }
      style = base/s
      cargo = [base/market]
    }
  }
}
"##;
    let pkg = ModPackage {
        id: "base".to_string(),
        namespace: "base".to_string(),
        dependencies: vec![],
        external: ron_styles(&["base/s"]),
        files: parse_files(&[src]),
    };
    let errs = compile_world(&[pkg]).expect_err("an ambiguous unpriced item must fail");
    let unpriced: Vec<_> = errs.iter().filter(|e| e.code == "unpriced_item").collect();
    assert_eq!(unpriced.len(), 1, "{errs:?}");
    assert!(unpriced[0].to_string().contains("base/alloy"), "{errs:?}");
}

#[test]
fn an_item_with_no_price_and_no_recipe_is_refused() {
    let src = r#"
mod "base"
item base/plate {
  name = "Plate"
  description = "Structural plate."
  category = parts
  mass_g = 900
}
section base/hull {
  name = "Hull"
  description = "Hull"
  integrity = 100
  density = 1.0
  collider = cuboid(1, 1, 1)
  link_points = all_six_faces()
  kind = hull()
}
recipe base/assemble_hull {
  inputs { base/plate = 2 }
  outputs { section base/hull = 1 }
}
"#;
    let compile = |src: &str| {
        compile_world(&[ModPackage {
            id: "base".to_string(),
            namespace: "base".to_string(),
            dependencies: vec![],
            external: Vec::new(),
            files: parse_files(&[src]),
        }])
    };
    let errors = compile(src).expect_err("an unpriced item must be refused");
    assert!(
        errors.iter().any(|e| e.code == "unpriced_item"),
        "{errors:?}"
    );
    let priced = src.replace("mass_g = 900", "mass_g = 900\n  target_price_cr = 15");
    compile(&priced).expect("a priced item permits the same assembly recipe");
}

#[test]
fn station_blueprint_invariants_reject_thrusters_and_missing_core_or_docking() {
    let src = r#"
mod "base"
section base/hull {
  name = "Hull"
  description = "Hull"
  integrity = 100
  density = 1.0
  collider = cuboid(1, 1, 1)
  link_points = all_six_faces()
  kind = hull()
}
section base/thruster {
  name = "Thruster"
  description = "Thruster"
  integrity = 80
  density = 1.0
  collider = cuboid(1, 1, 1)
  link_points = all_six_faces()
  kind = thruster(magnitude = 20)
}
station base/bad_station {
  name = "Bad Station"
  sections = [
    { id = "h", section = base/hull, pos = (0, 0, 0) },
    { id = "t", section = base/thruster, pos = (0, 0, 1) },
  ]
}
"#;
    let pkg = ModPackage {
        id: "base".to_string(),
        namespace: "base".to_string(),
        dependencies: vec![],
        external: Vec::new(),
        files: parse_files(&[src]),
    };
    let errs = compile_world(&[pkg]).expect_err("bad station must fail");
    let codes: BTreeSet<&str> = errs.iter().map(|e| e.code).collect();
    assert!(codes.contains("station_thruster"), "got {codes:?}");
    assert!(codes.contains("station_missing_docking"), "got {codes:?}");
    assert!(
        codes.contains("station_missing_controller"),
        "got {codes:?}"
    );
}

#[test]
fn start_role_cargo_over_hull_capacity_fails_loudly() {
    let src = r##"
mod "base"
item base/heavy_ingot {
  name = "Heavy Ingot"
  description = "Dense ingot"
  category = material
  mass_g = 60000
  target_price_cr = 100
}
section base/hull {
  name = "Hull"
  description = "Hull"
  integrity = 100
  density = 1.0
  collider = cuboid(1, 1, 1)
  link_points = all_six_faces()
  kind = hull()
}
section base/core {
  name = "Core"
  description = "Core"
  integrity = 100
  density = 1.0
  collider = cuboid(1, 1, 1)
  link_points = all_six_faces()
  kind = controller(torque = 10, steering_lag = 0.5s)
}
ship base/tiny {
  name = "Tiny"
  sections = [
    { id = "c", section = base/core, pos = (0, 0, 0) },
    { id = "h", section = base/hull, pos = (0, 0, 1) },
  ]
}
job base/j {
  name = "J"
  kind = own_station
  weight = 0
  reward_cr = 100
}
start_role base/overloaded {
  name = "Overloaded"
  icon = drill
  difficulty = 1
  description = "Too heavy"
  lore = "Too heavy"
  ship = base/tiny
  style = base/s
  cargo {
    credits = 500
    items = [{ item = base/heavy_ingot, qty = 2 }]
  }
  goal {
    title = "Goal"
    steps = [j = 1 x base/j]
  }
}
"##;
    let pkg = ModPackage {
        id: "base".to_string(),
        namespace: "base".to_string(),
        dependencies: vec![],
        external: ron_styles(&["base/s"]),
        files: parse_files(&[src]),
    };
    let errs = compile_world(&[pkg]).expect_err("overloaded starter cargo must fail");
    assert!(
        errs.iter().any(|e| e.code == "start_cargo_over_capacity"),
        "expected start_cargo_over_capacity, got {errs:?}"
    );
}

#[test]
fn a_raid_job_round_trips_and_cannot_post_on_a_board() {
    let source = r#"
mod "base"
job base/outlaw_raid {
  name = "Hulls taken"
  kind = raid_ships
  weight = 0
  reward_cr = count * 1000
}
"#;
    let package = |source: &str| ModPackage {
        id: "base".to_owned(),
        namespace: "base".to_owned(),
        dependencies: vec![],
        external: Vec::new(),
        files: parse_files(&[source]),
    };
    let formatted = format_nova(&parse_nova(source).unwrap());
    let compiled = compile_world(&[package(&formatted)]).expect("zero-weight raid job");
    let job = compiled.jobs.values().next().unwrap();
    assert_eq!(job.kind, JobKind::RaidShips);
    assert_eq!(job.weight, 0);
    let invalid = source.replace("weight = 0", "weight = 1");
    let errors = compile_world(&[package(&invalid)]).expect_err("milestone on board");
    assert!(errors
        .iter()
        .any(|error| error.code == "milestone_job_weight"));
}

#[test]
fn research_cycle_and_unreachable_lock_fail_loudly() {
    let cycle_src = r#"
mod "base"
item base/pack {
  name = "Pack"
  description = "Pack"
  category = material
  mass_g = 100
  target_price_cr = 10
}
research base/a {
  name = "A"
  description = "A"
  needs = [base/b]
  cost { 1 x base/pack duration 5s }
  effects = []
}
research base/b {
  name = "B"
  description = "B"
  needs = [base/a]
  cost { 1 x base/pack duration 5s }
  effects = []
}
"#;
    let errs = compile_world(&[ModPackage {
        id: "base".to_string(),
        namespace: "base".to_string(),
        dependencies: vec![],
        external: Vec::new(),
        files: parse_files(&[cycle_src]),
    }])
    .expect_err("research cycle must fail");
    assert!(
        errs.iter().any(|e| e.code == "research_cycle"),
        "expected research_cycle, got {errs:?}"
    );

    let lock_src = r#"
mod "base"
item base/ore {
  name = "Ore"
  description = "Ore"
  category = material
  mass_g = 100
  target_price_cr = 10
}
item base/secret_pack {
  name = "Secret Pack"
  description = "Deadlocked pack"
  category = material
  mass_g = 100
}
recipe base/make_secret {
  inputs { base/ore = 1 }
  outputs { item base/secret_pack = 1 }
  duration = 5s
}
research base/self_locked {
  name = "Self Locked"
  description = "Requires its own unlocked pack"
  cost { 1 x base/secret_pack duration 5s }
  effects = [unlock_recipe(base/make_secret)]
}
"#;
    let errs = compile_world(&[ModPackage {
        id: "base".to_string(),
        namespace: "base".to_string(),
        dependencies: vec![],
        external: Vec::new(),
        files: parse_files(&[lock_src]),
    }])
    .expect_err("self-locked research must fail");
    assert!(
        errs.iter().any(|e| e.code == "unreachable_lock"),
        "expected unreachable_lock, got {errs:?}"
    );
}

/// The compiler refuses every global event, filter, action or signature the
/// runtime does not run, and charges each refusal to the handler's own
/// declaration. `spawn_ship`, `spawn_station` and `spawn_asteroid` stay
/// refused in every global handler: one that fires twice would put one
/// scenario id on two objects.
#[test]
fn global_handlers_the_runtime_cannot_run_fail_at_their_declaration() {
    let cases = [
        (
            "on OnDocked {\n  narrative_cue(text = \"Docked.\")\n}",
            "unsupported_global_event",
            "does not run this event",
        ),
        (
            "on OnNeutralized {\n  spawn_canister(cargo = entity.cargo)\n}",
            "unsupported_global_action",
            "a dispatched global handler runs only",
        ),
        (
            "on OnDestroyed {\n  filter entity(type = ship)\n  spawn_ship(id = \"wreck\", ship = base/courier, style = base/industrial, controller = player, pos = (0, 0, 0))\n}",
            "unsupported_global_action",
            "a dispatched global handler runs only",
        ),
        (
            "on OnDestroyed {\n  filter entity(type = ship)\n  spawn_station(id = \"depot\", station = base/outpost, style = base/industrial, pos = (0, 0, 0))\n}",
            "unsupported_global_action",
            "a dispatched global handler runs only",
        ),
        (
            "on OnNeutralized {\n  filter entity(type = ship)\n  spawn_asteroid(id = \"rock\", asteroid = base/iron_rock, radius_m = 30, pos = (0, 0, 0))\n}",
            "unsupported_global_action",
            "a dispatched global handler runs only",
        ),
        (
            "on OnDestroyed {\n  filter timer(key = \"t\")\n  narrative_cue(text = \"Gone.\")\n}",
            "unsupported_global_filter",
            "filters on `entity(...)` or `id(...)`",
        ),
        (
            "on OnDamage {\n  filter entity(id = \"raider\"), expr(hp_fraction * 2 < 1)\n  narrative_cue(text = \"Breaking up.\")\n}",
            "unsupported_global_filter",
            "expects `hp_fraction <op> <number in 0..=1>`",
        ),
        (
            "on OnDamage {\n  filter entity(id = \"raider\"), expr(hp_fraction < 1.5)\n  narrative_cue(text = \"Breaking up.\")\n}",
            "unsupported_global_filter",
            "other than a number in 0..=1",
        ),
        (
            "on OnItemUsed {\n  filter item(id = base/steel)\n  repair_section(target = most_damaged)\n}",
            "unsupported_global_action",
            "needs exactly one positive `amount`",
        ),
        (
            "on OnItemUsed {\n  filter item(id = base/steel)\n  repair_section(target = all, amount = 10)\n}",
            "unsupported_global_action",
            "only `target = most_damaged`",
        ),
        (
            "on OnItemUsed {\n  filter item(id = base/steel)\n  consume_item(base/steel, 2)\n  repair_section(target = most_damaged, amount = 10)\n}",
            "unsupported_global_action",
            "exactly one of the filtered item",
        ),
        (
            "on OnItemUsed {\n  filter item(id = base/steel)\n  repair_section(target = most_damaged, amount = 10)\n  spawn_canister(cargo = base/ore_drop)\n}",
            "unsupported_global_action",
            "only `repair_section` and `consume_item`",
        ),
        (
            "on OnItemUsed {\n  repair_section(target = most_damaged, amount = 10)\n}",
            "unsupported_global_filter",
            "exactly one `filter item(id = <item>)`",
        ),
        (
            "on OnAsteroidMined once base/first_cut {\n  filter asteroid(id = base/iron_rock)\n  spawn_canister(cargo = base/ore_drop)\n}",
            "unsupported_global_once",
            "`once` is only run for dispatched global handlers",
        ),
        (
            "on OnAsteroidMined {\n  filter asteroid(id = base/iron_rock)\n  unlock_recipe(base/steel)\n}",
            "unsupported_global_action",
            "only `spawn_canister(cargo = <cargo table>)`",
        ),
        (
            "on OnDestroyed {\n  filter entity(type = ship)\n  spawn_canister(cargo = base/ore_drop)\n}",
            "unsupported_global_action",
            "only `spawn_canister(cargo = entity.cargo)`",
        ),
        (
            "on OnDamage {\n  filter entity(id = \"raider\"), expr(shield < 0.5)\n  destroy_ship(id = \"raider\")\n}",
            "unsupported_global_filter",
            "reads `shield`",
        ),
        (
            "on OnDamage {\n  filter entity(id = \"flagship\"), expr(hp_fraction < 0.5)\n  destroy_ship(id = \"escort\")\n}",
            "unsupported_global_action",
            "target `escort` must be the filtered ship `flagship`",
        ),
        (
            "on OnDamage {\n  filter entity(type = ship), expr(hp_fraction < 0.5)\n  destroy_ship(id = \"raider\")\n}",
            "unsupported_global_filter",
            "exactly one `entity(id = \"<ship>\")` filter",
        ),
        (
            "on OnDamage {\n  filter entity(type = ship)\n  retreat(id = \"raider\")\n}",
            "unsupported_global_action",
            "a dispatched global handler runs only",
        ),
        (
            "on OnItemUsed {\n  filter item(id = base/repair_kit)\n  consume_item(base/repair_kit, 1)\n  repair_section(target = most_damaged, amount = 40)\n  narrative_cue(text = \"Patched.\")\n}",
            "unsupported_global_action",
            "a dispatched action runs in its own handler",
        ),
        (
            "on OnAsteroidMined {\n  filter asteroid(id = base/iron_rock)\n  spawn_canister(cargo = base/ore_drop)\n  narrative_cue(text = \"Cut.\")\n}",
            "unsupported_global_action",
            "a dispatched action runs in its own handler",
        ),
        (
            "on OnItemUsed {\n  filter item(id = base/steel)\n  narrative_cue(text = \"Used.\")\n}",
            "unreachable_global_handler",
            "no engine `OnItemUsed` handler makes `base/steel` usable",
        ),
        (
            "on OnItemUsed {\n  filter item(id = base/nope)\n  narrative_cue(text = \"Used.\")\n}",
            "unknown_item",
            "names unknown item `base/nope`",
        ),
        (
            "on OnAsteroidMined {\n  filter asteroid(id = base/nope)\n  narrative_cue(text = \"Cut.\")\n}",
            "unknown_asteroid",
            "names unknown asteroid `base/nope`",
        ),
        (
            "on OnItemUsed {\n  filter item(id = base/repair_kit), item(id = base/steel)\n  narrative_cue(text = \"Used.\")\n}",
            "unsupported_global_filter",
            "at most one `item(...)` filter",
        ),
        (
            "on OnItemUsed {\n  filter item(base/repair_kit)\n  narrative_cue(text = \"Used.\")\n}",
            "unsupported_global_filter",
            "expects exactly `item(id = <item>)`",
        ),
        (
            "on OnAsteroidMined {\n  filter timer(key = \"t\")\n  narrative_cue(text = \"Cut.\")\n}",
            "unsupported_global_filter",
            "or `asteroid(id = ...)`",
        ),        (
            "on OnItemUsed once first_patch {\n  filter item(id = base/repair_kit)\n  narrative_cue(text = \"Used.\")\n}",
            "global_once_id_namespace",
            "a global handler id is `base/<name>`",
        ),
        (
            "on OnItemUsed once other/first_patch {\n  filter item(id = base/repair_kit)\n  narrative_cue(text = \"Used.\")\n}",
            "global_once_id_namespace",
            "a global handler id is `base/<name>`",
        ),
    ];
    for (handler, code, reason) in cases {
        let mut files = parse_files(&[
            BASE_CONSTS_NOVA,
            BASE_ITEMS_NOVA,
            BASE_SECTIONS_NOVA,
            BASE_RECIPES_NOVA,
            BASE_RESEARCH_NOVA,
            BASE_CARGO_EVENTS_NOVA,
            BASE_WORLD_NOVA,
        ]);
        let handler_file = files.len();
        files.push(parse_nova(&format!("world {{ {handler} }}")).expect("the handler parses"));
        let errs = compile_world(&[ModPackage {
            id: "base".to_string(),
            namespace: "base".to_string(),
            dependencies: vec![],
            external: ron_styles(&["base/industrial"]),
            files,
        }])
        .expect_err(handler);
        assert_eq!(errs.len(), 1, "{handler}: {errs:?}");
        let error = &errs[0];
        assert_eq!(error.code, code, "{handler}: {error}");
        assert!(error.message.contains(reason), "{handler}: {error}");
        assert_eq!(
            (error.location().file, error.location().span.line),
            (handler_file, 1),
            "{handler}: the refusal is charged to the handler"
        );
    }
}

/// A save names a spent global `once` handler by its id: two handlers of
/// one id fail at the second declaration, and a `once` with no id does not
/// parse.
#[test]
fn a_global_once_id_declared_twice_or_left_out_fails() {
    let handler = "world { on OnItemUsed once base/first_patch {\n  filter item(id = base/repair_kit)\n  narrative_cue(text = \"Used.\")\n} }\n";
    let mut files = parse_files(&[
        BASE_CONSTS_NOVA,
        BASE_ITEMS_NOVA,
        BASE_SECTIONS_NOVA,
        BASE_RECIPES_NOVA,
        BASE_RESEARCH_NOVA,
        BASE_CARGO_EVENTS_NOVA,
        BASE_WORLD_NOVA,
    ]);
    files.push(parse_nova(&handler.repeat(2)).expect("the handlers parse"));
    let errs = compile_world(&[ModPackage {
        id: "base".to_string(),
        namespace: "base".to_string(),
        dependencies: vec![],
        external: ron_styles(&["base/industrial"]),
        files,
    }])
    .expect_err("a doubled id");
    assert_eq!(
        errs.iter().map(|error| error.code).collect::<Vec<_>>(),
        ["duplicate_handler_id"],
        "{errs:?}"
    );
    assert_eq!(errs[0].location().span.line, 5, "{}", errs[0]);

    let missing = parse_nova(&handler.replace("once base/first_patch ", "once "))
        .expect_err("a `once` with no id must not parse");
    assert!(
        missing
            .to_string()
            .contains("`once` needs the handler's id"),
        "{missing}"
    );
}

/// The open world names civilizations from the seed and generates every
/// hull, so a `faction_profile` name pool or role blueprint list fails at the
/// profile's declaration instead of being dropped.
#[test]
fn faction_profile_pools_the_world_does_not_read_fail_at_their_declaration() {
    let cases = [
        (
            "faction_profile base/named {\n  name = \"Named\"\n  name_variants = [\"Ironhand Guild\"]\n  roles {\n  }\n}",
            "unsupported_name_variants",
            "`name_variants` is not supported yet",
        ),
        (
            "faction_profile base/built {\n  name = \"Built\"\n  roles {\n    civilian = {\n      colors = { top = (\"#7a663d\", 0.65, 0.35), wall = (\"#3a352c\", 0.8, 0.25) }\n      style = base/industrial\n      blueprints = [base/courier]\n      cargo = [base/raider_hold]\n    }\n  }\n}",
            "unsupported_blueprints",
            "role `civilian`: `blueprints` is not supported yet",
        ),
    ];
    for (profile, code, reason) in cases {
        let mut files = parse_files(&[
            BASE_CONSTS_NOVA,
            BASE_ITEMS_NOVA,
            BASE_SECTIONS_NOVA,
            BASE_RECIPES_NOVA,
            BASE_RESEARCH_NOVA,
            BASE_CARGO_EVENTS_NOVA,
            BASE_WORLD_NOVA,
        ]);
        let profile_file = files.len();
        files.push(parse_nova(profile).expect("the profile parses"));
        let errs = compile_world(&[ModPackage {
            id: "base".to_string(),
            namespace: "base".to_string(),
            dependencies: vec![],
            external: ron_styles(&["base/industrial"]),
            files,
        }])
        .expect_err(profile);
        assert_eq!(errs.len(), 1, "{profile}: {errs:?}");
        let error = &errs[0];
        assert_eq!(error.code, code, "{profile}: {error}");
        assert!(error.message.contains(reason), "{profile}: {error}");
        assert_eq!(
            (error.location().file, error.location().span.line),
            (profile_file, 1),
            "{profile}: the refusal is charged to the profile"
        );
    }
}

#[test]
fn unknown_cross_references_report_typed_errors() {
    let src = r#"
mod "base"
recipe base/bad_recipe {
  inputs { base/missing_item = 1 }
  outputs { section base/missing_section = 1 }
}
research base/bad_research {
  name = "Bad"
  description = "Bad"
  needs = [base/missing_research]
  cost { 1 x base/missing_item duration 5s }
  effects = [unlock_recipe(base/missing_recipe)]
}
start_role base/bad_role {
  name = "Bad"
  icon = drill
  difficulty = 1
  description = "Bad"
  lore = "Bad"
  ship = base/missing_ship
  style = base/missing_style
  cargo = base/missing_cargo
  goal {
    title = "Bad"
    steps = [missing = 1 x base/missing_job, missing = 1 x base/missing_job]
  }
}
"#;
    let errs = compile_world(&[ModPackage {
        id: "base".to_string(),
        namespace: "base".to_string(),
        dependencies: vec![],
        external: Vec::new(),
        files: parse_files(&[src]),
    }])
    .expect_err("dangling references must fail");
    let codes: BTreeSet<&str> = errs.iter().map(|e| e.code).collect();
    for expected in [
        "unknown_item",
        "unknown_section",
        "unknown_recipe",
        "unknown_research",
        "unknown_ship",
        "unknown_style",
        "unknown_cargo",
        "unknown_job",
        "duplicate_goal_step_id",
    ] {
        assert!(
            codes.contains(expected),
            "expected `{expected}` in {codes:?}"
        );
    }
}

#[test]
fn parser_rejects_removed_legacy_fields() {
    let legacy_cases = [
        (
            "stack on item",
            r#"item base/x { name = "X", description = "X", category = material, mass_g = 10, stack = 99 }"#,
        ),
        (
            "item without category",
            r#"item base/x { name = "X", description = "X", mass_g = 10 }"#,
        ),
        (
            "unknown item category",
            r#"item base/x { name = "X", description = "X", category = trade_good, mass_g = 10 }"#,
        ),
        (
            "tier on recipe",
            r#"recipe base/r { tier = 1, inputs { base/a = 1 }, outputs { item base/b = 1 } }"#,
        ),
        (
            "site on recipe",
            r#"recipe base/r { site = station, inputs { base/a = 1 }, outputs { item base/b = 1 } }"#,
        ),
        (
            "kept_port on station",
            r#"station base/s { name = "S", kept_port = "p", sections = [] }"#,
        ),
        (
            "style declaration",
            r##"style base/s { name = "S", palette { top = ("#aaaaaa", 0.5, 0.5), wall = ("#444444", 0.7, 0.2) } }"##,
        ),
        (
            "render_mesh on section",
            r#"section base/h { name = "H", description = "D", integrity = 1, density = 1, collider = cuboid(1, 1, 1), link_points = all_six_faces(), render_mesh = "m.glb", kind = hull() }"#,
        ),
        (
            "destroy_sound on section",
            r#"section base/h { name = "H", description = "D", integrity = 1, density = 1, collider = cuboid(1, 1, 1), link_points = all_six_faces(), destroy_sound = "s.ogg", kind = hull() }"#,
        ),
        (
            "section without collider",
            r#"section base/h { name = "H", description = "D", integrity = 1, density = 1, link_points = all_six_faces(), kind = hull() }"#,
        ),
        (
            "turret shorthand without arcs, damage or magazine",
            r#"section base/t { name = "T", description = "D", integrity = 1, density = 1, collider = cuboid(1, 1, 1), link_points = all_six_faces(), kind = turret(ammo = base/a, rpm = 240, range_m = 600) }"#,
        ),
        (
            "controller without steering_lag",
            r#"section base/c { name = "C", description = "D", integrity = 1, density = 1, collider = cuboid(1, 1, 1), link_points = all_six_faces(), kind = controller(torque = 10) }"#,
        ),
        (
            "unknown kind argument",
            r#"section base/m { name = "M", description = "D", integrity = 1, density = 1, collider = cuboid(1, 1, 1), link_points = all_six_faces(), kind = mining(range_m = 1, pulse_interval = 1s, carve_radius_cells = 1, beam = "b") }"#,
        ),
        (
            "style on ship",
            r#"ship base/s { name = "S", style = base/ind, sections = [] }"#,
        ),
        (
            "texture on asteroid",
            r#"asteroid base/r { kind = rock, texture = "t.png" }"#,
        ),
        (
            "destroy_sound on asteroid",
            r#"asteroid base/r { kind = rock, destroy_sound = "s.ogg" }"#,
        ),
        (
            "split credits on start_role",
            r#"start_role base/r { name = "R", icon = drill, description = "D", lore = "L", ship = base/s, style = base/st, credits = 100, cargo = base/c, goal { title = "T", steps = [] } }"#,
        ),
    ];

    // The section and asteroid cases differ from these by one field or argument.
    for valid in [
        r#"item base/x { name = "X", description = "X", category = contraband, mass_g = 10 }"#,
        r#"section base/h { name = "H", description = "D", integrity = 1, density = 1, collider = cuboid(1, 1, 1), link_points = all_six_faces(), kind = hull() }"#,
        r#"section base/c { name = "C", description = "D", integrity = 1, density = 1, collider = cuboid(1, 1, 1), link_points = all_six_faces(), kind = controller(torque = 10, steering_lag = 0.5s) }"#,
        r#"section base/m { name = "M", description = "D", integrity = 1, density = 1, collider = cuboid(1, 1, 1), link_points = all_six_faces(), kind = mining(range_m = 1, pulse_interval = 1s, carve_radius_cells = 1) }"#,
        r#"asteroid base/r { kind = rock }"#,
    ] {
        parse_nova(valid).unwrap_or_else(|error| panic!("{valid}: {error}"));
    }
    for (label, src) in legacy_cases {
        assert!(
            parse_nova(src).is_err(),
            "legacy field case `{label}` must be rejected by the parser"
        );
    }
}

#[test]
fn expr_evaluator_handles_precedence_functions_and_comparisons() {
    let vars = BTreeMap::from([("qty", 12.0), ("item_ask_cr", 40.0), ("adv", 0.5)]);
    let src = r#"
job base/test {
  name = "T"
  kind = delivery
  weight = 1
  reward_cr = round(clamp(qty * item_ask_cr * (1 + adv), 100, 1000))
}
"#;
    let file = parse_nova(src).expect("parse job expr");
    let Decl::Job(job) = &file.decls[0] else {
        panic!("expected job decl");
    };
    let val = eval_expr(&job.reward_cr, &vars).expect("eval expr");
    assert_eq!(val, 720.0);
    let mut used = Vec::new();
    collect_vars(&job.reward_cr, &mut used);
    assert_eq!(
        used.into_iter().collect::<BTreeSet<_>>(),
        BTreeSet::from([
            "adv".to_string(),
            "item_ask_cr".to_string(),
            "qty".to_string()
        ])
    );
}

#[test]
fn lexer_and_parser_handle_signed_percents_comments_escapes_and_tight_division() {
    let src = r#"
// Header comment
mod "base"

item base/a {
  name = "Alpha \"One\"\nLine 2"
  description = "Tab\tand\\slash"
  category = material
  mass_g = 1_500 // trailing comment
  target_price_cr = 100
}

research base/tune {
  name = "Tune"
  description = "Signed percent modifiers"
  cost { 1 x base/a duration 1.5s }
  effects = [
    mod_stat(storage_cap, +15%),
    mod_stat(craft_time, -10%),
    approach_stat(research_time, 20%),
    salvage_recovery(25%),
  ]
}

job base/div_test {
  name = "Div"
  kind = delivery
  weight = 1
  reward_cr = +qty/count + 10
}
"#;
    let file = parse_nova(src).expect("parse edge cases");
    let formatted = format_nova(&file);
    let reparsed = parse_nova(&formatted).expect("reparse formatted edge cases");
    assert_eq!(strip_spans_file(&file), strip_spans_file(&reparsed));

    let Decl::Item(item) = &file.decls[0] else {
        panic!("expected item");
    };
    assert_eq!(item.name, "Alpha \"One\"\nLine 2");
    assert_eq!(item.description, "Tab\tand\\slash");
    assert_eq!(item.mass_g, 1500);

    let Decl::Research(res) = &file.decls[1] else {
        panic!("expected research");
    };
    assert_eq!(res.effects[0].args[1].value, CallArgValue::Percent(15.0));
    assert_eq!(res.effects[1].args[1].value, CallArgValue::Percent(-10.0));
    assert_eq!(res.effects[2].name, "approach_stat");
    assert_eq!(res.effects[2].args[1].value, CallArgValue::Percent(20.0));
    assert_eq!(res.effects[3].name, "salvage_recovery");
    assert_eq!(res.effects[3].args[0].value, CallArgValue::Percent(25.0));

    let Decl::Job(job) = &file.decls[2] else {
        panic!("expected job");
    };
    let vars = BTreeMap::from([("qty", 30.0), ("count", 3.0)]);
    assert_eq!(eval_expr(&job.reward_cr, &vars).unwrap(), 20.0);
}

#[test]
fn lexer_and_parser_errors_report_accurate_line_and_column_spans() {
    let lex_err = tokenize("item base/x {\n  name = \"unterminated\n}").expect_err("unterminated");
    assert_eq!(lex_err.span.line, 2);
    assert_eq!(lex_err.span.col, 10);

    let bad_esc = tokenize("item base/x { name = \"bad\\q\" }").expect_err("bad escape");
    assert!(bad_esc.message.contains("escape"), "got: {bad_esc}");

    let bad_char = tokenize("item base/x { @ }").expect_err("unexpected char");
    assert_eq!(bad_char.span.line, 1);

    let parse_err = parse_nova("item base/x {\n  name = 123\n}").expect_err("type mismatch");
    assert_eq!(parse_err.span.line, 2);
}

#[test]
fn scenario_filter_expressions_support_bool_and_string_literals() {
    let src = r#"
mod "base"

scenario base/open_world {
  name = "Open World"
  description = "Filter test"
  role = chapter
  cubemap = "self://textures/cubemap.png"
  world = generated()
  on OnDestroyed once ship_destroyed {
    filter expr(controlled == true)
    outcome(defeat, message = "Ship destroyed.")
  }
  on OnJobDropped once job_lost {
    filter expr(cause == "Lost")
    narrative_cue(speaker = "Station Control", text = "Contract void.")
  }
}
"#;
    let file = parse_nova(src).expect("parse scenario filter literals");
    let formatted = format_nova(&file);
    let reparsed = parse_nova(&formatted).expect("reparse scenario filter literals");
    assert_eq!(strip_spans_file(&file), strip_spans_file(&reparsed));

    let Decl::Scenario(sc) = &file.decls[0] else {
        panic!("expected scenario");
    };
    let CallArgValue::Expr(ctrl_expr) = &sc.handlers[0].filters[0].args[0].value else {
        panic!("expected expr arg");
    };
    let CallArgValue::Expr(cause_expr) = &sc.handlers[1].filters[0].args[0].value else {
        panic!("expected expr arg");
    };

    let vars_match = BTreeMap::from([
        ("controlled", ExprValue::Bool(true)),
        ("cause", ExprValue::Str("Lost".to_string())),
    ]);
    let vars_miss = BTreeMap::from([
        ("controlled", ExprValue::Bool(false)),
        ("cause", ExprValue::Str("Abandoned".to_string())),
    ]);
    assert!(eval_predicate(ctrl_expr, &vars_match).unwrap());
    assert!(!eval_predicate(ctrl_expr, &vars_miss).unwrap());
    assert!(eval_predicate(cause_expr, &vars_match).unwrap());
    assert!(!eval_predicate(cause_expr, &vars_miss).unwrap());
}
