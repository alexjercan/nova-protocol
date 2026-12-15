//! station_docked_sandbox: start docked at a living station, rich, with
//! parts in the hold, and try the station UI by hand.
//!
//! Boots the shipped app and starts New Game on a pinned seed, as the Create
//! World modal does, but without a save folder: nothing this run does is
//! saved. When the window has streamed in, the player lets go of the
//! starting station and jumps to the origin. When the origin's window has
//! streamed in, it picks the nearest generated station that is living, not
//! not on the Enemy side. The player jumps beside it and is
//! put on a berth at its collar each frame until the dock takes.
//! Then the fixture lands, once:
//!
//! - the player holds [`PLAYER_CREDITS`], enough to buy the station, and
//!   the station holds [`STATION_CREDITS`], a fixed balance its price counts;
//! - the player's research gains `base/pdc_ammo`, closed under its needs, so
//!   the Catalogue lists the kinetic PDC and the T1 core's parts;
//! - the hold carries up to [`PARTS_PER_ITEM`] of every part a catalogue
//!   section's recipe asks for, as far as the hold has room;
//! - the TAB interface opens on the Hull tab.
//!
//! From there it is yours: nothing closes the interface and nothing ends the
//! run. On the Hull tab the view switch opens the Catalogue view and Esc
//! steps back to Sections, then closes the interface; TAB closes it on any
//! tab. Fly, dock again, or reopen it.
//!
//! What to try:
//!
//! 1. the Hull tab: rebuild sections, open the Catalogue to place a part
//!    with the ghost (R rolls it, F cycles
//!    its mating socket; a click buys the parts the hold lacks at the
//!    station's ask), pick a part off the ship with Q, drag the view with the
//!    right button to the docked station (dim outlines, on the ship's -X
//!    side) and aim a Cargo Intake end-on (F) at a plate facing it to see it
//!    refused, rebind a gun or a thruster with B (Backspace sends a
//!    thruster back to the Main Drive), and remove a selected section with
//!    Delete (the Remove card lists what goes back in the hold; a disabled
//!    Remove says it is refused and its tooltip names why);
//! 2. the Ships tab, For hire: hire an escort; the Stations tab: buy the
//!    station;
//! 3. switch tabs after a change, and check the schematic, the plating and
//!    the greebles follow it.
//!
//! ```text
//! nix develop --command cargo run --example station_docked_sandbox --features debug
//! ```
//!
//! The key hints over the Hull view name the keys that apply now. The diagnostics
//! layer (`nova_debug::diagnostics`, F3, on at start) in the Hull view draws the free sockets near the target (green rings,
//! a grey cross where the lane is closed), the target socket, the part in
//! hand's bounds (green valid, red refused) with its roll as a cyan arrow,
//! and the collision volume of the station and the ships at its docks
//! (violet). Its panel names the part in hand and the verdict; Shift+F3 adds
//! the target socket, the parts the click buys, the selected section's
//! binding, what a delete gives back or why it is refused, and the socket
//! counts.
//!
//! It needs `--features debug`, which owns the diagnostics layer. Under
//! `NOVA_AUTOPILOT=1` a smoke walk waits for
//! the docked Hull tab, opens the Catalogue, filters it to the kinetic PDC's
//! type, picks its row and places it in hand,
//! points at free sockets until the ghost stands valid, rolls the part and
//! steps its socket, steps the socket back and rolls until it fits, clicks the
//! view and checks the view eases onto the placed section and that the panel
//! shows the part in hand under Placing, presses Esc and checks the hand is
//! empty, the panel back on the selection and the interface still open, rebinds the new
//! gun to `T` and checks the selection did not step,
//! checks the Remove block is a recipe card (the section's code in, `+`, the
//! gun's yield out, no heading, Remove on its own row under it), deletes the
//! gun with Delete and checks it came off, selects the port the dock holds by
//! and checks its Remove is disabled and untagged under the port's refund
//! card with the tooltip `Docked port`, and that the Delete key and a click
//! leave the sections, the hold and both balances as they were,
//! cycles to a section whose delete would split the ship and checks the
//! verdict names the sections that would lose the dock and disables Remove
//! under that section's refund card with the tooltip `Splits ship`,
//! then in the Phosphor and Hardware themes at 640x600 and 1024x768 shoots
//! it, cycles on to a section that may come off and shoots its enabled
//! Delete in each theme, puts the shape
//! and theme back, picks a hull part off the ship with Q, puts it away with Q over empty space and
//! checks the hand is empty, takes the Cargo Intake from the Catalogue, drags the
//! view to the station and points the intake at the sockets nearest it, through every
//! mating socket, until the station refuses it (or warns that none reaches),
//! and switches tabs after it: a Map tab click, an Inventory tab click and the
//! next-tab key twice, which steps on to the Jobs tab and then the Ships
//! tab while docked. Back on the Hull tab it selects a thruster
//! and the mining beam and checks each card gives back its kept part (a
//! nozzle, a capacitor). It selects a whole Light Hull Section that may come
//! off, checks its card gives back one panel, damages it to half (disclosed
//! walk state) and checks that no card shows and only Remove stands, restores
//! it, fills the hold with Rations (disclosed walk state) and checks the card
//! over a disabled Remove with the tooltip `Hold: <free> free / <need>` and
//! that a click changes nothing, empties the hold, clicks Remove and checks
//! the section came off, the hold gained exactly one panel and the balances
//! did not move. Last it
//! selects the first thruster and checks its Control row shows the Main
//! Drive keys, rebinds it to `J` and checks the binding, closes the
//! interface, lets go of the dock with `dock`, holds `J` and checks the
//! thruster's throttle reaches 1, then reopens the Hull tab, rebinds and
//! presses Backspace and checks the Main Drive keys are back. Before the
//! Hull tab walk it closes the interface, waits for both sleeves of every
//! berth to reach out, checks the player stands one cell off its station port
//! with no two envelopes overlapping, and frames a close-up of the player's
//! berth. A gap that a station port recessed in a plated surface hides from
//! every eye is shot from outside, with a warning that names the blocking
//! root.
//! `NOVA_CAPTURE=1` shoots `sandbox-berth.png`, `sandbox-ship.png`,
//! `sandbox-catalogue-all.png`, `sandbox-catalogue.png`, `sandbox-ghost.png`, `sandbox-mount.png`, `sandbox-placed.png`, `sandbox-esc-put-away.png`,
//! `sandbox-rebind-armed.png`, `sandbox-rebind.png`,
//! `sandbox-delete-yield.png`,
//! `sandbox-delete.png`,
//! `sandbox-delete-refused.png`,
//! `sandbox-delete-split-<phosphor|hardware>-<640|1024>.png`,
//! `sandbox-delete-enabled-<phosphor|hardware>.png`,
//! `sandbox-remove-<gun|port|thruster|beam|nothing|refund|hold|delivered>-<phosphor|hardware>.png`,
//! `sandbox-pick.png`, `sandbox-catalogue-intake.png`,
//! `sandbox-station-refusal.png`,
//! `sandbox-map-after.png`, `sandbox-station.png`,
//! `sandbox-thruster-default.png`, `sandbox-thruster-own-key.png` and
//! `sandbox-thruster-cleared.png`.
//! Unset, no walk and no deadline run.

use avian3d::prelude::{AngularVelocity, LinearVelocity, Position, Rotation};
use bevy::prelude::*;
use clap::Parser;
use nova_protocol::{nova_debug::diagnostics, nova_interface::pane::InterfacePaneType, prelude::*};
use nova_world::prelude::{desired_sectors, SectorRoot, WorldConfig};

#[derive(Parser)]
#[command(name = "station_docked_sandbox")]
#[command(version = "1.0.0")]
#[command(
    about = "Start docked at a living generated station with credits and parts, on the Ship \
             tab, and try the station UI by hand",
    long_about = None
)]
struct Cli;

/// The world seed: `system_station_round_trip`'s, whose window around the
/// origin holds a living Neutral station that refits and builds every part in
/// [`WALK_PARTS`].
const SANDBOX_SEED: u32 = 10;
/// The start role the player spawns as: the scavenger's salvage hauler has
/// the largest start hold, so it takes the most recipe parts.
const SANDBOX_ROLE: &str = "base/scavenger";
/// The player's balance once docked: above the station's own price, which
/// counts the station's balance twice.
const PLAYER_CREDITS: u32 = 50_000_000;
/// The station's balance once docked, fixed so its price is too.
const STATION_CREDITS: u32 = 1_000_000;
/// The most of each recipe part the hold is given.
const PARTS_PER_ITEM: u32 = 4;
/// The three-cell intake the walk aims into the docked station. `nova_ship`
/// exports no id for it: fixture ids stay local.
const CARGO_INTAKE_SECTION_ID: &str = "base/cargo_intake_section";
/// The parts the walk takes from the Catalogue, whose blueprints
/// [`set_the_fixture`] gives. The sandbox picks a station that builds both.
const WALK_PARTS: [&str; 2] = ["base/pdc_kinetic_turret_section", CARGO_INTAKE_SECTION_ID];
/// How far from the station the player parks before the berth.
const PARK_DISTANCE: Meters = Meters(2_000.0);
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
    app.init_resource::<Sandbox>();
    app.add_plugins((
        diagnostics::DiagnosticsHintPlugin::new(INTRO),
        ship_overlay::ShipOverlayPlugin,
    ));
    app.add_systems(OnEnter(GameStates::MainMenu), start_the_world);
    app.add_systems(
        Update,
        drive_the_sandbox.run_if(in_state(GameStates::Playing)),
    );

    if std::env::var_os("NOVA_AUTOPILOT").is_some() {
        app.insert_resource(bevy::ecs::error::FallbackErrorHandler(
            bevy::ecs::error::panic,
        ));
        // The software rasterizer's frames are seconds long: the clamp
        // keeps the berth from integrating a whole frame of drift.
        app.add_systems(Update, smoke::hold_the_walk_clock);
        app.add_systems(
            Startup,
            nova_protocol::nova_debug::harness::force_capture_resolution,
        );
    }
    app.add_plugins(smoke::script());

    app.run()
}

/// Where the sandbox's setup stands.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum SandboxPhaseType {
    /// The world has not started yet.
    #[default]
    Menu,
    /// New Game is up; the window around the start is streaming in and the
    /// start is docking the player at its starting station.
    Streaming,
    /// The player was asked to let go of the starting station.
    Undocking,
    /// The player jumped to the origin, the spawn before the docked start;
    /// the origin's window is streaming in.
    Returning,
    /// The player jumped beside the station; its window is streaming in.
    Jumped,
    /// The player is put on the berth each frame until the dock takes.
    Docking,
    /// Docked, fixture set and the Hull tab open. The player has the run.
    Ready,
}

/// The sandbox's setup state.
#[derive(Resource, Default, Debug)]
struct Sandbox {
    phase: SandboxPhaseType,
    /// The chosen station's id, the cell it stands in and where it stood.
    station: Option<(GeneratedBodyId, SectorCoord, Meters3)>,
}

/// Start New Game on [`SANDBOX_SEED`] the first time the main menu comes up,
/// with no save folder. A later Back to Main Menu stays on the menu.
fn start_the_world(
    mut commands: Commands,
    mut sandbox: ResMut<Sandbox>,
    loaded: Res<LoadedSectionPacks>,
    styles: Res<GameStyles>,
    items: Res<GameItems>,
    recipes: Res<GameRecipes>,
    research: Res<GameResearchTree>,
    cargo: Res<GameCargoTables>,
    rocks: Res<RockDesigns>,
    mut mode: ResMut<GameMode>,
    mut pick: ResMut<NewGameScenario>,
    mut state: ResMut<NextState<GameStates>>,
) {
    if sandbox.phase != SandboxPhaseType::Menu {
        return;
    }
    let session = start_session(
        SANDBOX_SEED,
        SANDBOX_ROLE.into(),
        &loaded,
        &styles,
        &items,
        &recipes,
        &research,
        &cargo,
        &rocks,
    )
    .unwrap_or_else(|refusal| panic!("station sandbox: seed {SANDBOX_SEED} refused: {refusal}"));
    info!("station sandbox: the start docks at '{}'", session.start.id);
    commands.insert_resource(session);
    pick.0 = None;
    *mode = GameMode::NewGame;
    state.set(GameStates::Playing);
    sandbox.phase = SandboxPhaseType::Streaming;
    info!("station sandbox: New Game on seed {SANDBOX_SEED}, no save folder");
}

/// Advance the setup one phase at a time, each on a world value.
fn drive_the_sandbox(world: &mut World) {
    let phase = world.resource::<Sandbox>().phase;
    match phase {
        SandboxPhaseType::Menu | SandboxPhaseType::Ready => {}
        SandboxPhaseType::Streaming => {
            let Some(player) = the_player(world) else {
                return;
            };
            let home = player_cell(world);
            if window_is(world, home) && world.get::<DockedShip>(player).is_some() {
                // The start docked the player at its starting station; the
                // sandbox stages a station of its own.
                world.trigger(DockingReleaseRequest { entity: player });
                world.resource_mut::<Sandbox>().phase = SandboxPhaseType::Undocking;
            }
        }
        SandboxPhaseType::Undocking => {
            let Some(player) = the_player(world) else {
                return;
            };
            if world.get::<DockedShip>(player).is_none() {
                // Stations are a civilization apart: the station the sandbox
                // wants never streams in round the start.
                world.entity_mut(player).insert((
                    Position(Vec3::ZERO),
                    LinearVelocity::ZERO,
                    AngularVelocity::ZERO,
                ));
                world.resource_mut::<Sandbox>().phase = SandboxPhaseType::Returning;
            }
        }
        SandboxPhaseType::Returning => {
            if window_is(world, Some(SectorCoord::ORIGIN)) {
                choose_the_station(world);
                park_beside(world);
                world.resource_mut::<Sandbox>().phase = SandboxPhaseType::Jumped;
            }
        }
        SandboxPhaseType::Jumped => {
            let cell = world
                .resource::<Sandbox>()
                .station
                .as_ref()
                .map(|(_, cell, _)| *cell);
            let stands = station_root(world).is_some_and(|station| {
                world.get::<Position>(station).is_some()
                    && world.get::<PendingParkedHulls>(station).is_none()
            });
            if window_is(world, cell) && stands {
                world.resource_mut::<Sandbox>().phase = SandboxPhaseType::Docking;
            }
        }
        SandboxPhaseType::Docking => {
            let Some(player) = the_player(world) else {
                return;
            };
            if world.get::<DockedShip>(player).is_some() {
                set_the_fixture(world, player);
                open_the_ship_tab(world);
                world.resource_mut::<Sandbox>().phase = SandboxPhaseType::Ready;
            } else {
                berth_and_dock(world, player);
            }
        }
    }
}

/// The one player ship, if exactly one stands.
fn the_player(world: &mut World) -> Option<Entity> {
    let mut players = world.query_filtered::<Entity, With<PlayerSpaceshipMarker>>();
    let mut players = players.iter(world);
    let player = players.next()?;
    players.next().is_none().then_some(player)
}

/// The player's cell, once the player stands in an armed world.
fn player_cell(world: &mut World) -> Option<SectorCoord> {
    let edge = world
        .get_resource::<WorldConfig<NovaLayeredWorld>>()?
        .sector_edge;
    let player = the_player(world)?;
    let at = world.get::<Position>(player)?.0;
    Some(SectorCoord::containing(Meters3::from_engine(at), edge))
}

/// The entity wearing the chosen station's id, if one does.
fn station_root(world: &mut World) -> Option<Entity> {
    let (id, ..) = world.resource::<Sandbox>().station.clone()?;
    world
        .query::<(Entity, &GeneratedBodyId)>()
        .iter(world)
        .find(|(_, worn)| **worn == id)
        .map(|(entity, _)| entity)
}

/// Whether the world is armed around one player ship and the live set is
/// exactly the window around `centre`.
fn window_is(world: &mut World, centre: Option<SectorCoord>) -> bool {
    let Some(centre) = centre else {
        return false;
    };
    let Some(radius) = world
        .get_resource::<WorldConfig<NovaLayeredWorld>>()
        .map(|config| config.active_radius)
    else {
        return false;
    };
    if the_player(world).is_none() {
        return false;
    }
    let live: std::collections::BTreeSet<SectorCoord> = world
        .query::<&SectorRoot>()
        .iter(world)
        .map(|root| root.0)
        .collect();
    live == desired_sectors(centre, radius)
}

/// Pick the nearest station that is living, not on the Enemy side, offers
/// Refit and builds every part in [`WALK_PARTS`], outside the origin's cell.
fn choose_the_station(world: &mut World) {
    let edge = world
        .resource::<WorldConfig<NovaLayeredWorld>>()
        .sector_edge;
    let home = player_cell(world).expect("station sandbox: the player stands in the armed world");
    let start = world
        .get_resource::<OpenWorldSession>()
        .map(|session| session.start.id.clone());
    let mut rejected: Vec<(GeneratedBodyId, Vec<String>)> = Vec::new();
    let mut stations: Vec<(f32, GeneratedBodyId, Vec3, Vec<String>)> = world
        .query_filtered::<(
            &GeneratedBodyId,
            &Position,
            Has<DerelictShipMarker>,
            Option<&Allegiance>,
            Option<&StationBuilds>,
        ), With<StationMarker>>()
        .iter(world)
        .filter(|(id, position, derelict, allegiance, builds)| {
            let passes = !*derelict
                && *allegiance != Some(&Allegiance::Enemy)
                && SectorCoord::containing(Meters3::from_engine(position.0), edge) != home
                && start.as_ref() != Some(*id);
            if !passes {
                return false;
            }
            // A living station without the component is invalid content:
            // the site that reads it panics, as its contract says.
            let builds = builds
                .unwrap_or_else(|| panic!("station sandbox: station '{id}' has no StationBuilds"))
                .0
                .clone();
            let builds_every_part = WALK_PARTS
                .iter()
                .all(|part| builds.iter().any(|known| known == part));
            if !builds_every_part {
                rejected.push(((*id).clone(), builds));
            }
            builds_every_part
        })
        .map(|(id, position, _, _, builds)| {
            (
                Meters3::from_engine(position.0)
                    .distance(Meters3::ZERO)
                    .get(),
                id.clone(),
                position.0,
                builds
                    .expect("station sandbox: the filter read the station's StationBuilds")
                    .0
                    .clone(),
            )
        })
        .collect();
    stations.sort_by(|a, b| a.0.total_cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
    let Some((distance, id, at, builds)) = stations.into_iter().next() else {
        panic!(
            "station sandbox: the origin's window on seed {SANDBOX_SEED} holds no living, \
             non-Enemy station with Refit outside the origin's cell that builds \
             {WALK_PARTS:?}; rejected: {rejected:?}"
        );
    };
    let position = Meters3::from_engine(at);
    let cell = SectorCoord::containing(position, edge);
    info!(
        "station sandbox: chose '{id}' in cell {cell}, {distance:.0} m out; it builds {builds:?}"
    );
    world.resource_mut::<Sandbox>().station = Some((id, cell, position));
}

/// Jump the player [`PARK_DISTANCE`] from the station toward the spawn, at
/// rest, so the station's window streams in around it.
fn park_beside(world: &mut World) {
    let Some((_, _, position)) = world.resource::<Sandbox>().station.clone() else {
        return;
    };
    let Some(player) = the_player(world) else {
        return;
    };
    let toward_spawn = (-position.get()).normalize_or_zero();
    let beside = Meters3(position.get() + toward_spawn * PARK_DISTANCE.get());
    world.entity_mut(player).insert((
        Position(beside.to_engine()),
        LinearVelocity::ZERO,
        AngularVelocity::ZERO,
    ));
}

/// `section`'s position and rotation in `root`'s frame, by its mount chain.
fn local_pose(world: &World, section: Entity, root: Entity) -> (Vec3, Quat) {
    let (mut position, mut rotation, mut at) = (Vec3::ZERO, Quat::IDENTITY, section);
    while at != root {
        let transform = world
            .get::<Transform>(at)
            .expect("station sandbox: a mounted section has a transform");
        position = transform.translation + transform.rotation * position;
        rotation = transform.rotation * rotation;
        at = world
            .get::<ChildOf>(at)
            .expect("station sandbox: a section's chain reaches its root")
            .parent();
    }
    (position, rotation)
}

/// The lowest free, live docking port mounted on `root`.
fn free_port(world: &mut World, root: Entity) -> Option<Entity> {
    let ports: Vec<Entity> = world
        .query_filtered::<Entity, (
            With<DockingSectionMarker>,
            Without<DockedPort>,
            Without<SectionInactiveMarker>,
        )>()
        .iter(world)
        .collect();
    ports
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
        .min()
}

/// Put the player on the berth at the station's collar, moving and turning
/// with the station, then ask to dock.
fn berth_and_dock(world: &mut World, player: Entity) {
    let Some(station) = station_root(world) else {
        return;
    };
    let (Some(station_port), Some(player_port)) =
        (free_port(world, station), free_port(world, player))
    else {
        panic!("station sandbox: the station or the player has no free docking port");
    };
    let position = world.get::<Position>(station).expect("a station stands").0;
    let rotation = world.get::<Rotation>(station).expect("a station stands").0;
    let velocity = world
        .get::<LinearVelocity>(station)
        .map_or(Vec3::ZERO, |v| v.0);
    let spin = world
        .get::<AngularVelocity>(station)
        .map_or(Vec3::ZERO, |w| w.0);
    let (port_at, port_rot) = local_pose(world, station_port, station);
    let (own_at, own_rot) = local_pose(world, player_port, player);
    let (at, turn) = parked_hull_pose((position, rotation), (port_at, port_rot), (own_at, own_rot));
    world.entity_mut(player).insert((
        Position(at),
        Rotation(turn),
        LinearVelocity(velocity),
        AngularVelocity(spin),
    ));
    world.trigger(DockingConnectionRequest {
        entity: player,
        target: station,
    });
}

/// Give the player [`PLAYER_CREDITS`], the station [`STATION_CREDITS`], the
/// blueprints of [`WALK_PARTS`] beside the role's grants, and the hold up to
/// [`PARTS_PER_ITEM`] of every part a catalogue section's recipe asks for, in
/// id order, as far as it has room.
fn set_the_fixture(world: &mut World, player: Entity) {
    let nodes = world
        .resource::<GameResearchTree>()
        .closure(&"base/pdc_ammo".into());
    world.resource_mut::<PlayerResearch>().done.extend(nodes);
    let items = world.resource::<GameItems>().clone();
    let parts: std::collections::BTreeSet<ItemDesignId> = world
        .resource::<GameRecipes>()
        .section_recipes()
        .flat_map(|(_, recipe)| recipe.inputs.iter().map(|(item, _)| item.clone()))
        .collect();
    let mut given: Vec<(ItemDesignId, u32)> = Vec::new();
    if let Some(mut hold) = world.get_mut::<ShipInventory>(player) {
        for part in parts {
            let unit_g = items.design(&part).stack_mass_g(1).max(1);
            let room = u64::from(hold.free_g(&items)) / unit_g;
            let count = PARTS_PER_ITEM.min(u32::try_from(room).unwrap_or(u32::MAX));
            if count > 0 {
                hold.add(&items, &part, count);
                given.push((part, count));
            }
        }
    }
    if let Some(mut credits) = world.get_mut::<ShipCredits>(player) {
        credits.0 = PLAYER_CREDITS;
    }
    if let Some(station) = station_root(world) {
        if let Some(mut credits) = world.get_mut::<ShipCredits>(station) {
            credits.0 = STATION_CREDITS;
        }
    }
    info!(
        "station sandbox: docked; player {PLAYER_CREDITS} cr, station {STATION_CREDITS} cr, \
         parts in the hold: {given:?}"
    );
}

/// Open the TAB interface on the Hull tab, and say how to get back to it.
fn open_the_ship_tab(world: &mut World) {
    *world.resource_mut::<InterfacePaneType>() = InterfacePaneType::Hull;
    world
        .resource_mut::<NextState<PauseStates>>()
        .set(PauseStates::Interface);
    info!(
        "station sandbox: the Hull tab is open; the view switch opens the Catalogue, Esc steps back"
    );
}

/// What the sandbox is for, for the diagnostics intro.
const INTRO: &str = "Docked at a Refit station: edit the ship on the Hull tab.";

/// The Hull view's diagnostics on the shared layer: the free sockets near the
/// target, the target socket and its roll, the ghost's bounds and the
/// station's collision volume as gizmos; the part in hand and the verdict as
/// panel lines, the rest as detail lines; and the keys that apply now as
/// hints.
mod ship_overlay {
    use bevy::{camera::visibility::RenderLayers, ecs::system::SystemState};
    use nova_protocol::nova_interface::hull::{
        delete_yield_lines, hull_hovered_section, hull_placement, socket_lane_open, HullPlacement,
        HullRuntime, HullSectionView, HullSections,
    };

    use super::{diagnostics, diagnostics::palette, *};

    /// How far from the target socket a free socket is still drawn, in
    /// cells: the sockets of the target block and its neighbours, where the
    /// part in hand moves next.
    const NEAR_TARGET_CELLS: f32 = 1.0;

    /// What the gizmos draw this frame, read from the world.
    #[derive(Resource, Default)]
    struct ShipOverlay {
        /// The free sockets of live sections near the target socket, in
        /// ship-local space: where each sits, which way it faces, and whether
        /// its lane is open.
        free_points: Vec<(Vec3, Vec3, bool)>,
        /// The ghost's placement and its part's collider half extents.
        placement: Option<(HullPlacement, Vec3)>,
        /// The docked station's collision volume as the add fit measures it:
        /// each box's centre and its ship-local half extents.
        station: Vec<(Vec3, Vec3)>,
    }

    /// Reads the Hull pane into [`ShipOverlay`] and the panel, and draws it.
    pub(super) struct ShipOverlayPlugin;

    impl Plugin for ShipOverlayPlugin {
        fn build(&self, app: &mut App) {
            app.init_resource::<ShipOverlay>();
            app.add_systems(
                PostUpdate,
                (read_the_ship, draw_the_ship)
                    .chain()
                    .in_set(diagnostics::DiagnosticsSystems)
                    .after(TransformSystems::Propagate),
            );
        }
    }

    /// The Hull view camera's render layers, while it is open.
    fn ship_view_layers(world: &mut World) -> Option<RenderLayers> {
        world
            .query::<(&Name, &RenderLayers)>()
            .iter(world)
            .find(|(name, _)| name.as_str() == "NovaOsShipCamera")
            .map(|(_, layers)| layers.clone())
    }

    /// Each free socket of each live design section, with whether its lane
    /// is open.
    fn free_points(world: &mut World, views: &[HullSectionView]) -> Vec<(Vec3, Vec3, bool)> {
        let Some(design) = world
            .query_filtered::<&ShipDesignSections, With<PlayerSpaceshipMarker>>()
            .iter(world)
            .next()
        else {
            return Vec::new();
        };
        let placed: Vec<RefitPlacedSection<'_>> = design
            .0
            .iter()
            .map(|section| RefitPlacedSection {
                position: section.position,
                rotation: section.rotation,
                config: &section.config,
                working: true,
            })
            .collect();
        let mut points = Vec::new();
        for (index, section) in design.0.iter().enumerate() {
            let Some(view) = views.iter().find(|view| {
                world
                    .get::<EntityId>(view.entity)
                    .is_some_and(|id| id.0 == section.id)
            }) else {
                continue;
            };
            for point in free_link_points(&placed, index) {
                let (anchor, normal) = link_point_pose(
                    section.position,
                    section.rotation,
                    &section.config.base.link_points[point],
                );
                let open = socket_lane_open(anchor, normal, view.entity, views);
                points.push((anchor, normal, open));
            }
        }
        points
    }

    /// Read the Hull view: put the gizmos on its layers, collect what they
    /// draw, and write the panel lines.
    fn read_the_ship(world: &mut World, state: &mut SystemState<HullSections<'static, 'static>>) {
        let layers = ship_view_layers(world);
        diagnostics::draw_on_layers(
            &mut world.resource_mut::<GizmoConfigStore>(),
            layers.as_ref(),
        );
        let (Some(_), Some(runtime)) = (&layers, world.get_resource::<HullRuntime>()) else {
            *world.resource_mut::<ShipOverlay>() = ShipOverlay::default();
            return;
        };
        let held = world.resource::<HeldPart>().0.clone();
        let rebind_armed = runtime.rebind_armed();
        let docked = !runtime.station_colliders().is_empty();
        let mount = runtime.mount();
        let selected = runtime.selected();
        let delete = runtime
            .delete_verdict()
            .map(|verdict| verdict.cloned().map_err(|gate| format!("delete: {gate:?}")));
        let station: Vec<(Vec3, Vec3)> = runtime
            .station_colliders()
            .iter()
            .map(|placed| (placed.position, placed.half_extents()))
            .collect();
        let views: Vec<HullSectionView> = state
            .get(world)
            .map(|sections| sections.collect())
            .unwrap_or_default();
        let hovered = hull_hovered_section(world)
            .and_then(|hovered| views.iter().find(|view| view.entity == hovered));
        let free_points = free_points(world, &views);
        let placement = hull_placement(world).cloned().map(|placement| {
            let half = world
                .get_resource::<GameSections>()
                .and_then(|sections| sections.get_section(&placement.prototype))
                .map(|part| part.base.collider.unwrap_or_default().aabb_half_extents())
                .unwrap_or(Vec3::splat(0.5));
            (placement, half)
        });

        let mut lines = Vec::new();
        let mut details = Vec::new();
        if rebind_armed {
            lines.push("rebind: waiting for a key".to_string());
        }
        if let Some(part) = &held {
            lines.push(format!(
                "held: {part} roll {}/4 socket {}",
                mount.roll, mount.source
            ));
        }
        if let Some(view) = hovered.filter(|_| docked && !rebind_armed) {
            details.push(format!("hovered: {}", view.code));
        }
        match &placement {
            Some((placement, _)) => {
                lines.push(match &placement.verdict {
                    Ok(_) => "VALID".to_string(),
                    Err(line) => format!("REFUSED: {line}"),
                });
                details.push(format!(
                    "target: {} socket {}",
                    placement.section, placement.point
                ));
                if let Ok(line) = placement.verdict.as_ref() {
                    details.push(line.clone());
                }
                if let (Some(payment), Some(items)) =
                    (&placement.payment, world.get_resource::<GameItems>())
                {
                    let bought: Vec<String> = payment
                        .bought
                        .iter()
                        .map(|(item, count)| format!("{count} {}", items.design(item).name))
                        .collect();
                    let cost: u64 = payment
                        .bought
                        .iter()
                        .map(|(item, count)| items.design(item).traded_price().buy_cr(*count))
                        .sum();
                    details.push(if bought.is_empty() {
                        "quick buy: none".to_string()
                    } else {
                        format!("quick buy: {} = {cost} cr", bought.join(", "))
                    });
                }
            }
            None if held.is_some() => details.push("target: none".to_string()),
            None => {}
        }
        if let Some(view) =
            selected.and_then(|selected| views.iter().find(|view| view.entity == selected))
        {
            let binding = view
                .binding_chips(world.resource::<nova_input::prelude::InputBindings>())
                .map(|chips| {
                    chips
                        .iter()
                        .map(|chip| chip.text.as_str())
                        .collect::<Vec<_>>()
                        .join(" / ")
                });
            if let Some(verdict) = &delete {
                details.push(match verdict {
                    Ok(parts) => {
                        let lines = delete_yield_lines(world.resource::<GameItems>(), parts);
                        format!(
                            "delete: {}",
                            if lines.is_empty() {
                                "nothing to salvage".to_string()
                            } else {
                                lines.join(", ")
                            }
                        )
                    }
                    Err(line) => line.clone(),
                });
            }
            details.push(format!(
                "selected: {} bind {}",
                view.code,
                binding.unwrap_or_else(|| "none".to_string())
            ));
        }
        let open = free_points.iter().filter(|(.., open)| *open).count();
        details.push(format!(
            "sockets: {open} open, {} closed; station boxes {}",
            free_points.len() - open,
            station.len()
        ));
        // Only the sockets the part in hand could move to next.
        let near: Vec<(Vec3, Vec3, bool)> = placement
            .as_ref()
            .map(|(placement, _)| {
                free_points
                    .iter()
                    .copied()
                    .filter(|(anchor, ..)| anchor.distance(placement.anchor) <= NEAR_TARGET_CELLS)
                    .collect()
            })
            .unwrap_or_default();

        let mut panel = world.resource_mut::<diagnostics::DiagnosticsPanel>();
        for line in lines {
            panel.line(line);
        }
        for line in details {
            panel.detail(line);
        }
        *world.resource_mut::<ShipOverlay>() = ShipOverlay {
            free_points: near,
            placement,
            station,
        };
    }

    /// Draw the free sockets, the target socket and the part's roll, the
    /// ghost's bounds and the station's collision volume.
    fn draw_the_ship(
        overlay: Res<ShipOverlay>,
        mut gizmos: Gizmos<diagnostics::DiagnosticsGizmos>,
    ) {
        for &(anchor, normal, lane_open) in &overlay.free_points {
            if lane_open {
                diagnostics::ring(&mut gizmos, anchor, normal, 0.15, palette::OK);
                gizmos.line(anchor, anchor + normal * 0.3, palette::OK);
            } else {
                let (a, b) = normal.any_orthonormal_pair();
                let size = 0.12;
                gizmos.line(
                    anchor - (a + b) * size,
                    anchor + (a + b) * size,
                    palette::MUTED,
                );
                gizmos.line(
                    anchor - (a - b) * size,
                    anchor + (a - b) * size,
                    palette::MUTED,
                );
            }
        }
        for &(centre, half) in &overlay.station {
            gizmos.cube(
                Transform::from_translation(centre).with_scale(half * 2.0),
                palette::ZONE,
            );
        }
        let Some((placement, half)) = &overlay.placement else {
            return;
        };
        diagnostics::vector(
            &mut gizmos,
            placement.anchor,
            placement.normal,
            0.8,
            palette::TARGET,
        );
        let Some(pose) = placement.pose else {
            return;
        };
        let bounds = if placement.verdict.is_ok() {
            palette::OK
        } else {
            palette::ALERT
        };
        gizmos.cube(pose.with_scale(*half * 2.0), bounds);
        // The roll: the part's own +X, which turns a quarter per R.
        diagnostics::vector(
            &mut gizmos,
            pose.translation,
            pose.rotation * Vec3::X,
            half.x + 0.4,
            palette::VELOCITY,
        );
    }
}

mod smoke {
    use std::sync::Arc;

    use nova_input::prelude::InputSource;
    use nova_protocol::{
        nova_debug::harness::{
            press_action, release_action, shoot, AutopilotPlugin, Predicate, CAPTURE_RESOLUTION,
        },
        nova_interface::hull::{
            hull_ghost_aim, hull_hovered_section, hull_placement, hull_view_window_px,
            prelude::HULL_CONTROL, HullRuntime, SectionCode, HULL_HELD_PANEL,
        },
        nova_ship::sections::docking_section::GAP_SLACK,
    };
    use nova_ui::{
        prelude::{
            GateTagOf, RecipeArrowOver, RecipeNeedTile, RecipeOutTile, Tooltip, TooltipPanel,
            VerbGate,
        },
        theme::{ActiveUiTheme, SelectedUiTheme},
    };

    use super::*;

    /// Seconds the world gets to start, stream and dock on a software GPU.
    const SETUP_SECS: f32 = 600.0;
    /// Seconds a shot gets to land.
    const SHOT_SECS: f32 = 120.0;
    /// Frames the Hull pane gets to build its panel and lists.
    const SETTLE_FRAMES: u32 = 10;
    /// The virtual clock's clamp on the software rasterizer.
    const WALK_CLOCK_SECS: f32 = 1.0;
    /// The PNG of the docked Hull tab.
    const SHIP_SHOT: &str = "sandbox-ship.png";
    /// The PNG of a thruster on the Main Drive, its default.
    const THRUSTER_DEFAULT_SHOT: &str = "sandbox-thruster-default.png";
    /// The PNG of the thruster on its own key.
    const THRUSTER_OWN_SHOT: &str = "sandbox-thruster-own-key.png";
    /// The PNG of the thruster back on the Main Drive after Backspace.
    const THRUSTER_CLEARED_SHOT: &str = "sandbox-thruster-cleared.png";
    /// The thruster's own key: free on every rig.
    const THRUSTER_KEY: KeyCode = KeyCode::KeyJ;
    /// The PNG of the valid ghost before the click.
    const GHOST_SHOT: &str = "sandbox-ghost.png";
    /// Frames the pointer rests on one free socket before the walk tries the
    /// next one.
    const AIM_FRAMES: u32 = 6;
    /// How far the aim sits from a socket toward its section's centre, as a
    /// share of the way.
    const AIM_INSET: f32 = 0.15;
    /// The PNG of the ghost rolled a quarter turn and on its next socket.
    const MOUNT_SHOT: &str = "sandbox-mount.png";
    /// The PNG of the Hull tab after the add.
    const PLACED_SHOT: &str = "sandbox-placed.png";
    /// The PNG of the Hull tab after Esc put the part in hand away: no ghost,
    /// the interface still open.
    const ESC_SHOT: &str = "sandbox-esc-put-away.png";
    /// The PNG of the placed section after its rebind.
    const REBIND_SHOT: &str = "sandbox-rebind.png";
    /// The PNG of the armed rebind: the lit button and the prompt banner.
    const REBIND_ARMED_SHOT: &str = "sandbox-rebind-armed.png";
    /// The PNG of the rebound gun's enabled Delete, the Salvage block under it
    /// naming the parts it gives back.
    const DELETE_YIELD_SHOT: &str = "sandbox-delete-yield.png";
    /// The PNG of the Hull tab once the rebound gun is deleted: the gun gone
    /// and its parts in the hold.
    const DELETE_SHOT: &str = "sandbox-delete.png";
    /// The PNG of the docked port's refund card over its disabled Remove.
    const DELETE_REFUSED_SHOT: &str = "sandbox-delete-refused.png";
    /// The Hull panel's Delete button, inside the Salvage block.
    const DELETE_BUTTON: &str = "HullDelete";
    /// The Hull panel's Salvage block.
    const SALVAGE_BLOCK: &str = "HullSalvage";
    /// The tooltip of the disabled Remove on the port the dock holds by.
    const DOCKED_PORT_REASON: &str = "Docked port";
    /// The catalog ID of the salvage hauler's mining beam.
    const MINING_BEAM_PROTOTYPE: &str = "base/mining_beam_section";
    /// The tooltip of the disabled Remove on a section the ship hangs from.
    const SPLIT_REASON: &str = "Splits ship";
    /// The PNG of the Catalogue open on the kinetic PDC's category.
    const CATALOGUE_SHOT: &str = "sandbox-catalogue.png";
    /// The PNG of the Catalogue as it opens, on every part: each tile's name,
    /// kind and price or reason inside the tile, a part the station cannot
    /// craft muted.
    const CATALOGUE_ALL_SHOT: &str = "sandbox-catalogue-all.png";
    /// The PNG of the Catalogue open on the cargo intake's category.
    const CATALOGUE_INTAKE_SHOT: &str = "sandbox-catalogue-intake.png";
    /// The PNG of the hull part the pipette took off the ship.
    const PICK_SHOT: &str = "sandbox-pick.png";
    /// Mouse travel per frame while the walk drags the view, in pixels:
    /// rightward, the short way round to the station side. About 35 frames.
    const DRAG_PX: Vec2 = Vec2::new(16.0, 0.0);
    /// The PNG of the ghost refused against the docked station.
    const STATION_REFUSAL_SHOT: &str = "sandbox-station-refusal.png";
    /// How far from the station a free socket's aim may be for the walk to
    /// try it: the cargo intake's length end-on.
    const STATION_REACH_CELLS: f32 = 3.0;
    /// How far the Hull view turns toward the station before the walk aims:
    /// the camera looks along ship-local +X at least this much.
    const STATION_VIEW_FACING: f32 = 0.5;
    /// Seconds the walk gets to try every free socket against the station.
    const STATION_AIM_SECS: f32 = 600.0;
    /// The key the walk binds the placed gun to: `T`, the view's reset key
    /// and free of the flight table, so the panel binds it. `]` is the
    /// flight lock-next key and the panel refuses it.
    const REBIND_KEY: KeyCode = KeyCode::KeyT;
    /// How far the view's facing may drift over a key press and still count
    /// as not turned.
    const FACING_EPSILON: f32 = 1e-4;
    /// The PNG of the Map tab a click opens after the add.
    const MAP_AFTER_SHOT: &str = "sandbox-map-after.png";
    /// The Ships tab, reached with two next-tab presses from Inventory,
    /// through Jobs: the station's workers for hire.
    const STATION_SHOT: &str = "sandbox-station.png";
    /// The close-up of the player's berth at the station's port.
    const BERTH_SHOT: &str = "sandbox-berth.png";
    /// How far from the middle of a berth's gap the close-up may stand,
    /// engine units, nearest first: the first with a clear line of sight wins.
    const BERTH_VIEW_CELLS: [f32; 3] = [6.0, 9.0, 12.0];
    /// The most a close-up's line of sight may lean along the berth's axis,
    /// as the cosine to it: near square to the axis, so the gap shows end to
    /// end.
    const BERTH_VIEW_SQUARE: f32 = 0.35;
    /// How far a port's mount may stand from its design position and count
    /// as that section, engine units.
    const MOUNT_EPSILON: f32 = 1e-3;
    /// Points the close-up's line of sight is tested at, and the side of the
    /// cube tested at each, engine units.
    const BERTH_SIGHT_SAMPLES: u32 = 24;
    const BERTH_SIGHT_PROBE: f32 = 0.2;
    /// Seconds a click or a key gets to land.
    const BEAT_SECS: f32 = 60.0;
    /// How far inside the Hull view's top-right corner the walk points at
    /// empty space, in pixels: clear of the ship, which the view frames in
    /// its middle, and of the overlays the view's siblings own (the
    /// Sections/Catalogue switch top left, the legend bottom left, Fit and
    /// Reset bottom right), which take the pointer from the view.
    const EMPTY_INSET_PX: f32 = 24.0;

    /// The point [`EMPTY_INSET_PX`] inside the Hull view `view`'s top-right
    /// corner.
    fn empty_view_point(view: Rect) -> Vec2 {
        Vec2::new(view.max.x - EMPTY_INSET_PX, view.min.y + EMPTY_INSET_PX)
    }
    /// The Hull pane's 3D view.
    const SHIP_VIEWPORT: &str = "HullViewport";
    /// The window shapes the split is shot at: the smallest the Hull pane
    /// supports, then the editor's stock shape.
    const CARD_SIZES: [(f32, f32); 2] = [(640.0, 600.0), (1024.0, 768.0)];
    /// The themes the split is shot in, with the name their PNGs use.
    const CARD_THEMES: [(&str, &str); 2] = [
        (nova_ui::theme::PHOSPHOR_THEME_ID, "phosphor"),
        (nova_ui::theme::HARDWARE_THEME_ID, "hardware"),
    ];
    /// Frames a theme switch gets to re-tint the page.
    const THEME_FRAMES: u32 = 10;

    /// The part in hand before the pipette, and the section it picked from
    /// once Q is pressed.
    #[derive(Resource, Clone, Debug)]
    struct SmokePick {
        before: Option<String>,
        section: Option<Entity>,
    }

    /// The gun the delete takes off and the player's section count before.
    #[derive(Resource, Clone, Copy, Debug)]
    struct SmokeDelete {
        gun: Option<Entity>,
        sections: usize,
    }

    /// The section whose delete would split the ship, found by cycling the
    /// selection; the themed shots check it stays selected.
    #[derive(Resource, Clone, Copy, Debug)]
    struct SmokeSplit(Entity);

    /// The Hull view's eye and facing when the walk pressed on the ghost.
    #[derive(Resource, Clone, Copy, Debug)]
    struct SmokePivot {
        eye: Vec3,
        look: Vec3,
    }

    /// The share of its offset at the press the view's line of sight may keep
    /// from the placed section and count as eased onto it.
    const PIVOT_EASED: f32 = 0.5;

    /// The Hull view camera's position and facing, in the ship-local scene.
    fn ship_view_pose(world: &World) -> Option<(Vec3, Vec3)> {
        let mut cameras = world.try_query::<(&Name, &GlobalTransform)>()?;
        cameras
            .iter(world)
            .find(|(name, _)| name.as_str() == "NovaOsShipCamera")
            .map(|(_, pose)| (pose.translation(), *pose.forward()))
    }

    /// Where the live section `section` stands in the player's design.
    fn design_position(world: &World, section: Entity) -> Option<Vec3> {
        let id = world.get::<EntityId>(section)?;
        let mut designs =
            world.try_query_filtered::<&ShipDesignSections, With<PlayerSpaceshipMarker>>()?;
        let design = designs.iter(world).next()?;
        design.get(&id.0).map(|section| section.position)
    }

    /// Where the placed kinetic PDC stands, once the add selected it.
    fn placed_position(world: &World) -> Option<Vec3> {
        let section = world.resource::<HullRuntime>().selected()?;
        if built_part(world, section).as_deref() != Some("base/pdc_kinetic_turret_section") {
            return None;
        }
        design_position(world, section)
    }

    /// How far the placed section stands off the view's line of sight at the
    /// press and now, in scene units.
    fn pivot_offsets(world: &World) -> Option<(f32, f32)> {
        let pivot = world.get_resource::<SmokePivot>()?;
        let placed = placed_position(world)?;
        let (eye, look) = ship_view_pose(world)?;
        let off_sight = |eye: Vec3, look: Vec3| {
            let to = placed - eye;
            (to - look * to.dot(look)).length()
        };
        Some((off_sight(pivot.eye, pivot.look), off_sight(eye, look)))
    }

    /// The Hull view's facing and selection when the rebind armed.
    #[derive(Resource, Clone, Copy, Debug)]
    struct SmokeArmed {
        facing: Vec3,
        selected: Option<Entity>,
    }

    /// The player's section count before the add, the ship-local points the
    /// walk aims the ghost through, and the one it is on (`usize::MAX` before
    /// the first).
    #[derive(Resource, Clone, Debug)]
    struct SmokeAdd {
        sections: usize,
        aims: Vec<Vec3>,
        aiming: usize,
        /// Socket steps taken at the current aim.
        steps: u32,
    }

    /// Whether the selected section fires on [`REBIND_KEY`].
    fn rebound(world: &World) -> bool {
        let Some(runtime) = world.get_resource::<HullRuntime>() else {
            return false;
        };
        runtime
            .selected()
            .and_then(|section| world.get::<SpaceshipTurretInputBinding>(section))
            .is_some_and(|binding| binding.0.contains(&InputSource::from(REBIND_KEY)))
    }

    /// The Hull page's view switch option that opens the Catalogue view.
    const CATALOGUE_BUTTON: &str = "HullView-Catalogue";

    /// The parts table row of `part`.
    fn part_tile(part: &str) -> String {
        format!("HullPart-{part}")
    }

    /// The type filter option `part` lives under.
    fn part_category(world: &World, part: &str) -> GalleryCategory {
        GalleryCategory::of(
            &world
                .resource::<GameSections>()
                .get_section(part)
                .expect("the walk's parts are in the catalog")
                .kind,
        )
    }

    /// Open the Catalogue, filter it to the type of `part`, shoot it as
    /// `shot`, pick the row of `part` and press Place, so `part` is in
    /// hand. Records the section count and the free socket aims the first
    /// time.
    fn take_the_part(
        script: AutopilotPlugin<GameStates>,
        part: &'static str,
        opened_shot: Option<&'static str>,
        shot: &'static str,
    ) -> AutopilotPlugin<GameStates> {
        let script = script
            .step(format!("station sandbox: note the ship before {part}"))
            .on_enter(|world: &mut World| {
                if world.get_resource::<SmokeAdd>().is_some() {
                    return;
                }
                let sections = player_sections(world);
                let aims = free_socket_aims(world);
                world.insert_resource(SmokeAdd {
                    sections,
                    aims,
                    aiming: usize::MAX,
                    steps: 0,
                });
            })
            .until(frames(1))
            .add()
            .click_named(
                &format!("station sandbox: open the Catalogue for {part}"),
                CATALOGUE_BUTTON,
                ui_node_present("HullPartFilter-All"),
                BEAT_SECS,
            );
        let script = match opened_shot {
            Some(opened_shot) => script
                .step(format!(
                    "station sandbox: settle the opened Catalogue for {part}"
                ))
                .until(frames(SETTLE_FRAMES))
                .add()
                .step(format!(
                    "station sandbox: shoot the opened Catalogue for {part}"
                ))
                .on_enter(move |world: &mut World| shoot(world, opened_shot))
                .until(shot_written(opened_shot))
                .deadline(SHOT_SECS)
                .add(),
            None => script,
        };
        script
            .step(format!("station sandbox: filter the Catalogue to {part}"))
            .on_enter(move |world: &mut World| {
                let option = format!("HullPartFilter-{}", part_category(world, part).label());
                click_named(option)(world);
            })
            .until(pointer_pressed())
            .deadline(BEAT_SECS)
            .add()
            .step(format!("station sandbox: let the {part} filter up"))
            .on_enter(release_mouse(MouseButton::Left))
            .until(Arc::new(move |world: &World| {
                world.resource::<HullRuntime>().catalogue_filter() == part_category(world, part)
                    && ui_node_present(part_tile(part))(world)
            }))
            .diagnose(move |world| {
                format!(
                    "filter {:?}, row {}",
                    world.resource::<HullRuntime>().catalogue_filter(),
                    part_tile(part)
                )
            })
            .deadline(BEAT_SECS)
            .add()
            .click_named(
                &format!("station sandbox: pick the {part} row"),
                &part_tile(part),
                Arc::new(move |world: &World| {
                    world.resource::<HullRuntime>().catalogue_picked() == Some(part)
                }),
                BEAT_SECS,
            )
            .step(format!("station sandbox: settle the Catalogue for {part}"))
            .until(frames(SETTLE_FRAMES))
            .add()
            .step(format!("station sandbox: shoot the Catalogue for {part}"))
            .on_enter(move |world: &mut World| shoot(world, shot))
            .until(shot_written(shot))
            .deadline(SHOT_SECS)
            .add()
            .click_named(
                &format!("station sandbox: place {part}"),
                "HullPlace",
                Arc::new(move |world: &World| world.resource::<HeldPart>().id() == Some(part)),
                BEAT_SECS,
            )
    }

    /// A point beside each free socket of each live design section, in
    /// design order, where the pointer aims the ghost at that socket.
    fn free_socket_aims(world: &mut World) -> Vec<Vec3> {
        let Some((design, children)) = world
            .query_filtered::<(&ShipDesignSections, &Children), With<PlayerSpaceshipMarker>>()
            .iter(world)
            .next()
        else {
            return Vec::new();
        };
        let live: Vec<&str> = children
            .iter()
            .filter_map(|child| world.get::<EntityId>(child))
            .map(|id| id.0.as_str())
            .collect();
        let placed: Vec<RefitPlacedSection<'_>> = design
            .0
            .iter()
            .map(|section| RefitPlacedSection {
                position: section.position,
                rotation: section.rotation,
                config: &section.config,
                working: true,
            })
            .collect();
        design
            .0
            .iter()
            .enumerate()
            .filter(|(_, section)| live.contains(&section.id.as_str()))
            .flat_map(|(index, section)| {
                free_link_points(&placed, index)
                    .into_iter()
                    .map(move |point| {
                        let (socket, _) = link_point_pose(
                            section.position,
                            section.rotation,
                            &section.config.base.link_points[point],
                        );
                        socket.lerp(section.position, AIM_INSET)
                    })
            })
            .collect()
    }

    /// Point at the free sockets in turn, `AIM_FRAMES` frames each, until the
    /// ghost stands valid at one.
    fn aim_the_ghost(world: &mut World, _elapsed: f32, frame: u32) {
        if ghost_is_valid(world) || !frame.is_multiple_of(AIM_FRAMES) {
            return;
        }
        let Some(add) = world.get_resource::<SmokeAdd>().cloned() else {
            return;
        };
        let aiming = add.aiming.wrapping_add(1);
        let Some(&aim) = add.aims.get(aiming) else {
            return;
        };
        let Some(pixel) = hull_view_window_px(world, aim) else {
            return;
        };
        move_cursor(pixel)(world);
        world.resource_mut::<SmokeAdd>().aiming = aiming;
    }

    /// The catalogue part the live section `section` of the player ship was
    /// built from.
    fn built_part(world: &World, section: Entity) -> Option<String> {
        let id = world.get::<EntityId>(section)?;
        let mut designs =
            world.try_query_filtered::<&ShipDesignSections, With<PlayerSpaceshipMarker>>()?;
        let design = designs.iter(world).next()?;
        design
            .get(&id.0)
            .map(|section| section.config.base.id.clone())
    }

    /// Point at the centre of a hull section whose part is not in hand, and
    /// record the part in hand for the pipette.
    fn point_at_a_hull(world: &mut World) {
        let before = world.resource::<HeldPart>().0.clone();
        let Some(sections) = world
            .query_filtered::<&ShipDesignSections, With<PlayerSpaceshipMarker>>()
            .iter(world)
            .next()
            .map(|design| design.0.clone())
        else {
            return;
        };
        let pixel = sections.iter().find_map(|section| {
            let part = &section.config.base;
            if before.as_deref() == Some(part.id.as_str())
                || section.config.kind.class() != SectionClass::Hull
                || part.hide_in_editor
            {
                return None;
            }
            hull_view_window_px(world, section.position)
        });
        let Some(pixel) = pixel else {
            return;
        };
        move_cursor(pixel)(world);
        world.insert_resource(SmokePick {
            before,
            section: None,
        });
    }

    /// Whether Q put the part of the section under the pointer in hand.
    fn picked_the_hull(world: &World) -> bool {
        let Some(pick) = world.get_resource::<SmokePick>() else {
            return false;
        };
        let held = world
            .get_resource::<HeldPart>()
            .and_then(|held| held.0.clone());
        let built = pick.section.and_then(|section| built_part(world, section));
        held.is_some() && held != pick.before && held == built
    }

    /// Which way the Hull view camera looks, in the ship-local scene.
    fn ship_view_facing(world: &World) -> Vec3 {
        let Some(mut cameras) = world.try_query::<(&Name, &GlobalTransform)>() else {
            return Vec3::ZERO;
        };
        cameras
            .iter(world)
            .find(|(name, _)| name.as_str() == "NovaOsShipCamera")
            .map_or(Vec3::ZERO, |(_, pose)| *pose.forward())
    }

    /// Whether the ghost stands refused because it would hit the station.
    fn refused_by_the_station(world: &World) -> bool {
        hull_placement(world)
            .is_some_and(|placement| matches!(&placement.verdict, Err(tag) if tag == "BLOCKED"))
    }

    /// Aim again from the free sockets nearest the docked station.
    fn aim_from_the_station(world: &mut World) {
        let mut aims = free_socket_aims(world);
        let station: Vec<(Vec3, Vec3)> = world
            .resource::<HullRuntime>()
            .station_colliders()
            .iter()
            .map(|placed| (placed.position, placed.half_extents()))
            .collect();
        // The gap from an aim to the nearest station box's surface.
        let reach = |aim: &Vec3| {
            station
                .iter()
                .map(|(centre, half)| ((*aim - *centre).abs() - *half).max(Vec3::ZERO).length())
                .fold(f32::INFINITY, f32::min)
        };
        aims.sort_by(|a, b| reach(a).total_cmp(&reach(b)));
        let free = aims.len();
        aims.retain(|aim| reach(aim) <= STATION_REACH_CELLS);
        info!(
            "station sandbox: {free} free sockets, {} within reach, {} station boxes, nearest \
             gaps {:?} cells",
            aims.len(),
            station.len(),
            aims.iter().take(3).map(reach).collect::<Vec<_>>()
        );
        let mut add = world.resource_mut::<SmokeAdd>();
        add.aims = aims;
        add.aiming = usize::MAX;
        add.steps = 0;
    }

    /// Point at the free sockets in turn until the ghost hits the station,
    /// trying each mating socket of the part at each one; past the last aim,
    /// `aiming` stands at the aim count.
    fn aim_into_the_station(world: &mut World, _elapsed: f32, frame: u32) {
        if frame % AIM_FRAMES == 1 {
            release_action("hull_part_socket")(world);
        }
        if refused_by_the_station(world) || !frame.is_multiple_of(AIM_FRAMES) {
            return;
        }
        let Some(add) = world.get_resource::<SmokeAdd>().cloned() else {
            return;
        };
        debug!(
            "station sandbox: aim {} at {:?} step {}: {:?}",
            add.aiming,
            add.aims.get(add.aiming),
            add.steps,
            hull_placement(world).map(|placement| (
                &placement.section,
                &placement.point,
                placement.mount,
                &placement.verdict
            )),
        );
        // Every socket of the part in hand gets a turn at each aim.
        let tries = world
            .resource::<HeldPart>()
            .id()
            .and_then(|part| world.resource::<GameSections>().get_section(part))
            .map_or(0, |part| part.base.link_points.len());
        if add.aiming < add.aims.len() && (add.steps as usize) < tries {
            world.resource_mut::<SmokeAdd>().steps += 1;
            press_action("hull_part_socket")(world);
            return;
        }
        let aiming = add.aiming.wrapping_add(1).min(add.aims.len());
        let mut next = world.resource_mut::<SmokeAdd>();
        next.aiming = aiming;
        next.steps = 0;
        if let Some(pixel) = add
            .aims
            .get(aiming)
            .and_then(|&aim| hull_view_window_px(world, aim))
        {
            move_cursor(pixel)(world);
        }
    }

    fn aims_spent(world: &World) -> bool {
        world
            .get_resource::<SmokeAdd>()
            .is_some_and(|add| add.aiming == add.aims.len())
    }

    fn ghost_is_valid(world: &World) -> bool {
        hull_ghost_aim(world).is_some_and(|(_, _, valid)| valid)
    }

    /// How the part in hand mates its socket.
    fn mount(world: &World) -> MountPose {
        world
            .get_resource::<HullRuntime>()
            .map(HullRuntime::mount)
            .unwrap_or_default()
    }

    /// Tap `action` while `more` holds: press on even frames, release on odd
    /// ones, so each tap is one step of the pose.
    fn tap_while(
        action: &'static str,
        more: fn(&World) -> bool,
    ) -> impl Fn(&mut World, f32, u32) + Send + Sync + 'static {
        move |world, _, frame| {
            if frame % 2 == 0 && more(world) {
                press_action(action)(world);
            } else {
                release_action(action)(world);
            }
        }
    }

    /// Tap `viewer_next` or `viewer_prev`, whichever reaches `target` in
    /// fewer presses, until the Hull view selects it: press on even frames,
    /// release both on odd ones.
    ///
    /// The view cycles the player's sections in `SectionCode` order
    /// (`HullSections::collect`), one section per tap and two frames per
    /// tap. After the walk adds parts the hull has over 50 sections, and
    /// forward-only from a new `HULL-` could need most of the list: at
    /// lavapipe frame rates that ran past the beat's deadline.
    fn tap_toward(
        target: fn(&World) -> Option<Entity>,
    ) -> impl Fn(&mut World, f32, u32) + Send + Sync + 'static {
        move |world, _, frame| {
            let selected = world.resource::<HullRuntime>().selected();
            let action = target(world)
                .filter(|goal| selected != Some(*goal))
                .map(|goal| cycle_action(world, selected, goal));
            match action {
                Some(action) if frame % 2 == 0 => press_action(action)(world),
                _ => {
                    release_action("viewer_next")(world);
                    release_action("viewer_prev")(world);
                }
            }
        }
    }

    /// The cycle action with fewer presses from `selected` to `goal`, over
    /// the player's sections in the view's `SectionCode` order.
    fn cycle_action(world: &World, selected: Option<Entity>, goal: Entity) -> &'static str {
        let player = world
            .try_query_filtered::<Entity, With<PlayerSpaceshipMarker>>()
            .and_then(|mut players| players.single(world).ok());
        let mut order: Vec<(String, Entity)> = world
            .try_query::<(Entity, &ChildOf, &SectionCode)>()
            .map(|mut sections| {
                sections
                    .iter(world)
                    .filter(|(_, parent, _)| Some(parent.parent()) == player)
                    .map(|(entity, _, code)| (code.0.clone(), entity))
                    .collect()
            })
            .unwrap_or_default();
        order.sort();
        let at = |entity: Option<Entity>| {
            entity.and_then(|entity| order.iter().position(|(_, each)| *each == entity))
        };
        let (Some(goal), len) = (at(Some(goal)), order.len()) else {
            return "viewer_next";
        };
        // Nothing selected: the first press in either direction picks index 0.
        let from = at(selected).unwrap_or(len - 1);
        let forward = (goal + len - from) % len;
        if forward <= len - forward {
            "viewer_next"
        } else {
            "viewer_prev"
        }
    }

    /// The player's port the dock holds by, while it is docked.
    /// The player ship's first thruster by code (`THR-1`).
    fn first_thruster(world: &World) -> Option<Entity> {
        let player = world
            .try_query_filtered::<Entity, With<PlayerSpaceshipMarker>>()?
            .single(world)
            .ok()?;
        let mut thrusters = world
            .try_query_filtered::<(Entity, &ChildOf, &SectionCode), With<ThrusterSectionMarker>>(
            )?;
        thrusters
            .iter(world)
            .filter(|(_, parent, _)| parent.parent() == player)
            .min_by(|(_, _, a), (_, _, b)| a.0.cmp(&b.0))
            .map(|(thruster, ..)| thruster)
    }

    /// The first thruster's own key, or `None` while it fires on the Main
    /// Drive.
    fn thruster_own_binding(world: &World) -> Option<Vec<InputSource>> {
        first_thruster(world)
            .and_then(|thruster| world.get::<SpaceshipThrusterInputBinding>(thruster))
            .map(|binding| binding.0.clone())
    }

    /// The first thruster's throttle.
    fn thruster_throttle(world: &World) -> Option<f32> {
        first_thruster(world)
            .and_then(|thruster| world.get::<ThrusterSectionInput>(thruster))
            .map(|input| input.0)
    }

    /// The Hull panel's Control row keys in order: a keycap's key, or the
    /// text of a key with no art.
    fn control_text(world: &World) -> Option<Vec<String>> {
        let mut names = world.try_query::<(Entity, &Name)>()?;
        let (row, _) = names
            .iter(world)
            .find(|(_, name)| name.as_str() == HULL_CONTROL)?;
        let mut keys = Vec::new();
        let mut stack = vec![row];
        while let Some(entity) = stack.pop() {
            if let Some(key) = world
                .get::<Name>(entity)
                .and_then(|name| name.as_str().strip_prefix("Keycap: "))
            {
                keys.push(key.to_string());
            } else if let Some(text) = world.get::<Text>(entity) {
                keys.push(text.0.clone());
            }
            if let Some(children) = world.get::<Children>(entity) {
                stack.extend(children.iter().rev());
            }
        }
        Some(keys)
    }

    /// Whether the player ship is docked.
    fn player_docked(world: &World) -> bool {
        world
            .try_query_filtered::<(), (With<PlayerSpaceshipMarker>, With<DockedShip>)>()
            .is_some_and(|mut docked| docked.iter(world).next().is_some())
    }

    /// The Control row shows the Main Drive keys, read off the live table.
    fn on_the_main_drive(world: &World) -> bool {
        thruster_own_binding(world).is_none()
            && control_text(world).is_some_and(|keys| keys.iter().any(|key| key == "Space"))
    }

    fn select_the_thruster(script: AutopilotPlugin<GameStates>) -> AutopilotPlugin<GameStates> {
        script
            .step("station sandbox: select the first thruster")
            .each(tap_toward(first_thruster))
            .until(Arc::new(|world: &World| {
                first_thruster(world).is_some()
                    && world.resource::<HullRuntime>().selected() == first_thruster(world)
            }))
            .diagnose(|world| {
                format!(
                    "selected {:?}, thruster {:?}",
                    world.resource::<HullRuntime>().selected(),
                    first_thruster(world)
                )
            })
            // A cycle over the hull, sized like the split cycle: the
            // taps cost frames, and lavapipe frames cost seconds.
            .deadline(SETUP_SECS)
            .add()
            .step("station sandbox: let the thruster select key up")
            .on_enter(|world: &mut World| {
                release_action("viewer_next")(world);
                release_action("viewer_prev")(world);
            })
            .until(frames(SETTLE_FRAMES))
            .add()
    }

    fn arm_the_thruster_rebind(script: AutopilotPlugin<GameStates>) -> AutopilotPlugin<GameStates> {
        script
            .step("station sandbox: arm a rebind on the thruster")
            .on_enter(press_action("hull_rebind"))
            .until(Arc::new(|world: &World| {
                world
                    .get_resource::<HullRuntime>()
                    .is_some_and(HullRuntime::rebind_armed)
            }))
            .deadline(BEAT_SECS)
            .add()
            .step("station sandbox: let the thruster rebind key up")
            .on_enter(release_action("hull_rebind"))
            .until(frames(SETTLE_FRAMES))
            .add()
    }

    fn docked_port(world: &World) -> Option<Entity> {
        let mut players =
            world.try_query_filtered::<(Entity, &DockedShip), With<PlayerSpaceshipMarker>>()?;
        let (player, docked) = players.single(world).ok()?;
        let connection = world.get::<DockingConnection>(docked.connection)?;
        Some(if connection.first_ship == player {
            connection.first_section
        } else {
            connection.second_section
        })
    }

    /// How many live sections the player ship has.
    fn player_sections(world: &World) -> usize {
        let Some(mut players) =
            world.try_query_filtered::<&Children, With<PlayerSpaceshipMarker>>()
        else {
            return 0;
        };
        players.iter(world).next().map_or(0, |children| {
            children
                .iter()
                .filter(|child| world.get::<SectionMarker>(*child).is_some())
                .count()
        })
    }

    /// The Delete button's label and whether it takes a click.
    fn delete_button(world: &World) -> Option<(String, bool)> {
        let mut buttons =
            world.try_query::<(Entity, &Name, Has<bevy::ui::InteractionDisabled>)>()?;
        let (button, enabled) = buttons
            .iter(world)
            .find(|(_, name, _)| name.as_str() == DELETE_BUTTON)
            .map(|(button, _, disabled)| (button, !disabled))?;
        let mut labels = world.try_query::<(&ChildOf, &Text)>()?;
        let label = labels
            .iter(world)
            .find(|(parent, _)| parent.parent() == button)
            .map(|(_, text)| text.0.clone())?;
        Some((label, enabled))
    }

    /// The first entity called `name`.
    fn named_entity(world: &World, name: &str) -> Option<Entity> {
        world
            .try_query::<(Entity, &Name)>()?
            .iter(world)
            .find(|(_, each)| each.as_str() == name)
            .map(|(entity, _)| entity)
    }

    /// The Delete button's gate: ready while the delete holds.
    fn delete_gate(world: &World) -> Option<VerbGate> {
        world
            .get::<VerbGate>(named_entity(world, DELETE_BUTTON)?)
            .cloned()
    }

    /// The player ship's root.
    fn player_root(world: &World) -> Option<Entity> {
        world
            .try_query_filtered::<Entity, With<PlayerSpaceshipMarker>>()?
            .single(world)
            .ok()
    }

    /// The selected section's code, for the log.
    fn selected_code(world: &World) -> Option<String> {
        let selected = world.resource::<HullRuntime>().selected()?;
        world
            .get::<SectionCode>(selected)
            .map(|code| code.0.clone())
    }

    /// What the Remove block says while the panel shows it, hover panels
    /// out; `None` while it is hidden.
    fn salvage_texts(world: &World) -> Option<Vec<String>> {
        let mut blocks = world.try_query::<(Entity, &Name, &Node)>()?;
        let (block, _, node) = blocks
            .iter(world)
            .find(|(_, name, _)| name.as_str() == SALVAGE_BLOCK)?;
        (node.display == Display::Flex).then(|| said(world, block))
    }

    /// `root` and every entity under it, in tree order.
    fn tree(world: &World, root: Entity) -> Vec<Entity> {
        let mut found = Vec::new();
        let mut stack = vec![root];
        while let Some(entity) = stack.pop() {
            found.push(entity);
            if let Some(children) = world.get::<Children>(entity) {
                stack.extend(children.iter().rev());
            }
        }
        found
    }

    /// Every text and text span under `root`, in tree order, empty ones and
    /// the hidden hover panels out.
    fn said(world: &World, root: Entity) -> Vec<String> {
        let hints: Vec<Entity> = tree(world, root)
            .into_iter()
            .filter(|&at| world.get::<TooltipPanel>(at).is_some())
            .flat_map(|at| tree(world, at))
            .collect();
        tree(world, root)
            .into_iter()
            .filter(|at| !hints.contains(at))
            .filter_map(|at| {
                world
                    .get::<Text>(at)
                    .map(|text| text.0.clone())
                    .or_else(|| world.get::<TextSpan>(at).map(|span| span.0.clone()))
            })
            .filter(|text| !text.is_empty())
            .collect()
    }

    /// The box of the UI node `entity`, logical pixels.
    fn node_box(world: &World, entity: Entity) -> Rect {
        let node = world.get::<ComputedNode>(entity).expect("a laid-out node");
        let at = world
            .get::<UiGlobalTransform>(entity)
            .expect("a placed node");
        let scale = node.inverse_scale_factor();
        Rect::from_center_size(at.translation * scale, node.size() * scale)
    }

    /// The Remove block's parts: its card holder, its verb row, its button
    /// and the need tiles, out tiles and over texts of its card.
    struct RemoveBlock {
        block: Entity,
        holder: Entity,
        row: Entity,
        button: Entity,
        needs: Vec<Entity>,
        outs: Vec<Entity>,
        overs: Vec<Entity>,
    }

    fn remove_block(world: &World) -> RemoveBlock {
        let block = named_entity(world, SALVAGE_BLOCK).expect("station sandbox: the Remove block");
        let children = world.get::<Children>(block).expect("a built Remove block");
        assert_eq!(
            children.len(),
            2,
            "station sandbox: the Remove block is its card holder and its verb row, with no head"
        );
        let (holder, row) = (children[0], children[1]);
        let button =
            named_entity(world, DELETE_BUTTON).expect("station sandbox: the Remove button");
        assert_eq!(
            world.get::<ChildOf>(button).map(ChildOf::parent),
            Some(row),
            "station sandbox: Remove stands on the row under the card"
        );
        let all = tree(world, block);
        let with = |wanted: fn(&World, Entity) -> bool| -> Vec<Entity> {
            all.iter()
                .copied()
                .filter(|&at| wanted(world, at))
                .collect()
        };
        RemoveBlock {
            block,
            holder,
            row,
            button,
            needs: with(|world, at| world.get::<RecipeNeedTile>(at).is_some()),
            outs: with(|world, at| world.get::<RecipeOutTile>(at).is_some()),
            overs: with(|world, at| world.get::<RecipeArrowOver>(at).is_some()),
        }
    }

    /// The parts the selection gives back now, zero counts out, with their
    /// item names, in the verdict's order.
    fn refund(world: &World) -> Vec<(String, u32)> {
        let items = world.resource::<GameItems>();
        world
            .resource::<HullRuntime>()
            .delete_verdict()
            .and_then(Result::ok)
            .expect("station sandbox: the selection may come off")
            .iter()
            .filter(|(_, count)| **count > 0)
            .map(|(item, count)| (items.design(item).name.clone(), *count))
            .collect()
    }

    fn may_come_off(world: &World, with_parts: bool) -> bool {
        world
            .resource::<HullRuntime>()
            .delete_verdict()
            .and_then(Result::ok)
            .is_some_and(|parts| parts.values().any(|count| *count > 0) == with_parts)
    }

    /// The live section `section`'s design prototype and its recipe.
    fn built(world: &World, section: Entity) -> Option<(&str, StripTarget<'_>)> {
        let id = &world.get::<EntityId>(section)?.0;
        let base = &world
            .get::<ShipDesignSections>(player_root(world)?)?
            .get(id)?
            .config
            .base;
        let inputs = world
            .resource::<GameRecipes>()
            .section_recipe(&base.id)?
            .inputs
            .as_slice();
        let strip_yield = base
            .strip_yield
            .unwrap_or_else(|| world.resource::<GameSalvageConsts>().0.default_strip_yield as f32);
        Some((
            &base.id,
            StripTarget {
                inputs,
                strip_yield,
                strip_keep: base.strip_keep.as_ref(),
                health_share: integrity(world, section),
            },
        ))
    }

    /// The share of its integrity `section` has.
    fn integrity(world: &World, section: Entity) -> f32 {
        world
            .get::<Health>(section)
            .map_or(1.0, |health| health.current / health.max)
    }

    /// What the selection's catalogue recipe strips to at its integrity, with
    /// item names: read past the verdict, which gives a refusal no parts.
    fn catalogue_refund(world: &World) -> Vec<(String, u32)> {
        let selected = world
            .resource::<HullRuntime>()
            .selected()
            .expect("station sandbox: a selection");
        let (_, recipe) = built(world, selected).expect("station sandbox: a design section");
        let items = world.resource::<GameItems>();
        recipe
            .parts()
            .into_iter()
            .map(|(item, count)| (items.design(&item).name.clone(), count))
            .collect()
    }

    /// The words of the Remove button's hover hint.
    fn remove_hint(world: &World) -> String {
        named_entity(world, DELETE_BUTTON)
            .and_then(|button| world.get::<Tooltip>(button))
            .map(|hint| hint.0.clone())
            .expect("station sandbox: Remove carries a hover hint")
    }

    /// The text of the hover panel under Remove while it shows, and its box.
    fn shown_hint(world: &World) -> Option<(String, Entity)> {
        let button = named_entity(world, DELETE_BUTTON)?;
        let panel = tree(world, button).into_iter().find(|&at| {
            world.get::<TooltipPanel>(at).is_some()
                && world
                    .get::<Node>(at)
                    .is_some_and(|node| node.display == Display::Flex)
        })?;
        let text = tree(world, panel)
            .into_iter()
            .find_map(|at| world.get::<Text>(at))?;
        Some((text.0.clone(), panel))
    }

    /// Remove wears no tag: its row says its label alone.
    fn assert_untagged(world: &World) {
        let shown = remove_block(world);
        assert_eq!(
            said(world, shown.row),
            ["Remove"],
            "station sandbox: the verb row is the button alone"
        );
        assert!(
            !tree(world, shown.block)
                .into_iter()
                .any(|at| world.get::<GateTagOf>(at).is_some()),
            "station sandbox: Remove wears no tag"
        );
        let texts = said(world, shown.block);
        assert!(
            !texts
                .iter()
                .any(|text| ["port", "hold"].contains(&text.to_ascii_lowercase().as_str())),
            "station sandbox: no tag word and no Hold line: {texts:?}"
        );
    }

    /// An allowed removal with parts back: Remove ready and with no hint,
    /// under the card of [`assert_card`].
    fn assert_remove_card(world: &mut World) {
        let code = selected_code(world).expect("station sandbox: a selection");
        let parts = refund(world);
        assert!(
            !parts.is_empty(),
            "station sandbox: {code} gives parts back"
        );
        assert_eq!(parts, catalogue_refund(world), "{code}: verdict and recipe");
        assert_eq!(delete_gate(world), Some(VerbGate::Ready), "{code} is ready");
        assert_eq!(remove_hint(world), "", "{code}: a ready Remove has no hint");
        assert_untagged(world);
        assert_card(world, &parts);
    }

    /// A refused removal: Remove disabled, untagged and hinting `reason`,
    /// under the card of what the section would give back, if anything.
    fn assert_remove_refused(world: &mut World, reason: &str) {
        let code = selected_code(world).expect("station sandbox: a selection");
        let shown = remove_block(world);
        assert_eq!(delete_gate(world), Some(VerbGate::Disabled), "{code}");
        assert!(world
            .get::<bevy::ui::InteractionDisabled>(shown.button)
            .is_some());
        assert_eq!(remove_hint(world), reason, "{code}: the refusal's words");
        assert_untagged(world);
        let parts = catalogue_refund(world);
        if parts.is_empty() {
            assert_no_card(world);
        } else {
            assert_card(world, &parts);
        }
        info!("station sandbox: PASS refused removal of {code}: hint {reason:?}, refund {parts:?}");
    }

    /// An allowed removal that gives nothing back: no card, Remove alone and
    /// ready.
    fn assert_remove_empty(world: &mut World) {
        let code = selected_code(world).expect("station sandbox: a selection");
        assert!(may_come_off(world, false), "{code} comes off for nothing");
        assert!(catalogue_refund(world).is_empty(), "{code}: nothing back");
        assert_eq!(delete_gate(world), Some(VerbGate::Ready), "{code} is ready");
        assert_eq!(remove_hint(world), "");
        assert_untagged(world);
        assert_no_card(world);
        info!("station sandbox: PASS {code} gives nothing back: no card, Remove alone");
    }

    /// No card and no gap for one: the verb row alone.
    fn assert_no_card(world: &mut World) {
        let shown = remove_block(world);
        assert_eq!(said(world, shown.block), ["Remove"], "the verb alone");
        assert!(
            shown.needs.is_empty() && shown.outs.is_empty() && shown.overs.is_empty(),
            "station sandbox: no card tiles"
        );
        assert!(
            world
                .get::<Children>(shown.holder)
                .is_none_or(|children| children.is_empty()),
            "station sandbox: the card holder is empty"
        );
        assert_eq!(
            world.get::<Node>(shown.holder).map(|node| node.display),
            Some(Display::None),
            "station sandbox: the empty holder takes no gap above the verb"
        );
        // The verb row starts at the block's own rule and top padding.
        let style = world.get::<Node>(shown.block).expect("the block's style");
        let (Val::Px(rule), Val::Px(padding)) = (style.border.top, style.padding.top) else {
            panic!("station sandbox: the block's rule and padding are pixels");
        };
        let [block, row] = [shown.block, shown.row].map(|at| node_box(world, at));
        let above = row.min.y - block.min.y;
        assert!(
            (above - (rule + padding)).abs() <= 1.0,
            "station sandbox: the verb row sits {above} px under the block top, wanted the \
             {rule} px rule and {padding} px padding"
        );
    }

    /// The Remove card: one need tile with the section's code and `x1` left of
    /// the arrow, `+` over it and one out tile per part of `parts` with `xN`
    /// to its right; no heading or side label; Remove on its own row under the
    /// card, at the right.
    fn assert_card(world: &mut World, parts: &[(String, u32)]) {
        let code = selected_code(world).expect("station sandbox: a selection");
        let shown = remove_block(world);
        let texts = said(world, shown.block);
        assert_eq!(
            shown.needs.len(),
            1,
            "station sandbox: one need tile: {texts:?}"
        );
        let need = said(world, shown.needs[0]);
        assert_eq!(
            (need[0].as_str(), need[1..].concat().as_str()),
            (code.as_str(), "x1"),
            "station sandbox: the need tile names the section: {need:?}"
        );
        assert_eq!(shown.overs.len(), 1, "station sandbox: one arrow");
        let over = world
            .get::<Text>(shown.overs[0])
            .map(|text| text.0.clone())
            .expect("the arrow's over line");
        assert_eq!(over, "+", "station sandbox: over the arrow for {parts:?}");
        let outs: Vec<(String, String)> = shown
            .outs
            .iter()
            .map(|&tile| {
                let words = said(world, tile);
                (words[0].clone(), words[1..].concat())
            })
            .collect();
        let wanted: Vec<(String, String)> = parts
            .iter()
            .map(|(name, count)| (name.clone(), format!("x{count}")))
            .collect();
        assert_eq!(
            outs, wanted,
            "station sandbox: one out tile per refund part"
        );
        assert!(
            !texts
                .iter()
                .any(|text| ["needs", "gives"].contains(&text.to_ascii_lowercase().as_str())),
            "station sandbox: the card has no side labels: {texts:?}"
        );
        let removes: Vec<&String> = texts
            .iter()
            .filter(|text| text.eq_ignore_ascii_case("remove"))
            .collect();
        assert!(
            removes.len() == 1 && said(world, shown.holder).iter().all(|t| t != "Remove"),
            "station sandbox: Remove is the button's label alone, no heading: {texts:?}"
        );
        assert_eq!(said(world, shown.button), ["Remove"]);
        let cards = world
            .get::<Children>(shown.holder)
            .expect("station sandbox: a card");
        assert_eq!(cards.len(), 1, "station sandbox: one card");
        let [card, need_box, arrow, button, row, block] = [
            cards[0],
            shown.needs[0],
            shown.overs[0],
            shown.button,
            shown.row,
            shown.block,
        ]
        .map(|at| node_box(world, at));
        let out_boxes: Vec<Rect> = shown.outs.iter().map(|&at| node_box(world, at)).collect();
        assert!(
            need_box.max.x <= arrow.min.x + 0.5
                && arrow.height() > 0.0
                && out_boxes
                    .iter()
                    .all(|out| out.min.x >= arrow.max.x - 0.5 && out.max.x <= card.max.x + 0.5),
            "station sandbox: need, arrow, outs left to right: {need_box:?}, {arrow:?}, \
             {out_boxes:?}"
        );
        assert!(
            row.min.y >= card.max.y - 0.5
                && button.min.y >= card.max.y - 0.5
                && (button.max.x - card.max.x).abs() <= 1.0
                && button.min.x > card.center().x
                && button.max.y <= block.max.y + 0.5,
            "station sandbox: Remove under the card at the right: card {card:?}, button \
             {button:?}, block {block:?}"
        );
        // A section with a key shows its family icon on the Control row.
        let control = named_entity(world, HULL_CONTROL).and_then(|row| {
            let shown = node_box(world, row).height() > 0.0;
            tree(world, row)
                .into_iter()
                .find_map(|at| world.get::<ImageNode>(at))
                .filter(|_| shown)
                .map(|image| image.image.clone())
        });
        let icon = tree(world, shown.needs[0])
            .into_iter()
            .find_map(|at| world.get::<ImageNode>(at))
            .map(|image| image.image.clone())
            .expect("station sandbox: the need tile has an icon");
        if let Some(control) = &control {
            assert_eq!(
                &icon, control,
                "station sandbox: {code} wears its family icon"
            );
        }
        info!(
            "station sandbox: PASS remove card of {code}: need {need:?}, over {over:?}, outs \
             {outs:?}, family icon matched the Control row: {}; card {card:?}, button \
             {button:?}, texts {texts:?}",
            control.is_some()
        );
    }

    /// The Rations that fill the hold for the full-hold refusal, and what the
    /// walk notes before it: the button, the card and the section.
    #[derive(Resource, Clone)]
    struct SmokeHold {
        filler: u32,
        button: Entity,
        card: Entity,
        section: Entity,
        code: String,
    }

    /// Disclosed walk state: leave less than 2 kg free in the hold, so no
    /// refund part fits.
    fn fill_the_hold(world: &mut World) {
        let section = world
            .resource::<HullRuntime>()
            .selected()
            .expect("station sandbox: a selection");
        let code = selected_code(world).expect("station sandbox: a code");
        let shown = remove_block(world);
        let card = world.get::<Children>(shown.holder).expect("a card")[0];
        let player = player_root(world).expect("the player ship is live");
        let items = world.resource::<GameItems>();
        let ration = ItemDesignId::from("base/Rations");
        let hold = world.get::<ShipInventory>(player).expect("a hold");
        let filler = hold.free_g(items) / items.design(&ration).mass_g;
        let items = items.clone();
        if filler > 0 {
            world
                .get_mut::<ShipInventory>(player)
                .expect("a hold")
                .add(&items, &ration, filler);
        }
        info!("station sandbox: filling the hold with {filler} Rations before {code}");
        world.insert_resource(SmokeHold {
            filler,
            button: shown.button,
            card,
            section,
            code,
        });
    }

    /// The tooltip a full hold gives the selection: the hold's free mass and
    /// the mass of what the section would give back.
    fn full_hold_reason(world: &World) -> String {
        let selected = world.resource::<HullRuntime>().selected();
        let (_, recipe) = selected
            .and_then(|selected| built(world, selected))
            .expect("station sandbox: a design section");
        let items = world.resource::<GameItems>();
        let need: u64 = recipe
            .parts()
            .into_iter()
            .map(|(item, count)| u64::from(items.design(&item).mass_g) * u64::from(count))
            .sum();
        let hold = player_root(world)
            .and_then(|player| world.get::<ShipInventory>(player))
            .expect("a hold");
        format!(
            "Hold: {} free / {}",
            kg_text(u64::from(hold.free_g(items))),
            kg_text(need)
        )
    }

    /// Take the filler out of the hold again.
    fn empty_the_hold(world: &mut World) {
        let filler = world.resource::<SmokeHold>().filler;
        if filler > 0 {
            let player = player_root(world).expect("the player ship is live");
            world
                .get_mut::<ShipInventory>(player)
                .expect("a hold")
                .remove(&ItemDesignId::from("base/Rations"), filler);
        }
    }

    /// What a removal may move: the live sections, the selection, the hold
    /// and both balances.
    #[derive(Resource, Clone, Debug)]
    struct SmokeBooks {
        sections: usize,
        selected: Entity,
        hold: ShipInventory,
        credits: u32,
        station_credits: u32,
    }

    fn books(world: &World) -> SmokeBooks {
        let player = player_root(world).expect("the player ship is live");
        let docked = world.get::<DockedShip>(player).expect("docked");
        let connection = world
            .get::<DockingConnection>(docked.connection)
            .expect("a dock connection");
        let station = if connection.first_ship == player {
            connection.second_ship
        } else {
            connection.first_ship
        };
        let credits = |ship: Entity| world.get::<ShipCredits>(ship).expect("a balance").0;
        SmokeBooks {
            sections: player_sections(world),
            selected: world
                .resource::<HullRuntime>()
                .selected()
                .expect("station sandbox: a selection"),
            hold: world.get::<ShipInventory>(player).expect("a hold").clone(),
            credits: credits(player),
            station_credits: credits(station),
        }
    }

    /// The refused click changed nothing.
    fn assert_books_unchanged(world: &mut World) {
        let before = world.resource::<SmokeBooks>().clone();
        let now = books(world);
        assert_eq!(
            (now.sections, now.selected, now.credits, now.station_credits),
            (
                before.sections,
                before.selected,
                before.credits,
                before.station_credits
            ),
            "station sandbox: a refused Remove moves nothing"
        );
        assert_eq!(
            now.hold, before.hold,
            "station sandbox: the hold is as it was"
        );
        assert!(world.get_entity(before.selected).is_ok());
        info!(
            "station sandbox: PASS a click on the disabled Remove of {:?} changed nothing: \
             sections {}, balance {}, station {}, hold equal",
            selected_code(world),
            now.sections,
            now.credits,
            now.station_credits
        );
    }

    /// Check a refused removal that hints `reason`, click its Remove and
    /// check nothing moved, hover it until the hint shows, and shoot `stem`
    /// with the hint up.
    fn blocked_remove(
        script: AutopilotPlugin<GameStates>,
        stem: &'static str,
        reason: fn(&World) -> String,
    ) -> AutopilotPlugin<GameStates> {
        let script = script
            .step(format!("station sandbox: check the refused {stem} removal"))
            .on_enter(move |world: &mut World| {
                let reason = reason(world);
                assert_remove_refused(world, &reason);
                let books = books(world);
                world.insert_resource(books);
            })
            .until(frames(1))
            .add()
            .click_named(
                &format!("station sandbox: click the disabled Remove of {stem}"),
                DELETE_BUTTON,
                pointer_released(),
                BEAT_SECS,
            )
            .step(format!("station sandbox: settle the refused {stem} click"))
            .until(frames(SETTLE_FRAMES))
            .add()
            .step(format!("station sandbox: the {stem} click moved nothing"))
            .on_enter(assert_books_unchanged)
            .until(frames(1))
            .add()
            .step(format!(
                "station sandbox: hover the disabled Remove of {stem}"
            ))
            .on_enter(hover_named(DELETE_BUTTON))
            .each(|world, _, _| keep_hovering_named(DELETE_BUTTON)(world))
            .until(Arc::new(move |world: &World| {
                shown_hint(world).is_some_and(|(text, _)| text == reason(world))
            }))
            .diagnose(|world| format!("hint {:?}", shown_hint(world)))
            .deadline(BEAT_SECS)
            .add()
            .step(format!("station sandbox: settle the {stem} hint"))
            .until(frames(SETTLE_FRAMES))
            .add()
            .step(format!("station sandbox: the {stem} hint is on screen"))
            .on_enter(move |world: &mut World| {
                let (text, panel) = shown_hint(world).expect("station sandbox: the hint shows");
                let at = node_box(world, panel);
                let window = world
                    .query::<&Window>()
                    .single(world)
                    .expect("one window")
                    .size();
                assert!(
                    at.min.cmpge(Vec2::ZERO).all() && at.max.cmple(window).all(),
                    "station sandbox: the hint {at:?} is inside the window {window:?}"
                );
                info!("station sandbox: PASS hint {text:?} shows at {at:?} in {window:?}");
            })
            .until(frames(1))
            .add();
        remove_shots(script, stem)
            .step(format!("station sandbox: leave the {stem} Remove"))
            .on_enter(|world: &mut World| {
                let view = ui_node_rect(world, SHIP_VIEWPORT).expect("the Hull view is laid out");
                move_cursor(empty_view_point(view))(world);
            })
            .until(Arc::new(|world: &World| shown_hint(world).is_none()))
            .deadline(BEAT_SECS)
            .add()
    }

    /// Shoot `stem` in Phosphor and Hardware, then go back to Phosphor.
    fn remove_shots(
        script: AutopilotPlugin<GameStates>,
        stem: &'static str,
    ) -> AutopilotPlugin<GameStates> {
        let mut script = script;
        for (theme, theme_name) in CARD_THEMES {
            let shot = format!("sandbox-remove-{stem}-{theme_name}.png");
            script = switch_theme(script, theme, theme_name, stem)
                .step(format!(
                    "station sandbox: shoot Remove {stem} in {theme_name}"
                ))
                .on_enter({
                    let shot = shot.clone();
                    move |world: &mut World| shoot(world, &shot)
                })
                .until(shot_written(shot))
                .deadline(SHOT_SECS)
                .add();
        }
        let (theme, theme_name) = CARD_THEMES[0];
        switch_theme(script, theme, theme_name, stem)
    }

    /// The first live section of the player ship, by code, built from
    /// `prototype`.
    fn first_of(world: &World, prototype: &str) -> Option<Entity> {
        let player = player_root(world)?;
        let mut found: Vec<(String, Entity)> = world
            .try_query::<(Entity, &ChildOf, &SectionCode)>()?
            .iter(world)
            .filter(|(entity, parent, _)| {
                parent.parent() == player
                    && built(world, *entity).is_some_and(|(id, _)| id == prototype)
            })
            .map(|(entity, _, code)| (code.0.clone(), entity))
            .collect();
        found.sort();
        found.first().map(|(_, entity)| *entity)
    }

    fn first_thruster_built(world: &World) -> Option<Entity> {
        first_of(world, "base/basic_thruster_section")
    }

    fn first_mining_beam(world: &World) -> Option<Entity> {
        first_of(world, MINING_BEAM_PROTOTYPE)
    }

    /// Select `target`, whole, and check its Remove card gives back exactly
    /// one `part`, whether or not it may come off.
    fn kept_part_card(
        script: AutopilotPlugin<GameStates>,
        stem: &'static str,
        target: fn(&World) -> Option<Entity>,
        part: &'static str,
    ) -> AutopilotPlugin<GameStates> {
        let script = script
            .step(format!("station sandbox: select the {stem}"))
            .each(tap_toward(target))
            .until(Arc::new(move |world: &World| {
                target(world).is_some()
                    && world.resource::<HullRuntime>().selected() == target(world)
            }))
            .diagnose(|world| format!("selected {:?}", selected_code(world)))
            .deadline(SETUP_SECS)
            .add()
            .step(format!("station sandbox: settle the {stem}"))
            .on_enter(|world: &mut World| {
                release_action("viewer_next")(world);
                release_action("viewer_prev")(world);
            })
            .until(frames(SETTLE_FRAMES))
            .add()
            .step(format!("station sandbox: the {stem} gives back its {part}"))
            .on_enter(move |world: &mut World| {
                let selected = world
                    .resource::<HullRuntime>()
                    .selected()
                    .expect("selected");
                assert!(integrity(world, selected) >= 1.0, "{stem} is whole");
                let name = world
                    .resource::<GameItems>()
                    .design(&ItemDesignId::from(part))
                    .name
                    .clone();
                assert_eq!(catalogue_refund(world), [(name, 1)], "{stem}");
                if delete_gate(world) == Some(VerbGate::Ready) {
                    assert_remove_card(world);
                } else {
                    let reason = remove_hint(world);
                    assert!(!reason.is_empty(), "{stem}: a refusal names its cause");
                    assert_remove_refused(world, &reason);
                }
                info!(
                    "station sandbox: PASS kept part of {:?}: {part} x1, gate {:?}",
                    selected_code(world),
                    delete_gate(world)
                );
            })
            .until(frames(1))
            .add();
        remove_shots(script, stem)
    }

    /// Whether the selection is a whole Light Hull Section that may come off.
    fn whole_light_hull_selected(world: &World) -> bool {
        world
            .resource::<HullRuntime>()
            .selected()
            .is_some_and(|selected| {
                built(world, selected).is_some_and(|(id, _)| id == "base/light_hull_section")
                    && integrity(world, selected) >= 1.0
                    && may_come_off(world, true)
            })
    }

    /// Disclosed walk state: put the plate under test at `share` of its
    /// integrity.
    fn set_the_plate(world: &mut World, share: f32) {
        let section = world.resource::<SmokeHold>().section;
        let mut health = world
            .get_mut::<Health>(section)
            .expect("a section has health");
        health.current = health.max * share;
        info!("station sandbox: walk state, the plate at {share} of its integrity");
    }

    /// The kept parts of a thruster and the mining beam. Then a Light Hull
    /// Section: whole it gives back one panel; at half it gives nothing and no
    /// card shows; restored, a full hold refuses it; and, the hold emptied, a
    /// click on Remove delivers the panel.
    fn remove_cases(script: AutopilotPlugin<GameStates>) -> AutopilotPlugin<GameStates> {
        let script = kept_part_card(script, "thruster", first_thruster_built, "base/Nozzle");
        let script = kept_part_card(script, "beam", first_mining_beam, "base/Capacitor")
            .step("station sandbox: cycle to a whole light hull that may come off")
            .each(tap_while("viewer_next", |world| {
                !whole_light_hull_selected(world)
            }))
            .until(Arc::new(whole_light_hull_selected))
            .diagnose(|world| format!("selected {:?}", selected_code(world)))
            .deadline(SETUP_SECS)
            .add()
            .step("station sandbox: settle the light hull")
            .on_enter(release_action("viewer_next"))
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("station sandbox: the whole light hull gives back one panel")
            .on_enter(|world: &mut World| {
                assert!(whole_light_hull_selected(world));
                assert_remove_card(world);
                let panel = ItemDesignId::from("base/Panel");
                let verdict = world
                    .resource::<HullRuntime>()
                    .delete_verdict()
                    .and_then(Result::ok)
                    .expect("may come off")
                    .clone();
                assert_eq!(verdict, [(panel.clone(), 1)].into());
                let shown = remove_block(world);
                let card = world.get::<Children>(shown.holder).expect("a card")[0];
                let kept = SmokeHold {
                    filler: 0,
                    button: shown.button,
                    card,
                    section: world
                        .resource::<HullRuntime>()
                        .selected()
                        .expect("selected"),
                    code: selected_code(world).expect("a code"),
                };
                world.insert_resource(kept);
            })
            .until(frames(1))
            .add()
            .step("station sandbox: damage the light hull to half")
            .on_enter(|world: &mut World| set_the_plate(world, 0.5))
            .until(Arc::new(|world: &World| {
                may_come_off(world, false) && remove_block(world).needs.is_empty()
            }))
            .diagnose(|world| format!("salvage {:?}", salvage_texts(world)))
            .deadline(BEAT_SECS)
            .add()
            .step("station sandbox: settle the damaged plate")
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("station sandbox: the damaged plate shows no card")
            .on_enter(assert_remove_empty)
            .until(frames(1))
            .add();
        let script = remove_shots(script, "nothing")
            .step("station sandbox: restore the light hull")
            .on_enter(|world: &mut World| set_the_plate(world, 1.0))
            .until(Arc::new(|world: &World| {
                may_come_off(world, true) && !remove_block(world).needs.is_empty()
            }))
            .diagnose(|world| format!("salvage {:?}", salvage_texts(world)))
            .deadline(BEAT_SECS)
            .add()
            .step("station sandbox: settle the restored plate")
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("station sandbox: the card is back")
            .on_enter(|world: &mut World| {
                assert_remove_card(world);
                let shown = remove_block(world);
                let card = world.get::<Children>(shown.holder).expect("a card")[0];
                assert_eq!(shown.button, world.resource::<SmokeHold>().button);
                world.resource_mut::<SmokeHold>().card = card;
            })
            .until(frames(1))
            .add();
        let script = remove_shots(script, "refund")
            .step("station sandbox: fill the hold")
            .on_enter(fill_the_hold)
            .until(Arc::new(|world: &World| {
                delete_gate(world) == Some(VerbGate::Disabled)
                    && remove_hint(world).starts_with("Hold: ")
            }))
            .diagnose(|world| format!("hint {:?}", remove_hint(world)))
            .deadline(BEAT_SECS)
            .add()
            .step("station sandbox: settle the full hold")
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("station sandbox: the full hold keeps the card and Remove")
            .on_enter(|world: &mut World| {
                let kept = world.resource::<SmokeHold>().clone();
                let shown = remove_block(world);
                assert_eq!(shown.button, kept.button, "the same Remove");
                assert_eq!(
                    world.get::<Children>(shown.holder).expect("a card")[0],
                    kept.card,
                    "the refund did not change, so the card stands"
                );
            })
            .until(frames(1))
            .add();
        let script = blocked_remove(script, "hold", full_hold_reason)
            .step("station sandbox: empty the filler")
            .on_enter(empty_the_hold)
            .until(Arc::new(|world: &World| {
                delete_gate(world) == Some(VerbGate::Ready)
            }))
            .diagnose(|world| format!("salvage {:?}", salvage_texts(world)))
            .deadline(BEAT_SECS)
            .add()
            .step("station sandbox: settle the ready card")
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("station sandbox: note the books before Remove")
            .on_enter(|world: &mut World| {
                assert_remove_card(world);
                assert_eq!(
                    world.resource::<HullRuntime>().selected(),
                    Some(world.resource::<SmokeHold>().section)
                );
                let books = books(world);
                world.insert_resource(books);
            })
            .until(frames(1))
            .add()
            .click_named(
                "station sandbox: click Remove on the light hull",
                DELETE_BUTTON,
                Arc::new(|world: &World| {
                    let section = world.resource::<SmokeHold>().section;
                    world.get_entity(section).is_err()
                        && player_sections(world) < world.resource::<SmokeBooks>().sections
                }),
                BEAT_SECS,
            )
            .step("station sandbox: settle the removal")
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("station sandbox: the click delivered one panel")
            .on_enter(|world: &mut World| {
                let kept = world.resource::<SmokeHold>().clone();
                let before = world.resource::<SmokeBooks>().clone();
                let player = player_root(world).expect("the player ship is live");
                let hold = world.get::<ShipInventory>(player).expect("a hold").clone();
                let items = world.resource::<GameItems>().clone();
                let panel = ItemDesignId::from("base/Panel");
                let mut wanted = before.hold.clone();
                wanted.add(&items, &panel, 1);
                assert_eq!(hold, wanted, "the hold gains exactly one panel");
                assert_eq!(player_sections(world), before.sections - 1);
                assert_eq!(
                    world.get::<ShipCredits>(player).expect("a balance").0,
                    before.credits
                );
                info!(
                    "station sandbox: PASS a click on Remove took {} off: sections {} to {}, \
                     Panel {} to {}, balance {} unchanged",
                    kept.code,
                    before.sections,
                    player_sections(world),
                    before.hold.count(&panel),
                    hold.count(&panel),
                    before.credits
                );
            })
            .until(frames(1))
            .add();
        remove_shots(script, "delivered")
    }

    /// The Placing block's texts in tree order while the panel shows it in
    /// place of the selection; `None` while it is hidden.
    fn held_panel_lines(world: &World) -> Option<Vec<String>> {
        let mut blocks = world.try_query::<(Entity, &Name, &Node)>()?;
        let (block, _, node) = blocks
            .iter(world)
            .find(|(_, name, _)| name.as_str() == HULL_HELD_PANEL)?;
        if node.display != Display::Flex {
            return None;
        }
        let mut lines = Vec::new();
        let mut stack = vec![block];
        while let Some(entity) = stack.pop() {
            if let Some(text) = world.get::<Text>(entity).filter(|text| !text.0.is_empty()) {
                lines.push(text.0.clone());
            }
            if let Some(children) = world.get::<Children>(entity) {
                stack.extend(children.iter().rev());
            }
        }
        Some(lines)
    }

    fn the_interface_shows(pane: InterfacePaneType) -> Arc<Predicate> {
        Arc::new(move |world: &World| {
            world
                .get_resource::<State<PauseStates>>()
                .is_some_and(|pause| *pause.get() == PauseStates::Interface)
                && world.get_resource::<InterfacePaneType>() == Some(&pane)
        })
    }

    /// Log the pane tabs and what gates a tab click, so a tab that does not
    /// answer says why.
    fn report_the_tabs(world: &mut World) {
        let pane = world.get_resource::<InterfacePaneType>().copied();
        let rows: Vec<String> = world
            .query::<(
                &Name,
                Has<nova_ui::widget::Selected>,
                Has<bevy::ui::InteractionDisabled>,
            )>()
            .iter(world)
            .filter(|(name, ..)| name.as_str().starts_with("InterfaceTab"))
            .map(|(name, selected, disabled)| {
                format!("{name} selected={selected} disabled={disabled}")
            })
            .collect();
        info!("station sandbox: tabs, pane {pane:?}: {rows:?}");
    }

    /// Hold the virtual clock's clamp every frame: a scenario load hands
    /// `Time<Virtual>` back at its default.
    pub(super) fn hold_the_walk_clock(mut time: ResMut<Time<Virtual>>) {
        let clamp = std::time::Duration::from_secs_f32(WALK_CLOCK_SECS);
        if time.max_delta() != clamp {
            time.set_max_delta(clamp);
        }
    }

    /// The berths the close-up judges, as `(station port, hull, hull port)`:
    /// the player's, while it is docked at a station.
    fn station_berths(world: &World) -> Vec<(Entity, Entity, Entity)> {
        let ports = |ship: Entity| -> Option<(Entity, Entity, Entity)> {
            let docked = world.get::<DockedShip>(ship)?;
            let connection = world.get::<DockingConnection>(docked.connection)?;
            Some(if connection.first_ship == ship {
                (connection.second_section, ship, connection.first_section)
            } else {
                (connection.first_section, ship, connection.second_section)
            })
        };
        let Some(player) = world
            .try_query_filtered::<Entity, With<PlayerSpaceshipMarker>>()
            .and_then(|mut players| players.single(world).ok())
        else {
            return Vec::new();
        };
        ports(player).into_iter().collect()
    }

    /// The station `player` is docked at.
    fn berth_station(world: &World, player: Entity) -> Option<Entity> {
        let docked = world.get::<DockedShip>(player)?;
        let connection = world.get::<DockingConnection>(docked.connection)?;
        Some(if connection.first_ship == player {
            connection.second_ship
        } else {
            connection.first_ship
        })
    }

    /// `root`'s envelope ([`design_envelope`]) in `station`'s frame, from
    /// both roots' live poses.
    fn station_frame_envelope(
        world: &World,
        station: Entity,
        root: Entity,
    ) -> Vec<PlacedSectionCollider> {
        let pose = |entity: Entity| {
            (
                world
                    .get::<Position>(entity)
                    .expect("a berthed root stands")
                    .0,
                world
                    .get::<Rotation>(entity)
                    .expect("a berthed root stands")
                    .0,
            )
        };
        let (station_at, station_turn) = pose(station);
        let (at, turn) = pose(root);
        let into_station = station_turn.inverse();
        let design = world
            .get::<ShipDesignSections>(root)
            .expect("station sandbox: a berthed root has its design sections");
        let ShipSkin(skin) = *world
            .get::<ShipSkin>(root)
            .expect("station sandbox: a berthed root has its skin flag");
        design_envelope(
            &design.0,
            skin,
            (into_station * (at - station_at), into_station * turn),
        )
    }

    /// The box `port` takes in `root`'s `envelope`: the docking section of
    /// `root`'s design mounted where the port is.
    fn port_box(
        world: &World,
        root: Entity,
        port: Entity,
        envelope: &[PlacedSectionCollider],
    ) -> PlacedSectionCollider {
        let (at, _) = local_pose(world, port, root);
        let design = world
            .get::<ShipDesignSections>(root)
            .expect("station sandbox: a berthed root has its design sections");
        let index = design
            .0
            .iter()
            .position(|section| {
                section.config.kind.class() == SectionClass::Docking
                    && section.position.distance(at) < MOUNT_EPSILON
            })
            .unwrap_or_else(|| {
                panic!("station sandbox: port {port:?} is no docking section of {root:?}'s design")
            });
        envelope[index]
    }

    /// Every berth's measured gap between the facing faces of its two port
    /// boxes, along the station port's axis, and every pair of the station
    /// and its berthed hulls whose envelopes overlap
    /// ([`section_colliders_overlap`]). Measured in the station's frame.
    fn berth_report(world: &World) -> (Vec<(Entity, f32)>, Vec<(Entity, Entity)>) {
        let berths = station_berths(world);
        let Some(station) = berths
            .first()
            .and_then(|&(_, player, _)| berth_station(world, player))
        else {
            return (Vec::new(), Vec::new());
        };
        let bodies: Vec<(Entity, Vec<PlacedSectionCollider>)> = std::iter::once(station)
            .chain(berths.iter().map(|&(_, hull, _)| hull))
            .map(|root| (root, station_frame_envelope(world, station, root)))
            .collect();
        let gaps = berths
            .iter()
            .zip(&bodies[1..])
            .map(|(&(station_port, hull, hull_port), (_, envelope))| {
                let near = port_box(world, station, station_port, &bodies[0].1);
                let far = port_box(world, hull, hull_port, envelope);
                let axis = near.rotation * Vec3::NEG_Z;
                let reach = (near.half_extents() + far.half_extents()).dot(axis.abs());
                (hull, (far.position - near.position).dot(axis) - reach)
            })
            .collect();
        let mut overlaps = Vec::new();
        for (index, (first, first_envelope)) in bodies.iter().enumerate() {
            for (second, second_envelope) in &bodies[index + 1..] {
                let touches = first_envelope.iter().any(|&a| {
                    second_envelope
                        .iter()
                        .any(|&b| section_colliders_overlap(a, b))
                });
                if touches {
                    overlaps.push((*first, *second));
                }
            }
        }
        (gaps, overlaps)
    }

    /// Whether the player stands berthed [`BERTH_GAP`] off its station port
    /// within [`GAP_SLACK`], with no two envelopes overlapping.
    fn berths_hold(world: &World) -> bool {
        let (gaps, overlaps) = berth_report(world);
        !gaps.is_empty()
            && gaps
                .iter()
                .all(|(_, gap)| (gap - BERTH_GAP).abs() <= GAP_SLACK)
            && overlaps.is_empty()
    }

    /// Whether both sleeves of every berth are fully out.
    fn sleeves_out(world: &World) -> bool {
        let berths = station_berths(world);
        !berths.is_empty()
            && berths.iter().all(|&(station_port, _, hull_port)| {
                [station_port, hull_port].iter().all(|&port| {
                    world.get::<DockingSectionState>(port) == Some(&DockingSectionState::Extended)
                })
            })
    }

    /// A close-up of `hull`'s berth: the middle of its gap, seen near square
    /// to the berth's axis ([`BERTH_VIEW_SQUARE`]), level, above or below,
    /// from the nearest distance in [`BERTH_VIEW_CELLS`] whose line of sight
    /// crosses no box of the station or a berthed hull. With none clear, the
    /// first eye tried, and every tried eye in the station's frame with the
    /// root whose box blocks it and how far from the middle the block stands.
    /// `None` when `hull` is not berthed at the player's station.
    fn berth_view(
        world: &World,
        hull: Entity,
    ) -> Option<(ScriptedCameraPose, Option<Vec<(Vec3, Entity, f32)>>)> {
        let berths = station_berths(world);
        let station = berth_station(world, berths.first()?.1)?;
        let &(station_port, _, hull_port) =
            berths.iter().find(|&&(_, berthed, _)| berthed == hull)?;
        let boxes: Vec<(Entity, PlacedSectionCollider)> = std::iter::once(station)
            .chain(berths.iter().map(|&(_, berthed, _)| berthed))
            .flat_map(|root| {
                station_frame_envelope(world, station, root)
                    .into_iter()
                    .map(move |boxed| (root, boxed))
            })
            .collect();
        let near = port_box(
            world,
            station,
            station_port,
            &station_frame_envelope(world, station, station),
        );
        let far = port_box(
            world,
            hull,
            hull_port,
            &station_frame_envelope(world, station, hull),
        );
        let middle = (near.position + far.position) * 0.5;
        let axis = near.rotation * Vec3::NEG_Z;
        // The first box the line from `eye` to the middle crosses, eye first.
        let blocker = |eye: Vec3| {
            (1..BERTH_SIGHT_SAMPLES).find_map(|step| {
                let at = eye.lerp(middle, step as f32 / BERTH_SIGHT_SAMPLES as f32);
                let probe = PlacedSectionCollider {
                    position: at,
                    rotation: Quat::IDENTITY,
                    collider: SectionCollider::Cuboid {
                        size: Vec3::splat(BERTH_SIGHT_PROBE),
                    },
                };
                boxes
                    .iter()
                    .find(|&&(_, boxed)| section_colliders_overlap(probe, boxed))
                    .map(|&(root, _)| (root, at.distance(middle)))
            })
        };
        let at = world.get::<Position>(station)?.0;
        let turn = world.get::<Rotation>(station)?.0;
        // Every neighbour direction near square to the axis, highest in the
        // world first: the camera's up is world +Y, so a side near it is
        // dropped.
        let mut sides: Vec<Vec3> = (-1..=1)
            .flat_map(|x| (-1..=1).flat_map(move |y| (-1..=1).map(move |z| (x, y, z))))
            .filter(|&step| step != (0, 0, 0))
            .map(|(x, y, z)| Vec3::new(x as f32, y as f32, z as f32).normalize())
            .filter(|side| side.dot(axis).abs() < BERTH_VIEW_SQUARE && (turn * *side).y.abs() < 0.9)
            .collect();
        sides.sort_by(|a, b| (turn * *b).y.total_cmp(&(turn * *a).y));
        let pose = |eye: Vec3| ScriptedCameraPose {
            position: Meters3::from_engine(at + turn * eye),
            look_at: Meters3::from_engine(at + turn * middle),
        };
        let eyes: Vec<Vec3> = BERTH_VIEW_CELLS
            .iter()
            .flat_map(|&cells| sides.iter().map(move |side| middle + *side * cells))
            .collect();
        let mut blocked = Vec::new();
        for &eye in &eyes {
            match blocker(eye) {
                None => return Some((pose(eye), None)),
                Some((root, from_middle)) => blocked.push((eye, root, from_middle)),
            }
        }
        Some((pose(*eyes.first()?), Some(blocked)))
    }

    /// Pin the scenario camera on the close-up of the `index`th berth, if it
    /// is berthed.
    fn frame_the_berth(index: usize) -> impl Fn(&mut World) + Send + Sync + 'static {
        move |world: &mut World| {
            let Some(&(_, hull, _)) = station_berths(world).get(index) else {
                return;
            };
            let Some((view, blocked)) = berth_view(world, hull) else {
                error!("station sandbox: berth {index} ({hull:?}) is not berthed");
                return;
            };
            // A station port recessed in a plated surface rings the gap with
            // its own plates: no eye sees in, so the shot shows the pocket's
            // rim against the hull's collar from the first eye.
            if let Some(blocked) = blocked {
                warn!(
                    "station sandbox: berth {index} ({hull:?}) gap is hidden; \
                     (eye, blocking root, block's distance from the gap) {blocked:?}"
                );
            }
            info!(
                "station sandbox: berth {index} ({hull:?}) close-up from {:?} looking at {:?}",
                view.position, view.look_at
            );
            let cameras: Vec<Entity> = world
                .query_filtered::<Entity, With<ScenarioCameraMarker>>()
                .iter(world)
                .collect();
            for camera in cameras {
                world.entity_mut(camera).insert(view);
            }
        }
    }

    /// Whether the scenario camera is pinned on a close-up.
    fn camera_pinned(world: &World) -> bool {
        world
            .try_query_filtered::<(), (With<ScenarioCameraMarker>, With<ScriptedCameraPose>)>()
            .is_some_and(|mut cameras| cameras.iter(world).next().is_some())
    }

    /// The berth close-up: the interface closes so the clocks run and the
    /// sleeves reach out, the player's berth is measured and shot; then the
    /// camera goes back to its rig and the Hull tab opens again.
    fn berth_shots(script: AutopilotPlugin<GameStates>) -> AutopilotPlugin<GameStates> {
        script
            // The top bar's Close closes the interface.
            .click_named(
                "station sandbox: close the interface for the berth shots",
                "InterfaceClose",
                Arc::new(|world: &World| {
                    world
                        .get_resource::<State<PauseStates>>()
                        .is_some_and(|pause| *pause.get() == PauseStates::Unpaused)
                }),
                BEAT_SECS,
            )
            .step("station sandbox: let the close key up for the berth shots")
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("station sandbox: the berth sleeves reach out")
            .until(Arc::new(sleeves_out))
            .diagnose(|world| {
                let states: Vec<_> = station_berths(world)
                    .into_iter()
                    .map(|(station_port, hull, hull_port)| {
                        (
                            hull,
                            world.get::<DockingSectionState>(station_port).copied(),
                            world.get::<DockingSectionState>(hull_port).copied(),
                        )
                    })
                    .collect();
                format!("berths (hull, station sleeve, hull sleeve): {states:?}")
            })
            .deadline(BEAT_SECS)
            .add()
            .step("station sandbox: the berths stand one cell off and clear")
            .on_enter(|world: &mut World| {
                let (gaps, overlaps) = berth_report(world);
                info!(
                    "station sandbox: berth gaps {gaps:?} (want {BERTH_GAP} within {GAP_SLACK}), \
                     overlapping envelopes {overlaps:?}"
                );
            })
            .until(Arc::new(berths_hold))
            .diagnose(|world| {
                let (gaps, overlaps) = berth_report(world);
                format!("gaps {gaps:?}, overlaps {overlaps:?}")
            })
            .deadline(BEAT_SECS)
            .add()
            .step("station sandbox: frame the player's berth")
            .on_enter(frame_the_berth(0))
            .until(Arc::new(camera_pinned))
            .deadline(BEAT_SECS)
            .add()
            .step("station sandbox: settle the player's berth")
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("station sandbox: shoot the player's berth")
            .on_enter(|world: &mut World| shoot(world, BERTH_SHOT))
            .until(shot_written(BERTH_SHOT))
            .deadline(SHOT_SECS)
            .add()
            .step("station sandbox: unpin the player's berth")
            .on_enter(|world: &mut World| {
                let cameras: Vec<Entity> = world
                    .query_filtered::<Entity, With<ScriptedCameraPose>>()
                    .iter(world)
                    .collect();
                for camera in cameras {
                    world.entity_mut(camera).remove::<ScriptedCameraPose>();
                }
            })
            .until(Arc::new(|world: &World| !camera_pinned(world)))
            .deadline(BEAT_SECS)
            .add()
            .step("station sandbox: reopen the Hull tab after the berth shots")
            .on_enter(open_the_ship_tab)
            .until(ready_on_the_ship_tab())
            .deadline(BEAT_SECS)
            .add()
    }

    fn ready_on_the_ship_tab() -> Arc<Predicate> {
        Arc::new(|world: &World| {
            world
                .get_resource::<Sandbox>()
                .is_some_and(|sandbox| sandbox.phase == SandboxPhaseType::Ready)
                && world
                    .get_resource::<State<PauseStates>>()
                    .is_some_and(|pause| *pause.get() == PauseStates::Interface)
                && world.get_resource::<InterfacePaneType>() == Some(&InterfacePaneType::Hull)
        })
    }

    /// After the docked port: cycle to a section whose delete would split the
    /// ship and check the verdict names the sections that would lose the dock
    /// (live sections of the player ship, not the selection) under a muted
    /// Delete with the split reason as its tooltip. With it selected, in each
    /// theme at each of [`CARD_SIZES`] shoot it, unhovered. Then cycle on to
    /// a section that may come off and shoot
    /// its enabled Delete, unhovered, in each theme at the stock shape, for
    /// comparison. Last, put the theme and the capture shape back. The red
    /// fill and outline on the severed blocks are read on the PNGs.
    fn read_the_split(script: AutopilotPlugin<GameStates>) -> AutopilotPlugin<GameStates> {
        let mut script = script
            .step("station sandbox: cycle to a delete that would split the ship")
            .each(tap_while("viewer_next", |world| {
                world.resource::<HullRuntime>().delete_severed().is_empty()
            }))
            .until(Arc::new(|world: &World| {
                !world.resource::<HullRuntime>().delete_severed().is_empty()
            }))
            .diagnose(|world| {
                format!(
                    "selected {:?}, verdict {:?}",
                    selected_code(world),
                    world.resource::<HullRuntime>().delete_verdict()
                )
            })
            .deadline(SETUP_SECS)
            .add()
            .step("station sandbox: let the select key up after the split")
            .on_enter(release_action("viewer_next"))
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("station sandbox: the split names the sections that would lose the dock")
            .on_enter(|world: &mut World| {
                let runtime = world.resource::<HullRuntime>();
                let split = runtime.selected().expect("a section is selected");
                let severed = runtime.delete_severed().to_vec();
                let player = player_root(world).expect("the player ship is live");
                assert!(!severed.is_empty(), "the split names what would come off");
                assert!(
                    !severed.contains(&split),
                    "the deleted section itself is not severed"
                );
                for section in &severed {
                    assert!(
                        world.get::<SectionMarker>(*section).is_some()
                            && world
                                .get::<ChildOf>(*section)
                                .is_some_and(|parent| parent.parent() == player),
                        "{section:?} is a live section of the player ship"
                    );
                }
                let codes: Vec<String> = severed
                    .iter()
                    .filter_map(|section| world.get::<SectionCode>(*section))
                    .map(|code| code.0.clone())
                    .collect();
                info!(
                    "station sandbox: deleting {:?} would cut {codes:?} off the dock",
                    selected_code(world)
                );
                assert_eq!(
                    delete_button(world),
                    Some(("Remove".to_string(), false)),
                    "a split mutes Delete"
                );
                assert_eq!(
                    delete_gate(world),
                    Some(VerbGate::Disabled),
                    "a split disables Delete with no tag"
                );
                assert_remove_refused(world, SPLIT_REASON);
                world.insert_resource(SmokeSplit(split));
            })
            .add();
        for (theme, theme_name) in CARD_THEMES {
            script = switch_theme(script, theme, theme_name, "the split");
            for (width, height) in CARD_SIZES {
                let shape = format!("{width}x{height} {theme_name}");
                let shot = format!("sandbox-delete-split-{theme_name}-{width}.png");
                script = script
                    .step(format!("station sandbox: reshape to {shape} for the split"))
                    .on_enter(move |world: &mut World| set_size(world, width, height))
                    .until(window_size_is(width, height))
                    .deadline(BEAT_SECS)
                    .add()
                    .step(format!("station sandbox: check the split at {shape}"))
                    .on_enter(|world: &mut World| {
                        let runtime = world.resource::<HullRuntime>();
                        assert_eq!(
                            runtime.selected(),
                            Some(world.resource::<SmokeSplit>().0),
                            "the reshape and the theme keep the split selected"
                        );
                        assert!(
                            !runtime.delete_severed().is_empty(),
                            "the severed sections stay named while the split is selected"
                        );
                        assert_eq!(delete_gate(world), Some(VerbGate::Disabled));
                    })
                    .add()
                    .step(format!("station sandbox: settle the split at {shape}"))
                    .until(frames(SETTLE_FRAMES))
                    .add()
                    .step(format!("station sandbox: shoot the split at {shape}"))
                    .on_enter({
                        let shot = shot.clone();
                        move |world: &mut World| shoot(world, &shot)
                    })
                    .until(shot_written(shot))
                    .deadline(SHOT_SECS)
                    .add();
            }
        }
        script = script
            .step("station sandbox: cycle to a delete that holds")
            .each(tap_while("viewer_next", |world| {
                !world
                    .resource::<HullRuntime>()
                    .delete_verdict()
                    .is_some_and(|verdict| verdict.is_ok())
            }))
            .until(Arc::new(|world: &World| {
                world
                    .resource::<HullRuntime>()
                    .delete_verdict()
                    .is_some_and(|verdict| verdict.is_ok())
            }))
            .diagnose(|world| {
                format!(
                    "selected {:?}, verdict {:?}",
                    selected_code(world),
                    world.resource::<HullRuntime>().delete_verdict()
                )
            })
            .deadline(SETUP_SECS)
            .add()
            .step("station sandbox: let the select key up after the deletable")
            .on_enter(|world: &mut World| {
                release_action("viewer_next")(world);
                info!(
                    "station sandbox: {:?} may come off, for the enabled comparison",
                    selected_code(world)
                );
                // Off the button, so the enabled face is shot unhovered.
                let view = ui_node_rect(world, SHIP_VIEWPORT).expect("the Hull view is laid out");
                move_cursor(empty_view_point(view))(world);
            })
            .until(Arc::new(|world: &World| {
                delete_button(world).is_some_and(|(_, enabled)| enabled)
            }))
            .diagnose(|world| {
                format!(
                    "selected {:?}, button {:?}, gate {:?}",
                    selected_code(world),
                    delete_button(world),
                    delete_gate(world)
                )
            })
            .deadline(BEAT_SECS)
            .add();
        // The window is at the last of CARD_SIZES, the stock shape; the last
        // theme is live, so it is shot first.
        for (theme, theme_name) in CARD_THEMES.into_iter().rev() {
            let shot = format!("sandbox-delete-enabled-{theme_name}.png");
            script = switch_theme(script, theme, theme_name, "the enabled Delete")
                .step(format!(
                    "station sandbox: shoot the enabled Delete in {theme_name}"
                ))
                .on_enter({
                    let shot = shot.clone();
                    move |world: &mut World| shoot(world, &shot)
                })
                .until(shot_written(shot))
                .deadline(SHOT_SECS)
                .add();
        }
        let (width, height) = CAPTURE_RESOLUTION;
        let (width, height) = (width as f32, height as f32);
        script
            .step("station sandbox: back to the capture shape and theme after the split")
            .on_enter(move |world: &mut World| {
                *world.resource_mut::<SelectedUiTheme>() = SelectedUiTheme::default();
                set_size(world, width, height);
            })
            .until(window_size_is(width, height))
            .deadline(BEAT_SECS)
            .add()
            .step("station sandbox: settle the capture shape after the split")
            .until(frames(SETTLE_FRAMES))
            .add()
    }

    /// Switch to `theme` and let it re-tint, for the `what` shots.
    fn switch_theme(
        script: AutopilotPlugin<GameStates>,
        theme: &'static str,
        theme_name: &str,
        what: &str,
    ) -> AutopilotPlugin<GameStates> {
        script
            .step(format!(
                "station sandbox: switch to the {theme_name} theme for {what}"
            ))
            .on_enter(move |world: &mut World| {
                world.resource_mut::<SelectedUiTheme>().0 = theme.to_string();
            })
            .until(Arc::new(move |world: &World| {
                world.resource::<ActiveUiTheme>().id() == theme
            }))
            .deadline(BEAT_SECS)
            .add()
            .step(format!(
                "station sandbox: settle the {theme_name} theme for {what}"
            ))
            .until(frames(THEME_FRAMES))
            .add()
    }

    /// Reshape the window, the way dragging its corner does.
    fn set_size(world: &mut World, width: f32, height: f32) {
        world
            .query_filtered::<&mut Window, With<bevy::window::PrimaryWindow>>()
            .single_mut(world)
            .expect("one primary window")
            .resolution
            .set(width, height);
    }

    /// The smoke walk: the setup lands docked on the Hull tab, and a frame of
    /// it is shot.
    pub(super) fn script() -> AutopilotPlugin<GameStates> {
        let script = AutopilotPlugin::<GameStates>::new()
            .step("station sandbox: docked on the Hull tab")
            .until(ready_on_the_ship_tab())
            .diagnose(|world| format!("{:?}", world.get_resource::<Sandbox>()))
            .deadline(SETUP_SECS)
            .add();
        let script = berth_shots(script)
            .step("station sandbox: settle the schematic")
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("station sandbox: shoot the Hull tab")
            .on_enter(|world: &mut World| shoot(world, SHIP_SHOT))
            .until(shot_written(SHIP_SHOT))
            .deadline(SHOT_SECS)
            .add();
        let script = take_the_part(
            script,
            "base/pdc_kinetic_turret_section",
            Some(CATALOGUE_ALL_SHOT),
            CATALOGUE_SHOT,
        );
        let script = script
            .step("station sandbox: aim the ghost at a free socket")
            .each(aim_the_ghost)
            .until(Arc::new(ghost_is_valid))
            .diagnose(|world| {
                format!(
                    "{:?}, aim {:?}",
                    world.get_resource::<SmokeAdd>(),
                    hull_ghost_aim(world)
                )
            })
            .deadline(BEAT_SECS)
            .add()
            .step("station sandbox: settle the ghost")
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("station sandbox: shoot the ghost")
            .on_enter(|world: &mut World| shoot(world, GHOST_SHOT))
            .until(shot_written(GHOST_SHOT))
            .deadline(SHOT_SECS)
            .add()
            .step("station sandbox: roll the part a quarter turn")
            .on_enter(press_action("hull_part_roll"))
            .until(Arc::new(|world: &World| mount(world).roll == 1))
            .deadline(BEAT_SECS)
            .add()
            .step("station sandbox: let the roll key up")
            .on_enter(release_action("hull_part_roll"))
            .until(frames(2))
            .add()
            // The kinetic PDC mounts by one socket, so F leaves it in place;
            // the frame after it shows the view did not tilt.
            .step("station sandbox: press the socket key")
            .on_enter(press_action("hull_part_socket"))
            .until(frames(3))
            .add()
            .step("station sandbox: let the socket key up")
            .on_enter(release_action("hull_part_socket"))
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("station sandbox: shoot the rolled ghost")
            .on_enter(|world: &mut World| shoot(world, MOUNT_SHOT))
            .until(shot_written(MOUNT_SHOT))
            .deadline(SHOT_SECS)
            .diagnose(|world| format!("mount {:?}, aim {:?}", mount(world), hull_ghost_aim(world)))
            .add()
            .step("station sandbox: cycle the socket back to the drawn one")
            .each(tap_while("hull_part_socket", |world| {
                mount(world).source != 0
            }))
            .until(Arc::new(|world: &World| mount(world).source == 0))
            .deadline(BEAT_SECS)
            .add()
            .step("station sandbox: roll until the ghost fits")
            .each(tap_while("hull_part_roll", |world| !ghost_is_valid(world)))
            .until(Arc::new(ghost_is_valid))
            .deadline(BEAT_SECS)
            .add()
            .step("station sandbox: let the pose keys up")
            .on_enter(|world: &mut World| {
                release_action("hull_part_roll")(world);
                release_action("hull_part_socket")(world);
            })
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("station sandbox: press on the ghost")
            .on_enter(|world: &mut World| {
                if let Some((eye, look)) = ship_view_pose(world) {
                    world.insert_resource(SmokePivot { eye, look });
                }
                press_mouse(MouseButton::Left)(world);
            })
            .until(pointer_pressed())
            .deadline(BEAT_SECS)
            .add()
            .step("station sandbox: release on the ghost")
            .on_enter(release_mouse(MouseButton::Left))
            .until(Arc::new(|world: &World| {
                world
                    .get_resource::<SmokeAdd>()
                    .is_some_and(|add| player_sections(world) > add.sections)
            }))
            .diagnose(|world| format!("{:?}", world.get_resource::<SmokeAdd>()))
            .deadline(BEAT_SECS)
            .add()
            .step("station sandbox: the view eases onto the placed section")
            .until(Arc::new(|world: &World| {
                pivot_offsets(world).is_some_and(|(before, now)| now < before * PIVOT_EASED)
            }))
            .diagnose(|world| {
                format!(
                    "{:?}, offsets {:?}, placed {:?}",
                    world.get_resource::<SmokePivot>(),
                    pivot_offsets(world),
                    placed_position(world)
                )
            })
            .deadline(BEAT_SECS)
            .add()
            .step("station sandbox: settle the placed section")
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("station sandbox: report the pivot after the add")
            .on_enter(|world: &mut World| {
                // The ease moves the pivot only: the facing stays, and the
                // eye stands off the placed section at the orbit radius.
                let pivot = world.get_resource::<SmokePivot>().copied();
                let pose = ship_view_pose(world);
                let facing = pivot.zip(pose).map(|(pivot, (_, look))| pivot.look.dot(look));
                let reach = pose
                    .zip(placed_position(world))
                    .map(|((eye, _), placed)| eye.distance(placed));
                info!(
                    "station sandbox: pivot offsets {:?}, facing kept {facing:?}, eye to placed {reach:?}",
                    pivot_offsets(world)
                );
            })
            .add()
            .step("station sandbox: report the tabs after the add")
            .on_enter(report_the_tabs)
            .add()
            .step("station sandbox: the panel shows the part in hand")
            .until(Arc::new(|world: &World| {
                // The put-away cue sits in the footer, matched by text: the
                // hint component is private to nova_interface.
                let footer_shows_put_away = world
                    .try_query::<(&Text, &Node)>()
                    .is_some_and(|mut texts| {
                        texts.iter(world).any(|(text, node)| {
                            text.0 == "Q/Esc Put away" && node.display == Display::Flex
                        })
                    });
                footer_shows_put_away
                    && held_panel_lines(world).is_some_and(|lines| {
                        lines.first().is_some_and(|line| line == "PLACING")
                            && lines.iter().any(|line| line.ends_with(" cr"))
                            && !lines.iter().any(|line| line.contains("put away"))
                    })
            }))
            .diagnose(|world| format!("placing block {:?}", held_panel_lines(world)))
            .deadline(BEAT_SECS)
            .add()
            .step("station sandbox: report the part in hand")
            .on_enter(|world: &mut World| {
                info!("station sandbox: placing block {:?}", held_panel_lines(world));
            })
            .add()
            .step("station sandbox: shoot the placed section")
            .on_enter(|world: &mut World| shoot(world, PLACED_SHOT))
            .until(shot_written(PLACED_SHOT))
            .deadline(SHOT_SECS)
            .add()
            .step("station sandbox: Esc puts the part in hand away")
            .on_enter(press_key(KeyCode::Escape))
            .until(Arc::new(|world: &World| {
                world.resource::<HeldPart>().id().is_none()
                    && hull_ghost_aim(world).is_none()
                    && held_panel_lines(world).is_none()
            }))
            .diagnose(|world| {
                format!(
                    "held {:?}, aim {:?}",
                    world.resource::<HeldPart>().id(),
                    hull_ghost_aim(world)
                )
            })
            .deadline(BEAT_SECS)
            .add()
            .step("station sandbox: let Esc up")
            .on_enter(release_key(KeyCode::Escape))
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("station sandbox: the Esc that emptied the hand left the Hull tab open")
            .until(the_interface_shows(InterfacePaneType::Hull))
            .deadline(BEAT_SECS)
            .add()
            .step("station sandbox: shoot the empty hand")
            .on_enter(|world: &mut World| {
                info!(
                    "station sandbox: Esc put the part away, held {:?}, placing block {:?}, pause {:?}",
                    world.resource::<HeldPart>().id(),
                    held_panel_lines(world),
                    world.get_resource::<State<PauseStates>>().map(State::get)
                );
                shoot(world, ESC_SHOT);
            })
            .until(shot_written(ESC_SHOT))
            .deadline(SHOT_SECS)
            .add()
            .step("station sandbox: arm a rebind on the placed gun")
            .on_enter(press_action("hull_rebind"))
            .until(Arc::new(|world: &World| {
                world
                    .get_resource::<HullRuntime>()
                    .is_some_and(HullRuntime::rebind_armed)
            }))
            .deadline(BEAT_SECS)
            .add()
            .step("station sandbox: let the rebind key up")
            .on_enter(|world: &mut World| {
                release_action("hull_rebind")(world);
                let facing = ship_view_facing(world);
                let selected = world.resource::<HullRuntime>().selected();
                world.insert_resource(SmokeArmed { facing, selected });
            })
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("station sandbox: shoot the armed rebind")
            .on_enter(|world: &mut World| shoot(world, REBIND_ARMED_SHOT))
            .until(shot_written(REBIND_ARMED_SHOT))
            .deadline(SHOT_SECS)
            .add()
            .step("station sandbox: press the new key")
            .on_enter(press_key(REBIND_KEY))
            .until(Arc::new(rebound))
            .diagnose(|world| {
                format!(
                    "rebinding {:?}",
                    world
                        .get_resource::<HullRuntime>()
                        .map(HullRuntime::rebind_armed)
                )
            })
            .deadline(BEAT_SECS)
            .add()
            .step("station sandbox: let the new key up")
            .on_enter(release_key(REBIND_KEY))
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("station sandbox: the captured key kept the selection")
            .until(Arc::new(|world: &World| {
                world.get_resource::<SmokeArmed>().is_some_and(|armed| {
                    world.resource::<HullRuntime>().selected() == armed.selected
                })
            }))
            .diagnose(|world| {
                format!(
                    "selected {:?}, armed {:?}",
                    world.resource::<HullRuntime>().selected(),
                    world.get_resource::<SmokeArmed>()
                )
            })
            .deadline(BEAT_SECS)
            .add()
            .step("station sandbox: shoot the rebound gun")
            .on_enter(|world: &mut World| shoot(world, REBIND_SHOT))
            .until(shot_written(REBIND_SHOT))
            .deadline(SHOT_SECS)
            .add();
        let script = script
            .step("station sandbox: the rebound gun can come off")
            .until(Arc::new(|world: &World| {
                world
                    .get_resource::<HullRuntime>()
                    .and_then(HullRuntime::delete_verdict)
                    .is_some_and(|verdict| verdict.is_ok())
            }))
            .diagnose(|world| {
                format!(
                    "verdict {:?}",
                    world
                        .get_resource::<HullRuntime>()
                        .and_then(HullRuntime::delete_verdict)
                )
            })
            .deadline(BEAT_SECS)
            .add()
            .step("station sandbox: the Salvage block names the yield")
            .until(Arc::new(|world: &World| {
                delete_button(world).is_some_and(|(label, enabled)| enabled && label == "Remove")
                    && delete_gate(world) == Some(VerbGate::Ready)
                    && salvage_texts(world)
                        .is_some_and(|texts| texts.iter().any(|text| text == "Mechanism"))
            }))
            .diagnose(|world| {
                format!(
                    "button {:?}, gate {:?}, salvage {:?}",
                    delete_button(world),
                    delete_gate(world),
                    salvage_texts(world)
                )
            })
            .deadline(BEAT_SECS)
            .add()
            .step("station sandbox: settle the enabled Delete")
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("station sandbox: the gun's Remove block is a recipe card")
            .on_enter(assert_remove_card)
            .add();
        let script = remove_shots(script, "gun")
            .step("station sandbox: shoot the enabled Delete")
            .on_enter(|world: &mut World| {
                info!(
                    "station sandbox: delete button {:?}, salvage {:?}",
                    delete_button(world),
                    salvage_texts(world)
                );
                shoot(world, DELETE_YIELD_SHOT);
            })
            .until(shot_written(DELETE_YIELD_SHOT))
            .deadline(SHOT_SECS)
            .add()
            .step("station sandbox: delete the rebound gun")
            .on_enter(|world: &mut World| {
                let gun = world.resource::<HullRuntime>().selected();
                let sections = player_sections(world);
                world.insert_resource(SmokeDelete { gun, sections });
                press_action("hull_delete")(world);
            })
            .until(Arc::new(|world: &World| {
                world.get_resource::<SmokeDelete>().is_some_and(|delete| {
                    player_sections(world) < delete.sections
                        && delete.gun.is_some_and(|gun| world.get_entity(gun).is_err())
                })
            }))
            .diagnose(|world| {
                format!(
                    "{:?}, sections {}",
                    world.get_resource::<SmokeDelete>(),
                    player_sections(world),
                )
            })
            .deadline(BEAT_SECS)
            .add()
            .step("station sandbox: let the delete key up")
            .on_enter(release_action("hull_delete"))
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("station sandbox: shoot the deleted gun")
            .on_enter(|world: &mut World| shoot(world, DELETE_SHOT))
            .until(shot_written(DELETE_SHOT))
            .deadline(SHOT_SECS)
            .add()
            .step("station sandbox: select the port the dock holds by")
            .each(tap_toward(docked_port))
            .until(Arc::new(|world: &World| {
                docked_port(world).is_some()
                    && world.resource::<HullRuntime>().selected() == docked_port(world)
            }))
            .diagnose(|world| {
                format!(
                    "selected {:?}, port {:?}",
                    world.resource::<HullRuntime>().selected(),
                    docked_port(world)
                )
            })
            // A cycle over the hull, sized like the split cycle: the
            // taps cost frames, and lavapipe frames cost seconds.
            .deadline(SETUP_SECS)
            .add()
            .step("station sandbox: let the select key up")
            .on_enter(|world: &mut World| {
                release_action("viewer_next")(world);
                release_action("viewer_prev")(world);
            })
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("station sandbox: the docked port's Delete is muted")
            .until(Arc::new(|world: &World| {
                delete_button(world).is_some_and(|(label, enabled)| !enabled && label == "Remove")
                    && delete_gate(world) == Some(VerbGate::Disabled)
                    && remove_hint(world) == DOCKED_PORT_REASON
                    && !remove_block(world).outs.is_empty()
            }))
            .diagnose(|world| {
                format!(
                    "button {:?}, gate {:?}, salvage {:?}",
                    delete_button(world),
                    delete_gate(world),
                    salvage_texts(world)
                )
            })
            .deadline(BEAT_SECS)
            .add()
            .step("station sandbox: press Delete on the docked port")
            .on_enter(|world: &mut World| {
                let port = docked_port(world);
                let sections = player_sections(world);
                world.insert_resource(SmokeDelete {
                    gun: port,
                    sections,
                });
                press_action("hull_delete")(world);
            })
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("station sandbox: let the refused delete key up")
            .on_enter(release_action("hull_delete"))
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("station sandbox: the Delete key left the docked port on")
            .until(Arc::new(|world: &World| {
                world.get_resource::<SmokeDelete>().is_some_and(|kept| {
                    player_sections(world) == kept.sections
                        && kept.gun.is_some_and(|port| world.get_entity(port).is_ok())
                })
            }))
            .diagnose(|world| {
                format!(
                    "{:?}, sections {}",
                    world.get_resource::<SmokeDelete>(),
                    player_sections(world),
                )
            })
            .deadline(BEAT_SECS)
            .add()
            .step("station sandbox: settle the muted Delete")
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("station sandbox: shoot the muted Delete")
            .on_enter(|world: &mut World| {
                info!(
                    "station sandbox: delete button {:?}, gate {:?}, salvage {:?}",
                    delete_button(world),
                    delete_gate(world),
                    salvage_texts(world)
                );
                shoot(world, DELETE_REFUSED_SHOT);
            })
            .until(shot_written(DELETE_REFUSED_SHOT))
            .deadline(SHOT_SECS)
            .add();
        let script = read_the_split(blocked_remove(script, "port", |_| {
            DOCKED_PORT_REASON.to_string()
        }))
        .step("station sandbox: point at a hull section to pick")
        .on_enter(point_at_a_hull)
        .until(Arc::new(|world: &World| {
            world.get_resource::<SmokePick>().is_some_and(|pick| {
                hull_hovered_section(world)
                    .and_then(|hovered| built_part(world, hovered))
                    .is_some_and(|part| Some(part) != pick.before)
            })
        }))
        .diagnose(|world| {
            format!(
                "{:?}, hovered {:?}",
                world.get_resource::<SmokePick>(),
                hull_hovered_section(world)
            )
        })
        .deadline(BEAT_SECS)
        .add()
        .step("station sandbox: pick its part with Q")
        .on_enter(|world: &mut World| {
            let hovered = hull_hovered_section(world);
            if let Some(mut pick) = world.get_resource_mut::<SmokePick>() {
                pick.section = hovered;
            }
            press_action("hull_pick")(world);
        })
        .until(Arc::new(picked_the_hull))
        .diagnose(|world| {
            format!(
                "{:?}, held {:?}",
                world.get_resource::<SmokePick>(),
                world
                    .get_resource::<HeldPart>()
                    .and_then(|held| held.0.clone())
            )
        })
        .deadline(BEAT_SECS)
        .add()
        .step("station sandbox: let the pick key up")
        .on_enter(release_action("hull_pick"))
        .until(frames(SETTLE_FRAMES))
        .add()
        .step("station sandbox: the pick key did not turn the view")
        .until(Arc::new(|world: &World| {
            world.get_resource::<SmokeArmed>().is_some_and(|armed| {
                ship_view_facing(world).distance(armed.facing) < FACING_EPSILON
            })
        }))
        .deadline(BEAT_SECS)
        .add()
        .step("station sandbox: shoot the picked part")
        .on_enter(|world: &mut World| shoot(world, PICK_SHOT))
        .until(shot_written(PICK_SHOT))
        .deadline(SHOT_SECS)
        .add()
        .step("station sandbox: point at empty space in the view")
        .each(|world, _, _| {
            if let Some(view) = ui_node_rect(world, SHIP_VIEWPORT) {
                move_cursor(empty_view_point(view))(world);
            }
        })
        .until(Arc::new(|world: &World| {
            pointer_over_node(SHIP_VIEWPORT)(world) && hull_hovered_section(world).is_none()
        }))
        .diagnose(|world| format!("hovered {:?}", hull_hovered_section(world)))
        .deadline(BEAT_SECS)
        .add()
        .step("station sandbox: Q over empty space puts the part away")
        .on_enter(press_action("hull_pick"))
        .until(Arc::new(|world: &World| {
            world.resource::<HeldPart>().id().is_none() && hull_ghost_aim(world).is_none()
        }))
        .diagnose(|world| {
            format!(
                "held {:?}, aim {:?}",
                world.resource::<HeldPart>().id(),
                hull_ghost_aim(world)
            )
        })
        .deadline(BEAT_SECS)
        .add()
        .step("station sandbox: let the put-away key up")
        .on_enter(|world: &mut World| {
            release_action("hull_pick")(world);
            info!(
                "station sandbox: Q over empty space, held {:?}",
                world.resource::<HeldPart>().id()
            );
        })
        .until(frames(SETTLE_FRAMES))
        .add();
        // The cargo intake is three cells long when mated by an end socket:
        // the fixture's berth leaves 2.5 cells between the station-facing
        // plates and the station's boxes, so a one- or two-cell part never
        // reaches them. The station is on the ship's -X side, away from the
        // opening view, so the view turns first, by the right-button drag
        // the editor's camera looks with.
        let script = take_the_part(script, CARGO_INTAKE_SECTION_ID, None, CATALOGUE_INTAKE_SHOT);
        let script = script
            // Over the view first: the drag looks only while the pointer is
            // on it.
            .step("station sandbox: point at the view to drag it")
            .each(|world, _, _| keep_hovering_named(SHIP_VIEWPORT)(world))
            .until(pointer_over_node(SHIP_VIEWPORT))
            .deadline(BEAT_SECS)
            .add()
            .step("station sandbox: drag the view to the station")
            .on_enter(press_mouse(MouseButton::Right))
            .each(|world, _, _| {
                world.write_message(bevy::input::mouse::MouseMotion { delta: DRAG_PX });
            })
            .until(Arc::new(|world: &World| {
                ship_view_facing(world).x >= STATION_VIEW_FACING
            }))
            .diagnose(|world| format!("facing {:?}", ship_view_facing(world)))
            .deadline(BEAT_SECS)
            .add()
            .step("station sandbox: let the drag button up")
            .on_enter(release_mouse(MouseButton::Right))
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("station sandbox: aim from the sockets nearest the station")
            .on_enter(aim_from_the_station)
            .until(frames(1))
            .add()
            .step("station sandbox: aim the ghost into the station")
            .each(aim_into_the_station)
            .until(Arc::new(|world: &World| {
                refused_by_the_station(world) || aims_spent(world)
            }))
            .diagnose(|world| {
                format!(
                    "{:?}, verdict {:?}",
                    world.get_resource::<SmokeAdd>(),
                    hull_placement(world).map(|placement| &placement.verdict)
                )
            })
            .deadline(STATION_AIM_SECS)
            .add()
            .step("station sandbox: settle the refused ghost")
            .on_enter(|world: &mut World| {
                let verdict = hull_placement(world).map(|placement| placement.verdict.clone());
                if refused_by_the_station(world) {
                    info!("station sandbox: the station refuses the ghost: {verdict:?}");
                } else {
                    warn!("station sandbox: no free socket reaches the station: {verdict:?}");
                }
            })
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("station sandbox: shoot the ghost against the station")
            .on_enter(|world: &mut World| shoot(world, STATION_REFUSAL_SHOT))
            .until(shot_written(STATION_REFUSAL_SHOT))
            .deadline(SHOT_SECS)
            .add()
            .click_named(
                "station sandbox: open the Map tab after the add",
                "InterfaceTabMap",
                the_interface_shows(InterfacePaneType::Map),
                BEAT_SECS,
            )
            .step("station sandbox: shoot the Map tab after the add")
            .on_enter(|world: &mut World| shoot(world, MAP_AFTER_SHOT))
            .until(shot_written(MAP_AFTER_SHOT))
            .deadline(SHOT_SECS)
            .add()
            .click_named(
                "station sandbox: open the Inventory tab",
                "InterfaceTabInventory",
                the_interface_shows(InterfacePaneType::Inventory),
                BEAT_SECS,
            )
            .step("station sandbox: press the next-tab key")
            .on_enter(press_action("interface_next_tab"))
            .until(frames(1))
            .add()
            .step("station sandbox: let the next-tab key up on the Jobs tab")
            .on_enter(release_action("interface_next_tab"))
            .until(the_interface_shows(InterfacePaneType::Jobs))
            .deadline(BEAT_SECS)
            .add()
            .step("station sandbox: press the next-tab key again")
            .on_enter(press_action("interface_next_tab"))
            .until(frames(1))
            .add()
            .step("station sandbox: let the next-tab key up on the Ships tab")
            .on_enter(release_action("interface_next_tab"))
            .until(the_interface_shows(InterfacePaneType::Ships))
            .deadline(BEAT_SECS)
            .add()
            .step("station sandbox: settle the Ships tab")
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("station sandbox: shoot the Ships tab")
            .on_enter(|world: &mut World| shoot(world, STATION_SHOT))
            .until(shot_written(STATION_SHOT))
            .deadline(SHOT_SECS)
            .add();
        thruster_rebind_walk(script)
    }

    /// Rebind the first thruster to its own key, fire it on that key off
    /// the dock, and send it back to the Main Drive with Backspace.
    fn thruster_rebind_walk(script: AutopilotPlugin<GameStates>) -> AutopilotPlugin<GameStates> {
        let script = script
            .click_named(
                "station sandbox: back to the Hull tab",
                "InterfaceTabHull",
                the_interface_shows(InterfacePaneType::Hull),
                BEAT_SECS,
            )
            .step("station sandbox: put away the part in hand before the thruster")
            .on_enter(|world: &mut World| {
                if world.resource::<HeldPart>().id().is_some() {
                    press_key(KeyCode::Escape)(world);
                }
            })
            .until(Arc::new(|world: &World| {
                world.resource::<HeldPart>().id().is_none()
            }))
            .deadline(BEAT_SECS)
            .add()
            .step("station sandbox: let Esc up before the thruster")
            .on_enter(release_key(KeyCode::Escape))
            .until(the_interface_shows(InterfacePaneType::Hull))
            .deadline(BEAT_SECS)
            .add();
        let script = select_the_thruster(remove_cases(script))
            .step("station sandbox: the thruster shows its Main Drive default")
            .until(Arc::new(on_the_main_drive))
            .diagnose(|world| {
                format!(
                    "control {:?}, own {:?}",
                    control_text(world),
                    thruster_own_binding(world)
                )
            })
            .deadline(BEAT_SECS)
            .add()
            .step("station sandbox: shoot the thruster on the Main Drive")
            .on_enter(|world: &mut World| {
                info!(
                    "station sandbox: thruster default, control {:?}",
                    control_text(world)
                );
                shoot(world, THRUSTER_DEFAULT_SHOT);
            })
            .until(shot_written(THRUSTER_DEFAULT_SHOT))
            .deadline(SHOT_SECS)
            .add();
        let script = arm_the_thruster_rebind(script)
            .step("station sandbox: press the thruster's own key")
            .on_enter(press_key(THRUSTER_KEY))
            .until(Arc::new(|world: &World| {
                thruster_own_binding(world) == Some(vec![InputSource::Keyboard(THRUSTER_KEY)])
            }))
            .diagnose(|world| format!("own {:?}", thruster_own_binding(world)))
            .deadline(BEAT_SECS)
            .add()
            .step("station sandbox: let the thruster's key up")
            .on_enter(release_key(THRUSTER_KEY))
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("station sandbox: the Control row names the own key")
            .until(Arc::new(|world: &World| {
                control_text(world).is_some_and(|keys| keys == ["J"])
            }))
            .diagnose(|world| format!("control {:?}", control_text(world)))
            .deadline(BEAT_SECS)
            .add()
            .step("station sandbox: shoot the thruster on its own key")
            .on_enter(|world: &mut World| {
                info!(
                    "station sandbox: thruster own key {:?}, control {:?}",
                    thruster_own_binding(world),
                    control_text(world)
                );
                shoot(world, THRUSTER_OWN_SHOT);
            })
            .until(shot_written(THRUSTER_OWN_SHOT))
            .deadline(SHOT_SECS)
            .add()
            // The world is frozen while the interface is open, and a docked
            // hull's own throttle is inert without the helm, which a station
            // keeps: the ship lets go of the dock to fly.
            // The top bar's Close closes the interface.
            .click_named(
                "station sandbox: close the interface to fly",
                "InterfaceClose",
                Arc::new(|world: &World| {
                    world
                        .get_resource::<State<PauseStates>>()
                        .is_some_and(|pause| *pause.get() == PauseStates::Unpaused)
                }),
                BEAT_SECS,
            )
            .step("station sandbox: let the close key up")
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("station sandbox: let go of the dock")
            .on_enter(press_action("dock"))
            .until(Arc::new(|world: &World| !player_docked(world)))
            .deadline(BEAT_SECS)
            .add()
            .step("station sandbox: let the dock key up")
            .on_enter(release_action("dock"))
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("station sandbox: the thruster's own key fires it")
            .on_enter(press_key(THRUSTER_KEY))
            .until(Arc::new(|world: &World| {
                thruster_throttle(world).is_some_and(|throttle| throttle >= 1.0)
            }))
            .diagnose(|world| format!("throttle {:?}", thruster_throttle(world)))
            .deadline(BEAT_SECS)
            .add()
            .step("station sandbox: report the fired thruster")
            .on_enter(|world: &mut World| {
                info!(
                    "station sandbox: thruster throttle on its key {:?}",
                    thruster_throttle(world)
                );
            })
            .add()
            .step("station sandbox: let the thruster's key up in flight")
            .on_enter(release_key(THRUSTER_KEY))
            .until(Arc::new(|world: &World| {
                thruster_throttle(world).is_some_and(|throttle| throttle == 0.0)
            }))
            .diagnose(|world| format!("throttle {:?}", thruster_throttle(world)))
            .deadline(BEAT_SECS)
            .add()
            .step("station sandbox: open the interface again")
            .on_enter(press_action("interface_toggle"))
            .until(Arc::new(|world: &World| {
                world
                    .get_resource::<State<PauseStates>>()
                    .is_some_and(|pause| *pause.get() == PauseStates::Interface)
            }))
            .deadline(BEAT_SECS)
            .add()
            .step("station sandbox: let the open key up")
            .on_enter(release_action("interface_toggle"))
            .until(frames(SETTLE_FRAMES))
            .add()
            .click_named(
                "station sandbox: the Hull tab again",
                "InterfaceTabHull",
                the_interface_shows(InterfacePaneType::Hull),
                BEAT_SECS,
            );
        arm_the_thruster_rebind(select_the_thruster(script))
            .step("station sandbox: Backspace puts the thruster back on the Main Drive")
            .on_enter(press_key(KeyCode::Backspace))
            .until(Arc::new(on_the_main_drive))
            .diagnose(|world| {
                format!(
                    "control {:?}, own {:?}",
                    control_text(world),
                    thruster_own_binding(world)
                )
            })
            .deadline(BEAT_SECS)
            .add()
            .step("station sandbox: let Backspace up")
            .on_enter(release_key(KeyCode::Backspace))
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("station sandbox: shoot the thruster back on the Main Drive")
            .on_enter(|world: &mut World| {
                info!(
                    "station sandbox: thruster cleared, own {:?}, control {:?}",
                    thruster_own_binding(world),
                    control_text(world)
                );
                shoot(world, THRUSTER_CLEARED_SHOT);
            })
            .until(shot_written(THRUSTER_CLEARED_SHOT))
            .deadline(SHOT_SECS)
            .add()
    }
}
