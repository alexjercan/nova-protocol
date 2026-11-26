//! system_station_buy: a station holds its hulls for sale at sale spots
//! beside it, a buy takes one into the player's fleet at its full price
//! while the player stays in its ship, and a free Switch at the station
//! moves the player between the ships it owns there.
//!
//! Boots the shipped app (via [`editor_app`]), starts New Game on a pinned
//! seed the way the Create World modal does, and lets the window stream in
//! around the session's starting station, where the start docks the player.
//! The walk undocks and jumps to the origin, the spawn point before the
//! docked start: stations are a civilization apart, so the station it wants
//! never streams in round the start. Once the window stands round the origin
//! it picks the nearest generated station that is living, not on the Enemy
//! side, offers Refit, sells hulls, and stands outside the origin's cell.
//! The player jumps beside it and is put on a berth at a free port each
//! frame until the dock takes; the walk never flies the approach
//! (`system_station_docking` does).
//!
//! THE HOLD AND BOTH BALANCES ARE DISCLOSED FIXTURE STATE: once docked, the
//! hold is set to two section panels, and the player and the station each
//! hold 1,000,000 cr, so every hull is affordable. The buy and both
//! Switches go through the Ships pane's Buy and Switch buttons, the code
//! path a player clicks; the walk picks the ship's row through
//! `ShipsRuntime::picked`. THE BOUGHT SHIP'S BERTH IS ALSO FIXTURE STATE:
//! after the buy the walk puts the bought fleet ship on a berth at a free
//! port until it docks, as a fleet Dock order at an owned station would.
//! The first Switch moves the player into it and parks the old ship. Then
//! the player undocks and jumps away until the station's cell retires, and
//! jumps back until it thaws, docks, and Switches back into the old ship.
//! Then the
//! player leaves to the main menu, the leave save is read back off disk
//! through [`open_world`], and the world is loaded again in this process
//! through the Load screen.
//!
//! | # | marker | claim |
//! | - | - | - |
//! | 1 | `outcome: a station holds its hulls for sale at sale spots` | the station holds one hull for sale per docking port but two, each undocked at its own sale spot in the station's frame and inert: no driver, Neutral, not lootable |
//! | 2 | `outcome: a buy adds the hull to the fleet and the player stays in its ship` | a fleet ship of the player's own (`PlayerFleetMarker`, `OwnedShipMarker`, no contract) carries the bought hull's name and design within a cell of its spot; the player's design, hold and dock did not change; no ship of the player's is parked; the player paid the full price and the station took it, both as `ShipBuy`; `OnShipBought` fired once; storage did not change and nothing was stored |
//! | 3 | `outcome: a switch at the station hands the player the docked fleet ship` | the Ships pane lists the bought ship's row once, and its detail shows Switch; after the Switch the player's design and hold are the bought ship's, docked with the station through a new connection, the bought ship left the fleet, the old ship is parked as the player's own (`Owned`, `OwnedShipMarker`), docked, with its design and hold, neither balance moved and no buy was reported |
//! | 4 | `outcome: the retired record holds the parked hulls` | the cell is not live and the station's record lists every parked hull by name and listing, each hull for sale at its spot, the old ship with its sections and its hold |
//! | 5 | `outcome: the thawed station parks the same hulls` | the thawed station lists the same hulls in the same order, each hull for sale undocked at the same spot, the owned one docked, only the owned ones the player's, the old ship with its hold |
//! | 6 | `outcome: a switch hands the player the parked old ship back for free` | the Ships pane lists the old ship's row once, with Switch; after the Switch the player's design and hold are the old ship's, docked through a new connection, the bought hull is parked as the player's own, neither balance moved and no buy was reported |
//! | 7 | `outcome: the leave save holds the player's hull and the parked hulls` | the saved player carries the old ship's sections and none the bought hull adds; the saved station lists the same parked hulls, each hull for sale at its spot |
//! | 8 | `outcome: a loaded world gives back the player's hull and the parked hulls` | after Load the player's live sections and hold are the old ship's, and the station lists the same parked hulls, each hull for sale at its spot |
//!
//! Headless smoke test (needs a display, e.g. `Xvfb :99 & DISPLAY=:99`):
//! ```text
//! NOVA_AUTOPILOT=1 NOVA_AUTOPILOT_DEADLINE=3600 \
//!   cargo run --example system_station_buy --features debug
//! # look for: `station buy: PASS the loaded world gives back the player's hull and the parked hulls`,
//! #           `autopilot: cycle complete, no panic`
//! ```
//! Add `NOVA_CAPTURE=1 NOVA_CAPTURE_DIR=<dir>` to shoot the hulls for sale at
//! their spots as `station-buy-parked.png`, the Ships pane with the hull for
//! sale picked as `station-buy-offer.png`, the bought ship in the fleet as
//! `station-buy-joined.png`, the bought ship's Switch detail as
//! `station-buy-switch.png` and the old ship's as
//! `station-buy-switch-back.png`.

use bevy::prelude::*;
use clap::Parser;

#[derive(Parser)]
#[command(name = "system_station_buy")]
#[command(version = "1.0.0")]
#[command(
    about = "New Game on a pinned seed: dock at a living generated station that sells hulls, buy \
             one into the fleet, Switch to it, retire and thaw the station, Switch back, then \
             check both through a save and a Load. Autopilot-only correctness range",
    long_about = None
)]
struct Cli;

fn main() -> bevy::app::AppExit {
    let _ = Cli::parse();

    // This run's own settings: no player's saved world may be in the way.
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

    let mut app = nova_protocol::prelude::editor_app(true, None);

    #[cfg(feature = "debug")]
    {
        if std::env::var_os("NOVA_AUTOPILOT").is_some() {
            app.insert_resource(bevy::ecs::error::FallbackErrorHandler(
                bevy::ecs::error::panic,
            ));
        }
        // The fleet's 1920x1080, the size the Ships pane is shot at.
        app.add_systems(
            Startup,
            nova_protocol::nova_debug::harness::force_capture_resolution,
        );
        // No frame-time claim: the range holds counts, credits and ids.
        app.add_plugins(nova_probe::NovaProbePlugin::default().without_frametime());
        app.add_plugins(walk::BuyWatchPlugin);
        app.add_plugins(walk::script());
    }

    app.run()
}

#[cfg(feature = "debug")]
mod walk {
    use std::{
        collections::{BTreeMap, BTreeSet},
        sync::Arc,
    };

    use avian3d::prelude::{
        AngularVelocity, Collider, ColliderOf, ColliderTransform, LinearVelocity, Position,
        RigidBodyColliders, Rotation, Sensor, SpatialQuery, SpatialQueryFilter,
    };
    use bevy::ecs::system::SystemState;
    use nova_protocol::{
        nova_debug::harness::{
            press_action, release_action, shoot, AutopilotPlugin, Predicate, SHOT_DEADLINE_SECS,
        },
        nova_events::engine::GameEvent,
        nova_interface::{
            pane::InterfacePaneType,
            ships::prelude::{
                ShipKeyType, ShipsRuntime, SHIPS_BUY, SHIPS_DETAIL, SHIPS_ROW_PREFIX, SHIPS_SWITCH,
            },
        },
        prelude::*,
    };
    use nova_ui::widget::TextFieldValue;
    use nova_world::prelude::{
        desired_sectors, FrozenBody, FrozenBodyType, FrozenSector, FrozenSectors, SectorRoot,
        WorldConfig,
    };

    use super::*;

    /// The seed the range plays: `system_station_round_trip`'s seed, whose
    /// window around the origin holds a living Neutral station outside the
    /// origin's cell.
    const STATION_SEED: u32 = 10;

    const NEW_GAME_BUTTON: &str = "New Game Button";
    const WORLD_NAME_FIELD: &str = "World Name Field";
    const WORLD_NAME: &str = "Station Buy World";
    const SEED_FIELD: &str = "World Seed Field";
    const CREATE_WORLD_BUTTON: &str = "Create World Button";
    const WORLD_NEXT_BUTTON: &str = "World Next Button";
    /// The start role the walk picks: the scavenger's salvage hauler, whose
    /// forked bow stays one cell inboard of its port collar face. The first
    /// role's mining tug has a bow boom that can strike a berthed partner.
    const START_ROLE_BUTTON: &str = "Start Role Button: scavenger";
    const PAUSE_EXIT_BUTTON: &str = "Pause Exit Button";
    const BACK_TO_MENU_BUTTON: &str = "Back To Menu Button";
    const LOAD_BUTTON: &str = "Load Button";
    const LOAD_WORLD_BUTTON: &str = "Load World Button";

    /// The Ships pane's detail panel, which scrolls under the wheel.
    const STATION_PANEL: &str = SHIPS_DETAIL;

    /// The disclosed fixture hold, which stays in the old ship on the buy.
    const HELD_ITEM: &str = "SectionPanel";
    const HELD_COUNT: u32 = 2;
    /// The disclosed fixture balance of the player and of the station.
    const FIXTURE_CREDITS: u32 = 1_000_000;

    /// The PNGs the capture path shoots.
    const PARKED_SHOT: &str = "station-buy-parked.png";
    const OFFER_SHOT: &str = "station-buy-offer.png";
    const JOINED_SHOT: &str = "station-buy-joined.png";
    const SWITCH_SHOT: &str = "station-buy-switch.png";
    const BACK_SHOT: &str = "station-buy-switch-back.png";

    /// How far from the station the player parks before the berth.
    const PARK_DISTANCE: Meters = Meters(2_000.0);

    /// Seconds a load, a stream or a beat gets on a software-rendered GPU.
    const SESSION_SECS: f32 = 240.0;
    /// Seconds a click gets.
    const BEAT_SECS: f32 = 60.0;
    /// Frames the Ships pane gets to build its table and detail.
    const SETTLE_FRAMES: u32 = 10;
    /// The virtual clock's clamp on the software rasterizer.
    const WALK_CLOCK_SECS: f32 = 1.0;

    /// A parked hull as the walk compares it: its name, its listing, its
    /// design's section ids, its hold and, for a hull for sale, its spot in
    /// the station's frame.
    #[derive(Clone, Debug, PartialEq)]
    struct ParkedView {
        name: String,
        terms: ParkedHullType,
        sections: BTreeSet<String>,
        hold: BTreeMap<String, u32>,
        spot: Option<Vec3>,
    }

    /// What the walk recorded right before a buy or a Switch.
    #[derive(Clone, Debug)]
    struct BeforeBuy {
        player_cr: u32,
        station_cr: u32,
        hold: BTreeMap<String, u32>,
        storage: BTreeMap<String, u32>,
        /// The hull bought or switched to, its price (none for a Switch),
        /// name, design and hold.
        hull: Entity,
        price_cr: u32,
        name: String,
        offered: BTreeSet<String>,
        offered_hold: BTreeMap<String, u32>,
        /// The player's design and name before the buy.
        old: BTreeSet<String>,
        flown: String,
        parked: Vec<ParkedView>,
        connection: Entity,
        /// A hull for sale's spot, in the station's frame.
        spot: Option<Vec3>,
    }

    /// What the run saw and recorded between beats.
    #[derive(Resource, Default, Debug)]
    struct BuyWatch {
        /// Every buy, store and balance event, by name, with its payload.
        events: Vec<(String, serde_json::Value)>,
        /// The chosen station's typed id.
        id: Option<GeneratedBodyId>,
        /// The cell it stands in.
        cell: Option<SectorCoord>,
        /// The cell the retire jump lands in.
        away: Option<SectorCoord>,
        /// Where it stood when chosen, for the park point.
        position: Option<Meters3>,
        /// The station's docking ports.
        ports: usize,
        /// The facts right before the buy.
        buy: Option<BeforeBuy>,
        /// The bought ship in the fleet.
        joined: Option<Entity>,
        /// The facts right before the Switch to the bought ship.
        switch: Option<BeforeBuy>,
        /// The station's parked hulls as the player left it.
        left: Option<Vec<ParkedView>>,
        /// The entity that wore the station's id before the retire.
        retired: Option<Entity>,
        /// The facts right before the Switch back to the old ship.
        back: Option<BeforeBuy>,
        /// The station's parked hulls after the Switch back.
        after: Option<Vec<ParkedView>>,
        /// The Buy or Switch button the next click aims at.
        button: Option<String>,
        /// The ship whose Ships row the walk picks.
        aimed: Option<Entity>,
        /// The Ships table's rows of the aimed ship, seen before a Switch.
        rows: Vec<String>,
    }

    impl BuyWatch {
        fn named(&self, name: &str) -> Vec<&serde_json::Value> {
            self.events
                .iter()
                .filter(|(event, _)| event == name)
                .map(|(_, data)| data)
                .collect()
        }

        fn buy(&self) -> &BeforeBuy {
            self.buy
                .as_ref()
                .expect("station buy: the facts before the buy are recorded")
        }

        fn switch(&self) -> &BeforeBuy {
            self.switch
                .as_ref()
                .expect("station buy: the facts before the Switch are recorded")
        }

        fn back(&self) -> &BeforeBuy {
            self.back
                .as_ref()
                .expect("station buy: the facts before the Switch back are recorded")
        }
    }

    pub(super) struct BuyWatchPlugin;

    impl Plugin for BuyWatchPlugin {
        fn build(&self, app: &mut App) {
            app.init_resource::<BuyWatch>();
            app.add_systems(Update, hold_the_walk_clock);
            app.add_observer(|event: On<GameEvent>, mut watch: ResMut<BuyWatch>| {
                let name = event.name();
                if !matches!(name, "onshipbought" | "oncreditschanged" | "onstored") {
                    return;
                }
                let data = event.info().data.clone().unwrap_or_default();
                info!("station buy: {name} {data}");
                watch.events.push((name.to_string(), data));
            });
        }
    }

    /// Hold the virtual clock's clamp at [`WALK_CLOCK_SECS`] every frame: a
    /// scenario load hands `Time<Virtual>` back at its default.
    fn hold_the_walk_clock(mut time: ResMut<Time<Virtual>>) {
        let clamp = std::time::Duration::from_secs_f32(WALK_CLOCK_SECS);
        if time.max_delta() != clamp {
            time.set_max_delta(clamp);
        }
    }

    fn when(check: impl Fn(&World) -> bool + Send + Sync + 'static) -> Arc<Predicate> {
        Arc::new(check)
    }

    /// The one player ship, if exactly one stands.
    fn the_player(world: &World) -> Option<Entity> {
        let mut players = world.try_query_filtered::<Entity, With<PlayerSpaceshipMarker>>()?;
        let mut players = players.iter(world);
        let player = players.next()?;
        players.next().is_none().then_some(player)
    }

    fn player(world: &World) -> Entity {
        the_player(world).expect("station buy: exactly one player ship")
    }

    /// The entity wearing the chosen station's id, if one does.
    fn station_root(world: &World) -> Option<Entity> {
        let id = world.resource::<BuyWatch>().id.clone()?;
        let mut query = world.try_query::<(Entity, &GeneratedBodyId)>()?;
        query
            .iter(world)
            .find(|(_, worn)| **worn == id)
            .map(|(entity, _)| entity)
    }

    fn station(world: &World) -> Entity {
        station_root(world).expect("station buy: the station stands")
    }

    fn station_id(world: &World) -> GeneratedBodyId {
        world
            .resource::<BuyWatch>()
            .id
            .clone()
            .expect("station buy: the station is chosen")
    }

    fn credits(world: &World, root: Entity) -> u32 {
        world
            .get::<ShipCredits>(root)
            .expect("station buy: every ship carries a balance")
            .0
    }

    fn hold_map(inventory: &ShipInventory) -> BTreeMap<String, u32> {
        inventory
            .stacks()
            .map(|(item, count)| (item.to_string(), count))
            .collect()
    }

    fn hold_of(world: &World, root: Entity) -> BTreeMap<String, u32> {
        hold_map(
            world
                .get::<ShipInventory>(root)
                .expect("station buy: every ship carries a hold"),
        )
    }

    fn storage_map(world: &World, station: Entity) -> BTreeMap<String, u32> {
        world
            .get::<StationStorage>(station)
            .expect("station buy: a station root carries StationStorage")
            .stacks()
            .map(|(item, count)| (item.to_string(), count))
            .collect()
    }

    /// The ids of every live section of `root`.
    fn live_ids(world: &World, root: Entity) -> BTreeSet<String> {
        world
            .get::<Children>(root)
            .map_or_else(BTreeSet::new, |children| {
                children
                    .iter()
                    .filter(|child| world.get::<SectionMarker>(*child).is_some())
                    .filter_map(|child| world.get::<EntityId>(child).map(|id| id.0.clone()))
                    .collect()
            })
    }

    /// The ids of every section of `root`'s design.
    fn design_ids(world: &World, root: Entity) -> BTreeSet<String> {
        world
            .get::<ShipDesignSections>(root)
            .map_or_else(BTreeSet::new, |design| {
                design.0.iter().map(|section| section.id.clone()).collect()
            })
    }

    /// The hulls of `station` for sale or owned, in park order: the Station
    /// pane's hull rows.
    fn parked_hulls(world: &World, station: Entity) -> Vec<Entity> {
        world
            .get::<ParkedHulls>(station)
            .map_or_else(Vec::new, |parked| parked.iter().collect())
    }

    fn parked_view(world: &World, hull: Entity) -> ParkedView {
        ParkedView {
            name: world
                .get::<Name>(hull)
                .expect("station buy: a parked hull is named")
                .to_string(),
            terms: *world
                .get::<ParkedHullType>(hull)
                .expect("station buy: a parked hull is listed"),
            sections: design_ids(world, hull),
            hold: hold_of(world, hull),
            spot: world.get::<SaleSpot>(hull).map(|spot| spot.0.translation),
        }
    }

    /// Every hull `station` lists, as the walk compares them.
    fn parked_views(world: &World, station: Entity) -> Vec<ParkedView> {
        parked_hulls(world, station)
            .into_iter()
            .map(|hull| parked_view(world, hull))
            .collect()
    }

    /// The live docking ports mounted on `root`.
    fn ports_of(world: &mut World, root: Entity) -> Vec<Entity> {
        let ports: Vec<Entity> = world
            .query_filtered::<Entity, (With<DockingSectionMarker>, Without<SectionInactiveMarker>)>(
            )
            .iter(world)
            .collect();
        ports
            .into_iter()
            .filter(|port| mounted_on(world, *port, root))
            .collect()
    }

    fn mounted_on(world: &World, section: Entity, root: Entity) -> bool {
        let mut at = section;
        while let Some(parent) = world.get::<ChildOf>(at).map(ChildOf::parent) {
            if parent == root {
                return true;
            }
            at = parent;
        }
        false
    }

    /// Whether `ship` is docked with `station`.
    fn docked_with(world: &World, ship: Entity, station: Entity) -> bool {
        world.get::<DockedShip>(ship).is_some_and(|docked| {
            world
                .get::<DockingConnection>(docked.connection)
                .is_some_and(|connection| connection.joins(station))
        })
    }

    /// The station's first parked hull with `terms`.
    fn hull_of(world: &World, station: Entity, terms: fn(ParkedHullType) -> bool) -> Entity {
        parked_hulls(world, station)
            .into_iter()
            .find(|hull| {
                world
                    .get::<ParkedHullType>(*hull)
                    .is_some_and(|listed| terms(*listed))
            })
            .unwrap_or_else(|| panic!("station buy: no parked hull of the wanted listing"))
    }

    fn world_shape(world: &World) -> (Meters, i32) {
        let config = world.resource::<WorldConfig<NovaLayeredWorld>>();
        (config.sector_edge, config.active_radius)
    }

    /// The cell of the session's starting station, where the start docks the
    /// player, once the session and the world config stand.
    fn start_cell(world: &World) -> Option<SectorCoord> {
        let edge = world
            .get_resource::<WorldConfig<NovaLayeredWorld>>()?
            .sector_edge;
        let start = world.get_resource::<OpenWorldSession>()?.start.position;
        Some(SectorCoord::containing(start, edge))
    }

    fn live_cells(world: &World) -> BTreeSet<SectorCoord> {
        world
            .try_query::<&SectorRoot>()
            .map(|mut query| query.iter(world).map(|root| root.0).collect())
            .unwrap_or_default()
    }

    /// Advance once the world is armed around one player ship and the live
    /// set is exactly the window around `centre`.
    fn window_is(
        centre: impl Fn(&World) -> Option<SectorCoord> + Send + Sync + 'static,
    ) -> Arc<Predicate> {
        when(move |world| {
            if !world.contains_resource::<WorldConfig<NovaLayeredWorld>>()
                || the_player(world).is_none()
            {
                return false;
            }
            let Some(centre) = centre(world) else {
                return false;
            };
            let (_, radius) = world_shape(world);
            live_cells(world) == desired_sectors(centre, radius)
        })
    }

    /// Every ship the player owns at `station` is docked with it, and every
    /// hull for sale stands undocked at its spot.
    fn hulls_in_place(world: &World, station: Entity) -> bool {
        parked_hulls(world, station)
            .iter()
            .all(|hull| match world.get::<ParkedHullType>(*hull) {
                Some(ParkedHullType::Owned) => docked_with(world, *hull, station),
                _ => {
                    world.get::<DockedShip>(*hull).is_none()
                        && world.get::<SaleSpot>(*hull).is_some()
                }
            })
    }

    /// The station stands with its hulls parked, each in place.
    fn the_station_stands() -> Arc<Predicate> {
        when(|world| {
            station_root(world).is_some_and(|station| {
                world.get::<Position>(station).is_some()
                    && world.get::<PendingParkedHulls>(station).is_none()
                    && !parked_hulls(world, station).is_empty()
                    && hulls_in_place(world, station)
            })
        })
    }

    fn player_docked() -> Arc<Predicate> {
        when(|world| {
            the_player(world).is_some_and(|player| world.get::<DockedShip>(player).is_some())
        })
    }

    fn player_free() -> Arc<Predicate> {
        when(|world| {
            the_player(world).is_some_and(|player| world.get::<DockedShip>(player).is_none())
        })
    }

    /// The player flies the design `pick` reads off the record, every section
    /// live.
    fn flies(pick: fn(&BuyWatch) -> &BTreeSet<String>) -> Arc<Predicate> {
        when(move |world| {
            let Some(player) = the_player(world) else {
                return false;
            };
            let watch = world.resource::<BuyWatch>();
            let want = pick(watch);
            design_ids(world, player) == *want && live_ids(world, player) == *want
        })
    }

    /// The player's own fleet ship named `name`, if one flies.
    fn fleet_ship(world: &World, name: &str) -> Option<Entity> {
        world
            .try_query_filtered::<(Entity, &Name), (
                With<PlayerFleetMarker>,
                With<OwnedShipMarker>,
                Without<HireContract>,
            )>()?
            .iter(world)
            .find(|(_, found)| found.as_str() == name)
            .map(|(entity, _)| entity)
    }

    /// The buy reported and the bought hull flies in the fleet, while the
    /// player stays docked in its ship.
    fn joined() -> Arc<Predicate> {
        when(|world| {
            let watch = world.resource::<BuyWatch>();
            let Some(before) = watch.buy.as_ref() else {
                return false;
            };
            let Some(player) = the_player(world) else {
                return false;
            };
            !watch.named("onshipbought").is_empty()
                && fleet_ship(world, &before.name).is_some()
                && world
                    .get::<DockedShip>(player)
                    .is_some_and(|docked| docked.connection == before.connection)
        })
    }

    /// The Switch `pick` reads: the player flies the target, docked with
    /// the station through a new connection, and the old ship parked there,
    /// docked.
    fn switched(pick: fn(&BuyWatch) -> Option<&BeforeBuy>) -> Arc<Predicate> {
        when(move |world| {
            let watch = world.resource::<BuyWatch>();
            let Some(before) = pick(watch) else {
                return false;
            };
            let (Some(player), Some(station)) = (the_player(world), station_root(world)) else {
                return false;
            };
            live_ids(world, player) == before.offered
                && docked_with(world, player, station)
                && world
                    .get::<DockedShip>(player)
                    .is_some_and(|docked| docked.connection != before.connection)
                && parked_hulls(world, station).iter().any(|hull| {
                    world.get::<ParkedHullType>(*hull) == Some(&ParkedHullType::Owned)
                        && world.get::<Name>(*hull).map(Name::as_str) == Some(&before.flown)
                })
                && hulls_in_place(world, station)
        })
    }

    fn the_interface_shows(pane: InterfacePaneType) -> Arc<Predicate> {
        when(move |world| {
            world
                .get_resource::<State<PauseStates>>()
                .is_some_and(|pause| *pause.get() == PauseStates::Interface)
                && world
                    .get_resource::<InterfacePaneType>()
                    .is_some_and(|shown| *shown == pane)
        })
    }

    fn unpaused() -> Arc<Predicate> {
        when(|world| {
            world
                .get_resource::<State<PauseStates>>()
                .is_some_and(|pause| *pause.get() == PauseStates::Unpaused)
        })
    }

    fn the_button(world: &World) -> String {
        world
            .resource::<BuyWatch>()
            .button
            .clone()
            .expect("station buy: a Buy or Switch button is aimed at")
    }

    /// Whether the aimed Buy or Switch button lies inside the Ships detail
    /// panel's box, where a click lands on it.
    fn buy_button_in_view(world: &World) -> bool {
        match (
            ui_node_rect(world, &the_button(world)),
            ui_node_rect(world, STATION_PANEL),
        ) {
            (Some(button), Some(panel)) => {
                button.min.y >= panel.min.y && button.max.y <= panel.max.y
            }
            _ => false,
        }
    }

    /// The Ships table's rows named for the ship the Switch aims at.
    fn aimed_rows(world: &World) -> Vec<String> {
        let watch = world.resource::<BuyWatch>();
        let name = watch
            .aimed
            .and_then(|aimed| world.get::<Name>(aimed))
            .map_or_else(String::new, ToString::to_string);
        let row = format!("{SHIPS_ROW_PREFIX}{name}");
        world
            .try_query::<&Name>()
            .map(|mut names| {
                names
                    .iter(world)
                    .filter(|name| name.as_str() == row)
                    .map(|name| name.to_string())
                    .collect()
            })
            .unwrap_or_default()
    }

    /// Teleport the player to `position`, at rest.
    fn park_player(world: &mut World, position: Meters3) {
        let player = player(world);
        world.entity_mut(player).insert((
            Position(position.to_engine()),
            LinearVelocity::ZERO,
            AngularVelocity::ZERO,
        ));
        info!("station buy: the player jumps to {position:?}");
    }

    /// Where the player parks: [`PARK_DISTANCE`] from the station toward the
    /// origin, in the station's own cell.
    fn park_beside(world: &mut World) {
        let watch = world.resource::<BuyWatch>();
        let position = watch.position.expect("the station is chosen");
        let toward_origin = (-position.get()).normalize_or_zero();
        let beside = Meters3(position.get() + toward_origin * PARK_DISTANCE.get());
        let (edge, _) = world_shape(world);
        assert_eq!(
            SectorCoord::containing(beside, edge),
            watch.cell.expect("the station is chosen"),
            "station buy: the park point stands in the station's cell"
        );
        park_player(world, beside);
    }

    /// `section`'s position and rotation in `root`'s frame, by its mount chain.
    fn local_pose(world: &World, section: Entity, root: Entity) -> (Vec3, Quat) {
        let (mut position, mut rotation, mut at) = (Vec3::ZERO, Quat::IDENTITY, section);
        while at != root {
            let transform = world
                .get::<Transform>(at)
                .expect("station buy: a mounted section has a transform");
            position = transform.translation + transform.rotation * position;
            rotation = transform.rotation * rotation;
            at = world
                .get::<ChildOf>(at)
                .expect("station buy: a section's chain reaches its root")
                .parent();
        }
        (position, rotation)
    }

    /// The free, live docking ports mounted on `root`, lowest first.
    fn free_ports(world: &mut World, root: Entity) -> Vec<Entity> {
        let mut ports: Vec<Entity> = ports_of(world, root)
            .into_iter()
            .filter(|port| world.get::<DockedPort>(*port).is_none())
            .collect();
        ports.sort();
        ports
    }

    /// The lowest free, live docking port mounted on `root`.
    fn free_port(world: &mut World, root: Entity) -> Entity {
        free_ports(world, root)
            .into_iter()
            .next()
            .unwrap_or_else(|| panic!("station buy: {root:?} has no free docking port"))
    }

    /// The solid colliders of `root`, each with its pose in `root`'s frame.
    fn solid_colliders(world: &World, root: Entity) -> Vec<(Entity, Collider, Vec3, Quat)> {
        world
            .get::<RigidBodyColliders>(root)
            .into_iter()
            .flat_map(|colliders| colliders.iter())
            .filter(|collider| world.get::<Sensor>(*collider).is_none())
            .filter_map(|collider| {
                let shape = world.get::<Collider>(collider)?.clone();
                let local = world.get::<ColliderTransform>(collider)?;
                Some((collider, shape, local.translation, local.rotation))
            })
            .collect()
    }

    /// The berth at the free port of `station` that sets `player` clear of
    /// every other body, the port that faces most squarely away from the
    /// station's root first: the port, and the player's pose there. A berth
    /// is a teleport, and at a port beside a docked hull a wide hull lands
    /// inside it and the contact breaks both. The DOCK flight refuses such a
    /// pair; the walk must too.
    fn clear_berth(world: &mut World, station: Entity, player: Entity) -> (Vec3, Quat) {
        let player_port = free_port(world, player);
        let position = world.get::<Position>(station).expect("a station stands").0;
        let rotation = world.get::<Rotation>(station).expect("a station stands").0;
        let (own_at, own_rot) = local_pose(world, player_port, player);
        let mut ports: Vec<(Entity, f32)> = free_ports(world, station)
            .into_iter()
            .map(|port| {
                let (at, rotation) = local_pose(world, port, station);
                (port, (rotation * Vec3::NEG_Z).dot(at.normalize_or_zero()))
            })
            .collect();
        ports.sort_by(|a, b| b.1.total_cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        let shapes = solid_colliders(world, player);
        let excluded: Vec<Entity> = shapes
            .iter()
            .map(|(collider, ..)| *collider)
            .chain(
                world
                    .get::<RigidBodyColliders>(station)
                    .into_iter()
                    .flat_map(|c| c.iter()),
            )
            .collect();
        let berths: Vec<(Entity, Vec3, Quat)> = ports
            .iter()
            .map(|(port, _)| {
                let (port_at, port_rot) = local_pose(world, *port, station);
                let (at, turn) =
                    parked_hull_pose((position, rotation), (port_at, port_rot), (own_at, own_rot));
                (*port, at, turn)
            })
            .collect();
        let mut state = SystemState::<SpatialQuery>::new(world);
        let query = state
            .get(world)
            .expect("station buy: the spatial query is readable");
        let filter = SpatialQueryFilter::default().with_excluded_entities(excluded);
        let mut refused = Vec::new();
        for (port, at, turn) in berths {
            let hits: Vec<Entity> = shapes
                .iter()
                .flat_map(|(_, shape, offset, local)| {
                    query.shape_intersections(shape, at + turn * *offset, turn * *local, &filter)
                })
                .filter(|hit| world.get::<Sensor>(*hit).is_none())
                .collect();
            if hits.is_empty() {
                info!(
                    "station buy: berth at port {port:?}, clear of every other body; refused {refused:?}"
                );
                return (at, turn);
            }
            let bodies: Vec<String> = hits
                .iter()
                .map(|hit| {
                    let body = world.get::<ColliderOf>(*hit).map_or(*hit, |of| of.body);
                    world
                        .get::<Name>(body)
                        .map_or_else(|| format!("{body:?}"), |name| format!("{name} ({body:?})"))
                })
                .collect();
            refused.push((port, bodies));
        }
        panic!("station buy: every free port's berth meets another body: {refused:?}");
    }

    /// Put the player on a clear berth at the station's free port, moving
    /// and turning with the station, then ask to dock. Every frame until the
    /// dock takes, as `system_station_round_trip` does.
    fn berth_and_dock(world: &mut World) {
        let player = player(world);
        berth_and_dock_ship(world, player);
    }

    /// Put `ship` on a clear berth at the station's free port and ask to
    /// dock, as [`berth_and_dock`] does for the player.
    fn berth_and_dock_ship(world: &mut World, ship: Entity) {
        if world.get::<DockedShip>(ship).is_some() {
            return;
        }
        let player = ship;
        let is_player = world.get::<PlayerSpaceshipMarker>(ship).is_some();
        let station = station(world);
        let velocity = world
            .get::<LinearVelocity>(station)
            .map_or(Vec3::ZERO, |v| v.0);
        let spin = world
            .get::<AngularVelocity>(station)
            .map_or(Vec3::ZERO, |w| w.0);
        let (at, turn) = clear_berth(world, station, player);
        world.entity_mut(player).insert((
            Position(at),
            Rotation(turn),
            LinearVelocity(velocity),
            AngularVelocity(spin),
        ));
        // Point the mouse rig where the berth points the hull. Left on the
        // spawn heading, it turns the hull off the berth once a Switch lets
        // the old dock go, and the new hull finds no port pair to redock.
        let rigs: Vec<Entity> = if is_player {
            world
                .query_filtered::<Entity, With<PointRotationOutput>>()
                .iter(world)
                .collect()
        } else {
            Vec::new()
        };
        for rig in rigs {
            world.entity_mut(rig).insert((
                PointRotation {
                    initial_rotation: turn,
                },
                PointRotationOutput(turn),
            ));
        }
        world.trigger(DockingConnectionRequest {
            entity: player,
            target: station,
        });
    }

    fn set_field_text(world: &mut World, name: &str, text: &str) {
        let mut fields = world.query::<(&Name, &mut TextFieldValue)>();
        let (_, mut value) = fields
            .iter_mut(world)
            .find(|(found, _)| found.as_str() == name)
            .unwrap_or_else(|| panic!("station buy: no field named '{name}'"));
        value.0 = text.to_string();
    }

    /// Press and release a key action, one frame each.
    fn tap(
        script: AutopilotPlugin<GameStates>,
        label: &str,
        action: &'static str,
        landed: Arc<Predicate>,
    ) -> AutopilotPlugin<GameStates> {
        script
            .step(format!("station buy: press {label}"))
            .on_enter(press_action(action))
            .until(frames(1))
            .add()
            .step(format!("station buy: let {label} up"))
            .on_enter(release_action(action))
            .until(landed)
            .deadline(SESSION_SECS)
            .add()
    }

    /// Pick the nearest station that is living, not on the Enemy side,
    /// offers Refit, sells hulls, and stands outside the origin's cell, where
    /// the walk stands after its jump; choose the retire jump.
    fn choose_the_station(world: &mut World) {
        let (edge, radius) = world_shape(world);
        let mut stations: Vec<(f32, GeneratedBodyId, Vec3)> = world
            .query_filtered::<(
                &GeneratedBodyId,
                &Position,
                Option<&StationServices>,
                Has<DerelictShipMarker>,
                Option<&Allegiance>,
                Has<PendingParkedHulls>,
                Has<ParkedHulls>,
            ), With<StationMarker>>()
            .iter(world)
            .filter(
                |(_, position, services, derelict, allegiance, pending, parked)| {
                    station_offers(*services, *derelict, StationServiceType::Refit)
                        && (*pending || *parked)
                        && *allegiance != Some(&Allegiance::Enemy)
                        && SectorCoord::containing(Meters3::from_engine(position.0), edge)
                            != SectorCoord::ORIGIN
                },
            )
            .map(|(id, position, ..)| {
                (
                    Meters3::from_engine(position.0)
                        .distance(Meters3::ZERO)
                        .get(),
                    id.clone(),
                    position.0,
                )
            })
            .collect();
        stations.sort_by(|a, b| a.0.total_cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
        let Some((distance, id, at)) = stations.into_iter().next() else {
            panic!(
                "station buy: the window on seed {STATION_SEED} holds no living, non-Enemy \
                 station with Refit and parked hulls outside the origin's cell"
            );
        };
        let position = Meters3::from_engine(at);
        let cell = SectorCoord::containing(position, edge);
        let axes = [cell.x, cell.y, cell.z];
        let (axis, _) = axes
            .iter()
            .enumerate()
            .max_by_key(|(_, index)| index.abs())
            .expect("three axes");
        let mut away = [0; 3];
        away[axis] = axes[axis] - axes[axis].signum() * (radius + 1);
        let away = SectorCoord::new(away[0], away[1], away[2]);
        assert!(
            !desired_sectors(away, radius).contains(&cell),
            "station buy: the window around {away} leaves {cell} out"
        );
        info!("station buy: chose '{id}' in cell {cell}, {distance:.0} m out");
        let mut watch = world.resource_mut::<BuyWatch>();
        watch.id = Some(id);
        watch.cell = Some(cell);
        watch.away = Some(away);
        watch.position = Some(position);
    }

    /// Claim 1: the station holds one hull for sale per port but
    /// [`STATION_PORT_SURPLUS`], each undocked and inert at its own spot in
    /// the station's frame, so no hull for sale holds a port. A world ship
    /// may hold one: traffic docks at its own pace.
    fn assert_the_parked(world: &mut World) {
        let station = station(world);
        let ports = ports_of(world, station).len();
        let free = free_ports(world, station).len();
        let parked = parked_hulls(world, station);
        assert!(
            ports > STATION_PORT_SURPLUS,
            "station buy: the station has {ports} ports"
        );
        assert_eq!(
            parked.len(),
            ports - STATION_PORT_SURPLUS,
            "station buy: one hull for sale per port but the surplus"
        );
        let station_at = world.get::<Position>(station).expect("a station stands").0;
        let station_turn = world.get::<Rotation>(station).expect("a station stands").0;
        for hull in &parked {
            let view = parked_view(world, *hull);
            assert_eq!(
                view.terms,
                ParkedHullType::Sale,
                "station buy: '{}' is for sale",
                view.name
            );
            let spot = view
                .spot
                .unwrap_or_else(|| panic!("station buy: '{}' has no sale spot", view.name));
            let at = world.get::<Position>(*hull).expect("a hull stands").0;
            let found = station_turn.inverse() * (at - station_at);
            assert!(
                world.get::<DockedShip>(*hull).is_none() && found.distance(spot) < 0.01,
                "station buy: '{}' waits undocked at its spot {spot}, found at {found}",
                view.name
            );
            assert!(
                matches!(
                    world.get::<SpaceshipController>(*hull),
                    Some(SpaceshipController::None)
                ),
                "station buy: '{}' has no driver",
                view.name
            );
            assert_eq!(
                world.get::<Allegiance>(*hull),
                Some(&Allegiance::Neutral),
                "station buy: '{}' is Neutral",
                view.name
            );
            assert!(
                world.get::<LootableShipMarker>(*hull).is_none(),
                "station buy: '{}' is not lootable",
                view.name
            );
        }
        let names: Vec<String> = parked
            .iter()
            .map(|hull| parked_view(world, *hull).name)
            .collect();
        let spots: Vec<[f32; 3]> = parked
            .iter()
            .filter_map(|hull| parked_view(world, *hull).spot)
            .map(|spot| (spot * 10.0).to_array())
            .collect();
        world.resource_mut::<BuyWatch>().ports = ports;
        nova_probe::probe_marker(
            world,
            "outcome: a station holds its hulls for sale at sale spots",
            serde_json::json!({
                "station": station_id(world).to_string(),
                "ports": ports,
                "parked": names,
                "spots_m": spots,
            }),
        );
        info!("station buy: {ports} ports, {free} free, for sale {names:?} at spots {spots:?} m");
    }

    /// The facts before buying the hull for sale `hull` or switching to the
    /// owned ship `hull`, and aim the next click at its Buy or Switch
    /// button.
    fn record_before(world: &mut World, hull: Entity) -> BeforeBuy {
        let player = player(world);
        let station = station(world);
        let sale = world.get::<ParkedHullType>(hull) == Some(&ParkedHullType::Sale);
        let price_cr = if sale {
            let design = world
                .get::<ShipDesignSections>(hull)
                .expect("station buy: a hull for sale has a design");
            u32::try_from(hull_price_cr(
                world.resource::<GameItems>(),
                design.0.iter().map(|section| &section.config.base.build),
            ))
            .expect("the price fits")
        } else {
            0
        };
        let button = if sale { SHIPS_BUY } else { SHIPS_SWITCH };
        let mut watch = world.resource_mut::<BuyWatch>();
        watch.button = Some(button.to_string());
        watch.aimed = Some(hull);
        BeforeBuy {
            player_cr: credits(world, player),
            station_cr: credits(world, station),
            hold: hold_of(world, player),
            storage: storage_map(world, station),
            hull,
            price_cr,
            name: world
                .get::<Name>(hull)
                .expect("station buy: the ship is named")
                .to_string(),
            offered: design_ids(world, hull),
            offered_hold: hold_of(world, hull),
            old: design_ids(world, player),
            flown: world
                .get::<Name>(player)
                .expect("station buy: the player's ship has a name")
                .to_string(),
            spot: world.get::<SaleSpot>(hull).map(|spot| spot.0.translation),
            parked: parked_views(world, station),
            connection: world
                .get::<DockedShip>(player)
                .expect("station buy: the player is docked")
                .connection,
        }
    }

    /// Disclosed fixture state: the hold set to [`HELD_COUNT`] of
    /// [`HELD_ITEM`] and both balances set to [`FIXTURE_CREDITS`]. Then record
    /// the facts the buy of the first hull for sale must change.
    fn record_before_buy(world: &mut World) {
        let player = player(world);
        let station = station(world);
        let items = world.resource::<GameItems>().clone();
        {
            let mut hold = world
                .get_mut::<ShipInventory>(player)
                .expect("station buy: the player carries a hold");
            let stacks: Vec<(ItemDesignId, u32)> = hold
                .stacks()
                .map(|(item, count)| (item.clone(), count))
                .collect();
            for (item, count) in stacks {
                hold.remove(&item, count);
            }
            hold.add(&items, &HELD_ITEM.into(), HELD_COUNT);
        }
        world.get_mut::<ShipCredits>(player).expect("a balance").0 = FIXTURE_CREDITS;
        world.get_mut::<ShipCredits>(station).expect("a balance").0 = FIXTURE_CREDITS;
        info!(
            "station buy: fixture sets the hold to {HELD_COUNT} {HELD_ITEM} and both balances to \
             {FIXTURE_CREDITS} cr"
        );
        let hull = hull_of(world, station, |terms| terms == ParkedHullType::Sale);
        let before = record_before(world, hull);
        info!(
            "station buy: '{}' costs {} cr",
            before.name, before.price_cr
        );
        world.resource_mut::<BuyWatch>().buy = Some(before);
    }

    /// The money and the reports after the buy: both balances moved by the
    /// price as `ShipBuy` once, one `OnShipBought` stands, the buy's, and
    /// storage did not change.
    fn assert_the_money(world: &World, before: &BeforeBuy, buy: &BeforeBuy) {
        let player = player(world);
        let station = station(world);
        let watch = world.resource::<BuyWatch>();
        assert_eq!(
            storage_map(world, station),
            before.storage,
            "station buy: storage did not change"
        );
        assert!(
            watch.named("onstored").is_empty(),
            "station buy: nothing was stored"
        );
        assert_eq!(
            credits(world, player),
            before.player_cr - before.price_cr,
            "station buy: the player paid the full price on a buy and nothing on a Switch"
        );
        assert_eq!(
            credits(world, station),
            before.station_cr + before.price_cr,
            "station buy: the station took the full price on a buy and nothing on a Switch"
        );
        let causes = watch
            .named("oncreditschanged")
            .into_iter()
            .filter(|data| data["cause"] == "ShipBuy")
            .count();
        assert_eq!(
            causes, 2,
            "station buy: both balances moved as ShipBuy on the buy, and not on a Switch"
        );
        let reports = watch.named("onshipbought");
        assert_eq!(
            reports.len(),
            1,
            "station buy: one OnShipBought, the buy's; a Switch reports none"
        );
        let event = reports[0].clone();
        assert_eq!(event["hull"], buy.name.as_str());
        assert_eq!(event["price_cr"], buy.price_cr);
        assert!(
            event.get("trade_in_cr").is_none(),
            "station buy: OnShipBought carries no trade-in"
        );
    }

    /// Check the Switch `before` led to: the player flies the target with
    /// its hold, docked with the station through a new connection, the
    /// target's root is gone, and the hull the player flew is parked as the
    /// player's own, docked, with its design and hold, under the name it was
    /// flown as. Returns the station's parked hulls.
    fn assert_the_switch_of(world: &World, before: &BeforeBuy, buy: &BeforeBuy) -> Vec<ParkedView> {
        let player = player(world);
        let station = station(world);
        assert_eq!(before.price_cr, 0, "station buy: a Switch is free");
        assert_eq!(
            design_ids(world, player),
            before.offered,
            "station buy: the player's design is the target's"
        );
        assert_eq!(
            live_ids(world, player),
            before.offered,
            "station buy: every section of the target is live"
        );
        assert_eq!(
            hold_of(world, player),
            before.offered_hold,
            "station buy: the player has the target's hold"
        );
        assert_eq!(
            world.get::<Name>(player).map(Name::as_str),
            Some(before.name.as_str()),
            "station buy: the player's ship takes the target's name"
        );
        assert!(
            world.get_entity(before.hull).is_err(),
            "station buy: the target's root is gone"
        );
        assert!(
            docked_with(world, player, station),
            "station buy: the player docked with the station"
        );
        assert_ne!(
            world
                .get::<DockedShip>(player)
                .expect("station buy: the player is docked")
                .connection,
            before.connection,
            "station buy: the player docked through a new connection"
        );
        let old_ship = parked_hulls(world, station)
            .into_iter()
            .find(|hull| world.get::<Name>(*hull).map(Name::as_str) == Some(&before.flown))
            .expect("station buy: the old ship is parked");
        let old = parked_view(world, old_ship);
        assert_eq!(
            old.terms,
            ParkedHullType::Owned,
            "station buy: the old ship is parked as the player's own"
        );
        assert_eq!(
            old.sections, before.old,
            "station buy: the old ship keeps its design"
        );
        assert_eq!(
            old.hold, before.hold,
            "station buy: the old ship keeps its hold"
        );
        assert!(
            world.get::<OwnedShipMarker>(old_ship).is_some(),
            "station buy: the old ship is the player's own"
        );
        assert!(
            docked_with(world, old_ship, station),
            "station buy: the old ship is docked with the station"
        );
        assert!(
            matches!(
                world.get::<SpaceshipController>(old_ship),
                Some(SpaceshipController::None)
            ),
            "station buy: the old ship has no driver"
        );
        assert_the_money(world, before, buy);
        parked_views(world, station)
    }

    /// Claim 2: the buy adds the hull to the fleet at its spot and the
    /// player stays in its ship.
    fn assert_the_buy(world: &mut World) {
        let before = world.resource::<BuyWatch>().buy().clone();
        let player = player(world);
        let station = station(world);
        let joined = fleet_ship(world, &before.name).expect("station buy: the bought ship flies");
        assert_eq!(
            design_ids(world, joined),
            before.offered,
            "station buy: the fleet ship is the bought hull"
        );
        let spot = before
            .spot
            .expect("station buy: a hull for sale has a spot");
        let station_at = world.get::<Position>(station).expect("a station stands").0;
        let station_turn = world.get::<Rotation>(station).expect("a station stands").0;
        let at = world
            .get::<Position>(joined)
            .expect("the fleet ship stands")
            .0;
        let found = station_turn.inverse() * (at - station_at);
        assert!(
            found.distance(spot) < 1.0,
            "station buy: the bought ship joins within a cell of its spot {spot}, found at \
             {found}"
        );
        assert!(
            world.get_entity(before.hull).is_err(),
            "station buy: the hull for sale is no longer parked"
        );
        assert_eq!(
            design_ids(world, player),
            before.old,
            "station buy: the player stays in its ship"
        );
        assert_eq!(
            hold_of(world, player),
            before.hold,
            "station buy: the player keeps its hold"
        );
        assert_eq!(
            world
                .get::<DockedShip>(player)
                .map(|docked| docked.connection),
            Some(before.connection),
            "station buy: the player stays docked through the same connection"
        );
        assert!(
            parked_hulls(world, station)
                .iter()
                .all(|hull| world.get::<OwnedShipMarker>(*hull).is_none()),
            "station buy: a buy parks no ship of the player's"
        );
        assert_eq!(
            parked_hulls(world, station).len() + 1,
            before.parked.len(),
            "station buy: the station parks one hull fewer"
        );
        assert_the_money(world, &before, &before);
        world.resource_mut::<BuyWatch>().joined = Some(joined);
        nova_probe::probe_marker(
            world,
            "outcome: a buy adds the hull to the fleet and the player stays in its ship",
            serde_json::json!({
                "station": station_id(world).to_string(),
                "hull": before.name,
                "sections": before.offered.len(),
                "price_cr": before.price_cr,
                "flown": before.flown,
            }),
        );
        info!(
            "station buy: bought '{}' ({} sections) for {} cr into the fleet at its spot; the \
             player stays in '{}'",
            before.name,
            before.offered.len(),
            before.price_cr,
            before.flown
        );
    }

    /// Record the facts the Switch to the bought ship must change.
    fn record_before_switch(world: &mut World) {
        let joined = world
            .resource::<BuyWatch>()
            .joined
            .expect("station buy: the bought ship joined");
        let before = record_before(world, joined);
        info!("station buy: switching to '{}'", before.name);
        world.resource_mut::<BuyWatch>().switch = Some(before);
    }

    /// Claim 3: the Switch hands the player the bought ship docked at the
    /// station and parks the old one; then undock.
    fn assert_the_switch(world: &mut World) {
        let watch = world.resource::<BuyWatch>();
        let buy = watch.buy().clone();
        let before = watch.switch().clone();
        let rows = watch.rows.clone();
        assert_eq!(
            rows.len(),
            1,
            "station buy: the Ships table shows the bought ship's row once: {rows:?}"
        );
        let parked = assert_the_switch_of(world, &before, &buy);
        assert!(
            fleet_ship(world, &before.name).is_none(),
            "station buy: the bought ship left the fleet"
        );
        let names: Vec<&str> = parked.iter().map(|view| view.name.as_str()).collect();
        nova_probe::probe_marker(
            world,
            "outcome: a switch at the station hands the player the docked fleet ship",
            serde_json::json!({
                "station": station_id(world).to_string(),
                "hull": before.name,
                "player_cr": before.player_cr,
                "row": rows,
                "parked": names,
            }),
        );
        info!(
            "station buy: switched to '{}' for 0 cr; the station parks {names:?}",
            before.name
        );
        let player = player(world);
        world.trigger(DockingReleaseRequest { entity: player });
    }

    /// The station's parked hulls as the player leaves it for the retire.
    fn record_the_station_as_left(world: &mut World) {
        let station = station(world);
        let left = parked_views(world, station);
        let mut watch = world.resource_mut::<BuyWatch>();
        watch.left = Some(left);
        watch.retired = Some(station);
    }

    fn the_station_record(
        sector: Option<&FrozenSector>,
        id: &str,
        cell: SectorCoord,
    ) -> FrozenBody {
        match sector {
            Some(FrozenSector::Visited(bodies)) => bodies
                .iter()
                .find(|body| body.id() == Some(id))
                .cloned()
                .unwrap_or_else(|| panic!("station buy: {cell}'s record has no '{id}'")),
            other => panic!("station buy: {cell} froze as {other:?}, not a visit"),
        }
    }

    /// The parked hulls a station record lists, as the walk compares them.
    /// A record keeps a design, not its section list, so `sections` holds
    /// the ids of `want` the record carries.
    fn record_views(body: &FrozenBody, want: &[ParkedView]) -> Vec<ParkedView> {
        let FrozenBodyType::Station(station, _) = body.body() else {
            panic!("station buy: the station froze as {:?}", body.body());
        };
        station
            .parked()
            .iter()
            .zip(want.iter().map(Some).chain(std::iter::repeat(None)))
            .map(|(parked, want)| ParkedView {
                name: parked.name().to_string(),
                terms: parked.terms(),
                sections: want.map_or_else(BTreeSet::new, |want| {
                    want.sections
                        .iter()
                        .filter(|id| parked.ship().has_section(id))
                        .cloned()
                        .collect()
                }),
                hold: hold_map(parked.ship().inventory()),
                spot: (parked.terms() == ParkedHullType::Sale).then(|| parked.pose().translation),
            })
            .collect()
    }

    /// Claim 4: the retired record lists the parked hulls as left.
    fn assert_the_retire(world: &mut World) {
        let id = station_id(world).to_string();
        let watch = world.resource::<BuyWatch>();
        let cell = watch.cell.expect("chosen");
        let left = watch.left.clone().expect("left");
        let retired = watch.retired.expect("left");
        assert!(
            !live_cells(world).contains(&cell),
            "station buy: the station's cell {cell} is retired"
        );
        assert!(
            world.get_entity(retired).is_err(),
            "station buy: the retire despawned the station"
        );
        let body = the_station_record(world.resource::<FrozenSectors>().get(cell), &id, cell);
        let recorded = record_views(&body, &left);
        assert_eq!(
            recorded, left,
            "station buy: the record lists the parked hulls as left"
        );
        let names: Vec<&str> = recorded.iter().map(|view| view.name.as_str()).collect();
        nova_probe::probe_marker(
            world,
            "outcome: the retired record holds the parked hulls",
            serde_json::json!({ "id": id, "cell": cell.to_string(), "parked": names }),
        );
        info!("station buy: sector {cell} retired with '{id}' parking {names:?}");
    }

    /// Claim 5: the thawed station parks the same hulls, each hull for sale
    /// at its spot and the owned one docked.
    fn assert_the_thaw(world: &mut World) {
        let watch = world.resource::<BuyWatch>();
        let left = watch.left.clone().expect("left");
        let retired = watch.retired.expect("left");
        let station = station(world);
        assert_ne!(station, retired, "station buy: the thaw is a new entity");
        assert_eq!(
            parked_views(world, station),
            left,
            "station buy: the thawed station parks the same hulls"
        );
        for hull in parked_hulls(world, station) {
            let owned = world.get::<OwnedShipMarker>(hull).is_some();
            let listed_owned = world.get::<ParkedHullType>(hull) == Some(&ParkedHullType::Owned);
            assert_eq!(
                owned, listed_owned,
                "station buy: only a hull listed as owned is the player's own"
            );
        }
        let names: Vec<&str> = left.iter().map(|view| view.name.as_str()).collect();
        nova_probe::probe_marker(
            world,
            "outcome: the thawed station parks the same hulls",
            serde_json::json!({ "id": station_id(world).to_string(), "parked": names }),
        );
        info!("station buy: the thawed station parks {names:?}, each in place");
    }

    /// Record the facts the Switch back to the old ship must change.
    fn record_before_back(world: &mut World) {
        let station = station(world);
        let hull = hull_of(world, station, |terms| terms == ParkedHullType::Owned);
        let before = record_before(world, hull);
        info!("station buy: switching back to '{}'", before.name);
        world.resource_mut::<BuyWatch>().back = Some(before);
    }

    /// Claim 6: the Switch back hands the player the old ship for free;
    /// then undock.
    fn assert_the_back(world: &mut World) {
        let watch = world.resource::<BuyWatch>();
        let buy = watch.buy().clone();
        let before = watch.back().clone();
        let rows = watch.rows.clone();
        assert_eq!(
            rows.len(),
            1,
            "station buy: the Ships table shows the old ship's row once: {rows:?}"
        );
        assert_eq!(
            before.offered, buy.old,
            "station buy: the ship switched back to is the old ship"
        );
        assert_eq!(
            before.offered_hold, buy.hold,
            "station buy: the old ship still holds its hold"
        );
        let parked = assert_the_switch_of(world, &before, &buy);
        world.resource_mut::<BuyWatch>().after = Some(parked.clone());
        let names: Vec<&str> = parked.iter().map(|view| view.name.as_str()).collect();
        nova_probe::probe_marker(
            world,
            "outcome: a switch hands the player the parked old ship back for free",
            serde_json::json!({
                "station": station_id(world).to_string(),
                "hull": before.name,
                "player_cr": before.player_cr,
                "row": rows,
                "parked": names,
            }),
        );
        info!(
            "station buy: switched back to '{}' for 0 cr, {} cr before and after; the station \
             parks {names:?}",
            before.name, before.player_cr
        );
        let player = player(world);
        world.trigger(DockingReleaseRequest { entity: player });
    }

    /// Claim 7: the leave save holds the old ship and the parked hulls.
    fn assert_the_save(world: &mut World) {
        let id = station_id(world).to_string();
        let watch = world.resource::<BuyWatch>();
        let cell = watch.cell.expect("chosen");
        let buy = watch.buy().clone();
        let after = watch.after.clone().expect("switched back");
        let root = nova_assets::storage::worlds_root()
            .expect("station buy: the sandboxed CONFIG_ROOT gives a worlds root");
        let slug = world_slug(WORLD_NAME).expect("the world name has a slug");
        let (_folder, _lock, header, state) = open_world(
            &root,
            &slug,
            world.resource::<LoadedSectionPacks>(),
            world.resource::<GameStartRoles>(),
            world.resource::<GameItems>(),
            &RegisteredScenarios::from(world.resource::<GameScenarios>()),
            world.resource::<GameShipDesigns>(),
            world.resource::<GameTradeProfiles>(),
            world.resource::<GameRecipes>(),
            world.resource::<GameConsumables>(),
            world.resource::<GameEncounters>(),
        )
        .unwrap_or_else(|refusal| panic!("station buy: cannot open the leave save: {refusal}"));
        for section in &buy.old {
            assert!(
                state.player.ship.has_section(section),
                "station buy: the saved player carries the old ship's '{section}'"
            );
        }
        for section in buy.offered.difference(&buy.old) {
            assert!(
                !state.player.ship.has_section(section),
                "station buy: the saved player keeps no bought '{section}'"
            );
        }
        let body = the_station_record(state.sectors.get(cell), &id, cell);
        let saved = record_views(&body, &after);
        assert_eq!(saved, after, "station buy: the save lists the parked hulls");
        let names: Vec<&str> = saved.iter().map(|view| view.name.as_str()).collect();
        nova_probe::probe_marker(
            world,
            "outcome: the leave save holds the player's hull and the parked hulls",
            serde_json::json!({
                "slug": slug,
                "generation": header.generation,
                "format": header.format,
                "sections": buy.old.len(),
                "parked": names,
            }),
        );
        info!(
            "station buy: save generation {} (format {}) holds the old ship and parks {names:?}",
            header.generation, header.format
        );
    }

    /// Claim 8: the loaded world gives back the old ship and the parked
    /// hulls.
    fn assert_the_load(world: &mut World) {
        let watch = world.resource::<BuyWatch>();
        let buy = watch.buy().clone();
        let after = watch.after.clone().expect("switched back");
        let player = player(world);
        let station = station(world);
        assert_eq!(
            live_ids(world, player),
            buy.old,
            "station buy: the loaded player's live sections are the old ship's"
        );
        assert_eq!(
            hold_of(world, player),
            buy.hold,
            "station buy: the loaded player holds the old ship's hold"
        );
        assert_eq!(
            parked_views(world, station),
            after,
            "station buy: the loaded station parks the same hulls"
        );
        let names: Vec<&str> = after.iter().map(|view| view.name.as_str()).collect();
        nova_probe::probe_marker(
            world,
            "outcome: a loaded world gives back the player's hull and the parked hulls",
            serde_json::json!({
                "id": station_id(world).to_string(),
                "sections": buy.old.len(),
                "parked": names,
            }),
        );
        info!(
            "station buy: PASS the loaded world gives back the player's hull and the parked \
             hulls {names:?}"
        );
    }

    /// Click the Buy or Switch button [`BuyWatch::button`] names, the beats
    /// `click_named` appends with the name read at run time: which row a
    /// hull takes is known only once it is parked.
    fn click_the_button(
        script: AutopilotPlugin<GameStates>,
        label: &str,
        landed: Arc<Predicate>,
    ) -> AutopilotPlugin<GameStates> {
        script
            .step(format!("{label}: the button is up"))
            .until(when(|world| {
                ui_node_rect(world, &the_button(world)).is_some()
            }))
            .deadline(BEAT_SECS)
            .add()
            .step(format!("{label}: aim"))
            .on_enter(|world: &mut World| hover_named(the_button(world))(world))
            .each(|world, _, _| keep_hovering_named(the_button(world))(world))
            .until(when(|world| pointer_over_node(the_button(world))(world)))
            .deadline(BEAT_SECS)
            .add()
            .step(format!("{label}: press"))
            .on_enter(press_mouse(MouseButton::Left))
            .until(pointer_pressed())
            .deadline(BEAT_SECS)
            .add()
            .step(format!("{label}: release"))
            .on_enter(release_mouse(MouseButton::Left))
            .until(landed)
            .deadline(SESSION_SECS)
            .add()
    }

    /// Open the interface on the Ships pane, pick the aimed ship's row and
    /// scroll its Buy or Switch button into view.
    fn open_the_hull_list(
        script: AutopilotPlugin<GameStates>,
        label: &str,
    ) -> AutopilotPlugin<GameStates> {
        tap(
            script,
            &format!("the interface key ({label})"),
            "interface_toggle",
            when(|world| {
                world
                    .get_resource::<State<PauseStates>>()
                    .is_some_and(|pause| *pause.get() == PauseStates::Interface)
            }),
        )
        .click_named(
            &format!("station buy: open the Ships pane ({label})"),
            "InterfaceTabShips",
            the_interface_shows(InterfacePaneType::Ships),
            SESSION_SECS,
        )
        .step(format!("station buy: pick the hull's row ({label})"))
        .on_enter(|world: &mut World| {
            let hull = world
                .resource::<BuyWatch>()
                .aimed
                .expect("station buy: a hull is aimed at");
            world.resource_mut::<ShipsRuntime>().picked = Some(ShipKeyType::Ship(hull));
        })
        .until(when(|world| {
            ui_node_rect(world, &the_button(world)).is_some()
        }))
        .deadline(BEAT_SECS)
        .add()
        .step(format!("station buy: settle the detail ({label})"))
        .until(frames(SETTLE_FRAMES))
        .add()
        // The verb can stand past the bottom of a short panel: the wheel
        // over the panel scrolls it into view.
        .step(format!(
            "station buy: scroll the button into view ({label})"
        ))
        .each(|world, _, frame| {
            keep_hovering_named(STATION_PANEL)(world);
            if frame % 2 == 1 && !buy_button_in_view(world) {
                scroll_lines(-1.0)(world);
            }
        })
        .until(when(buy_button_in_view))
        .deadline(SESSION_SECS)
        .add()
        .step(format!("station buy: settle the scroll ({label})"))
        .until(frames(SETTLE_FRAMES))
        .add()
    }

    /// The walk. Every beat waits on a world value.
    pub(super) fn script() -> AutopilotPlugin<GameStates> {
        let script = AutopilotPlugin::<GameStates>::new()
            .step("station buy: reach the main menu")
            .until(ui_node_present(NEW_GAME_BUTTON))
            .deadline(SESSION_SECS)
            .add()
            .click_named(
                "station buy: click New Game",
                NEW_GAME_BUTTON,
                ui_node_present(WORLD_NEXT_BUTTON),
                BEAT_SECS,
            )
            .step("station buy: name the world and enter the seed")
            .on_enter(|world: &mut World| {
                set_field_text(world, WORLD_NAME_FIELD, WORLD_NAME);
                set_field_text(world, SEED_FIELD, &STATION_SEED.to_string());
            })
            .until(frames(2))
            .add()
            .step("station buy: click Next: the seed is drawn")
            .until(world_seed_drawn())
            .deadline(BEAT_DEADLINE_SECS)
            .add()
            .click_named(
                "station buy: click Next",
                WORLD_NEXT_BUTTON,
                ui_node_present(CREATE_WORLD_BUTTON),
                BEAT_SECS,
            )
            .click_named(
                "station buy: pick the start role",
                START_ROLE_BUTTON,
                pointer_released(),
                BEAT_SECS,
            )
            .click_named(
                "station buy: click Create",
                CREATE_WORLD_BUTTON,
                state_is(GameStates::Playing),
                SESSION_SECS,
            )
            .step("station buy: the window streams in around the start")
            .until(window_is(start_cell))
            .deadline(SESSION_SECS)
            .add()
            .step("station buy: the start docks the player at its starting station")
            .until(and(player_docked(), frames(SETTLE_FRAMES)))
            .deadline(SESSION_SECS)
            .add()
            .step("station buy: undock from the starting station")
            .on_enter(|world: &mut World| {
                let player = player(world);
                world.trigger(DockingReleaseRequest { entity: player });
            })
            .until(and(player_free(), frames(SETTLE_FRAMES)))
            .deadline(SESSION_SECS)
            .add()
            .step("station buy: jump to the origin, the spawn before the docked start")
            .on_enter(|world: &mut World| park_player(world, Meters3::ZERO))
            .until(window_is(|_| Some(SectorCoord::ORIGIN)))
            .deadline(SESSION_SECS)
            .add()
            .step("station buy: choose the station")
            .on_enter(choose_the_station)
            .add()
            .step("station buy: jump to the station's side")
            .on_enter(park_beside)
            .until(and(
                window_is(|world| world.resource::<BuyWatch>().cell),
                the_station_stands(),
            ))
            .deadline(SESSION_SECS)
            .add()
            .step("station buy: assert the parked hulls")
            .on_enter(assert_the_parked)
            .add()
            .step("station buy: berth and dock")
            .each(|world, _, _| berth_and_dock(world))
            .until(player_docked())
            .deadline(SESSION_SECS)
            .add()
            .step("station buy: settle the dock")
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("station buy: shoot the parked hulls")
            .on_enter(|world: &mut World| shoot(world, PARKED_SHOT))
            .until(shot_written(PARKED_SHOT))
            .deadline(SHOT_DEADLINE_SECS)
            .add()
            .step("station buy: set the fixture and record the balances")
            .on_enter(record_before_buy)
            .until(frames(1))
            .add();
        let script = open_the_hull_list(script, "buy")
            .step("station buy: shoot the picked hull for sale")
            .on_enter(|world: &mut World| shoot(world, OFFER_SHOT))
            .until(shot_written(OFFER_SHOT))
            .deadline(SHOT_DEADLINE_SECS)
            .add();
        let script = click_the_button(
            script,
            "station buy: buy the first hull for sale",
            // The hull for sale's root goes as it joins the fleet.
            when(|world| {
                world
                    .resource::<BuyWatch>()
                    .buy
                    .as_ref()
                    .is_some_and(|buy| world.get_entity(buy.hull).is_err())
            }),
        );
        // The pane pushed its reports under the interface pause; the tracker
        // drains them once the clock runs again.
        let script = tap(script, "the interface key", "interface_toggle", unpaused())
            .step("station buy: the buy reports and the hull joins the fleet")
            .until(joined())
            .deadline(SESSION_SECS)
            .add()
            .step("station buy: assert the buy")
            .on_enter(assert_the_buy)
            .add()
            .step("station buy: settle the view")
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("station buy: shoot the bought ship in the fleet")
            .on_enter(|world: &mut World| shoot(world, JOINED_SHOT))
            .until(shot_written(JOINED_SHOT))
            .deadline(SHOT_DEADLINE_SECS)
            .add()
            .step("station buy: berth and dock the bought ship at a free port")
            .each(|world, _, _| {
                let joined = world.resource::<BuyWatch>().joined.expect("joined");
                berth_and_dock_ship(world, joined);
            })
            .until(when(|world| {
                world
                    .resource::<BuyWatch>()
                    .joined
                    .is_some_and(|joined| docked_with(world, joined, station(world)))
            }))
            .deadline(SESSION_SECS)
            .add()
            .step("station buy: record the Switch")
            .on_enter(record_before_switch)
            .until(frames(1))
            .add();
        let script = open_the_hull_list(script, "switch")
            .step("station buy: the Ships table shows the bought ship to switch to")
            .until(when(|world| !aimed_rows(world).is_empty()))
            .deadline(BEAT_SECS)
            .add()
            .step("station buy: record the bought ship's row")
            .on_enter(|world: &mut World| {
                let rows = aimed_rows(world);
                info!("station buy: the Ships table shows {rows:?}");
                world.resource_mut::<BuyWatch>().rows = rows;
            })
            .add()
            .step("station buy: shoot the Switch row")
            .on_enter(|world: &mut World| shoot(world, SWITCH_SHOT))
            .until(shot_written(SWITCH_SHOT))
            .deadline(SHOT_DEADLINE_SECS)
            .add();
        let script = click_the_button(
            script,
            "station buy: switch to the bought ship",
            flies(|watch| &watch.switch().offered),
        );
        // The Switch swaps the root's ports, so for a frame the player docks
        // nowhere; docked again at a refit station, the interface key there
        // opens the catalogue. Escape closes the interface from any pane.
        let script = script
            .step("station buy: the bought ship docks")
            .until(switched(|watch| watch.switch.as_ref()))
            .deadline(SESSION_SECS)
            .add()
            .step("station buy: press escape")
            .on_enter(press_key(KeyCode::Escape))
            .until(frames(1))
            .add()
            .step("station buy: let escape go, the interface closed")
            .on_enter(release_key(KeyCode::Escape))
            .until(unpaused())
            .deadline(BEAT_SECS)
            .add()
            .step("station buy: assert the Switch, and undock")
            .on_enter(assert_the_switch)
            .until(player_free())
            .deadline(SESSION_SECS)
            .add()
            .step("station buy: record the station as left")
            .on_enter(record_the_station_as_left)
            .add()
            .step("station buy: jump away until the station's cell retires")
            .on_enter(|world: &mut World| {
                let (edge, _) = world_shape(world);
                let away = world.resource::<BuyWatch>().away.expect("chosen");
                park_player(world, away.centre(edge));
            })
            .until(window_is(|world| world.resource::<BuyWatch>().away))
            .deadline(SESSION_SECS)
            .add()
            .step("station buy: assert the retired record")
            .on_enter(assert_the_retire)
            .add()
            .step("station buy: jump back to the station's side")
            .on_enter(park_beside)
            .until(and(
                window_is(|world| world.resource::<BuyWatch>().cell),
                the_station_stands(),
            ))
            .deadline(SESSION_SECS)
            .add()
            .step("station buy: assert the thaw")
            .on_enter(assert_the_thaw)
            .add()
            .step("station buy: berth and dock again")
            .each(|world, _, _| berth_and_dock(world))
            .until(player_docked())
            .deadline(SESSION_SECS)
            .add()
            .step("station buy: record the Switch back")
            .on_enter(record_before_back)
            .until(frames(1))
            .add();
        let script = open_the_hull_list(script, "switch back")
            .step("station buy: the Ships table shows the old ship to switch to")
            .until(when(|world| !aimed_rows(world).is_empty()))
            .deadline(BEAT_SECS)
            .add()
            .step("station buy: record the old ship's row")
            .on_enter(|world: &mut World| {
                let rows = aimed_rows(world);
                info!("station buy: the Ships table shows {rows:?}");
                world.resource_mut::<BuyWatch>().rows = rows;
            })
            .add()
            .step("station buy: shoot the Switch back row")
            .on_enter(|world: &mut World| shoot(world, BACK_SHOT))
            .until(shot_written(BACK_SHOT))
            .deadline(SHOT_DEADLINE_SECS)
            .add();
        let script = click_the_button(
            script,
            "station buy: switch back to the old ship",
            flies(|watch| &watch.back().offered),
        );
        script
            .step("station buy: the old ship docks")
            .until(switched(|watch| watch.back.as_ref()))
            .deadline(SESSION_SECS)
            .add()
            .step("station buy: press escape again")
            .on_enter(press_key(KeyCode::Escape))
            .until(frames(1))
            .add()
            .step("station buy: let escape go again, the interface closed")
            .on_enter(release_key(KeyCode::Escape))
            .until(unpaused())
            .deadline(BEAT_SECS)
            .add()
            .step("station buy: assert the Switch back, and undock")
            .on_enter(assert_the_back)
            .until(player_free())
            .deadline(SESSION_SECS)
            .add()
            .step("station buy: open the pause menu")
            .on_enter(press_key(KeyCode::Escape))
            .until(ui_node_present(PAUSE_EXIT_BUTTON))
            .deadline(BEAT_SECS)
            .add()
            .step("station buy: let escape go")
            .on_enter(release_key(KeyCode::Escape))
            .add()
            .click_named(
                "station buy: click Back to Main Menu",
                BACK_TO_MENU_BUTTON,
                state_is(GameStates::MainMenu),
                SESSION_SECS,
            )
            .step("station buy: assert the leave save")
            .on_enter(assert_the_save)
            .add()
            .click_named(
                "station buy: click Load",
                LOAD_BUTTON,
                ui_node_present(format!(
                    "Load World Row: {}",
                    world_slug(WORLD_NAME).expect("the world name has a slug")
                )),
                BEAT_SECS,
            )
            .click_named(
                "station buy: select the world",
                &format!(
                    "Load World Row: {}",
                    world_slug(WORLD_NAME).expect("the world name has a slug")
                ),
                frames(2),
                BEAT_SECS,
            )
            .click_named(
                "station buy: click Load World",
                LOAD_WORLD_BUTTON,
                state_is(GameStates::Playing),
                SESSION_SECS,
            )
            .step("station buy: the loaded window streams the station back")
            .until(and(
                window_is(|world| world.resource::<BuyWatch>().cell),
                and(the_station_stands(), flies(|watch| &watch.back().offered)),
            ))
            .deadline(SESSION_SECS)
            .add()
            .step("station buy: assert the loaded world")
            .on_enter(assert_the_load)
            .add()
    }
}
