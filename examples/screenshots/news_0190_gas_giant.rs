//! news_0190_gas_giant: the v0.19.0 news still of a gas giant in a generated
//! world (`news-0190-gas-giant.png`): the flight view of a New Game ship in
//! front of a planet the world generator drew. Nothing is locked: a lock's
//! corner frame round a body this near would cover the picture.
//!
//! The walk clicks New Game, types [`WORLD_SEED`], clicks Create and undocks,
//! as `loop_world_start` does. The gas giant is the one nearest the start:
//! the walk finds it with [`nova_world::generation::generate_sector`], the same
//! pure call the streaming system resolves a cell with. The flight there is
//! NOT flown: the walk writes the ship's pose [`STANDOFF_RADII`] out on
//! [`BEARING`], at rest, and then waits for the real stream to spawn the
//! planet.
//!
//! Two run modes, both under the autopilot (`NOVA_AUTOPILOT`):
//! - `NOVA_AUTOPILOT=1` alone: the smoke path - the whole walk, writing
//!   nothing.
//! - `NOVA_AUTOPILOT=1 NOVA_CAPTURE=1`: also write the PNG, staged under
//!   `NOVA_CAPTURE_DIR`:
//! ```text
//! NOVA_CAPTURE_DIR=target/news-0190-shots NOVA_AUTOPILOT=1 NOVA_CAPTURE=1 \
//!   cargo run --example news_0190_gas_giant --features debug
//! # look for: `gas giant: the world streamed it in`
//! ```

use std::sync::Arc;

use avian3d::prelude::*;
use bevy::prelude::*;
use clap::Parser;
use nova_protocol::{nova_debug::harness::Predicate, prelude::*};
use nova_ui::widget::TextFieldValue;
use nova_world::prelude::{generate_sector, SectorCoord, SectorRoot, WorldConfig};

#[derive(Parser)]
#[command(name = "news_0190_gas_giant")]
#[command(version = "1.0.0")]
#[command(
    about = "Capture a generated world's gas giant from the flight view. Autopilot-only: the ship's pose is written, not flown",
    long_about = None
)]
struct Cli;

/// The still this producer writes.
const SHOT_FILE: &str = "news-0190-gas-giant.png";

/// The seed the walk plays: the one `loop_world_start` types.
const WORLD_SEED: u32 = 115;

/// How many cells out from the origin's cell the search looks for a gas giant.
const SEARCH_CELLS: i32 = 4;

/// Where the ship stands, in planet radii from the planet's centre: the whole
/// disc is in the chase camera's frame.
const STANDOFF_RADII: f32 = 5.0;

/// How far the ship's nose points right of and below the planet's centre,
/// radians: the disc then reads up and left of the hull, which fills the lower
/// middle of the frame.
const NOSE_RIGHT: f32 = 0.22;
const NOSE_BELOW: f32 = 0.045;

/// The direction from the planet to the ship.
const BEARING: Vec3 = Vec3::new(0.0, 0.0, 1.0);

const NEW_GAME_BUTTON: &str = "New Game Button";
const SEED_FIELD: &str = "World Seed Field";
const WORLD_NEXT_BUTTON: &str = "World Next Button";
const CREATE_WORLD_BUTTON: &str = "Create World Button";

/// Backspaces that clear the random u32 the seed field opens with.
const SEED_DIGITS_MAX: usize = 10;

/// How many cells the open world keeps live: radius 2 is a 5x5x5 window.
const LIVE_SECTORS: usize = 125;

/// Seconds a load or a stream gets on a software rasterizer.
const SESSION_SECS: f32 = 240.0;

fn main() -> bevy::app::AppExit {
    let _ = Cli::parse();

    // This run's own settings and saved worlds, set before the app reads
    // them: Create makes a world, and neither a player's worlds nor an
    // earlier run's "New World" may be in its way.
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
    app.add_plugins(nova_probe::NovaProbePlugin::default().without_frametime());
    app.add_systems(Startup, (force_capture_resolution, hide_dev_overlays));
    app.add_plugins(gas_giant_script());
    app.run()
}

/// The generated planet the still shows.
#[derive(Resource, Clone, Debug)]
struct Subject {
    id: String,
    name: String,
    position: Meters3,
    radius: Meters,
}

/// The gas giant nearest the origin, from the live world config.
///
/// # Panics
///
/// When no cell within [`SEARCH_CELLS`] of the origin holds one.
fn nearest_gas_giant(config: &WorldConfig<NovaLayeredWorld>) -> Subject {
    let axis = || -SEARCH_CELLS..=SEARCH_CELLS;
    axis()
        .flat_map(|x| axis().flat_map(move |y| axis().map(move |z| SectorCoord::new(x, y, z))))
        .flat_map(|coord| {
            let sector = generate_sector(config, coord)
                .unwrap_or_else(|fault| panic!("gas giant: {coord} faulted: {fault}"));
            sector
                .planets()
                .iter()
                .filter(|planet| planet.config.planet_type == PlanetType::GasGiant)
                .map(|planet| Subject {
                    id: planet.id.to_string(),
                    name: planet.name.clone(),
                    position: planet.position,
                    radius: planet.config.radius,
                })
                .collect::<Vec<_>>()
        })
        .min_by(|a, b| a.position.length().0.total_cmp(&b.position.length().0))
        .unwrap_or_else(|| {
            panic!("gas giant: seed {WORLD_SEED} has none within {SEARCH_CELLS} cells of the start")
        })
}

/// The one player ship, if exactly one stands.
fn the_player(world: &World) -> Option<Entity> {
    let mut players = world.try_query_filtered::<Entity, With<PlayerSpaceshipMarker>>()?;
    let mut players = players.iter(world);
    let player = players.next()?;
    players.next().is_none().then_some(player)
}

/// The live entity of the subject.
fn the_subject(world: &World) -> Option<Entity> {
    let subject = world.get_resource::<Subject>()?;
    world
        .try_query_filtered::<(Entity, &EntityId), With<PlanetMarker>>()?
        .iter(world)
        .find_map(|(entity, id)| (id.0 == subject.id).then_some(entity))
}

/// Find the subject and write the ship's pose in front of it, at rest.
fn stand_before_the_subject(world: &mut World) {
    let subject = nearest_gas_giant(world.resource::<WorldConfig<NovaLayeredWorld>>());
    info!(
        "gas giant: '{}' ({}), {:.0} m radius, {:.0} km from the origin",
        subject.name,
        subject.id,
        subject.radius.0,
        subject.position.length().0 / 1_000.0
    );
    let bearing = BEARING.normalize();
    let at = Meters3(subject.position.0 + bearing * subject.radius.0 * STANDOFF_RADII).to_engine();
    let turn = Transform::default().looking_to(-bearing, Vec3::Y).rotation
        * Quat::from_euler(EulerRot::YXZ, -NOSE_RIGHT, -NOSE_BELOW, 0.0);
    world.insert_resource(subject);
    // The flight computer turns the hull to the look, so both take the turn.
    set_look_rotation(world, turn);

    let player = the_player(world).expect("gas giant: exactly one player ship");
    let mut ship = world.entity_mut(player);
    let mut transform = ship.get_mut::<Transform>().expect("a ship has a Transform");
    transform.translation = at;
    transform.rotation = turn;
    ship.get_mut::<Position>().expect("a ship has a Position").0 = at;
    ship.get_mut::<Rotation>().expect("a ship has a Rotation").0 = turn;
    ship.get_mut::<LinearVelocity>()
        .expect("a ship has a LinearVelocity")
        .0 = Vec3::ZERO;
    ship.get_mut::<AngularVelocity>()
        .expect("a ship has an AngularVelocity")
        .0 = Vec3::ZERO;
}

/// The whole window is live round the ship.
fn window_is_live(world: &World) -> bool {
    world
        .try_query_filtered::<(), With<SectorRoot>>()
        .is_some_and(|mut roots| roots.iter(world).count() == LIVE_SECTORS)
}

/// The seed field reads [`WORLD_SEED`].
fn seed_is_typed() -> Arc<Predicate> {
    Arc::new(|world: &World| {
        world
            .try_query::<(&Name, &TextFieldValue)>()
            .is_some_and(|mut fields| {
                fields.iter(world).any(|(field, text)| {
                    field.as_str() == SEED_FIELD && text.0 == WORLD_SEED.to_string()
                })
            })
    })
}

/// Move the pointer to the seed field's right edge.
fn move_to_seed_field_edge(world: &mut World) {
    let rect = ui_node_rect(world, SEED_FIELD)
        .unwrap_or_else(|| panic!("gas giant: the seed field '{SEED_FIELD}' is not laid out"));
    move_cursor(Vec2::new(rect.max.x - 2.0, rect.center().y))(world);
}

/// New Game on the seed, undock, stand before the gas giant, shoot.
fn gas_giant_script() -> nova_protocol::nova_debug::harness::AutopilotPlugin<GameStates> {
    nova_protocol::nova_debug::harness::AutopilotPlugin::<GameStates>::new()
        .step("reach the main menu")
        .until(ui_node_present(NEW_GAME_BUTTON))
        .deadline(SESSION_SECS)
        .add()
        .click_named(
            "click New Game",
            NEW_GAME_BUTTON,
            ui_node_present(WORLD_NEXT_BUTTON),
            BEAT_DEADLINE_SECS,
        )
        .step("move to the seed field's right edge")
        .on_enter(move_to_seed_field_edge)
        .until(frames(1))
        .add()
        .step("click the seed field to place the caret")
        .on_enter(press_mouse(MouseButton::Left))
        .until(pointer_pressed())
        .deadline(BEAT_DEADLINE_SECS)
        .add()
        .step("release and let the caret land")
        .on_enter(release_mouse(MouseButton::Left))
        .until(pointer_released())
        .deadline(BEAT_DEADLINE_SECS)
        .add()
        .step("clear the pre-filled seed")
        .on_enter(|world: &mut World| {
            press_edit_key(Key::End)(world);
            for _ in 0..SEED_DIGITS_MAX {
                press_edit_key(Key::Backspace)(world);
            }
        })
        .until(frames(1))
        .add()
        .step("type the seed")
        .on_enter(type_text(WORLD_SEED.to_string()))
        .until(seed_is_typed())
        .deadline(BEAT_DEADLINE_SECS)
        .add()
        .step("the seed is drawn")
        .until(world_seed_drawn())
        .deadline(BEAT_DEADLINE_SECS)
        .add()
        .click_named(
            "click Next",
            WORLD_NEXT_BUTTON,
            ui_node_present(CREATE_WORLD_BUTTON),
            BEAT_DEADLINE_SECS,
        )
        .click_named(
            "click Create",
            CREATE_WORLD_BUTTON,
            state_is(GameStates::Playing),
            SESSION_SECS,
        )
        .step("the start docks the player at its starting station")
        .until(Arc::new(|world: &World| {
            window_is_live(world)
                && the_player(world).is_some_and(|ship| world.get::<DockedShip>(ship).is_some())
        }))
        .deadline(SESSION_SECS)
        .add()
        .step("undock")
        .on_enter(|world: &mut World| {
            hide_dev_overlays(world);
            hide_status_bar(world);
            let entity = the_player(world).expect("gas giant: exactly one player ship");
            world.trigger(DockingReleaseRequest { entity });
        })
        .until(Arc::new(|world: &World| {
            the_player(world).is_some_and(|ship| world.get::<DockedShip>(ship).is_none())
        }))
        .deadline(BEAT_DEADLINE_SECS)
        .add()
        .step("stand before the gas giant until the world streams it in")
        .on_enter(stand_before_the_subject)
        .until(Arc::new(|world: &World| {
            the_subject(world).is_some() && window_is_live(world)
        }))
        .deadline(SESSION_SECS)
        .add()
        .step("settle the view")
        .on_enter(|_: &mut World| info!("gas giant: the world streamed it in"))
        .until(and(frames(SETTLE_FRAMES), elapsed(2.0)))
        .add()
        .step("shoot it")
        .on_enter(|world: &mut World| shoot(world, SHOT_FILE))
        .until(shot_written(SHOT_FILE))
        .deadline(SHOT_DEADLINE_SECS)
        .add()
}
