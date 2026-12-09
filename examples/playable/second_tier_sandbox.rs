//! second_tier_sandbox: start docked at a T3 yard, holding the blueprint of
//! every second-tier section, with the recipe parts and the credits aboard,
//! and fit them to a shipped hull in place of its first-tier parts.
//!
//! A generated yard stands in a void, Neutral and living, at advancement
//! 0.65: past the 0.6 the heavy railgun opens at. A civilization knows a part
//! above advancement 0 on a 50 % draw, so the sandbox takes the first station
//! seed whose build list names all six second-tier parts. `--hull` chooses
//! the shipped hull the player flies, by the first-tier parts it carries:
//!
//! | `--hull` | hull | first-tier parts |
//! | - | - | - |
//! | `picket` (default) | `patrol_picket` | torpedo bay, cargo intake, docking port, controller |
//! | `tug` | `mining_tug` | mining beam, cargo intake, docking port, controller |
//! | `warship` | `line_warship` | railgun lance, torpedo bays, cargo intake, docking ports, controllers |
//!
//! THE PLAYER'S RESEARCH IS DISCLOSED FIXTURE STATE: the nodes that open the
//! six parts, closed under their needs, so the player tier is T3. THE HOLD
//! AND THE BALANCE ARE DISCLOSED FIXTURE STATE: one recipe of the
//! second-tier part for every first-tier part on the hull, an alloy plate in
//! each, and 20,000 cr. Weapons and the mining beam take the start-role
//! keys. The dock is made by the docking verb itself, with the hull put on
//! the berth until the dock takes. What to do:
//!
//! 1. press Tab and open the Hull tab;
//! 2. click a first-tier part on the hull;
//! 3. click Remove. Its salvage goes into the hold. Remove refuses the last
//!    controller and the port the ship is docked by, so the picket and the
//!    tug keep their one controller;
//! 4. open the Catalogue, click the second-tier part of the same kind and
//!    click Place;
//! 5. click the vacated socket. The recipe parts leave the hold and the fee
//!    goes to the yard;
//! 6. a weapon with no other of its class aboard comes up unbound: select it
//!    and Rebind it. Press Tab, then D to undock, and use the part. A rock
//!    stands 700 m off the yard as a target.
//!
//! The diagnostics layer (F3) is on at start: in flight, one panel line per
//! upgrade with how many of each part the hull carries now; always, the count
//! of second-tier parts mounted and the credits.
//!
//! ```text
//! nix develop --command cargo run --example second_tier_sandbox --features debug
//! nix develop --command cargo run --example second_tier_sandbox --features debug -- --hull tug
//! nix develop --command cargo run --example second_tier_sandbox --features debug -- --hull warship
//! ```
//!
//! No deadline ends the run unless `NOVA_AUTOPILOT=1` is set. Then a smoke
//! walk checks the staging: docked and at rest, the yard builds all six
//! parts and refits, each second-tier part has the class and the footprint of
//! its first-tier part, and the hold pays each. It opens the Hull pane and
//! tries each upgrade the hull carries: select, Remove, check the count and
//! the salvage, Catalogue, pick, Place, put the part on the vacated socket,
//! check the count, the pose, the charge against the shown price and the
//! parts taken. The walk sends the socket request a ghost click raises; it
//! does not aim the ghost. A part Remove refuses is logged with the words of
//! its tooltip and left on the hull. `NOVA_CAPTURE=1` shoots the docked flight view,
//! the Hull pane and each removal and placement.

#[path = "../shared/generated_station.rs"]
mod generated_station;
#[path = "shared/open_world_stage.rs"]
mod open_world_stage;
#[path = "shared/station_void.rs"]
mod station_void;

use std::collections::BTreeMap;

use bevy::prelude::*;
use clap::{Parser, ValueEnum};
use diagnostics::{palette, DiagnosticsPanel, DiagnosticsSystems};
use generated_station::generated_station_design;
use nova_protocol::{nova_debug::diagnostics, prelude::*};

/// The shipped hull the player flies.
#[derive(ValueEnum, Clone, Copy, Debug, Default, PartialEq, Eq)]
enum SandboxHullType {
    /// The patrol picket: a torpedo bay, an intake, two ports.
    #[default]
    Picket,
    /// The mining tug: a mining beam, an intake, one port.
    Tug,
    /// The line warship: a railgun lance, two torpedo bays, an intake.
    Warship,
}

impl SandboxHullType {
    /// The catalog id of the hull.
    fn ship_id(self) -> &'static str {
        match self {
            Self::Picket => "patrol_picket",
            Self::Tug => "mining_tug",
            Self::Warship => "line_warship",
        }
    }
}

#[derive(Parser, Resource, Clone, Copy)]
#[command(name = "second_tier_sandbox")]
#[command(version = "1.0.0")]
#[command(
    about = "Start docked at a yard that builds every second-tier section, with the recipe \
             parts aboard, to fit in place of the first-tier parts of a shipped hull",
    long_about = None
)]
struct Cli {
    /// The shipped hull the player flies.
    #[arg(long, value_enum, default_value_t = SandboxHullType::Picket)]
    hull: SandboxHullType,
}

/// Each first-tier part, the second-tier part that takes its socket and the
/// Catalogue filter that lists it.
const UPGRADES: [(&str, &str, &str); 6] = [
    ("torpedo_section", "dart_torpedo_section", "Ordnance"),
    ("railgun_lance_section", "heavy_railgun_section", "Weapons"),
    (
        "mining_beam_section",
        "long_mining_beam_section",
        "Structure",
    ),
    ("cargo_intake_section", "wide_intake_section", "Structure"),
    (
        "docking_port_section",
        "wide_docking_port_section",
        "Docking",
    ),
    (
        "basic_controller_section",
        "armoured_controller_section",
        "Control",
    ),
];

/// The yard's scenario id and name.
const YARD_ID: &str = "yard";
const YARD_NAME: &str = "YARD";
/// The civilization's advancement: past the 0.6 the heavy railgun opens at.
const YARD_ADVANCEMENT: f32 = 0.65;
/// How many station seeds the search tries. Six 50 % draws make one seed in
/// 64 build all six parts.
const YARD_SEEDS: u32 = 2_048;
/// The yard's park, meters.
const YARD_POSITION: Meters3 = Meters3::new(0.0, 0.0, 0.0);
/// Where the player spawns, meters: clear of the largest yard, which keeps
/// 300 m. The staging puts the hull on the berth.
const PLAYER_POSITION: Meters3 = Meters3::new(0.0, 0.0, 600.0);
/// The player's ship name.
const PLAYER_NAME: &str = "Refit";
/// The fixture balance: every upgrade of the warship costs under 6,000 cr.
const PLAYER_CREDITS: u32 = 20_000;

/// The target rock: its id, its park and its nominal radius. The meshed
/// surface stands well past the radius.
const ROCK_ID: &str = "target_rock";
const ROCK_POSITION: Meters3 = Meters3::new(0.0, 0.0, 700.0);
const ROCK_RADIUS: Meters = Meters(15.0);
const ROCK_SEED: u32 = 7;

fn main() -> bevy::app::AppExit {
    let cli = Cli::parse();
    let mut app = AppBuilder::new()
        .with_game_plugins(second_tier_plugin)
        .build();
    app.insert_resource(cli);
    app.add_plugins(diagnostics::DiagnosticsHintPlugin::new(
        "Docked at a yard with the parts aboard: Tab, Hull, click a part, Remove, Catalogue, Place.",
    ));
    app.add_systems(
        PostUpdate,
        draw_the_upgrades
            .in_set(DiagnosticsSystems)
            .after(TransformSystems::Propagate)
            .run_if(in_state(GameStates::Playing)),
    );

    if std::env::var_os("NOVA_AUTOPILOT").is_some() {
        app.insert_resource(bevy::ecs::error::FallbackErrorHandler(
            bevy::ecs::error::panic,
        ));
        app.add_systems(Startup, force_capture_resolution);
    }
    app.add_plugins(smoke::script());

    app.run()
}

fn second_tier_plugin(app: &mut App) {
    station_void::stand_in_for_the_open_world(app);
    app.init_resource::<Staging>();
    app.add_systems(OnEnter(GameAssetsStates::Loaded), load_the_void);
    app.add_systems(Update, stage_the_dock.run_if(in_state(GameStates::Playing)));
}

/// The first yard whose civilization knows all six second-tier parts.
///
/// # Panics
///
/// When no seed under [`YARD_SEEDS`] builds them: the sandbox has no yard to
/// refit at.
fn the_yard(
    loaded: &LoadedSectionPacks,
    research: &GameResearchTree,
    items: &GameItems,
) -> StationDesign {
    let (seed, yard) = (0..YARD_SEEDS)
        .map(|seed| {
            let (_, yard) = generated_station_design(
                loaded,
                research,
                items,
                StationArchetypeType::Yard,
                YARD_ADVANCEMENT,
                seed,
            );
            (seed, yard)
        })
        .find(|(_, yard)| {
            UPGRADES
                .iter()
                .all(|(_, second, _)| builds(research, yard).iter().any(|id| id == second))
        })
        .unwrap_or_else(|| {
            panic!(
                "second_tier_sandbox: no yard of seeds 0..{YARD_SEEDS} at advancement \
                 {YARD_ADVANCEMENT} builds all six second-tier parts"
            )
        });
    info!(
        "second_tier_sandbox: the yard of seed {seed} builds {} parts, all six second-tier \
         parts among them",
        builds(research, &yard).len()
    );
    yard
}

/// The sections a generated station's research set opens.
fn builds(research: &GameResearchTree, design: &StationDesign) -> Vec<String> {
    research.sections(&design.research.iter().cloned().collect())
}

/// One recipe of the second-tier part for every first-tier part on `hull`.
///
/// # Panics
///
/// When the catalog lacks a part of [`UPGRADES`].
fn recipe_stock(hull: &ResolvedShipDesign, sections: &GameSections) -> BTreeMap<ItemDesignId, u32> {
    let mut stock = BTreeMap::new();
    for mounted in &hull.sections {
        let Some((_, second, _)) = UPGRADES
            .iter()
            .find(|(first, _, _)| mounted.config.base.id == *first)
        else {
            continue;
        };
        let offered = sections
            .get_section(second)
            .unwrap_or_else(|| panic!("second_tier_sandbox: the catalog has no '{second}'"));
        for (item, count) in &offered.base.build.parts {
            *stock.entry(item.clone()).or_default() += count;
        }
    }
    stock
}

fn load_the_void(
    mut commands: Commands,
    game_assets: Res<GameAssets>,
    loaded: Res<LoadedSectionPacks>,
    research: Res<GameResearchTree>,
    items: Res<GameItems>,
    designs: Res<GameShipDesigns>,
    sections: Res<GameSections>,
    cli: Res<Cli>,
) {
    // The blueprints of the six second-tier parts; the closures carry the
    // T2 and T3 band markers.
    let mut blueprints = PlayerResearch::new(&research, &[]);
    for node in [
        "base/torpedo_bays_2",
        "base/heavy_railgun",
        "base/deep_mining",
        "base/freight_hulls",
        "base/armored_hulls",
    ] {
        blueprints.done.extend(research.closure(&node.into()));
    }
    commands.insert_resource(blueprints);
    let yard = the_yard(&loaded, &research, &items);
    let design = ShipDesignSource::prototype(cli.hull.ship_id());
    let (hull, errors) = resolve_ship_design(&design, &designs, &sections);
    assert!(
        errors.is_empty(),
        "second_tier_sandbox: the hull '{}' does not resolve: {errors:?}",
        cli.hull.ship_id()
    );
    let stock = recipe_stock(&hull, &sections);
    let stock_g: u64 = stock
        .iter()
        .map(|(item, count)| u64::from(items.design(item).mass_g) * u64::from(*count))
        .sum();
    assert!(
        stock_g <= u64::from(hull.cargo_capacity_g()),
        "second_tier_sandbox: the recipe parts weigh {stock_g} g, past the hold of '{}'",
        cli.hull.ship_id()
    );
    let player = station_void::player(
        PLAYER_NAME,
        PLAYER_POSITION,
        SpaceshipConfig {
            controller: SpaceshipController::Player(PlayerControllerConfig {
                input_mapping: start_role_bindings(&hull),
            }),
            design,
            inventory: ShipInventoryStock::new(stock),
            credits: PLAYER_CREDITS,
            ..default()
        },
    );
    let rock = ScenarioObjectConfig {
        base: BaseScenarioObjectConfig {
            id: ROCK_ID.to_string(),
            name: "Target Rock".to_string(),
            position: ROCK_POSITION,
            rotation: Quat::IDENTITY,
        },
        kind: ScenarioObjectKind::Asteroid(AsteroidConfig {
            radius: ROCK_RADIUS,
            texture: game_assets.asteroid_texture.clone().into(),
            kind: KIND_METAL.into(),
            destroy_sound: None,
            initial_velocity: MetersPerSecond3::ZERO,
            lock_signature: None,
            seed: Some(ROCK_SEED),
        }),
    };
    commands.trigger(LoadScenario(station_void::void(
        "second_tier_sandbox",
        "Second Tier Sandbox",
        vec![
            station_void::station(
                YARD_ID,
                YARD_NAME,
                YARD_POSITION,
                StationDesignSource::Inline(yard),
            ),
            player,
            rock,
        ],
        &[(YARD_POSITION, 8.0), (ROCK_POSITION, 4.0)],
        &game_assets,
    )));
}

/// Whether the first dock was staged. The staging stops there, so the player
/// can undock and fly.
#[derive(Resource, Default)]
struct Staging {
    docked: bool,
}

/// Put the player on the yard's berth and ask to dock, each frame until the
/// dock takes.
fn stage_the_dock(world: &mut World) {
    if world.resource::<Staging>().docked {
        return;
    }
    if station_void::berth_and_dock_at(world, YARD_ID) {
        world.resource_mut::<Staging>().docked = true;
        info!("second_tier_sandbox: docked at {YARD_NAME}; TAB opens the interface");
    }
}

/// How many sections of the catalog part `id` the design `hull` places.
fn mounted(hull: &ShipDesignSections, id: &str) -> usize {
    hull.0
        .iter()
        .filter(|section| section.config.base.id == id)
        .count()
}

/// The panel: one line per upgrade the hull has room for or carries, and the
/// keys.
fn draw_the_upgrades(
    mut panel: ResMut<DiagnosticsPanel>,
    sections: Res<GameSections>,
    pause: Option<Res<State<PauseStates>>>,
    q_player: Query<
        (
            &ShipDesignSections,
            &ShipCredits,
            &GlobalTransform,
            Has<DockedShip>,
        ),
        With<PlayerSpaceshipMarker>,
    >,
    q_yard: Query<&StationBuilds, With<StationMarker>>,
    q_rock: Query<(&EntityId, &GlobalTransform)>,
) {
    let Ok((hull, credits, at, docked)) = q_player.single() else {
        return;
    };
    let name = |id: &str| {
        sections
            .get_section(id)
            .map_or_else(|| id.to_string(), |section| section.base.name.clone())
    };
    let interface = station_void::interface_up(pause.as_deref());
    let (mut left, mut done) = (0, 0);
    for (first, second, _) in UPGRADES {
        let (have, fitted) = (mounted(hull, first), mounted(hull, second));
        left += have;
        done += fitted;
        // The Hull pane's legend stands where the panel drops to while the
        // interface is up, so the table shows in flight only.
        if have + fitted == 0 || interface {
            continue;
        }
        let built = q_yard
            .iter()
            .any(|builds| builds.0.iter().any(|id| id == second));
        panel.line(format!(
            "{} x{have} -> {} x{fitted}{}",
            name(first),
            name(second),
            if built { "" } else { " (no yard builds it)" }
        ));
    }
    panel.line(format!(
        "Second-tier parts mounted: {done}, first-tier parts aboard: {left}, {} cr",
        credits.0
    ));
    if let Some((_, rock)) = q_rock.iter().find(|(id, _)| id.0 == ROCK_ID) {
        let range = Meters::from_engine(rock.translation().distance(at.translation()));
        panel.label_tinted(
            rock.translation(),
            format!("target rock\n{:.0} m", range.0),
            palette::TARGET,
        );
    }
    if !docked {
        panel.hint("F", "torpedo");
        panel.hint("R", "railgun");
        panel.hint("V", "mining beam");
        panel.hint("Ctrl", "hold on the yard to lock it, then D to dock");
    } else if interface {
        panel.hint(
            "Ship",
            "click a part, Remove, Catalogue, the new part, Place, the socket",
        );
    } else {
        panel.hint("TAB", "Hull > a part > Remove > Catalogue > Place");
        panel.hint("D", "undock");
    }
}

mod smoke {
    use std::sync::Arc;

    use nova_input::prelude::InputSource;
    use nova_protocol::{
        nova_debug::harness::{
            press_action, release_action, AutopilotPlugin, Predicate, SHOT_DEADLINE_SECS,
        },
        nova_interface::{
            hull::{
                prelude::{
                    HullRuntime, HULL_CRAFT_CARD, HULL_PART_FILTER_PREFIX, HULL_PART_PREFIX,
                },
                SectionAddCommand,
            },
            pane::InterfacePaneType,
        },
    };
    use nova_ui::prelude::{RecipeArrowOver, Tooltip};

    use super::*;

    /// Seconds the walk gives the void to load and the dock to take.
    const LOAD_SECS: f32 = 300.0;
    /// Seconds any later beat may stall before the walk fails it.
    const BEAT_SECS: f32 = 60.0;
    /// Seconds the select key gets to walk the candidates of one upgrade.
    const SELECT_SECS: f32 = 300.0;
    /// Frames a view gets to settle before a shot.
    const SETTLE_FRAMES: u32 = 10;

    /// The frames the capture path writes.
    const DOCKED_SHOT: &str = "second-tier-sandbox-docked.png";
    const SHIP_SHOT: &str = "second-tier-sandbox-ship.png";

    fn when(check: impl Fn(&World) -> bool + Send + Sync + 'static) -> Arc<Predicate> {
        Arc::new(check)
    }

    /// The staging: docked and at rest at a living yard that refits and
    /// builds all six parts, on a hull with first-tier parts to upgrade, with
    /// a hold and a balance that pay each upgrade.
    fn assert_the_staging(world: &mut World) {
        let yard =
            station_void::station_root(world, YARD_ID).expect("second_tier_sandbox: the yard");
        let player = station_void::player_root(world).expect("second_tier_sandbox: a player");
        assert!(
            station_void::docked_at(world, YARD_ID),
            "second_tier_sandbox: the player starts docked at the yard"
        );
        station_void::assert_at_rest(world, player, yard);
        let services = world
            .get::<StationServices>(yard)
            .expect("second_tier_sandbox: a station root carries its services");
        assert!(
            services.0.contains(&StationServiceType::Refit),
            "second_tier_sandbox: the yard must offer Refit: {services:?}"
        );
        let builds = world
            .get::<StationBuilds>(yard)
            .expect("second_tier_sandbox: a station root carries its build list")
            .0
            .clone();
        let hull = world
            .get::<ShipDesignSections>(player)
            .expect("second_tier_sandbox: the player has design sections")
            .clone();
        let (items, sections) = (
            world.resource::<GameItems>(),
            world.resource::<GameSections>(),
        );
        let (yard_hold, yard_cr, hold, credits) = (
            world.get::<ShipInventory>(yard).expect("a yard hold"),
            world.get::<ShipCredits>(yard).expect("a yard balance").0,
            world.get::<ShipInventory>(player).expect("a player hold"),
            world.get::<ShipCredits>(player).expect("a balance").0,
        );
        let mut kinds = 0;
        for (first, second, _) in UPGRADES {
            assert!(
                builds.iter().any(|id| id == second),
                "second_tier_sandbox: the yard builds '{second}': {builds:?}"
            );
            let Some(current) = hull
                .0
                .iter()
                .find(|section| section.config.base.id == first)
            else {
                continue;
            };
            kinds += 1;
            let offered = sections
                .get_section(second)
                .expect("second_tier_sandbox: the catalog ships every second-tier part");
            let shape = |part: &SectionConfig| {
                (
                    part.kind.class(),
                    SectionFootprint::from_collider(part.base.collider.unwrap_or_default()),
                )
            };
            assert_eq!(
                shape(&current.config),
                shape(offered),
                "second_tier_sandbox: '{second}' has the class and footprint of '{first}'"
            );
            let payment = plan_recipe_payment(
                items,
                &offered.base.build,
                yard_hold,
                yard_cr,
                hold,
                credits,
            )
            .unwrap_or_else(|refusal| {
                panic!("second_tier_sandbox: the hold cannot pay '{second}': {refusal:?}")
            });
            assert!(
                payment.bought.is_empty(),
                "second_tier_sandbox: the hold carries every part of '{second}': {payment:?}"
            );
            info!(
                "second_tier_sandbox: PASS the hold pays '{second}' for '{first}' x{} at {} cr",
                mounted(&hull, first),
                payment.price_cr
            );
        }
        assert!(
            kinds >= 4,
            "second_tier_sandbox: the hull carries first-tier parts to upgrade, found {kinds} kinds"
        );
        info!(
            "second_tier_sandbox: PASS staged docked with {kinds} kinds of upgrade, {credits} cr"
        );
    }

    /// The smoke walk. Inert unless `NOVA_AUTOPILOT` is set.
    pub(super) fn script() -> AutopilotPlugin<GameStates> {
        let script = AutopilotPlugin::<GameStates>::new()
            .step("second tier sandbox: load the void and dock")
            .enter(GameStates::Loading)
            .until(when(|world| {
                world
                    .get_resource::<Staging>()
                    .is_some_and(|staging| staging.docked)
            }))
            .deadline(LOAD_SECS)
            .add()
            .step("second tier sandbox: settle the dock")
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("second tier sandbox: check the staging")
            .on_enter(assert_the_staging)
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("second tier sandbox: shoot the docked view")
            .on_enter(|world: &mut World| shoot(world, DOCKED_SHOT))
            .until(shot_written(DOCKED_SHOT))
            .deadline(SHOT_DEADLINE_SECS)
            .add()
            .step("second tier sandbox: open the Hull pane")
            .on_enter(|world: &mut World| {
                station_void::open_pane(world, InterfacePaneType::Hull);
            })
            .until(ui_node_present("HullView-Catalogue"))
            .deadline(BEAT_SECS)
            .add()
            .step("second tier sandbox: settle the pane")
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("second tier sandbox: shoot the Hull pane")
            .on_enter(|world: &mut World| shoot(world, SHIP_SHOT))
            .until(shot_written(SHIP_SHOT))
            .deadline(SHOT_DEADLINE_SECS)
            .add();
        UPGRADES
            .iter()
            .fold(script, |script, &(first, second, filter)| {
                upgrade(script, first, second, filter)
            })
            .step("second tier sandbox: sum up the upgrades")
            .on_enter(|world: &mut World| {
                let walk = world.resource::<Walk>();
                assert!(
                    !walk.fitted.is_empty(),
                    "second_tier_sandbox: no upgrade went by Remove then Place: {:?}",
                    walk.kept
                );
                info!(
                    "second_tier_sandbox: PASS Remove then Place fitted {}: {:?}; not fitted {}: \
                     {:?}",
                    walk.fitted.len(),
                    walk.fitted,
                    walk.kept.len(),
                    walk.kept
                );
            })
            .until(frames(SETTLE_FRAMES))
            .add()
    }

    /// What the upgrades did, and the one in progress.
    #[derive(Resource, Default)]
    struct Walk {
        trial: Trial,
        /// The parts that went on by Remove then Place.
        fitted: Vec<&'static str>,
        /// The parts that did not, each with why.
        kept: Vec<String>,
    }

    /// One upgrade in progress.
    #[derive(Default)]
    struct Trial {
        /// Nothing left to do for this upgrade: its remaining beats pass.
        skip: bool,
        /// The live sections of the first-tier part, and the one on trial.
        candidates: Vec<Entity>,
        index: usize,
        /// Frames the candidate on trial has been selected.
        held_frames: u32,
        /// The tooltips Remove gave on the refused candidates.
        refused: Vec<String>,
        chosen: Option<Entity>,
        /// The chosen section: design id, position, rotation, keys.
        old: Option<(String, Vec3, Quat, Option<Vec<InputSource>>)>,
        /// The salvage the verdict shows.
        refund: Vec<(ItemDesignId, u32)>,
        /// The live sections and the books before the beat under check.
        sections: usize,
        own: Option<(ShipInventory, u32)>,
        yard: Option<(ShipInventory, u32)>,
        payment: Option<RecipePayment>,
        shown: String,
        /// The live sections of the second-tier part before the add.
        had: Vec<Entity>,
        /// The socket request that fills the vacated pose.
        request: Option<SectionAddCommand>,
    }

    fn skipped(world: &World) -> bool {
        world
            .get_resource::<Walk>()
            .is_some_and(|walk| walk.trial.skip)
    }

    /// `done`, or nothing left to do for this upgrade.
    fn or_skipped(done: Arc<Predicate>) -> Arc<Predicate> {
        when(move |world| skipped(world) || done(world))
    }

    fn player(world: &World) -> Entity {
        world
            .try_query_filtered::<Entity, With<PlayerSpaceshipMarker>>()
            .and_then(|mut query| query.iter(world).next())
            .expect("second_tier_sandbox: a player")
    }

    fn live_sections(world: &World) -> Vec<Entity> {
        world
            .get::<Children>(player(world))
            .into_iter()
            .flatten()
            .copied()
            .filter(|&child| world.get::<SectionMarker>(child).is_some())
            .collect()
    }

    /// The design section of the live section `section`.
    fn design_of(world: &World, section: Entity) -> Option<(String, String, Vec3, Quat)> {
        let id = &world.get::<EntityId>(section)?.0;
        let found = world.get::<ShipDesignSections>(player(world))?.get(id)?;
        Some((
            id.clone(),
            found.config.base.id.clone(),
            found.position,
            found.rotation,
        ))
    }

    fn live_of(world: &World, prototype: &str) -> Vec<Entity> {
        live_sections(world)
            .into_iter()
            .filter(|&section| {
                design_of(world, section).is_some_and(|(_, found, _, _)| found == prototype)
            })
            .collect()
    }

    /// The keys the live section `section` is bound to, if it takes input.
    fn keys(world: &World, section: Entity) -> Option<Vec<InputSource>> {
        world
            .get::<SpaceshipTorpedoInputBinding>(section)
            .map(|binding| binding.0.clone())
            .or_else(|| {
                world
                    .get::<SpaceshipRailgunInputBinding>(section)
                    .map(|binding| binding.0.clone())
            })
            .or_else(|| {
                world
                    .get::<SpaceshipMiningInputBinding>(section)
                    .map(|binding| binding.0.clone())
            })
    }

    fn books(world: &World, ship: Entity) -> (ShipInventory, u32) {
        (
            world
                .get::<ShipInventory>(ship)
                .expect("second_tier_sandbox: a hold")
                .clone(),
            world
                .get::<ShipCredits>(ship)
                .expect("second_tier_sandbox: a balance")
                .0,
        )
    }

    /// Start the upgrade from `first` to `second`.
    fn begin(world: &mut World, first: &'static str, second: &'static str) {
        let candidates = live_of(world, first);
        let skip = candidates.is_empty();
        if skip {
            info!("second_tier_sandbox: the hull carries no '{first}': no '{second}'");
        }
        world.get_resource_or_insert_with(Walk::default).trial = Trial {
            skip,
            candidates,
            ..default()
        };
    }

    /// Tap the select key to the candidate on trial and read its Remove: take
    /// the first that may come off.
    fn find_a_removable_one(world: &mut World, frame: u32, first: &str, second: &str) {
        let trial = &world.resource::<Walk>().trial;
        if trial.skip || trial.chosen.is_some() {
            return;
        }
        let wanted = trial.candidates[trial.index];
        if world.resource::<HullRuntime>().selected() != Some(wanted) {
            if frame % 2 == 0 {
                press_action("viewer_next")(world);
            } else {
                release_action("viewer_next")(world);
            }
            world.resource_mut::<Walk>().trial.held_frames = 0;
            return;
        }
        release_action("viewer_next")(world);
        world.resource_mut::<Walk>().trial.held_frames += 1;
        if world.resource::<Walk>().trial.held_frames < SETTLE_FRAMES {
            return;
        }
        let hint = world
            .try_query::<(&Name, &Tooltip)>()
            .expect("second_tier_sandbox: tooltips")
            .iter(world)
            .find(|(name, _)| name.as_str() == "HullDelete")
            .map(|(_, hint)| hint.0.clone())
            .expect("second_tier_sandbox: Remove carries a hover hint");
        let verdict = world
            .resource::<HullRuntime>()
            .delete_verdict()
            .map(|verdict| verdict.map(|_| ()).map_err(|_| hint));
        let id = design_of(world, wanted)
            .expect("second_tier_sandbox: the candidate is in the design")
            .0;
        let mut walk = world.resource_mut::<Walk>();
        match verdict {
            None => {}
            Some(Ok(())) => walk.trial.chosen = Some(wanted),
            Some(Err(hint)) => {
                info!("second_tier_sandbox: Remove refuses '{id}' ({first}): {hint:?}");
                walk.trial.refused.push(format!("{id} {hint:?}"));
                walk.trial.index += 1;
                walk.trial.held_frames = 0;
                if walk.trial.index == walk.trial.candidates.len() {
                    walk.trial.skip = true;
                    let why = format!("{second}: Remove refused {:?}", walk.trial.refused);
                    walk.kept.push(why);
                }
            }
        }
    }

    fn note_the_removal(world: &mut World) {
        if skipped(world) {
            return;
        }
        let chosen = world.resource::<Walk>().trial.chosen.expect("a candidate");
        let (id, _, position, rotation) = design_of(world, chosen).expect("a design section");
        let old = (id, position, rotation, keys(world, chosen));
        let refund: Vec<(ItemDesignId, u32)> = world
            .resource::<HullRuntime>()
            .delete_verdict()
            .and_then(Result::ok)
            .expect("second_tier_sandbox: Remove is still offered")
            .iter()
            .map(|(item, &count)| (item.clone(), count))
            .collect();
        let sections = live_sections(world).len();
        let own = books(world, player(world));
        let trial = &mut world.resource_mut::<Walk>().trial;
        (trial.old, trial.refund, trial.sections, trial.own) =
            (Some(old), refund, sections, Some(own));
    }

    fn check_the_removal(world: &mut World) {
        if skipped(world) {
            return;
        }
        let (hold, credits) = books(world, player(world));
        let sections = live_sections(world).len();
        let trial = &world.resource::<Walk>().trial;
        let (before, before_cr) = trial.own.as_ref().expect("the books before");
        let id = &trial.old.as_ref().expect("the old section").0;
        assert_eq!(sections, trial.sections - 1, "one section fewer");
        for (item, count) in &trial.refund {
            assert_eq!(
                hold.count(item),
                before.count(item) + count,
                "second_tier_sandbox: the salvage {item:?} of '{id}' is aboard"
            );
        }
        info!(
            "second_tier_sandbox: PASS Remove took '{id}' off: sections {} to {sections}, \
             salvage {:?} aboard, balance {before_cr} to {credits}",
            trial.sections, trial.refund
        );
    }

    /// Read the books, the shown price and the socket request that fills the
    /// vacated pose.
    fn note_the_place(world: &mut World, second: &'static str) {
        if skipped(world) {
            return;
        }
        let ship = player(world);
        let yard = station_void::station_root(world, YARD_ID).expect("a yard");
        let (own, yard_books) = (books(world, ship), books(world, yard));
        let offered = world
            .resource::<GameSections>()
            .get_section(second)
            .expect("second_tier_sandbox: the part")
            .clone();
        let payment = plan_recipe_payment(
            world.resource::<GameItems>(),
            &offered.base.build,
            &yard_books.0,
            yard_books.1,
            &own.0,
            own.1,
        )
        .unwrap_or_else(|refusal| panic!("second_tier_sandbox: Place pays {second}: {refusal:?}"));
        let mut names = world.query::<(Entity, &Name)>();
        let area = names
            .iter(world)
            .find(|(_, name)| name.as_str() == HULL_CRAFT_CARD)
            .map(|(entity, _)| entity)
            .expect("second_tier_sandbox: the recipe area");
        let mut stack = vec![area];
        let mut shown = None;
        while let Some(entity) = stack.pop() {
            if world.get::<RecipeArrowOver>(entity).is_some() {
                shown = world.get::<Text>(entity).map(|text| text.0.clone());
            }
            stack.extend(world.get::<Children>(entity).into_iter().flatten().copied());
        }
        let shown = shown.expect("second_tier_sandbox: the card shows a price");
        let digits: String = shown.chars().filter(char::is_ascii_digit).collect();
        assert_eq!(
            digits.parse::<u32>().ok(),
            Some(payment.price_cr),
            "second_tier_sandbox: the card shows the price Place charges: {shown}"
        );

        let (_, old_position, old_rotation, _) = world
            .resource::<Walk>()
            .trial
            .old
            .clone()
            .expect("the old section");
        let live: Vec<String> = live_sections(world)
            .into_iter()
            .filter_map(|section| world.get::<EntityId>(section).map(|id| id.0.clone()))
            .collect();
        let design = world
            .get::<ShipDesignSections>(ship)
            .expect("a design")
            .clone();
        let placed: Vec<RefitPlacedSection<'_>> = design
            .0
            .iter()
            .map(|section| RefitPlacedSection {
                position: section.position,
                rotation: section.rotation,
                config: &section.config,
                working: live.contains(&section.id),
            })
            .collect();
        let live_indices: Vec<usize> = design
            .0
            .iter()
            .enumerate()
            .filter(|(_, section)| live.contains(&section.id))
            .map(|(index, _)| index)
            .collect();
        let outside = world.resource::<HullRuntime>().station_colliders().to_vec();
        let visitor = largest_visitor();
        let mut request: Option<(bool, SectionAddCommand)> = None;
        let mut faults = Vec::new();
        for &index in &live_indices {
            for point in free_link_points(&placed, index) {
                for source in 0..offered.base.link_points.len() {
                    for roll in 0..4 {
                        let mount = MountPose { source, roll };
                        let fit = section_add_fit(
                            &placed,
                            &live_indices,
                            index,
                            point,
                            &offered,
                            mount,
                            &outside,
                            &visitor,
                        );
                        let (position, rotation) = match fit {
                            Ok(pose) => pose,
                            Err(fault) => {
                                faults.push(format!("{fault:?}"));
                                continue;
                            }
                        };
                        if !position.abs_diff_eq(old_position, 1e-3) {
                            continue;
                        }
                        let turned_alike = rotation.angle_between(old_rotation) < 1e-2;
                        if request
                            .as_ref()
                            .is_none_or(|(alike, _)| !alike && turned_alike)
                        {
                            let section = &design.0[index];
                            request = Some((
                                turned_alike,
                                SectionAddCommand {
                                    section: section.id.clone(),
                                    point: section.config.base.link_points[point].id.clone(),
                                    prototype: second.to_string(),
                                    mount,
                                },
                            ));
                        }
                    }
                }
            }
        }
        let had = live_of(world, second);
        let sections = live.len();
        let mut walk = world.resource_mut::<Walk>();
        match request {
            Some((alike, request)) => {
                info!(
                    "second_tier_sandbox: '{second}' fits the vacated pose on '{}' socket '{}', \
                     rotation kept {alike}",
                    request.section, request.point
                );
                walk.trial.request = Some(request);
            }
            None => {
                faults.sort();
                faults.dedup();
                walk.trial.skip = true;
                walk.kept.push(format!(
                    "{second}: removed, but no socket gives the vacated pose; faults {faults:?}"
                ));
            }
        }
        let trial = &mut walk.trial;
        (trial.own, trial.yard, trial.payment, trial.shown) =
            (Some(own), Some(yard_books), Some(payment), shown);
        (trial.had, trial.sections) = (had, sections);
    }

    fn check_the_place(world: &mut World, second: &'static str) {
        if skipped(world) {
            return;
        }
        let ship = player(world);
        let yard = station_void::station_root(world, YARD_ID).expect("a yard");
        let ((hold, credits), (_, yard_cr)) = (books(world, ship), books(world, yard));
        let sections = live_sections(world).len();
        let had = world.resource::<Walk>().trial.had.clone();
        let added: Vec<Entity> = live_of(world, second)
            .into_iter()
            .filter(|section| !had.contains(section))
            .collect();
        assert_eq!(added.len(), 1, "second_tier_sandbox: one more '{second}'");
        let (id, _, position, _) = design_of(world, added[0]).expect("a design section");
        let new_keys = keys(world, added[0]);
        let trial = &world.resource::<Walk>().trial;
        let (old_id, old_position, _, old_keys) = trial.old.as_ref().expect("the old section");
        let (before, before_cr) = trial.own.as_ref().expect("the books before");
        let before_yard_cr = trial.yard.as_ref().expect("the yard before").1;
        let payment = trial.payment.as_ref().expect("the payment");
        assert_eq!(sections, trial.sections + 1, "one section more");
        assert!(position.abs_diff_eq(*old_position, 1e-3));
        assert_eq!(
            (credits, yard_cr),
            (
                before_cr - payment.price_cr,
                before_yard_cr + payment.price_cr
            ),
            "second_tier_sandbox: Place charged the shown {}",
            trial.shown
        );
        assert!(payment.bought.is_empty());
        for (item, &count) in &payment.from_hold {
            assert_eq!(
                hold.count(item),
                before.count(item) - count,
                "hold {item:?}"
            );
        }
        info!(
            "second_tier_sandbox: PASS Place put '{second}' ('{id}') where '{old_id}' stood: \
             sections {} to {sections}, shown {} and charged {} cr, balance {before_cr} to \
             {credits}, from hold {:?}, keys {old_keys:?} to {new_keys:?}",
            trial.sections, trial.shown, payment.price_cr, payment.from_hold
        );
        world.resource_mut::<Walk>().fitted.push(second);
    }

    /// [`AutopilotPlugin::click_named`], passed when the upgrade is skipped.
    fn click(
        script: AutopilotPlugin<GameStates>,
        label: String,
        name: String,
        landed: Arc<Predicate>,
    ) -> AutopilotPlugin<GameStates> {
        let (aim, re_aim) = (hover_named(name.clone()), keep_hovering_named(name.clone()));
        script
            .step(format!("{label}: aim"))
            .on_enter(move |world: &mut World| {
                if !skipped(world) {
                    aim(world);
                }
            })
            .each(move |world, _, _| {
                if !skipped(world) {
                    re_aim(world);
                }
            })
            .until(or_skipped(pointer_over_node(name.clone())))
            .diagnose(pointer_hover_diagnosis(name))
            .deadline(BEAT_SECS)
            .add()
            .step(format!("{label}: press"))
            .on_enter(|world: &mut World| {
                if !skipped(world) {
                    press_mouse(MouseButton::Left)(world);
                }
            })
            .until(or_skipped(pointer_pressed()))
            .deadline(BEAT_SECS)
            .add()
            .step(format!("{label}: release"))
            .on_enter(|world: &mut World| {
                if !skipped(world) {
                    release_mouse(MouseButton::Left)(world);
                }
            })
            .until(or_skipped(landed))
            .deadline(BEAT_SECS)
            .add()
    }

    fn settle(script: AutopilotPlugin<GameStates>, label: String) -> AutopilotPlugin<GameStates> {
        script.step(label).until(frames(SETTLE_FRAMES)).add()
    }

    fn picture(
        script: AutopilotPlugin<GameStates>,
        label: String,
        file: String,
    ) -> AutopilotPlugin<GameStates> {
        let (shot, written) = (file.clone(), shot_written(file));
        script
            .step(label)
            .on_enter(move |world: &mut World| {
                if !skipped(world) {
                    shoot(world, &shot);
                }
            })
            .until(or_skipped(written))
            .deadline(SHOT_DEADLINE_SECS)
            .add()
    }

    /// Remove one `first`, then Place `second` in its pose.
    fn upgrade(
        script: AutopilotPlugin<GameStates>,
        first: &'static str,
        second: &'static str,
        filter: &'static str,
    ) -> AutopilotPlugin<GameStates> {
        let at = format!("second tier sandbox: {second}");
        let script = script
            .step(format!("{at}: begin"))
            .on_enter(move |world: &mut World| begin(world, first, second))
            .until(frames(1))
            .add()
            .step(format!("{at}: select a '{first}' that may come off"))
            .each(move |world, _, frame| find_a_removable_one(world, frame, first, second))
            .until(or_skipped(when(|world| {
                world.resource::<Walk>().trial.chosen.is_some()
            })))
            .deadline(SELECT_SECS)
            .add()
            .step(format!("{at}: note the removal"))
            .on_enter(note_the_removal)
            .until(frames(1))
            .add();
        let script = click(
            script,
            format!("{at}: Remove"),
            "HullDelete".to_string(),
            when(|world| {
                let chosen = world.resource::<Walk>().trial.chosen;
                chosen.is_some_and(|section| world.get_entity(section).is_err())
            }),
        );
        let script = settle(script, format!("{at}: settle the removal"))
            .step(format!("{at}: check the removal"))
            .on_enter(check_the_removal)
            .until(frames(1))
            .add();
        let script = picture(
            script,
            format!("{at}: shoot the removal"),
            format!("second-tier-{second}-removed.png"),
        );
        let filter_button = format!("{HULL_PART_FILTER_PREFIX}{filter}");
        let row = format!("{HULL_PART_PREFIX}{second}");
        let script = click(
            script,
            format!("{at}: open the Catalogue"),
            "HullView-Catalogue".to_string(),
            ui_node_present(filter_button.clone()),
        );
        let script = click(
            script,
            format!("{at}: filter to {filter}"),
            filter_button,
            ui_node_present(row.clone()),
        );
        let script = click(
            settle(script, format!("{at}: let the rows fill")),
            format!("{at}: pick the part"),
            row,
            when(move |world| {
                world.resource::<HullRuntime>().catalogue_picked() == Some(second)
                    && ui_node_present(HULL_CRAFT_CARD)(world)
            }),
        );
        let script = settle(script, format!("{at}: let the card fill"))
            .step(format!("{at}: note the books before Place"))
            .on_enter(move |world: &mut World| note_the_place(world, second))
            .until(frames(1))
            .add();
        let script = click(
            script,
            format!("{at}: Place"),
            "HullPlace".to_string(),
            when(move |world| world.resource::<HeldPart>().id() == Some(second)),
        );
        let script = settle(script, format!("{at}: let the Sections view return"))
            .step(format!("{at}: put the part on the vacated socket"))
            .on_enter(|world: &mut World| {
                if !skipped(world) {
                    let request = world.resource::<Walk>().trial.request.clone();
                    world.write_message(request.expect("a socket request"));
                }
            })
            .until(or_skipped(when(|world| {
                live_sections(world).len() > world.resource::<Walk>().trial.sections
            })))
            .deadline(BEAT_SECS)
            .add();
        let script = settle(script, format!("{at}: settle the part"))
            .step(format!("{at}: check the part"))
            .on_enter(move |world: &mut World| check_the_place(world, second))
            .until(frames(1))
            .add()
            .step(format!("{at}: Esc puts the part away"))
            .on_enter(|world: &mut World| {
                if world.resource::<HeldPart>().id().is_some() {
                    press_key(KeyCode::Escape)(world);
                }
            })
            .until(when(|world| world.resource::<HeldPart>().id().is_none()))
            .deadline(BEAT_SECS)
            .add()
            .step(format!("{at}: let Esc up"))
            .on_enter(release_key(KeyCode::Escape))
            .until(frames(SETTLE_FRAMES))
            .add();
        picture(
            script,
            format!("{at}: shoot the part"),
            format!("second-tier-{second}-placed.png"),
        )
    }
}
