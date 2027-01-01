//! system_station_storage: a living generated station trades with the docked
//! player and keeps what the player stores, through a retire, a thaw and a
//! save.
//!
//! Boots the shipped app (via [`editor_app`]), starts New Game on a pinned
//! seed the way the Create World modal does, and lets the window stream in
//! around the session's starting station, where the start docks the player.
//! The walk undocks and jumps to the origin, the spawn point before the
//! docked start: stations are a civilization apart, so the station it wants
//! never streams in round the start. Once the window stands round the origin
//! it picks the nearest generated station that is living, not on the Enemy
//! side, and stands outside the origin's cell. THE
//! HOLD AND THE BALANCE ARE DISCLOSED FIXTURE STATE: the player's hold is set
//! to one section panel more than the station's storage cap takes, plus 3
//! rations, and its balance to 1,000 cr, so the walk does not depend on what
//! the start role spawns with. The player jumps
//! beside the station and is put on a berth at its collar each frame until the
//! dock takes; the walk never flies the approach (`system_station_docking`
//! does).
//!
//! Every move after the dock goes through the Inventory pane by clicks: buy a
//! hull plate, sell a ration, store five panels and the plate. The expected
//! credits are what one unit costs and earns at the station's stock at the
//! choice, read through the market's bulk quotes the trade itself pays by. A
//! Buy pays the ask at the stock it leaves. (The walk once bought a turret barrel at
//! the catalog's 60 cr: the waystation stocks no turret parts and a trader
//! prices by its market, so the bought item is now the hull plate every
//! station's goods stock holds.) The player
//! undocks and jumps away until the station's cell retires, and the cell's
//! record must hold the station's storage. The jump back thaws a new station
//! entity; the player docks again and withdraws both stacks, and the counts
//! must be the ones stored. Then a store of one panel more than the empty
//! storage's cap takes (the cap is 1 t at advancement 0, once 100 kg) must
//! refuse on the form with Confirm disabled, two panels are stored, and the player
//! leaves to the main menu. The leave save is read back off disk through
//! [`open_world`], and the world is loaded again in this process through the
//! Load screen: the thawed station must hold the two panels.
//!
//! | # | marker | claim |
//! | - | - | - |
//! | 1 | `outcome: the docked player buys and sells at a living station` | a Buy and a Sell through the pane move items and credits by the item's ask and bid, and fire `OnTraded` once each |
//! | 2 | `outcome: the player stores parts in the station's storage` | a Give to the Storage Target moves the stacks from the hold to the station's storage with no credits, and fires `OnStored` once per stack with the station as subject |
//! | 3 | `outcome: the retired station's record holds its storage` | the retired cell's record holds the station with the stored stacks |
//! | 4 | `outcome: the thawed station gives back the same stacks` | the thawed station is a new entity holding the stored stacks; a Take of each from the Storage Target moves it back, the hold counts are the ones before the store, and `OnWithdrawn` fires once per stack |
//! | 5 | `outcome: a store past the cap refuses on the form` | one panel more than the empty storage's cap takes shows the total weight beside `<cap> free` in the danger tone with Confirm disabled, and nothing moves |
//! | 6 | `outcome: the leave save holds the station's storage` | the leave save, read with [`open_world`], holds the station in its cell with the two stored panels |
//! | 7 | `outcome: a loaded world gives the station its storage back` | after Load, the station stands under its id with the two stored panels |
//!
//! ONE SUBJECT: station storage and trade through the pane, kept across a
//! retire and a save. The planners' refusal order is unit-tested in
//! `nova_gameplay::inventory`; the pane's gate per partner in
//! `nova_interface::inventory::tests`.
//!
//! Headless smoke test (needs a display, e.g. `Xvfb :99 & DISPLAY=:99`):
//! ```text
//! NOVA_AUTOPILOT=1 NOVA_AUTOPILOT_DEADLINE=1800 \
//!   cargo run --example system_station_storage --features debug
//! # look for: `station storage: PASS the loaded station holds 2 Panel`,
//! #           `autopilot: cycle complete, no panic`
//! ```

use bevy::prelude::*;
use clap::Parser;

#[derive(Parser)]
#[command(name = "system_station_storage")]
#[command(version = "1.0.0")]
#[command(
    about = "New Game on a pinned seed, then dock at a living generated station, buy, sell and \
             store through the Inventory pane, retire and thaw the station, withdraw, refuse an \
             over-cap store, and check the storage through a save and a Load. Autopilot-only \
             correctness range",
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
    // The script reads a world that stands still behind the TAB interface.
    app.insert_resource(nova_protocol::prelude::InterfaceTimeType::Stops);

    #[cfg(feature = "debug")]
    {
        if std::env::var_os("NOVA_AUTOPILOT").is_some() {
            app.insert_resource(bevy::ecs::error::FallbackErrorHandler(
                bevy::ecs::error::panic,
            ));
        }
        // No frame-time claim: the range holds counts, credits and records.
        app.add_plugins(nova_probe::NovaProbePlugin::default().without_frametime());
        // The Inventory pane draws one list at a time in a narrower
        // window, and the walk clicks both the hold's and the station's.
        app.add_systems(
            Startup,
            nova_protocol::nova_debug::harness::force_capture_resolution,
        );
        app.add_plugins(walk::StorageWatchPlugin);
        app.add_plugins(walk::script());
    }

    app.run()
}

#[cfg(feature = "debug")]
mod walk {
    use std::{collections::BTreeMap, sync::Arc};

    use avian3d::prelude::{AngularVelocity, LinearVelocity, Position, Rotation};
    use bevy::ui::InteractionDisabled;
    use nova_protocol::{
        nova_debug::harness::{press_action, release_action, AutopilotPlugin, Predicate},
        nova_events::engine::GameEvent,
        nova_interface::pane::InterfacePaneType,
        prelude::*,
    };
    use nova_ui::{
        theme::UiColorType,
        widget::{TextFieldValue, ThemedText},
    };
    use nova_world::prelude::{
        desired_sectors, FrozenBodyType, FrozenSector, FrozenSectors, SectorRoot, WorldConfig,
    };

    use super::*;

    /// The seed the range plays. Its window around the origin holds one
    /// station, a living Neutral waystation in cell (1, 0, 0), 48 km out.
    /// Seeds 6 to 9 and 11 to 13 hold only an Enemy, a dead or an origin-cell
    /// station.
    const STATION_SEED: u32 = 10;

    const NEW_GAME_BUTTON: &str = "New Game Button";
    const WORLD_NAME_FIELD: &str = "World Name Field";
    const WORLD_NAME: &str = "Storage World";
    const SEED_FIELD: &str = "World Seed Field";
    const CREATE_WORLD_BUTTON: &str = "Create World Button";
    const WORLD_NEXT_BUTTON: &str = "World Next Button";
    /// The start role the walk picks: the scavenger's salvage hauler, whose
    /// forked bow stays one cell inboard of its port collar face. The first
    /// role's mining tug has a bow boom that can strike a berthed partner.
    const START_ROLE_BUTTON: &str = "Start Role Button: base/scavenger";
    const PAUSE_EXIT_BUTTON: &str = "Pause Exit Button";
    const BACK_TO_MENU_BUTTON: &str = "Back To Menu Button";
    const LOAD_BUTTON: &str = "Load Button";
    const LOAD_WORLD_BUTTON: &str = "Load World Button";

    const QUANTITY_FIELD: &str = "InventoryDraftField";
    const TOTAL_WEIGHT: &str = "InventoryTotalWeight";
    const CONFIRM: &str = "InventoryDraftConfirm";

    /// Item ids the walk moves.
    const PANEL: &str = "base/Panel";
    const RATIONS: &str = "base/Rations";
    /// The item the walk buys: a goods item every generated station stocks
    /// and the fixture hold does not hold.
    const PLATE: &str = "base/HullPlate";

    /// The disclosed fixture hold and balance. The panel count is one more
    /// than the station's storage cap fits, read at the choice.
    const HOLD_RATIONS: u32 = 3;
    const PLAYER_CREDITS: u32 = 1_000;

    /// What the first visit stores, and what the second stores for the save.
    const STORED_PANELS: u32 = 5;
    const SAVED_PANELS: u32 = 2;

    /// How far from the station the player parks before the berth.
    const PARK_DISTANCE: Meters = Meters(2_000.0);

    /// Seconds a load, a stream or a beat gets on a software-rendered GPU.
    const SESSION_SECS: f32 = 240.0;
    /// Seconds a click gets.
    const BEAT_SECS: f32 = 60.0;
    /// Frames a pane gets to draw its rows or its form.
    const SETTLE_FRAMES: u32 = 4;
    /// The virtual clock's clamp on the software rasterizer.
    const WALK_CLOCK_SECS: f32 = 1.0;

    /// What the run saw and recorded between beats.
    #[derive(Resource, Default, Debug)]
    struct StorageWatch {
        /// Every trade and storage event, by name, with its payload.
        events: Vec<(String, serde_json::Value)>,
        /// The chosen station's typed id.
        id: Option<GeneratedBodyId>,
        /// The cell it stands in.
        cell: Option<SectorCoord>,
        /// The cell the retire jump lands in.
        away: Option<SectorCoord>,
        /// Where it stood before the retire.
        position: Option<Meters3>,
        /// The entity that wore the id before the retire.
        before: Option<Entity>,
        /// The player's panels and plates right before the first store.
        before_store: Option<(u32, u32)>,
        /// The player's panels and plates right after the two withdraws.
        after_withdraw: Option<(u32, u32)>,
        /// The station's live ask for a plate and bid for a ration at the
        /// choice, as the pane quotes them.
        prices: Option<(u32, u32)>,
        /// One panel more than the station's empty storage takes: the
        /// fixture hold's panels and the over-cap store.
        over_cap_panels: Option<u32>,
        /// The station's storage cap, for the refusal's free text.
        cap_g: Option<u32>,
        /// The storage right before the retire.
        stored: Option<BTreeMap<String, u32>>,
    }

    impl StorageWatch {
        fn named(&self, name: &str) -> Vec<&serde_json::Value> {
            self.events
                .iter()
                .filter(|(event, _)| event == name)
                .map(|(_, data)| data)
                .collect()
        }
    }

    pub(super) struct StorageWatchPlugin;

    impl Plugin for StorageWatchPlugin {
        fn build(&self, app: &mut App) {
            app.init_resource::<StorageWatch>();
            app.add_systems(Update, hold_the_walk_clock);
            app.add_observer(|event: On<GameEvent>, mut watch: ResMut<StorageWatch>| {
                let name = event.name();
                if !matches!(name, "ontraded" | "onstored" | "onwithdrawn") {
                    return;
                }
                let data = event.info().data.clone().unwrap_or_default();
                info!("station storage: {name} {data}");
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
        the_player(world).expect("station storage: exactly one player ship")
    }

    /// The entity wearing the chosen station's id, if one does.
    fn station_root(world: &World) -> Option<Entity> {
        let id = world.resource::<StorageWatch>().id.clone()?;
        let mut query = world.try_query::<(Entity, &GeneratedBodyId)>()?;
        query
            .iter(world)
            .find(|(_, worn)| **worn == id)
            .map(|(entity, _)| entity)
    }

    fn station(world: &World) -> Entity {
        station_root(world).expect("station storage: the station stands")
    }

    fn station_id(world: &World) -> GeneratedBodyId {
        world
            .resource::<StorageWatch>()
            .id
            .clone()
            .expect("station storage: the station is chosen")
    }

    fn held(world: &World, root: Entity, item: &str) -> u32 {
        world
            .get::<ShipInventory>(root)
            .expect("station storage: every ship carries a hold")
            .count(&item.into())
    }

    fn credits(world: &World, root: Entity) -> u32 {
        world
            .get::<ShipCredits>(root)
            .expect("station storage: every ship carries a balance")
            .0
    }

    fn storage_map(storage: &StationStorage) -> BTreeMap<String, u32> {
        storage
            .stacks()
            .map(|(item, count)| (item.to_string(), count))
            .collect()
    }

    fn stored(world: &World) -> BTreeMap<String, u32> {
        storage_map(
            world
                .get::<StationStorage>(station(world))
                .expect("station storage: a station root carries StationStorage"),
        )
    }

    fn over_cap_panels(world: &World) -> u32 {
        world
            .resource::<StorageWatch>()
            .over_cap_panels
            .expect("station storage: the over-cap count is chosen")
    }

    /// The form's total weight for a store past the empty storage's cap,
    /// with the room left beside it.
    fn over_cap_weight(world: &World) -> String {
        let cap_g = world
            .resource::<StorageWatch>()
            .cap_g
            .expect("station storage: the cap is read");
        let total_g = world
            .resource::<GameItems>()
            .design(&PANEL.into())
            .stack_mass_g(over_cap_panels(world));
        format!(
            "{}, room {}",
            mass_words(total_g),
            mass_words(u64::from(cap_g))
        )
    }

    /// `grams` as the form writes a mass: whole kilograms under a tonne,
    /// tonnes to the tenth from there.
    fn mass_words(grams: u64) -> String {
        if grams < 1_000_000 {
            return format!("{} kg", grams / 1_000);
        }
        let tenths = (grams + 50_000) / 100_000;
        match tenths % 10 {
            0 => format!("{} t", tenths / 10),
            tenth => format!("{}.{tenth} t", tenths / 10),
        }
    }

    /// The tone of the UI text named `name`.
    fn node_tone(world: &mut World, name: &str) -> UiColorType {
        let mut texts = world.query::<(&Name, &ThemedText)>();
        texts
            .iter(world)
            .find(|(found, _)| found.as_str() == name)
            .map(|(_, themed)| themed.color)
            .unwrap_or_else(|| panic!("station storage: no text named '{name}'"))
    }

    fn stored_count(world: &World, item: &str) -> u32 {
        stored(world).get(item).copied().unwrap_or(0)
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

    fn live_cells(world: &World) -> std::collections::BTreeSet<SectorCoord> {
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

    fn the_station_stands() -> Arc<Predicate> {
        when(|world| station_root(world).is_some())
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

    fn the_interface_shows(pane: Option<InterfacePaneType>) -> Arc<Predicate> {
        when(move |world| {
            world
                .get_resource::<State<PauseStates>>()
                .is_some_and(|pause| *pause.get() == PauseStates::Interface)
                && pane.is_none_or(|pane| {
                    world
                        .get_resource::<InterfacePaneType>()
                        .is_some_and(|shown| *shown == pane)
                })
        })
    }

    fn unpaused() -> Arc<Predicate> {
        when(|world| {
            world
                .get_resource::<State<PauseStates>>()
                .is_some_and(|pause| *pause.get() == PauseStates::Unpaused)
        })
    }

    /// Teleport the player to `position`, at rest.
    fn park_player(world: &mut World, position: Meters3) {
        let player = player(world);
        world.entity_mut(player).insert((
            Position(position.to_engine()),
            LinearVelocity::ZERO,
            AngularVelocity::ZERO,
        ));
        info!("station storage: the player jumps to {position:?}");
    }

    /// Where the player parks: [`PARK_DISTANCE`] from the station toward the
    /// origin, in the station's own cell.
    fn park_beside(world: &mut World) {
        let watch = world.resource::<StorageWatch>();
        let position = watch.position.expect("the station is chosen");
        let toward_origin = (-position.get()).normalize_or_zero();
        let beside = Meters3(position.get() + toward_origin * PARK_DISTANCE.get());
        let (edge, _) = world_shape(world);
        assert_eq!(
            SectorCoord::containing(beside, edge),
            watch.cell.expect("the station is chosen"),
            "station storage: the park point stands in the station's cell"
        );
        park_player(world, beside);
    }

    /// `section`'s position and rotation in `root`'s frame, by its mount chain.
    fn local_pose(world: &World, section: Entity, root: Entity) -> (Vec3, Quat) {
        let (mut position, mut rotation, mut at) = (Vec3::ZERO, Quat::IDENTITY, section);
        while at != root {
            let transform = world
                .get::<Transform>(at)
                .expect("station storage: a mounted section has a transform");
            position = transform.translation + transform.rotation * position;
            rotation = transform.rotation * rotation;
            at = world
                .get::<ChildOf>(at)
                .expect("station storage: a section's chain reaches its root")
                .parent();
        }
        (position, rotation)
    }

    /// The free, live docking ports mounted on `root`, lowest first.
    fn free_ports(world: &mut World, root: Entity) -> Vec<Entity> {
        let ports: Vec<Entity> = world
            .query_filtered::<Entity, (
                With<DockingSectionMarker>,
                Without<DockedPort>,
                Without<SectionInactiveMarker>,
            )>()
            .iter(world)
            .collect();
        let mut ports: Vec<Entity> = ports
            .into_iter()
            .filter(|port| {
                let mut at = *port;
                while let Some(parent) = world.get::<ChildOf>(at).map(ChildOf::parent) {
                    if parent == root {
                        return true;
                    }
                    at = parent;
                }
                false
            })
            .collect();
        ports.sort();
        ports
    }

    /// The lowest free, live docking port mounted on `root`.
    fn free_port(world: &mut World, root: Entity) -> Entity {
        free_ports(world, root)
            .into_iter()
            .next()
            .unwrap_or_else(|| panic!("station storage: {root:?} has no free docking port"))
    }

    /// The free port of `target` that faces most squarely away from its
    /// root, so the berth sets the player outside the hull. A thawed station
    /// respawns with new entity ids, so its lowest port can face into its own
    /// structure, and a berth there puts the two hulls through each other.
    fn outward_port(world: &mut World, target: Entity) -> Entity {
        free_ports(world, target)
            .into_iter()
            .map(|port| {
                let (at, rotation) = local_pose(world, port, target);
                let facing = (rotation * Vec3::NEG_Z).dot(at.normalize_or_zero());
                (port, facing)
            })
            .max_by(|a, b| a.1.total_cmp(&b.1).then_with(|| b.0.cmp(&a.0)))
            .map(|(port, _)| port)
            .unwrap_or_else(|| panic!("station storage: {target:?} has no free docking port"))
    }

    /// Put the player on the berth at the station's collar: its port facing
    /// the station's across [`BERTH_GAP`], moving and turning with the
    /// station, then ask to dock. Every frame until the dock takes, so a
    /// station's own drift or the player's attitude hold cannot carry the
    /// player off the berth between frames.
    fn berth_and_dock(world: &mut World) {
        let player = player(world);
        if world.get::<DockedShip>(player).is_some() {
            return;
        }
        let station = station(world);
        let station_port = outward_port(world, station);
        let player_port = free_port(world, player);
        let body = |entity: Entity| {
            (
                world
                    .get::<Position>(entity)
                    .expect("a hull has a position")
                    .0,
                world
                    .get::<Rotation>(entity)
                    .expect("a hull has a rotation")
                    .0,
                world
                    .get::<LinearVelocity>(entity)
                    .map_or(Vec3::ZERO, |v| v.0),
                world
                    .get::<AngularVelocity>(entity)
                    .map_or(Vec3::ZERO, |w| w.0),
            )
        };
        let (station_at, station_rot, station_velocity, station_spin) = body(station);
        let (port_at, port_rot) = local_pose(world, station_port, station);
        let (own_at, own_rot) = local_pose(world, player_port, player);
        let (position, rotation) = parked_hull_pose(
            (station_at, station_rot),
            (port_at, port_rot),
            (own_at, own_rot),
        );
        world.entity_mut(player).insert((
            Position(position),
            Rotation(rotation),
            LinearVelocity(station_velocity),
            AngularVelocity(station_spin),
        ));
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
            .unwrap_or_else(|| panic!("station storage: no field named '{name}'"));
        value.0 = text.to_string();
    }

    /// The text of the node named `name`, with the spans after it: a figure
    /// carries its unit as a span.
    fn node_text(world: &mut World, name: &str) -> String {
        let mut texts = world.query::<(&Name, &Text, Option<&Children>)>();
        let mut spans = world.query::<&TextSpan>();
        let (_, text, children) = texts
            .iter(world)
            .find(|(found, ..)| found.as_str() == name)
            .unwrap_or_else(|| panic!("station storage: no text named '{name}'"));
        let units = children
            .into_iter()
            .flat_map(|children| children.iter())
            .filter_map(|child| spans.get(world, child).ok())
            .map(|span| span.0.as_str());
        std::iter::once(text.0.as_str()).chain(units).collect()
    }

    fn confirm_disabled(world: &mut World) -> bool {
        let mut buttons = world.query::<(&Name, Has<InteractionDisabled>)>();
        buttons
            .iter(world)
            .find(|(found, _)| found.as_str() == CONFIRM)
            .map(|(_, disabled)| disabled)
            .expect("station storage: the form has a Confirm")
    }

    /// Pick the nearest station that is living, not on the Enemy side, and
    /// stands outside the origin's cell, where the walk stands after its
    /// jump; choose the retire jump; set the disclosed fixture hold and
    /// balance.
    fn choose_the_station(world: &mut World) {
        let (edge, radius) = world_shape(world);
        let seen: Vec<String> = world
            .query_filtered::<(
                &GeneratedBodyId,
                Has<DerelictShipMarker>,
                Option<&Allegiance>,
            ), With<StationMarker>>()
            .iter(world)
            .map(|(id, derelict, allegiance)| {
                format!("{id} derelict={derelict} side={allegiance:?}")
            })
            .collect();
        info!(
            "station storage: the window holds {} stations: {seen:#?}",
            seen.len()
        );
        let mut stations: Vec<(f32, GeneratedBodyId, Entity)> = world
            .query_filtered::<(
                Entity,
                &GeneratedBodyId,
                &Position,
                Has<DerelictShipMarker>,
                Option<&Allegiance>,
            ), With<StationMarker>>()
            .iter(world)
            .filter(|(_, _, position, derelict, allegiance)| {
                !*derelict
                    && *allegiance != Some(&Allegiance::Enemy)
                    && SectorCoord::containing(Meters3::from_engine(position.0), edge)
                        != SectorCoord::ORIGIN
            })
            .map(|(entity, id, position, ..)| {
                (
                    Meters3::from_engine(position.0)
                        .distance(Meters3::ZERO)
                        .get(),
                    id.clone(),
                    entity,
                )
            })
            .collect();
        stations.sort_by(|a, b| a.0.total_cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
        let Some((distance, id, entity)) = stations.into_iter().next() else {
            panic!(
                "station storage: the window on seed {STATION_SEED} holds no living, non-Enemy \
                 station outside the origin's cell"
            );
        };
        let position = Meters3::from_engine(world.get::<Position>(entity).expect("a body").0);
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
            "the window around {away} leaves {cell} out"
        );
        let stock: BTreeMap<String, u32> = world
            .get::<ShipInventory>(entity)
            .expect("a station carries a hold")
            .stacks()
            .map(|(item, count)| (item.to_string(), count))
            .collect();
        let station_cr = credits(world, entity);
        info!(
            "station storage: chose '{id}' in cell {cell}, {distance:.0} m out; stock {stock:?}, \
             {station_cr} cr"
        );

        // What a trade of one unit moves, by the station's market and
        // its stock of each item at the choice: the Buy of a plate leaves the
        // ration stock where it is.
        let items = world.resource::<GameItems>().clone();
        let table = world.resource::<GamePricingConsts>().clone();
        let market = world
            .get::<TraderMarket>(entity)
            .expect("station storage: a living station carries a TraderMarket")
            .clone();
        let multiplier = world
            .get::<StationPriceMultiplier>(entity)
            .copied()
            .unwrap_or_default();
        let one_cr = |total: u64| u32::try_from(total).expect("one unit's price fits the balance");
        let plate_ask = one_cr(quote_bulk_buy_cr(
            &table,
            items.design(&PLATE.into()),
            &market.target,
            stock_of(&stock, PLATE),
            1,
            multiplier,
        ));
        let ration_bid = one_cr(quote_bulk_sell_cr(
            &table,
            items.design(&RATIONS.into()),
            &market.target,
            stock_of(&stock, RATIONS),
            1,
            multiplier,
        ));
        assert!(
            stock_of(&stock, PLATE) > 0,
            "station storage: '{id}' stocks no {PLATE} to buy"
        );
        // One panel more than the empty storage takes.
        let cap_g = world
            .get::<StationStorage>(entity)
            .expect("station storage: a living station carries StationStorage")
            .cap_g();
        let panel_g = items.design(&PANEL.into()).mass_g;
        let over_cap_panels = cap_g / panel_g + 1;

        // Disclosed fixture state: the hold and the balance the walk spends.
        // The hold is widened to carry the over-cap panels, the rations and
        // the bought plate.
        let player = player(world);
        let needed_g = over_cap_panels * panel_g
            + HOLD_RATIONS * items.design(&RATIONS.into()).mass_g
            + items.design(&PLATE.into()).mass_g;
        let capacity_g = world
            .get::<ShipInventory>(player)
            .expect("the player carries a hold")
            .capacity_g()
            .max(needed_g);
        let hold = ShipInventory::new(
            &items,
            capacity_g,
            [
                (PANEL.into(), over_cap_panels),
                (RATIONS.into(), HOLD_RATIONS),
            ],
        );
        world
            .entity_mut(player)
            .insert((hold, ShipCredits(PLAYER_CREDITS)));
        info!(
            "station storage: fixture hold {over_cap_panels} {PANEL}, {HOLD_RATIONS} {RATIONS} in \
             {capacity_g} g, {PLAYER_CREDITS} cr; the station asks {plate_ask} cr a {PLATE}, bids \
             {ration_bid} cr a {RATIONS}, stores {cap_g} g"
        );

        let mut watch = world.resource_mut::<StorageWatch>();
        watch.id = Some(id);
        watch.cell = Some(cell);
        watch.away = Some(away);
        watch.position = Some(position);
        watch.before = Some(entity);
        watch.prices = Some((plate_ask, ration_bid));
        watch.over_cap_panels = Some(over_cap_panels);
        watch.cap_g = Some(cap_g);
    }

    /// `item`'s count in a stock listing.
    fn stock_of(stock: &BTreeMap<String, u32>, item: &str) -> u32 {
        stock.get(item).copied().unwrap_or(0)
    }

    /// Press and release a key action, one frame each.
    fn tap(
        script: AutopilotPlugin<GameStates>,
        label: &str,
        action: &'static str,
        landed: Arc<Predicate>,
    ) -> AutopilotPlugin<GameStates> {
        script
            .step(format!("station storage: press {label}"))
            .on_enter(press_action(action))
            .until(frames(1))
            .add()
            .step(format!("station storage: let {label} up"))
            .on_enter(release_action(action))
            .until(landed)
            .deadline(SESSION_SECS)
            .add()
    }

    /// Open the interface on the Inventory pane.
    fn open_inventory(script: AutopilotPlugin<GameStates>) -> AutopilotPlugin<GameStates> {
        tap(
            script,
            "the interface key",
            "interface_toggle",
            the_interface_shows(None),
        )
        .click_named(
            "station storage: open the Inventory pane",
            "InterfaceTabInventory",
            the_interface_shows(Some(InterfacePaneType::Inventory)),
            BEAT_SECS,
        )
        .step("station storage: settle the pane")
        .until(frames(SETTLE_FRAMES))
        .add()
    }

    /// Click a row, which opens its action at one unit, and let the form draw.
    fn pick_row(script: AutopilotPlugin<GameStates>, row: &str) -> AutopilotPlugin<GameStates> {
        script.click_named(
            &format!("station storage: pick {row}"),
            row,
            frames(SETTLE_FRAMES),
            BEAT_SECS,
        )
    }

    /// Open the Target select and click the docked station's Storage, whose
    /// option holds the generated station's name.
    fn show_storage(script: AutopilotPlugin<GameStates>) -> AutopilotPlugin<GameStates> {
        fn storage_option(world: &mut World) -> String {
            let mut names = world.query::<&Name>();
            names
                .iter(world)
                .map(|name| name.as_str().to_string())
                .find(|name| name.starts_with("Select Option ") && name.ends_with(" Storage"))
                .expect("station storage: the Target select lists the station's Storage")
        }
        script
            .click_named(
                "station storage: open the Target select",
                "InventoryTarget",
                frames(SETTLE_FRAMES),
                BEAT_SECS,
            )
            .step("station storage: pick the Storage as the Target")
            .on_enter(|world: &mut World| {
                let option = storage_option(world);
                click_named(option)(world);
            })
            .each(|world: &mut World, _, frame| {
                if frame == 1 {
                    release_mouse(MouseButton::Left)(world);
                }
            })
            .until(and(frames(SETTLE_FRAMES), pointer_released()))
            .deadline(BEAT_SECS)
            .add()
    }

    /// Make the docked Storage the Target of the open own-row draft, which
    /// then reads Give, and type `quantity`.
    fn store_draft(
        script: AutopilotPlugin<GameStates>,
        label: &str,
        quantity: impl Fn(&World) -> u32 + Send + Sync + 'static,
    ) -> AutopilotPlugin<GameStates> {
        show_storage(script)
            .step(format!("station storage: type {label}"))
            .on_enter(move |world: &mut World| {
                let quantity = quantity(world);
                set_field_text(world, QUANTITY_FIELD, &quantity.to_string());
            })
            .until(frames(SETTLE_FRAMES))
            .add()
    }

    fn confirm(
        script: AutopilotPlugin<GameStates>,
        label: &str,
        landed: Arc<Predicate>,
    ) -> AutopilotPlugin<GameStates> {
        script.click_named(
            &format!("station storage: confirm {label}"),
            CONFIRM,
            landed,
            BEAT_SECS,
        )
    }

    /// Claims 1 and 2: the trades and the stores moved what they should and
    /// reported once each; then undock.
    fn assert_trades_and_stores(world: &mut World) {
        let player = player(world);
        let id = station_id(world).to_string();
        let (panels, plates) = world
            .resource::<StorageWatch>()
            .before_store
            .expect("recorded before the store");
        let (plate_ask, ration_bid) = world
            .resource::<StorageWatch>()
            .prices
            .expect("recorded at the choice");
        assert_eq!(plates, 1, "station storage: the Buy brought one plate");
        assert_eq!(
            held(world, player, RATIONS),
            HOLD_RATIONS - 1,
            "the Sell took one ration"
        );
        assert_eq!(
            credits(world, player),
            PLAYER_CREDITS - plate_ask + ration_bid,
            "the Buy paid the ask and the Sell earned the bid"
        );
        assert_eq!(held(world, player, PANEL), panels - STORED_PANELS);
        assert_eq!(held(world, player, PLATE), 0);
        let expected: BTreeMap<String, u32> =
            [(PANEL.to_string(), STORED_PANELS), (PLATE.to_string(), 1)].into();
        let storage = stored(world);
        assert_eq!(
            storage, expected,
            "station storage: the storage holds the stored stacks"
        );
        let player_id = world
            .get::<EntityId>(player)
            .expect("station storage: the player's hull has an id")
            .to_string();
        let watch = world.resource::<StorageWatch>();
        let traded = watch.named("ontraded");
        assert_eq!(traded.len(), 2, "one OnTraded per trade: {traded:?}");
        assert!(traded.iter().all(|data| data["id"] == id.as_str()));
        let stored_events = watch.named("onstored");
        assert_eq!(
            stored_events.len(),
            2,
            "one OnStored per stack: {stored_events:?}"
        );
        for (item, count) in [(PANEL, STORED_PANELS), (PLATE, 1)] {
            assert!(
                stored_events.iter().any(|data| data["id"] == id.as_str()
                    && data["other_id"] == player_id.as_str()
                    && data["item"] == item
                    && data["count"] == count),
                "station storage: OnStored names the station, the player, {count} {item}: \
                 {stored_events:?}"
            );
        }
        nova_probe::probe_marker(
            world,
            "outcome: the docked player buys and sells at a living station",
            serde_json::json!({ "station": id, "credits": credits(world, player), "traded": traded.len() }),
        );
        nova_probe::probe_marker(
            world,
            "outcome: the player stores parts in the station's storage",
            serde_json::json!({ "station": id, "storage": storage }),
        );
        info!("station storage: stored {storage:?} at '{id}'");
        world.resource_mut::<StorageWatch>().stored = Some(storage);
        world.trigger(DockingReleaseRequest { entity: player });
    }

    /// Claim 3: the retired cell's record holds the station with its storage.
    fn assert_the_retire(world: &mut World) {
        let id = station_id(world);
        let watch = world.resource::<StorageWatch>();
        let cell = watch.cell.expect("chosen");
        let before = watch.before.expect("chosen");
        let expected = watch.stored.clone().expect("stored before the retire");
        assert!(
            !live_cells(world).contains(&cell),
            "the station's cell {cell} is retired"
        );
        assert!(
            world.get_entity(before).is_err(),
            "the retire despawned the station"
        );
        let record = match world.resource::<FrozenSectors>().get(cell) {
            Some(sector @ FrozenSector::Visited(_)) => sector
                .bodies()
                .iter()
                .find(|body| body.id() == Some(id.to_string().as_str()))
                .map(|body| match body.body() {
                    FrozenBodyType::Station(station, _) => storage_map(station.storage()),
                    other => panic!("station storage: the station froze as {other:?}"),
                })
                .expect("station storage: the cell's record holds the station"),
            other => panic!("station storage: {cell} froze as {other:?}, not a visit"),
        };
        assert_eq!(
            record, expected,
            "station storage: the record holds the stored stacks"
        );
        nova_probe::probe_marker(
            world,
            "outcome: the retired station's record holds its storage",
            serde_json::json!({ "id": id.to_string(), "cell": cell.to_string(), "storage": record }),
        );
        info!("station storage: sector {cell} retired with storage {record:?}");
    }

    /// The thawed station is a new entity holding the stored stacks.
    fn assert_the_thawed_storage(world: &mut World) {
        let watch = world.resource::<StorageWatch>();
        let before = watch.before.expect("chosen");
        let expected = watch.stored.clone().expect("stored");
        let thawed = station(world);
        assert_ne!(thawed, before, "the thaw is a new entity");
        assert_eq!(
            stored(world),
            expected,
            "station storage: the thaw kept the storage"
        );
    }

    /// Claim 4: both stacks came back and the hold counts are the ones before
    /// the store.
    fn assert_the_withdraw(world: &mut World) {
        let id = station_id(world).to_string();
        let watch = world.resource::<StorageWatch>();
        let (panels, plates) = watch.before_store.expect("recorded before the store");
        assert_eq!(
            watch.after_withdraw,
            Some((panels, plates)),
            "station storage: the withdraw gave back the stored stacks"
        );
        let withdrawn = world.resource::<StorageWatch>().named("onwithdrawn");
        assert_eq!(
            withdrawn.len(),
            2,
            "one OnWithdrawn per stack: {withdrawn:?}"
        );
        for (item, count) in [(PANEL, STORED_PANELS), (PLATE, 1)] {
            assert!(
                withdrawn.iter().any(|data| data["id"] == id.as_str()
                    && data["item"] == item
                    && data["count"] == count),
                "station storage: OnWithdrawn names the station and {count} {item}: {withdrawn:?}"
            );
        }
        nova_probe::probe_marker(
            world,
            "outcome: the thawed station gives back the same stacks",
            serde_json::json!({ "station": id, "panels": panels, "plates": plates }),
        );
        info!("station storage: withdrew {panels} {PANEL} and {plates} {PLATE}");
    }

    /// Claim 5: one panel over the cap refuses on the form: the total
    /// weight beside the room left, in the danger tone, Confirm disabled.
    fn assert_the_over_cap_refusal(world: &mut World) {
        let player = player(world);
        let summary = node_text(world, TOTAL_WEIGHT);
        assert_eq!(
            (summary.clone(), node_tone(world, TOTAL_WEIGHT)),
            (over_cap_weight(world), UiColorType::Danger),
            "station storage: the form shows the store does not fit"
        );
        assert!(
            confirm_disabled(world),
            "station storage: Confirm is disabled on a refusal"
        );
        assert!(stored(world).is_empty(), "nothing moved");
        let panels = held(world, player, PANEL);
        nova_probe::probe_marker(
            world,
            "outcome: a store past the cap refuses on the form",
            serde_json::json!({ "summary": summary, "panels": panels, "tried": over_cap_panels(world) }),
        );
        info!("station storage: '{summary}'");
    }

    /// Claim 6: the leave save holds the station with the two panels.
    fn assert_the_saved_storage(world: &mut World) {
        let id = station_id(world).to_string();
        let cell = world.resource::<StorageWatch>().cell.expect("chosen");
        let root = nova_assets::storage::worlds_root()
            .expect("station storage: the sandboxed CONFIG_ROOT gives a worlds root");
        let slug = world_slug(WORLD_NAME).expect("the world name has a slug");
        let (_folder, _lock, header, state) = open_world(&root, &slug, &SaveContent::of(world))
            .unwrap_or_else(|refusal| {
                panic!("station storage: cannot open the leave save: {refusal}")
            });
        let saved = match state.sectors.get(cell) {
            Some(sector @ FrozenSector::Visited(_)) => sector
                .bodies()
                .iter()
                .find(|body| body.id() == Some(id.as_str()))
                .map(|body| match body.body() {
                    FrozenBodyType::Station(station, _) => storage_map(station.storage()),
                    other => panic!("station storage: the save holds the station as {other:?}"),
                })
                .expect("station storage: the save's cell holds the station"),
            other => panic!("station storage: the save holds {cell} as {other:?}"),
        };
        let expected: BTreeMap<String, u32> = [(PANEL.to_string(), SAVED_PANELS)].into();
        assert_eq!(
            saved, expected,
            "station storage: the save holds the stored panels"
        );
        nova_probe::probe_marker(
            world,
            "outcome: the leave save holds the station's storage",
            serde_json::json!({
                "slug": slug,
                "generation": header.generation,
                "format": header.format,
                "storage": saved,
            }),
        );
        info!(
            "station storage: save generation {} (format {}) holds {saved:?} at '{id}'",
            header.generation, header.format
        );
    }

    /// Claim 7: the loaded station holds the two panels.
    fn assert_the_loaded_storage(world: &mut World) {
        let id = station_id(world).to_string();
        let storage = stored(world);
        let expected: BTreeMap<String, u32> = [(PANEL.to_string(), SAVED_PANELS)].into();
        assert_eq!(
            storage, expected,
            "station storage: the Load kept the storage"
        );
        nova_probe::probe_marker(
            world,
            "outcome: a loaded world gives the station its storage back",
            serde_json::json!({ "station": id, "storage": storage }),
        );
        info!("station storage: PASS the loaded station holds {SAVED_PANELS} {PANEL}");
    }

    /// The walk. Every beat waits on a world value.
    pub(super) fn script() -> AutopilotPlugin<GameStates> {
        let script = AutopilotPlugin::<GameStates>::new()
            .step("station storage: reach the main menu")
            .until(ui_node_present(NEW_GAME_BUTTON))
            .deadline(SESSION_SECS)
            .add()
            .click_named(
                "station storage: click New Game",
                NEW_GAME_BUTTON,
                ui_node_present(WORLD_NEXT_BUTTON),
                BEAT_SECS,
            )
            .step("station storage: name the world and enter the seed")
            .on_enter(|world: &mut World| {
                set_field_text(world, WORLD_NAME_FIELD, WORLD_NAME);
                set_field_text(world, SEED_FIELD, &STATION_SEED.to_string());
            })
            .until(frames(2))
            .add()
            .step("station storage: click Next: the seed is drawn")
            .until(world_seed_drawn())
            .deadline(BEAT_DEADLINE_SECS)
            .add()
            .click_named(
                "station storage: click Next",
                WORLD_NEXT_BUTTON,
                ui_node_present(CREATE_WORLD_BUTTON),
                BEAT_SECS,
            )
            .click_named(
                "station storage: pick the start role",
                START_ROLE_BUTTON,
                pointer_released(),
                BEAT_SECS,
            )
            .click_named(
                "station storage: click Create",
                CREATE_WORLD_BUTTON,
                state_is(GameStates::Playing),
                SESSION_SECS,
            )
            .step("station storage: the window streams in around the start")
            .until(window_is(start_cell))
            .deadline(SESSION_SECS)
            .add()
            .step("station storage: the start docks the player at its starting station")
            .until(and(player_docked(), frames(SETTLE_FRAMES)))
            .deadline(SESSION_SECS)
            .add()
            .step("station storage: undock from the starting station")
            .on_enter(|world: &mut World| {
                let player = player(world);
                world.trigger(DockingReleaseRequest { entity: player });
            })
            .until(and(player_free(), frames(SETTLE_FRAMES)))
            .deadline(SESSION_SECS)
            .add()
            .step("station storage: jump to the origin, the spawn before the docked start")
            .on_enter(|world: &mut World| park_player(world, Meters3::ZERO))
            .until(window_is(|_| Some(SectorCoord::ORIGIN)))
            .deadline(SESSION_SECS)
            .add()
            .step("station storage: choose the station and set the fixture hold")
            .on_enter(choose_the_station)
            .add()
            .step("station storage: jump to the station's side")
            .on_enter(park_beside)
            .until(and(
                window_is(|world| world.resource::<StorageWatch>().cell),
                the_station_stands(),
            ))
            .deadline(SESSION_SECS)
            .add()
            .step("station storage: berth and dock")
            .each(|world, _, _| berth_and_dock(world))
            .until(player_docked())
            .deadline(SESSION_SECS)
            .add();
        let script = open_inventory(script);
        let script = pick_row(script, &format!("InventoryRowPartner{PLATE}"));
        let script = confirm(
            script,
            "the Buy",
            when(|world| held(world, player(world), PLATE) == 1),
        );
        let script = pick_row(script, &format!("InventoryRowOwn{RATIONS}"));
        let script = confirm(
            script,
            "the Sell",
            when(|world| held(world, player(world), RATIONS) == HOLD_RATIONS - 1),
        )
        .step("station storage: record the hold before the store")
        .on_enter(|world: &mut World| {
            let player = player(world);
            let counts = (held(world, player, PANEL), held(world, player, PLATE));
            world.resource_mut::<StorageWatch>().before_store = Some(counts);
        })
        .add();
        let script = pick_row(script, &format!("InventoryRowOwn{PANEL}"));
        let script = store_draft(script, "the panels", |_| STORED_PANELS);
        let script = confirm(
            script,
            "the panel store",
            when(|world| stored_count(world, PANEL) == STORED_PANELS),
        );
        let script = pick_row(script, &format!("InventoryRowOwn{PLATE}"));
        let script = store_draft(script, "the plate", |_| 1);
        let script = confirm(
            script,
            "the plate store",
            when(|world| stored_count(world, PLATE) == 1),
        );
        // The pane pushed its reports under the interface pause; the tracker
        // drains them once the clock runs again.
        let script = tap(script, "the interface key", "interface_toggle", unpaused())
            .step("station storage: the trades and stores report")
            .until(when(|world| {
                let watch = world.resource::<StorageWatch>();
                watch.named("ontraded").len() >= 2 && watch.named("onstored").len() >= 2
            }))
            .deadline(SESSION_SECS)
            .add()
            .step("station storage: assert the trades and stores, and undock")
            .on_enter(assert_trades_and_stores)
            .until(player_free())
            .deadline(SESSION_SECS)
            .add()
            .step("station storage: jump away until the station's cell retires")
            .on_enter(|world: &mut World| {
                let (edge, _) = world_shape(world);
                let away = world.resource::<StorageWatch>().away.expect("chosen");
                park_player(world, away.centre(edge));
            })
            .until(window_is(|world| world.resource::<StorageWatch>().away))
            .deadline(SESSION_SECS)
            .add()
            .step("station storage: assert the retired record")
            .on_enter(assert_the_retire)
            .add()
            .step("station storage: jump back to the station's side")
            .on_enter(park_beside)
            .until(and(
                window_is(|world| world.resource::<StorageWatch>().cell),
                the_station_stands(),
            ))
            .deadline(SESSION_SECS)
            .add()
            .step("station storage: the thawed station holds the storage")
            .on_enter(assert_the_thawed_storage)
            .add()
            .step("station storage: berth and dock again")
            .each(|world, _, _| berth_and_dock(world))
            .until(player_docked())
            .deadline(SESSION_SECS)
            .add();
        let script = show_storage(open_inventory(script));
        let script = pick_row(script, &format!("InventoryRowStorage{PANEL}"));
        let script = script.click_named(
            "station storage: withdraw every panel",
            "InventoryDraftMax",
            frames(SETTLE_FRAMES),
            BEAT_SECS,
        );
        let script = confirm(
            script,
            "the panel withdraw",
            when(|world| stored_count(world, PANEL) == 0),
        );
        let script = pick_row(script, &format!("InventoryRowStorage{PLATE}"));
        let script = confirm(
            script,
            "the plate withdraw",
            when(|world| stored_count(world, PLATE) == 0),
        )
        .step("station storage: record the hold after the withdraw")
        .on_enter(|world: &mut World| {
            assert!(
                stored(world).is_empty(),
                "station storage: the withdraws empty the storage"
            );
            let player = player(world);
            let counts = (held(world, player, PANEL), held(world, player, PLATE));
            world.resource_mut::<StorageWatch>().after_withdraw = Some(counts);
        })
        .add();
        let script = pick_row(script, &format!("InventoryRowOwn{PANEL}"));
        let script = store_draft(script, "one panel over the cap", over_cap_panels)
            .step("station storage: assert the over-cap refusal")
            .on_enter(assert_the_over_cap_refusal)
            .add()
            .step(format!("station storage: type {SAVED_PANELS}"))
            .on_enter(|world: &mut World| {
                set_field_text(world, QUANTITY_FIELD, &SAVED_PANELS.to_string());
            })
            .until(frames(SETTLE_FRAMES))
            .add();
        let script = confirm(
            script,
            "the store for the save",
            when(|world| stored_count(world, PANEL) == SAVED_PANELS),
        );
        tap(script, "the interface key", "interface_toggle", unpaused())
            .step("station storage: the withdraws report")
            .until(when(|world| {
                let watch = world.resource::<StorageWatch>();
                watch.named("onwithdrawn").len() >= 2 && watch.named("onstored").len() >= 3
            }))
            .deadline(SESSION_SECS)
            .add()
            .step("station storage: assert the withdraw, and undock")
            .on_enter(|world: &mut World| {
                assert_the_withdraw(world);
                let player = player(world);
                world.trigger(DockingReleaseRequest { entity: player });
            })
            .until(player_free())
            .deadline(SESSION_SECS)
            .add()
            .step("station storage: open the pause menu")
            .on_enter(press_key(KeyCode::Escape))
            .until(ui_node_present(PAUSE_EXIT_BUTTON))
            .deadline(BEAT_SECS)
            .add()
            .step("station storage: let escape go")
            .on_enter(release_key(KeyCode::Escape))
            .add()
            .click_named(
                "station storage: click Back to Main Menu",
                BACK_TO_MENU_BUTTON,
                state_is(GameStates::MainMenu),
                SESSION_SECS,
            )
            .step("station storage: assert the leave save")
            .on_enter(assert_the_saved_storage)
            .add()
            .click_named(
                "station storage: click Load",
                LOAD_BUTTON,
                ui_node_present(format!(
                    "Load World Row: {}",
                    world_slug(WORLD_NAME).expect("the world name has a slug")
                )),
                BEAT_SECS,
            )
            .click_named(
                "station storage: select the world",
                &format!(
                    "Load World Row: {}",
                    world_slug(WORLD_NAME).expect("the world name has a slug")
                ),
                frames(2),
                BEAT_SECS,
            )
            .click_named(
                "station storage: click Load World",
                LOAD_WORLD_BUTTON,
                state_is(GameStates::Playing),
                SESSION_SECS,
            )
            .step("station storage: the loaded window streams the station back")
            .until(and(
                window_is(|world| world.resource::<StorageWatch>().cell),
                the_station_stands(),
            ))
            .deadline(SESSION_SECS)
            .add()
            .step("station storage: assert the loaded storage")
            .on_enter(assert_the_loaded_storage)
            .add()
    }
}
