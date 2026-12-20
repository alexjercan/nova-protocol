//! Shared catalog fixtures for asset and world tests.

use std::{
    fs,
    path::Path,
    time::{Duration, Instant},
};

use bevy::{
    asset::{AssetPlugin, RecursiveDependencyLoadState, UntypedAssetId},
    ecs::system::RunSystemOnce,
    prelude::*,
    state::app::StatesPlugin,
};
use nova_gameplay::prelude::GameStates;
use nova_modding::prelude::{BundleAsset, InstalledCatalog, NovaModdingPlugin};

use crate::prelude::*;

const BASE_CONSTS_NOVA: &str = r#"
mod "base"

consts pricing {
  labor_rate_per_sec = 0.5
  bid_ask_spread = 0.08
  scarcity_curve = 0.8
  empty_stock_buffer = 0.3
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
  mass_g = 2000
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
"#;

const BASE_WORLD_NOVA: &str = r##"
mod "base"

section base/turret {
  name = "Turret"
  description = "An autocannon mount."
  integrity = 75
  density = 1.0
  collider = cuboid(1, 1, 1)
  link_points = [
    socket(id = "positive_x", pos = (0.5, 0, 0), normal = (1, 0, 0)),
    socket(id = "negative_x", pos = (-0.5, 0, 0), normal = (-1, 0, 0)),
    socket(id = "negative_y", pos = (0, -0.5, 0), normal = (0, -1, 0)),
    socket(id = "positive_z", pos = (0, 0, 0.5), normal = (0, 0, 1)),
    socket(id = "negative_z", pos = (0, 0, -0.5), normal = (0, 0, -1)),
  ]
  kind = turret(
    ammo = base/ammo_slug,
    muzzle_speed_mps = 1000,
    range_m = 600,
    damage = 4,
    damage_type = kinetic,
    magazine = unlimited,
    pivots = [
      pivot(role = "yaw", speed_deg_s = 180),
      pivot(role = "pitch", speed_deg_s = 180, min_deg = -10, max_deg = 90),
    ],
    muzzles = [muzzle(id = "main", rpm = 240)],
  )
}

section base/docking {
  name = "Docking Collar"
  description = "An outpost port."
  integrity = 50
  density = 1.0
  collider = cuboid(1, 1, 1)
  link_points = [
    socket(id = "positive_x", pos = (0.5, 0, 0), normal = (1, 0, 0)),
    socket(id = "negative_x", pos = (-0.5, 0, 0), normal = (-1, 0, 0)),
    socket(id = "positive_y", pos = (0, 0.5, 0), normal = (0, 1, 0)),
    socket(id = "negative_y", pos = (0, -0.5, 0), normal = (0, -1, 0)),
    socket(id = "positive_z", pos = (0, 0, 0.5), normal = (0, 0, 1)),
  ]
  kind = docking(capture_radius_m = 40, capture_angle_deg = 30, max_speed_mps = 5, max_angular_speed_deg_s = 20)
}

section base/intake {
  name = "Cargo Intake"
  description = "The courier's cargo intake."
  integrity = 50
  density = 1.0
  collider = cuboid(1, 1, 1)
  link_points = [
    socket(id = "positive_x", pos = (0.5, 0, 0), normal = (1, 0, 0)),
    socket(id = "negative_x", pos = (-0.5, 0, 0), normal = (-1, 0, 0)),
    socket(id = "positive_y", pos = (0, 0.5, 0), normal = (0, 1, 0)),
    socket(id = "negative_y", pos = (0, -0.5, 0), normal = (0, -1, 0)),
    socket(id = "positive_z", pos = (0, 0, 0.5), normal = (0, 0, 1)),
  ]
  kind = cargo_intake(reach_m = 20, pull_speed_mps = 30, capture_gap_m = 2, aperture_width_m = 8, aperture_height_m = 6, eject_speed_mps = 15)
}

ship base/courier {
  name = "Courier"
  sections = [
    { id = "bridge", section = base/controller, pos = (0, 0, 0) },
    { id = "hold", section = base/hull, pos = (0, 0, 1) },
    { id = "gun", section = base/turret, pos = (0, 1, 0), rot = (0, 90, 0) },
    { id = "intake", section = base/intake, pos = (-1, 0, 0) },
  ]
}

station base/outpost {
  name = "Outpost"
  sections = [
    { id = "core", section = base/controller, pos = (0, 0, 0) },
    { id = "hold", section = base/hull, pos = (0, 0, 1) },
    { id = "port", section = base/docking, pos = (1, 0, 1) },
  ]
}

encounter base/ambush {
  weight = 5
  player_filter = armed
  kind = ambush(ship = base/courier, style = base/industrial, cargo = base/station_trade)
}
"##;

/// `.nova` declares no styles: the base fixture authors its one style in RON.
const BASE_STYLES_RON: &str = r#"[
    Style((
        id: "base/industrial",
        name: "Industrial Hull",
        palette: (
            top: (
                color: LinearRgba((red: 0.2, green: 0.15, blue: 0.05, alpha: 1.0)),
                roughness: 0.65,
                metallic: 0.35,
            ),
            wall: (
                color: LinearRgba((red: 0.04, green: 0.035, blue: 0.025, alpha: 1.0)),
                roughness: 0.8,
                metallic: 0.25,
            ),
        ),
        fixtures: [
            (
                id: "antenna",
                model: "models/antenna.glb",
                health: 20.0,
                collider: (0.3, 0.8, 0.3),
                tint: Hull,
            ),
        ],
        greeble_rules: (
            link_types: [(id: "plate", connects: ["plate"])],
            greebles: [
                (
                    id: "antenna",
                    fixture: Some("antenna"),
                    weight: 1.0,
                    rotate: r#None,
                    link_points: (up: "plate", right: "plate", down: "plate", left: "plate"),
                    near: [(greebles: ["antenna"], radius: 1, factor: 0.0)],
                    max_count: Some(3),
                ),
                (
                    id: "empty",
                    fixture: None,
                    weight: 4.0,
                    rotate: r#None,
                    link_points: (up: "plate", right: "plate", down: "plate", left: "plate"),
                ),
            ],
        ),
    )),
]"#;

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
"#;

const BASE_EVENTS_NOVA: &str = r#"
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

world {
  on OnItemUsed {
    filter item(id = base/repair_kit)
    consume_item(base/repair_kit, 1)
    repair_section(target = most_damaged, amount = 40)
  }
}
"#;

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
    unlock_recipe(base/assemble_thruster),
    unlock_recipe(base/thruster_nozzle),
  ]
}

job frontier/raider_bounty {
  name = "Frontier Bounty"
  kind = bounty
  weight = 3
  player_filter = armed
  reward_cr = 1200 + target_sections * 250
}

start_role frontier/hunter {
  name = "Frontier Hunter"
  icon = star
  difficulty = 1
  description = "Hunt frontier raiders."
  lore = "The belt has a long memory."
  ship = base/courier
  style = base/industrial
  cargo { credits = 250 }
  goal {
    title = "Frontier Patrol"
    steps = [bounties = 3 x frontier/raider_bounty]
  }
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

/// The RON presentation of every base fixture `.nova` section.
/// Art entries for the standard section fixtures.
pub const BASE_SECTION_ART_RON: &str = r#"[
    SectionPresentation((
        id: "base/hull",
        destroy_sound: Some("self://sounds/hull_break.ogg"),
        kind: Hull((render_mesh: Some("self://gltf/hull.glb"))),
    )),
    SectionPresentation((id: "base/controller", kind: Controller(()))),
    SectionPresentation((id: "base/thruster", kind: Thruster((mesh: ())))),
    SectionPresentation((
        id: "base/turret",
        kind: Turret((
            rig: (
                offset: (0.0, -0.5, 0.0),
                children: [(
                    offset: (0.0, 0.1, 0.0),
                    pivot: Some((role: "yaw", axis: (0.0, 1.0, 0.0))),
                    children: [(
                        offset: (0.0, 0.2, 0.0),
                        pivot: Some((role: "pitch", axis: (1.0, 0.0, 0.0))),
                        children: [(
                            offset: (0.1, 0.2, -0.5),
                            muzzle: Some((id: "main")),
                        )],
                    )],
                )],
            ),
        )),
    )),
    SectionPresentation((id: "base/docking", kind: Docking((mesh: ())))),
]"#;

/// The resources [`BASE_SECTION_ART_RON`], [`intake_art`] and [`mining_art`]
/// name.
const BASE_RESOURCES: &str = r#"[
    "sounds/hull_break.ogg",
    "gltf/hull.glb",
    "gltf/intake.glb",
    "gltf/canister.glb",
    "sounds/intake_door.wav",
    "sounds/intake_eject.wav",
    "sounds/intake_take.wav",
    "textures/iron.png",
]"#;

/// The presentation of `.nova` ship or station `id`: a collapse sound and
/// the default hull alarm.
/// Make an art entry for a fixture ship.
pub fn ship_art(id: &str) -> String {
    format!(
        r#"ShipPresentation((
        id: "{id}",
        warn_hull_fraction: 0.3,
        collapse_sound: Some("self://sounds/hull_break.ogg"),
    )),"#
    )
}

/// The presentation of `.nova` asteroid `id`: the base iron texture.
/// Make an art entry for a fixture asteroid.
pub fn asteroid_art(id: &str) -> String {
    format!(r#"AsteroidPresentation((id: "{id}", texture: "self://textures/iron.png")),"#)
}

/// A cargo intake presentation for `.nova` section `id`, with the door track
/// the intake lint requires.
/// Make art for a fixture cargo intake.
pub fn intake_art(id: &str) -> String {
    format!(
        r#"SectionPresentation((
        id: "{id}",
        animations: [(
            cue: IntakeDoor,
            node_prefix: "intake_slat_",
            motion: Fold(degrees: 80.0, slat_width: 0.2292, slat_thickness: 0.02),
            open_seconds: 1.2,
            close_seconds: 1.2,
        )],
        kind: CargoIntake((
            render_mesh: "self://gltf/intake.glb",
            canister_mesh: "self://gltf/canister.glb",
            door_sound: "self://sounds/intake_door.wav",
            eject_sound: "self://sounds/intake_eject.wav",
            take_sound: "self://sounds/intake_take.wav",
        )),
    )),"#
    )
}

/// A mining presentation for `.nova` section `id`, with the stow tracks the
/// mining lint requires.
/// Make art for a fixture mining section.
pub fn mining_art(id: &str) -> String {
    format!(
        r#"SectionPresentation((
        id: "{id}",
        animations: [
            (
                cue: StowDoors,
                node_prefix: "stow_lid_",
                motion: Translate(offset: (-0.22, 0.0, 0.0)),
                open_seconds: 0.3,
                close_seconds: 0.3,
            ),
            (
                cue: StowLift,
                node_prefix: "beam_tip",
                motion: Translate(offset: (0.0, 0.0, 0.16)),
                open_seconds: 0.3,
                close_seconds: 0.3,
            ),
        ],
        kind: Mining((
            render_mesh: "self://gltf/hull.glb",
            pulse_sound: "self://sounds/intake_take.wav",
            refusal_sound: "self://sounds/intake_take.wav",
            door_open_sound: "self://sounds/intake_door.wav",
            door_close_sound: "self://sounds/intake_door.wav",
        )),
    )),"#
    )
}

/// Adds presentation `items` (comma-terminated RON) to the base fixture's
/// section art, for a `.nova` section a test adds to the base.
/// Appends RON presentations to the base art file.
/// Replace the base art pack with the standard entries and extra `items`.
pub fn add_base_art(root: &Path, items: &str) {
    let path = root.join("base/section_art.content.ron");
    let art = fs::read_to_string(&path).expect("read the base section art");
    let body = art.trim_end().strip_suffix(']').expect("a RON list");
    fs::write(path, format!("{body}{items}\n]")).expect("write the base section art");
}

/// Write one fixture asset relative to `root`.
pub fn write_asset(root: &Path, rel: &str, body: &str) {
    let full = root.join(rel);
    if let Some(parent) = full.parent() {
        fs::create_dir_all(parent).expect("create asset parent dirs");
    }
    fs::write(full, body).expect("write asset file");
}

/// Write the base bundle and its fixture assets.
pub fn write_base_nova_bundle(root: &Path) {
    write_asset(
        root,
        "base/base.bundle.ron",
        &r#"(
            content: [
                "consts.nova",
                "items.nova",
                "sections.nova",
                "recipes.nova",
                "research.nova",
                "events.nova",
                "world.nova",
                "styles.content.ron",
                "section_art.content.ron",
            ],
            resources: RESOURCES,
            meta: (
                name: "Base Game",
                version: "0.1.0",
            ),
        )"#
        .replace("RESOURCES", BASE_RESOURCES),
    );
    write_asset(root, "base/consts.nova", BASE_CONSTS_NOVA);
    write_asset(root, "base/items.nova", BASE_ITEMS_NOVA);
    write_asset(root, "base/sections.nova", BASE_SECTIONS_NOVA);
    write_asset(root, "base/recipes.nova", BASE_RECIPES_NOVA);
    write_asset(root, "base/research.nova", BASE_RESEARCH_NOVA);
    write_asset(root, "base/events.nova", BASE_EVENTS_NOVA);
    write_asset(root, "base/world.nova", BASE_WORLD_NOVA);
    write_asset(root, "base/styles.content.ron", BASE_STYLES_RON);
    write_asset(root, "base/section_art.content.ron", BASE_SECTION_ART_RON);
    add_base_art(
        root,
        &(intake_art("base/intake") + &ship_art("base/courier") + &ship_art("base/outpost")),
    );
}

fn headless_app_for_dir(root: &Path) -> App {
    let mut app = App::new();
    app.add_plugins((
        MinimalPlugins,
        AssetPlugin {
            file_path: root.to_string_lossy().into_owned(),
            ..default()
        },
        StatesPlugin,
        NovaModdingPlugin,
    ));
    app.init_state::<GameStates>();
    app.init_resource::<DownloadedMods>();
    app.init_resource::<OptionalBundles>();
    app.init_resource::<ModQuarantine>();
    app
}

fn wait_recursive_loaded(
    app: &mut App,
    asset_server: &AssetServer,
    handle: UntypedAssetId,
    what: &str,
) {
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        app.update();
        match asset_server.get_recursive_dependency_load_state(handle) {
            Some(RecursiveDependencyLoadState::Loaded) => break,
            Some(RecursiveDependencyLoadState::Failed(err)) => {
                panic!("{what} failed to load: {err}")
            }
            _ => {}
        }
        assert!(Instant::now() < deadline, "timed out loading {what}");
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn game_assets_with_catalog(catalog: Handle<InstalledCatalog>) -> GameAssets {
    GameAssets {
        cubemap: Handle::default(),
        asteroid_texture: Handle::default(),
        hull_01: Handle::default(),
        turret_yaw_01: Handle::default(),
        turret_pitch_01: Handle::default(),
        turret_barrel_01: Handle::default(),
        torpedo_bay_01: Handle::default(),
        fps_icon: Handle::default(),
        target_sprite: Handle::default(),
        nova_crt_mark: Handle::default(),
        ui_sfx: Default::default(),
        key_glyphs: Default::default(),
        catalog,
    }
}

/// Load the installed catalog in a headless app and merge the enabled mods.
pub fn load_catalog_and_merge(root: &Path, enabled: &[&str]) -> App {
    let mut app = headless_app_for_dir(root);
    let asset_server = app.world().resource::<AssetServer>().clone();
    let catalog: Handle<InstalledCatalog> = asset_server.load("mods.catalog.ron");
    wait_recursive_loaded(
        &mut app,
        &asset_server,
        catalog.id().untyped(),
        "mods.catalog.ron",
    );

    let optional: Vec<OptionalBundle> = {
        let catalogs = app.world().resource::<Assets<InstalledCatalog>>();
        let installed = catalogs.get(&catalog).expect("catalog loaded");
        installed
            .entries
            .iter()
            .filter(|entry| entry.bundle.is_none())
            .map(|entry| OptionalBundle {
                id: entry.decl.id.clone(),
                bundle: asset_server.load::<BundleAsset>(entry.decl.bundle.clone()),
            })
            .collect()
    };
    for loaded in &optional {
        wait_recursive_loaded(
            &mut app,
            &asset_server,
            loaded.bundle.id().untyped(),
            &format!("bundle '{}'", loaded.id),
        );
    }

    app.world_mut().insert_resource(OptionalBundles(optional));
    app.world_mut()
        .insert_resource(game_assets_with_catalog(catalog));
    app.world_mut().insert_resource(EnabledMods(
        enabled.iter().map(|id| (*id).to_string()).collect(),
    ));
    app.world_mut()
        .run_system_once(crate::register_bundles)
        .expect("register_bundles runs");
    app
}

/// Loads the bundle at `rel` under `root` and returns why it failed to load.
/// Panics when it loads.
pub fn bundle_load_failure(root: &Path, rel: &str) -> String {
    let mut app = headless_app_for_dir(root);
    let asset_server = app.world().resource::<AssetServer>().clone();
    let bundle: Handle<BundleAsset> = asset_server.load(rel.to_owned());
    let deadline = Instant::now() + Duration::from_secs(60);
    loop {
        app.update();
        match asset_server.get_recursive_dependency_load_state(bundle.id()) {
            Some(RecursiveDependencyLoadState::Failed(error)) => return error.to_string(),
            Some(RecursiveDependencyLoadState::Loaded) => panic!("bundle '{rel}' loaded"),
            _ => {}
        }
        assert!(Instant::now() < deadline, "timed out loading {rel}");
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// The mods the load refused, each with its reason, in refusal order.
pub fn refused(app: &App) -> Vec<(String, String)> {
    app.world()
        .resource::<ModQuarantine>()
        .disabled
        .iter()
        .map(|refused| (refused.id.clone(), refused.reason.clone()))
        .collect()
}

/// Asserts the load refused exactly `mod_id`, for a reason that names
/// `code`.
/// Assert that the merge refused `mod_id` with `code`.
pub fn assert_refused(app: &App, mod_id: &str, code: &str) {
    let refused = refused(app);
    assert!(
        matches!(refused.as_slice(), [(id, reason)] if id == mod_id && reason.contains(code)),
        "expected only `{mod_id}` refused for `{code}`, got: {refused:?}"
    );
}

/// Write the base and frontier fixture bundles and their installed catalog.
pub fn write_base_and_frontier(root: &Path) {
    write_base_nova_bundle(root);
    write_asset(
        root,
        "mods/frontier/frontier.bundle.ron",
        r#"(
            content: ["frontier.nova", "section_art.content.ron"],
            meta: (
                name: "Frontier Drives",
                version: "1.0.0",
            ),
        )"#,
    );
    write_asset(root, "mods/frontier/frontier.nova", FRONTIER_MOD_NOVA);
    write_asset(
        root,
        "mods/frontier/section_art.content.ron",
        r#"[SectionPresentation((id: "frontier/ion_thruster", kind: Thruster((mesh: ()))))]"#,
    );
    write_asset(
        root,
        "mods.catalog.ron",
        r#"(mods: [
            (id: "base", bundle: "base/base.bundle.ron", base: true),
            (id: "frontier", bundle: "mods/frontier/frontier.bundle.ron"),
        ])"#,
    );
}
