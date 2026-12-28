//! lesson_world: the pictures of the open world lessons that no practice level
//! can show.
//!
//! One walk starts a new game on a pinned seed, docked at its station, and
//! stages each picture there: what the hold carries, a lost section, whom a
//! civilization likes, a hail, two patrols that meet. The staging writes the
//! world directly (the drill kit's verbs); every pane is the real one, opened
//! and clicked the way a player does it, and each picture asserts the row its
//! lesson talks about.
//!
//! `NOVA_AUTOPILOT=1` walks and records nothing. With `NOVA_CAPTURE=1` it also
//! writes the pictures under `NOVA_CAPTURE_DIR`;
//! `scripts/capture-lesson-media.sh` runs it that way and encodes them:
//! ```text
//! NOVA_CAPTURE_DIR=target/lesson-shots NOVA_AUTOPILOT=1 NOVA_CAPTURE=1 \
//!   cargo run --example lesson_world --features debug
//! ```

#[cfg(feature = "debug")]
use std::{collections::BTreeMap, sync::Arc};

#[cfg(feature = "debug")]
use bevy::prelude::*;
use clap::Parser;
use nova_protocol::prelude::*;

#[cfg(feature = "debug")]
#[path = "../shared/drill/mod.rs"]
pub mod drill;
#[cfg(feature = "debug")]
#[path = "shared/ui_walk.rs"]
mod ui_walk;
#[cfg(feature = "debug")]
use drill::{encounter_range, kit, DRILL_SEED};
#[cfg(feature = "debug")]
use nova_protocol::{
    nova_debug::harness::{aim_screen_centre_at, AutopilotPlugin, Predicate},
    nova_interface::pane::InterfacePaneType,
};
#[cfg(feature = "debug")]
use ui_walk::Gestures;

#[derive(Parser)]
#[command(name = "lesson_world")]
#[command(version = "1.0.0")]
#[command(about = "Record the handbook's pictures of the open world", long_about = None)]
struct Cli;

/// An armed start, so that patrols and hails are for this ship too.
#[cfg(feature = "debug")]
const ROLE: &str = "base/bounty_hunter";
/// The armed hull of the two patrols.
#[cfg(feature = "debug")]
const PATROL: &str = "base/patrol_picket";
/// Seconds a world may take to stream in.
#[cfg(feature = "debug")]
const WORLD_SECS: f32 = 120.0;
/// Frames the chase camera takes to rest on a new look.
#[cfg(feature = "debug")]
const LOOK_FRAMES: u32 = 90;
/// Seconds a staged event may take to happen.
#[cfg(feature = "debug")]
const EVENT_SECS: f32 = 60.0;

fn main() -> bevy::app::AppExit {
    let _ = Cli::parse();

    // This run's own settings and saved worlds, set before the app reads them.
    std::env::set_var(
        nova_assets::storage::CONFIG_ROOT_ENV,
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(format!(
            "target/example-profiles/{}-{}-{}",
            env!("CARGO_CRATE_NAME"),
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .expect("the clock is after 1970")
                .as_nanos(),
        )),
    );

    let mut app = editor_app(true, None);

    #[cfg(feature = "debug")]
    {
        app.add_plugins(nova_probe::NovaProbePlugin::default().without_frametime());
        app.add_systems(Startup, (force_capture_resolution, hide_dev_overlays));
        app.add_plugins(the_walk());
    }

    app.run()
}

/// Whether a visible node has a name that starts with `prefix`.
#[cfg(feature = "debug")]
fn a_node_called(prefix: &'static str) -> Arc<Predicate> {
    Arc::new(move |world: &World| {
        world
            .try_query::<(&Name, &InheritedVisibility)>()
            .is_some_and(|mut nodes| {
                nodes
                    .iter(world)
                    .any(|(name, seen)| seen.get() && name.as_str().starts_with(prefix))
            })
    })
}

/// Activate the first visible button whose name starts with `prefix`.
#[cfg(feature = "debug")]
fn press_first(prefix: &'static str) -> impl Fn(&mut World) + Send + Sync + 'static {
    move |world: &mut World| {
        let name = world
            .query_filtered::<(&Name, &InheritedVisibility), With<bevy::ui_widgets::Button>>()
            .iter(world)
            .find(|(name, seen)| seen.get() && name.as_str().starts_with(prefix))
            .map(|(name, _)| name.as_str().to_string())
            .unwrap_or_else(|| panic!("no visible button starts with `{prefix}`"));
        assert!(kit::press(world, &name), "`{name}` cannot be pressed");
    }
}

/// The visible nodes whose name starts with `prefix`.
#[cfg(feature = "debug")]
fn names_from(world: &mut World, prefix: &str) -> Vec<String> {
    world
        .query::<(&Name, &InheritedVisibility)>()
        .iter(world)
        .filter(|(name, seen)| seen.get() && name.as_str().starts_with(prefix))
        .map(|(name, _)| name.as_str().to_string())
        .collect()
}

/// Pick the storage of the station in the open list of sides.
#[cfg(feature = "debug")]
fn press_the_storage(world: &mut World) {
    let storage = names_from(world, "Select Option ")
        .into_iter()
        .find(|name| name.ends_with(" Storage"))
        .expect("a station with people offers its storage");
    assert!(kit::press(world, &storage), "`{storage}` cannot be pressed");
}

/// Frames the detail of a picked ship gets to draw itself.
#[cfg(feature = "debug")]
const ROW_FRAMES: u32 = 10;

/// The frames the Ships table was searched so far.
#[cfg(feature = "debug")]
#[derive(Resource, Default)]
struct RowSearch(u32);

/// The civilization of the station nearest to the player.
#[cfg(feature = "debug")]
fn the_neighbour(world: &mut World) -> (Entity, CivilizationId) {
    let (station, _) = kit::nearest_station(world).expect("the start has a station");
    let civilization =
        kit::civilization_of(world, station).expect("the starting station is a living one");
    (station, civilization)
}

/// Stand the player off the nearest station, with it in front.
#[cfg(feature = "debug")]
fn face_the_station(distance: Meters) -> impl Fn(&mut World) + Send + Sync + 'static {
    move |world: &mut World| {
        let (station, _) = the_neighbour(world);
        encounter_range::park_off(world, station, distance);
    }
}

/// Stand the player off the nearest ship that works for a station, and lock it.
#[cfg(feature = "debug")]
fn lock_a_neighbour_ship(world: &mut World) {
    kit::undock(world);
    let own = kit::player_at(world).expect("the player flies");
    let ship = world
        .query_filtered::<(Entity, &avian3d::prelude::Position), (
            With<TraderMarket>,
            With<SpaceshipRootMarker>,
            Without<StationMarker>,
            Without<PlayerSpaceshipMarker>,
        )>()
        .iter(world)
        .map(|(ship, at)| (Meters3::from_engine(at.0).distance(own).get(), ship))
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, ship)| ship)
        .expect("a station has ships that work for it");
    encounter_range::park_off(world, ship, Meters(230.0));
    let player = encounter_range::the_player(world).expect("the player flies");
    world.entity_mut(player).insert(TravelLock(Some(ship)));
}

/// Two armed ships of two living civilizations that are enemies, in front of
/// the player and nose to nose.
#[cfg(feature = "debug")]
fn set_two_patrols(world: &mut World) {
    let field = CivilizationField::new(DRILL_SEED);
    let mut pair = None;
    for node in (-1..=1).flat_map(|x| (-1..=1).flat_map(move |y| (-1..=1).map(move |z| [x, y, z])))
    {
        let one = field.civilization(node);
        if one.status != CivilizationStatusType::Living {
            continue;
        }
        let foe = field
            .neighbours(one.id.node)
            .into_iter()
            .find(|other| field.edge(one.id.node, other.id.node) == Some(RelationType::Enemy));
        if let Some(foe) = foe {
            pair = Some([one.id, foe.id]);
            break;
        }
    }
    let pair = pair.expect("the seed has two living civilizations at war near its origin");
    let at = kit::player_at(world).expect("the player flies");
    let player = encounter_range::the_player(world).expect("the player flies");
    let ahead = kit::nose_of(world, player);
    let side = ahead.cross(Vec3::Y).normalize_or(Vec3::X);
    world.entity_mut(player).insert(TravelLock(None));
    for (index, (civilization, way)) in pair.into_iter().zip([1.0, -1.0]).enumerate() {
        kit::set_relation(world, civilization, RelationType::Neutral);
        let ship = kit::turned(
            kit::ai_ship(
                &format!("patrol_{index}"),
                PATROL,
                Allegiance::Neutral,
                Meters3(at.get() + ahead * 420.0 + side * way * 220.0),
            ),
            Transform::default()
                .looking_to(-side * way, Vec3::Y)
                .rotation,
        );
        kit::spawn(world, &ship);
    }
    world.insert_resource(Patrols(pair));
}

/// The civilizations the two staged patrols fly for.
#[cfg(feature = "debug")]
#[derive(Resource)]
struct Patrols([CivilizationId; 2]);

/// Give each patrol the market a generated ship of its civilization carries.
/// It is what a pilot reads a ship's side from.
#[cfg(feature = "debug")]
fn enlist_the_patrols(world: &mut World) {
    let pair = world.resource::<Patrols>().0;
    for (index, civilization) in pair.into_iter().enumerate() {
        let Some(hull) = kit::hull_named(world, &format!("patrol_{index}")) else {
            continue;
        };
        let built = world.get::<ShipInventory>(hull).is_some()
            && world.get::<HullRadius>(hull).is_some()
            && world.get::<TraderMarket>(hull).is_none();
        if built {
            world.entity_mut(hull).insert(TraderMarket {
                cluster: ClusterType::RockOnly,
                civilization,
                role_preference: [0.0, 0.0, 0.0, 1.0],
                target: BTreeMap::new(),
            });
        }
    }
}

/// The middle between the two patrols, while both stand.
#[cfg(feature = "debug")]
fn between_the_patrols(world: &mut World) -> Option<Meters3> {
    let [one, other] = [0, 1].map(|index| {
        let hull = kit::hull_named(world, &format!("patrol_{index}"))?;
        kit::centre_of(world, hull)
    });
    Some(Meters3((one?.get() + other?.get()) / 2.0))
}

/// Take the two patrols and what broke off them out of the world. The player
/// and the ships of the station stay.
#[cfg(feature = "debug")]
fn dismiss_the_patrols(world: &mut World) {
    for index in 0..2 {
        if let Some(hull) = kit::hull_named(world, &format!("patrol_{index}")) {
            world.despawn(hull);
        }
    }
    kit::trim_the_wrecks(world, 0);
}

/// Turn the player's view so that `point` stands above the player's own hull,
/// which covers the middle of the screen.
#[cfg(feature = "debug")]
fn look_under(world: &mut World, point: Meters3) {
    let own = kit::player_at(world).expect("the player flies");
    let below = Vec3::Y * own.distance(point).get() * 0.32;
    aim_screen_centre_at(world, Meters3(point.get() - below).to_engine());
}

/// The hull that hails the player.
#[cfg(feature = "debug")]
fn the_caller(world: &World) -> Option<Entity> {
    let live = world.resource::<Encounters>().live.as_ref()?;
    encounter_range::body_wearing(world, live.bodies.first()?)
}

/// Whether a round of a patrol flies.
#[cfg(feature = "debug")]
fn rounds_fly(world: &World) -> bool {
    world
        .try_query_filtered::<(), With<TurretBulletProjectileMarker>>()
        .is_some_and(|mut rounds| rounds.iter(world).count() >= 6)
}

#[cfg(feature = "debug")]
trait WorldShots: Sized {
    /// Run `stage` and give the world a moment to answer it.
    fn stage(self, label: &str, stage: impl Fn(&mut World) + Send + Sync + 'static) -> Self;
    /// Keep the body `find` names in view above the player's hull until the
    /// camera rests on it.
    fn look_at(
        self,
        label: &str,
        find: impl Fn(&mut World) -> Option<Meters3> + Send + Sync + 'static,
    ) -> Self;
    /// Draw the interface `scale` times as large.
    fn ui_scale(self, scale: f32) -> Self;
    /// Open the interface on `pane`.
    fn pane(self, pane: InterfacePaneType) -> Self;
    /// Close the interface.
    fn fly_on(self) -> Self;
    /// Pick the rows of the Ships table one after the other, until the detail
    /// has a button whose name starts with `button`.
    fn ship_with(self, button: &'static str) -> Self;
    /// Wait for `sight`, then take `<lesson>.png`.
    fn still(self, lesson: &'static str, sight: Arc<Predicate>) -> Self;
}

#[cfg(feature = "debug")]
impl WorldShots for AutopilotPlugin<GameStates> {
    fn stage(self, label: &str, stage: impl Fn(&mut World) + Send + Sync + 'static) -> Self {
        self.step(label)
            .on_enter(stage)
            .until(frames(SETTLE_FRAMES))
            .add()
    }

    fn look_at(
        self,
        label: &str,
        find: impl Fn(&mut World) -> Option<Meters3> + Send + Sync + 'static,
    ) -> Self {
        self.step(label)
            .each(move |world: &mut World, _, _| {
                if let Some(point) = find(world) {
                    look_under(world, point);
                }
            })
            .until(frames(LOOK_FRAMES))
            .add()
    }

    fn ui_scale(self, scale: f32) -> Self {
        self.stage("set the interface scale", move |world: &mut World| {
            world.insert_resource(UiScale(scale));
        })
    }

    fn pane(self, pane: InterfacePaneType) -> Self {
        self.stage(&format!("open {pane:?}"), move |world: &mut World| {
            kit::open_pane(world, pane);
        })
    }

    fn fly_on(self) -> Self {
        self.stage("close the interface", |world: &mut World| {
            kit::show(world, PauseStates::Unpaused);
        })
    }

    fn ship_with(self, button: &'static str) -> Self {
        self.step(format!("find a ship with {button}"))
            .on_enter(|world: &mut World| world.insert_resource(RowSearch::default()))
            .each(move |world: &mut World, _, _| {
                if !names_from(world, button).is_empty() {
                    return;
                }
                let frame = world.resource::<RowSearch>().0;
                world.resource_mut::<RowSearch>().0 += 1;
                let rows = names_from(world, "ShipsRow-");
                if frame.is_multiple_of(ROW_FRAMES) && !rows.is_empty() {
                    let row = &rows[(frame / ROW_FRAMES) as usize % rows.len()];
                    kit::press(world, row);
                }
            })
            .until(a_node_called(button))
            .deadline(EVENT_SECS)
            .add()
    }

    fn still(self, lesson: &'static str, sight: Arc<Predicate>) -> Self {
        let file = format!("{lesson}.png");
        let written = file.clone();
        self.step(format!("{lesson}: the sight is there"))
            .until(sight)
            .deadline(EVENT_SECS)
            .add()
            .step(format!("settle before {lesson}"))
            .until(frames(SETTLE_FRAMES))
            .add()
            .step(format!("shoot {lesson}"))
            .on_enter(move |world: &mut World| {
                hide_status_bar(world);
                shoot(world, &file);
            })
            .until(shot_written(written))
            .deadline(SHOT_DEADLINE_SECS)
            .add()
    }
}

/// How much larger the interface is drawn, so that a reader can read it.
#[cfg(feature = "debug")]
const READING_SCALE: f32 = 1.5;

#[cfg(feature = "debug")]
fn the_walk() -> AutopilotPlugin<GameStates> {
    AutopilotPlugin::<GameStates>::new()
        .step("reach the main menu")
        .enter(GameStates::Loading)
        .until(state_is(GameStates::MainMenu))
        .deadline(STEP_DEADLINE_SECS)
        .add()
        .step("start a new game, docked")
        .on_enter(|world: &mut World| kit::new_game(world, DRILL_SEED, ROLE, false))
        .until(Arc::new(|world: &World| {
            encounter_range::window_streamed(world)
                && encounter_range::the_player(world)
                    .is_some_and(|player| world.get::<DockedShip>(player).is_some())
        }))
        .deadline(WORLD_SECS)
        .add()
        // The handbook shows these pictures small.
        .ui_scale(READING_SCALE)
        .pane(InterfacePaneType::Jobs)
        .still("map_goal", a_node_called("JobsGoalStep-"))
        .stage("pick an offer", press_first("JobsAvailableRow-"))
        .still("map_jobs", a_node_called("JobAccept-"))
        .pane(InterfacePaneType::Map)
        .still("map_read", a_node_called("MapReframe"))
        .click("show the sectors", "MapViewSectors")
        .still("map_sectors", a_node_called("MapChartMark"))
        .pane(InterfacePaneType::Factions)
        .still("faction_sides", a_node_called("FactionsRow-"))
        .pane(InterfacePaneType::Inventory)
        .stage("pick something to buy", press_first("InventoryRowPartner"))
        .still("cargo_prices", a_node_called("InventoryDraftConfirm"))
        .click("open the list of sides", "InventoryTarget")
        .stage("pick the storage", press_the_storage)
        .still("cargo_storage", a_node_called("InventoryTarget"))
        .click("pick a part of parts", "CraftRow-base/mechanism")
        .still("cargo_plan", a_node_called("CraftPlan"))
        .click("pick a research pack", "CraftRow-base/research_pack")
        .still("research_packs", a_node_called("CraftCost"))
        .pane(InterfacePaneType::Research)
        .still("research_tree", a_node_called("ResearchNode-"))
        .stage("load research packs", |world: &mut World| {
            kit::load_the_hold(world, &[("base/ResearchPack", 30)]);
        })
        .click("pick the first box", "ResearchNode-base/structural_parts")
        .click("start it", "ResearchStart")
        .click("pick the second box", "ResearchNode-base/gear_parts")
        .click("put it in the queue", "ResearchStart")
        .click("pick the third box", "ResearchNode-base/steel_smelting")
        .click("put it in the queue too", "ResearchStart")
        .still("research_queue", a_node_called("ResearchQueue-"))
        .stage("pick a box with no end", |world: &mut World| {
            assert!(kit::press(world, "ResearchNode-base/line_speed_3"));
        })
        .still("research_repeat", a_node_called("ResearchDetail"))
        .pane(InterfacePaneType::Hull)
        .stage("pick a section", press_first("HullSection-"))
        .still("hull_remove", a_node_called("HullDelete"))
        .stage("load ammunition", |world: &mut World| {
            kit::load_the_hold(
                world,
                &[
                    ("base/PdcRound", 400),
                    ("base/RailSlug", 12),
                    ("base/Torpedo", 6),
                ],
            );
        })
        .pane(InterfacePaneType::Inventory)
        .click("filter on ammunition", "InventoryFilter-Ammo")
        .still("cargo_ammo", a_node_called("InventoryRowOwnbase/PdcRound"))
        .stage("load contraband", |world: &mut World| {
            kit::load_the_hold(world, &[("base/UnmarkedCores", 12)]);
        })
        .click("filter on contraband", "InventoryFilter-Contraband")
        .still(
            "cargo_contraband",
            a_node_called("InventoryRowOwnbase/UnmarkedCores"),
        )
        .stage(
            "load a repair kit and hurt the hull",
            |world: &mut World| {
                kit::load_the_hold(world, &[("base/RepairKit", 3), ("base/HullPlate", 10)]);
                let player = encounter_range::the_player(world).expect("the player flies");
                for section in live_ship_sections(world, player) {
                    if let Some(mut health) = world.get_mut::<Health>(section) {
                        health.current = health.max * 0.45;
                    }
                }
            },
        )
        .click("filter on everything", "InventoryFilter-All")
        .click("pick the kit", "InventoryRowOwnbase/RepairKit")
        .still("hull_kit", a_node_called("InventoryUse"))
        .fly_on()
        .stage("lose a gun", |world: &mut World| {
            let player = encounter_range::the_player(world).expect("the player flies");
            let gun = kit::parts_of::<TurretSectionMarker>(world, player)
                .into_iter()
                .next()
                .expect("the start is armed");
            kit::kill(world, gun);
        })
        .pane(InterfacePaneType::Hull)
        .stage("pick the lost gun", press_first("HullLost-"))
        .click("fit the ship in the view", "HullFit")
        .still("hull_rebuild", a_node_called("HullRebuild-"))
        .stage("make the neighbours like us", |world: &mut World| {
            let (_, civilization) = the_neighbour(world);
            kit::set_relation(world, civilization, RelationType::Ally);
        })
        .pane(InterfacePaneType::Factions)
        .stage("pick them", |world: &mut World| {
            let (_, civilization) = the_neighbour(world);
            let row = format!("FactionsRow-{}", civilization.name());
            assert!(kit::press(world, &row), "`{row}` cannot be pressed");
        })
        .still("faction_friends", a_node_called("FactionsNeighbours"))
        .fly_on()
        .stage(
            "stand in front of a ship with people",
            lock_a_neighbour_ship,
        )
        .look_at("look at the ship", |world: &mut World| {
            let player = encounter_range::the_player(world)?;
            let ship = world.get::<TravelLock>(player)?.0?;
            kit::centre_of(world, ship)
        })
        .still("map_people", a_node_called("TargetInsetHUD"))
        .stage("leave for open space", kit::go_to_open_space)
        .stage("set two patrols against each other", set_two_patrols)
        .step("the patrols meet")
        .each(|world: &mut World, _, _| {
            enlist_the_patrols(world);
            if let Some(middle) = between_the_patrols(world) {
                look_under(world, middle);
            }
        })
        // The camera needs that long to rest on them. Longer, and they ram.
        .until(and(frames(SETTLE_FRAMES), Arc::new(rounds_fly)))
        .deadline(EVENT_SECS)
        .add()
        .still("faction_rivals", Arc::new(rounds_fly))
        .stage("take the patrols away", dismiss_the_patrols)
        .stage("somebody calls", |world: &mut World| {
            kit::fire_encounter(world, "base/distress_call");
        })
        .step("the caller is out there")
        .until(Arc::new(|world: &World| {
            world
                .get_resource::<Encounters>()
                .and_then(|encounters| encounters.live.as_ref())
                .is_some_and(|live| !live.bodies.is_empty())
        }))
        .deadline(EVENT_SECS)
        .add()
        .stage("go to it", |world: &mut World| {
            kit::close_on_the_encounter(world, Meters(260.0));
        })
        .look_at("look at the caller", |world: &mut World| {
            let hull = the_caller(world)?;
            kit::centre_of(world, hull)
        })
        // The words of a chip fold away after a few seconds, before the camera
        // rests on the caller.
        .stage("keep the words of the chip", |world: &mut World| {
            for mut dwell in world.query::<&mut ObjectiveChipDwell>().iter_mut(world) {
                dwell.open_secs = 60.0;
            }
        })
        .still("map_hail", frames(SETTLE_FRAMES))
        .stage("shoot at the station's people", |world: &mut World| {
            let (_, civilization) = the_neighbour(world);
            kit::set_relation(world, civilization, RelationType::Enemy);
            // The ship has to stand its fire until the picture is taken.
            let player = encounter_range::the_player(world).expect("the player flies");
            kit::toughen(world, player, 200.0);
        })
        .stage(
            "stand in front of its guns",
            face_the_station(Meters(900.0)),
        )
        .look_at("look at the station", |world: &mut World| {
            let (station, _) = the_neighbour(world);
            kit::centre_of(world, station)
        })
        .still("faction_enemies", Arc::new(rounds_fly))
        .stage("make peace and buy it", |world: &mut World| {
            let (station, civilization) = the_neighbour(world);
            kit::set_relation(world, civilization, RelationType::Neutral);
            kit::own_the_nearest_station(world);
            encounter_range::berth_and_dock(world, station);
        })
        .step("docked at our own station")
        .until(Arc::new(|world: &World| {
            encounter_range::the_player(world)
                .is_some_and(|player| world.get::<DockedShip>(player).is_some())
        }))
        .deadline(EVENT_SECS)
        .add()
        .pane(InterfacePaneType::Stations)
        .stage("pick it", press_first("StationsRow-"))
        .still("station_money", a_node_called("StationsCredits"))
        .pane(InterfacePaneType::Ships)
        .ship_with("ShipsWorkerJob-")
        .still("station_jobs", a_node_called("ShipsWorkerJob-"))
        .pane(InterfacePaneType::Stations)
        .stage("pick the station again", press_first("StationsRow-"))
        .click("switch to it", "StationsSwitch")
        .fly_on()
        .still(
            "station_control",
            Arc::new(|world: &World| {
                encounter_range::the_player(world)
                    .is_some_and(|player| world.get::<StationMarker>(player).is_some())
            }),
        )
        // The ship left at the port is an owned ship to switch to.
        .pane(InterfacePaneType::Ships)
        .ship_with("ShipsSwitch")
        .still("fleet_switch", a_node_called("ShipsSwitch"))
}
