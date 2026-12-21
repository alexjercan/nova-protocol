//! start_hull_showroom: the six start hulls, one at a time, up close.
//!
//! Each start hull wears its own style: a palette and a greeble kit. This
//! example stands one hull alone under the photo rig, on the game's own
//! skybox, clad and dressed by the game's own spawn path, so what you see is
//! what the hull looks like in a scene.
//!
//! What to try:
//!
//! 1. `1` to `6` stand a start hull, `N` stands the next one, `L` stands all
//!    six at once;
//! 2. fly round the hull (WASD, mouse) and look at it from bow, stern, flank
//!    and above;
//! 3. step through all six and compare the hull colours and the pieces.
//!
//! ```text
//! nix develop --command cargo run --example start_hull_showroom --features debug
//! nix develop --command cargo run --example start_hull_showroom --features debug -- --ship base/raider
//! ```
//!
//! The diagnostics (`F3`) name the hull on stage, the style it wears and the
//! count of greeble pieces on it; `1-6`, `N` and `L` are hinted.
//!
//! Under `NOVA_AUTOPILOT=1` a smoke walk stands each hull in turn, checks
//! that it carries greeble pieces and that the six hulls wear six styles, and
//! shoots `start-hull-<name>.png` with `NOVA_CAPTURE=1`. It ends on the
//! lineup: all six at once, three over three in `1` to `6` order, square to
//! one eye, checked again and shot as `start-hull-lineup.png`. Unset, no walk
//! and no deadline run.

#[path = "../screenshots/shared/kit.rs"]
mod kit;

use bevy::prelude::*;
use clap::Parser;
use diagnostics::{DiagnosticsPanel, DiagnosticsSystems};
use nova_protocol::{nova_debug::diagnostics, prelude::*};

#[derive(Parser)]
#[command(name = "start_hull_showroom")]
#[command(version = "1.0.0")]
#[command(about = "The six start hulls, one at a time, up close", long_about = None)]
struct Cli {
    /// The start hull to stand first.
    #[arg(long, default_value = "base/mining_tug")]
    ship: String,
}

/// The start hulls, in the order the keys `1` to `6` pick them, each with
/// the scale of its eye offset.
const HULLS: [(&str, f32); 6] = [
    ("base/mining_tug", 1.0),
    ("base/salvage_hauler", 1.0),
    ("base/light_freighter", 1.0),
    ("base/interceptor", 0.9),
    ("base/raider", 0.9),
    ("base/patrol_picket", 0.8),
];

/// The keys that pick a hull, in [`HULLS`] order.
const PICK_KEYS: [KeyCode; 6] = [
    KeyCode::Digit1,
    KeyCode::Digit2,
    KeyCode::Digit3,
    KeyCode::Digit4,
    KeyCode::Digit5,
    KeyCode::Digit6,
];

/// The eye's offset from the hull: above the port bow, as in
/// `screenshot_base_fleet`.
const EYE: Meters3 = Meters3::new(-110.0, 55.0, -95.0);

/// The lineup's column pitch across the eye's view, in meters.
const LINEUP_COLUMN: f32 = 140.0;

/// The lineup's row pitch up the eye's view, in meters.
const LINEUP_ROW: f32 = 100.0;

/// The eye's distance from the lineup's middle, in meters.
const LINEUP_DISTANCE: f32 = 330.0;

/// The lineup's columns.
const LINEUP_COLUMNS: usize = 3;

/// Whether all six hulls stand at once.
#[derive(Resource, Default, Clone, Copy)]
struct Lineup(bool);

/// The eye's unit view direction, from the eye to the hull.
fn view_direction() -> Vec3 {
    -EYE.0.normalize()
}

/// Where hull `index` of [`HULLS`] stands in the lineup: its cell of a grid
/// square to the eye, centred on the origin.
fn lineup_position(index: usize) -> Meters3 {
    let view = view_direction();
    let right = view.cross(Vec3::Y).normalize();
    let up = right.cross(view);
    let rows = HULLS.len().div_ceil(LINEUP_COLUMNS);
    let column = (index % LINEUP_COLUMNS) as f32 - (LINEUP_COLUMNS as f32 - 1.0) * 0.5;
    let row = (rows as f32 - 1.0) * 0.5 - (index / LINEUP_COLUMNS) as f32;
    Meters3(right * column * LINEUP_COLUMN + up * row * LINEUP_ROW)
}

fn main() -> bevy::app::AppExit {
    let cli = Cli::parse();
    let start = HULLS
        .iter()
        .position(|(id, _)| *id == cli.ship)
        .unwrap_or_else(|| panic!("start_hull_showroom: '{}' is not a start hull", cli.ship));

    let mut app = AppBuilder::new()
        .with_game_plugins(move |app: &mut App| {
            app.insert_resource(Focus(start));
            app.init_resource::<Staged>();
            app.init_resource::<Lineup>();
            app.add_systems(OnEnter(GameAssetsStates::Loaded), load_hull);
            app.add_systems(
                Update,
                (
                    pick_hull_on_key.run_if(in_state(GameStates::Playing)),
                    frame_new_camera,
                    read_the_stage,
                ),
            );
        })
        .build();
    app.add_plugins(diagnostics::DiagnosticsHintPlugin::new(
        "the six start hulls, one at a time",
    ));
    app.add_systems(
        PostUpdate,
        fill_the_panel
            .in_set(DiagnosticsSystems)
            .run_if(in_state(GameStates::Playing)),
    );
    // Nothing flies the hull; a still hull stays in the frame.
    app.add_systems(Update, freeze_bodies);
    if std::env::var_os("NOVA_AUTOPILOT").is_some() {
        app.insert_resource(bevy::ecs::error::FallbackErrorHandler(
            bevy::ecs::error::panic,
        ));
        app.add_systems(Startup, force_capture_resolution);
    }
    app.add_plugins(smoke::script());

    app.run()
}

/// The index into [`HULLS`] of the hull on stage.
#[derive(Resource, Clone, Copy)]
struct Focus(usize);

/// What stands on the stage this frame.
#[derive(Resource, Default)]
struct Staged {
    /// The index into [`HULLS`] of the hull whose root is up.
    hull: Option<usize>,
    /// The id of the style the hull wears.
    style: String,
    /// How many greeble pieces are spawned.
    pieces: usize,
}

/// The scenario object id of hull `id`. The design id's `/` becomes `_`:
/// authored object ids may not hold `/`, which only minted ids carry.
fn stage_id(id: &str) -> String {
    format!("hull_{}", id.replace('/', "_"))
}

/// The spawn of start hull `id` at `position`, in the style New Game
/// dresses it in.
fn hull_action(
    id: &str,
    position: Meters3,
    ships: &GameShipDesigns,
    roles: &GameStartRoles,
) -> EventActionConfig {
    // A catalog hull carries no style; the start role that flies it names
    // the one New Game dresses it in.
    let style = roles
        .0
        .iter()
        .find(|role| role.hull.to_string() == id)
        .map(|role| role.style.clone())
        .unwrap_or_else(|| panic!("start_hull_showroom: no start role flies '{id}'"));
    EventActionConfig::SpawnScenarioObject(ScenarioObjectConfig {
        base: BaseScenarioObjectConfig {
            id: stage_id(id),
            name: id.to_string(),
            position,
            rotation: Quat::IDENTITY,
        },
        kind: ScenarioObjectKind::Spaceship(SpaceshipConfig {
            controller: SpaceshipController::None,
            allegiance: Some(Allegiance::Neutral),
            design: ShipDesignSource::Inline(kit::catalog_ship(ships, id)),
            look: ShipLook {
                style: Some(style),
                ..default()
            },
            ..default()
        }),
    })
}

/// Stand the focused hull, or the whole lineup, once the assets are in.
fn load_hull(
    mut commands: Commands,
    focus: Res<Focus>,
    lineup: Res<Lineup>,
    game_assets: Res<GameAssets>,
    ships: Res<GameShipDesigns>,
    roles: Res<GameStartRoles>,
) {
    let (hulls, description): (Vec<EventActionConfig>, &str) = if lineup.0 {
        (
            HULLS
                .iter()
                .enumerate()
                .map(|(index, (id, _))| hull_action(id, lineup_position(index), &ships, &roles))
                .collect(),
            "The six start hulls, three over three, under the photo rig.",
        )
    } else {
        let (id, _) = HULLS[focus.0];
        (
            vec![hull_action(id, Meters3::ZERO, &ships, &roles)],
            "One start hull, alone, under the photo rig.",
        )
    };
    let rig = ThreePointRig::around("photo", Meters3::ZERO, 1.0).actions();
    commands.trigger(LoadScenario::strict(ScenarioConfig {
        description: description.to_string(),
        events: vec![ScenarioEventConfig {
            label: None,
            position: None,
            name: EventConfig::OnStart,
            once: None,
            filters: vec![],
            actions: hulls.into_iter().chain(rig).collect(),
        }],
        ..ScenarioConfig::new(
            "start_hull_showroom".to_string(),
            "Start Hull Showroom".to_string(),
            game_assets.cubemap.clone().into(),
            ScenarioWorldType::void(&InterfaceFeatureType::VOID_WORLD),
        )
    }));
}

/// `1` to `6` stand that hull; `N` stands the next one; `L` stands all six.
fn pick_hull_on_key(
    keys: Res<ButtonInput<KeyCode>>,
    mut focus: ResMut<Focus>,
    mut lineup: ResMut<Lineup>,
    mut commands: Commands,
) {
    if keys.just_pressed(KeyCode::KeyL) && !lineup.0 {
        lineup.0 = true;
        commands.run_system_cached(load_hull);
        return;
    }
    let picked = PICK_KEYS
        .iter()
        .position(|key| keys.just_pressed(*key))
        .or_else(|| {
            keys.just_pressed(KeyCode::KeyN)
                .then_some((focus.0 + 1) % HULLS.len())
        });
    let Some(picked) = picked.filter(|picked| lineup.0 || *picked != focus.0) else {
        return;
    };
    lineup.0 = false;
    focus.0 = picked;
    commands.run_system_cached(load_hull);
}

/// Stand every new scenario camera off the hull's port bow.
///
/// The free-fly rig reads its pose from the `Transform` when its component is
/// inserted and writes the `Transform` from then on, so the rig component is
/// inserted again after the pose is set.
fn frame_new_camera(
    mut commands: Commands,
    focus: Res<Focus>,
    lineup: Res<Lineup>,
    mut q_camera: Query<
        (Entity, &mut Transform, &WASDCamera),
        (With<ScenarioCameraMarker>, Added<ScenarioCameraMarker>),
    >,
) {
    let eye = if lineup.0 {
        Meters3(-view_direction() * LINEUP_DISTANCE)
    } else {
        EYE * HULLS[focus.0].1
    };
    for (camera, mut transform, rig) in &mut q_camera {
        *transform = Transform::from_translation(eye.to_engine()).looking_at(Vec3::ZERO, Vec3::Y);
        commands.entity(camera).insert(*rig);
    }
}

/// Read which hull is up, the style it wears and its piece count.
fn read_the_stage(
    mut staged: ResMut<Staged>,
    styles: Option<Res<GameStyles>>,
    q_root: Query<(&EntityId, &ShipStyle), With<SpaceshipRootMarker>>,
    q_pieces: Query<(), With<ShipDecorMarker>>,
) {
    let Some(styles) = styles else { return };
    let up = q_root.iter().find_map(|(id, worn)| {
        let hull = HULLS.iter().position(|(hull, _)| stage_id(hull) == id.0)?;
        Some((hull, worn.resolve(&styles)?.style.id.clone()))
    });
    *staged = match up {
        Some((hull, style)) => Staged {
            hull: Some(hull),
            style,
            pieces: q_pieces.iter().count(),
        },
        None => Staged::default(),
    };
}

/// Name the hull, its style and its piece count on the panel, or the lineup.
fn fill_the_panel(
    focus: Res<Focus>,
    lineup: Res<Lineup>,
    staged: Res<Staged>,
    mut panel: ResMut<DiagnosticsPanel>,
) {
    panel.hint("1-6", "pick a hull");
    panel.hint("N", "next hull");
    panel.hint("L", "all six");
    if lineup.0 {
        panel.line("the six start hulls, three over three");
        return;
    }
    let (id, _) = HULLS[focus.0];
    if staged.hull == Some(focus.0) {
        panel.line(format!(
            "hull {id}   style {}   {} pieces",
            staged.style, staged.pieces
        ));
    } else {
        panel.line(format!("hull {id}: waiting for it"));
    }
}

mod smoke {
    use std::sync::Arc;

    use nova_protocol::nova_debug::{
        harness::{hide_dev_overlays, hide_hud, shoot, AutopilotPlugin},
        hud::overlays::DebugOverlays,
    };

    use super::*;

    /// Seconds a hull gets to load and clad on a software GPU.
    const SETUP_SECS: f32 = 300.0;
    /// Seconds a shot gets to land.
    const SHOT_SECS: f32 = 120.0;
    /// Frames the view gets before the check and the shot: the pieces spawn
    /// some frames after the root.
    const SETTLE_FRAMES: u32 = 20;
    /// The name of the panel a scenario load raises while the game plays.
    const LOAD_PANEL: &str = "Scenario Loading Screen";

    /// The style each hull wore when the walk checked it, in [`HULLS`] order.
    #[derive(Resource, Default)]
    struct Worn(Vec<String>);

    fn stand(hull: usize) -> impl Fn(&mut World) + Send + Sync + 'static {
        move |world: &mut World| {
            if world.resource::<Focus>().0 == hull {
                return;
            }
            world.resource_mut::<Focus>().0 = hull;
            world
                .run_system_cached(load_hull)
                .expect("the hull loader runs");
        }
    }

    /// The hull is up with its pieces, and the panel a load raises over the
    /// scene is down again.
    fn staged(hull: usize) -> Arc<dyn Fn(&World) -> bool + Send + Sync> {
        Arc::new(move |world: &World| {
            world
                .get_resource::<Staged>()
                .is_some_and(|staged| staged.hull == Some(hull) && staged.pieces > 0)
                && !ui_node_present(LOAD_PANEL)(world)
        })
    }

    /// What stands: the staged record, each ship root's id and whether it
    /// wears a style, and the loading screen.
    fn describe_the_stage(world: &World) -> String {
        let roots: Vec<String> = world
            .try_query_filtered::<(&EntityId, Has<ShipStyle>), With<SpaceshipRootMarker>>()
            .map(|mut roots| {
                roots
                    .iter(world)
                    .map(|(id, styled)| format!("{}{}", id.0, if styled { " styled" } else { "" }))
                    .collect()
            })
            .unwrap_or_default();
        let pieces = world
            .try_query::<&ShipDecorMarker>()
            .map_or(0, |mut pieces| pieces.iter(world).count());
        format!(
            "staged {:?} {:?}; roots {roots:?}; decor {pieces}; loading {}",
            world.get_resource::<Staged>().map(|staged| staged.hull),
            world.get_resource::<Staged>().map(|staged| staged.pieces),
            ui_node_present(LOAD_PANEL)(world),
        )
    }

    /// The hull `--ship` named is up. `load_hull` reads `GameAssets`, which
    /// exists only after loading, so the walk stands no other hull before
    /// this holds.
    fn first_hull_staged() -> Arc<dyn Fn(&World) -> bool + Send + Sync> {
        Arc::new(|world: &World| {
            world
                .get_resource::<Focus>()
                .is_some_and(|focus| staged(focus.0)(world))
        })
    }

    fn check(hull: usize) -> impl Fn(&mut World) + Send + Sync + 'static {
        move |world: &mut World| {
            let (id, _) = HULLS[hull];
            let staged = world.resource::<Staged>();
            assert_eq!(
                staged.hull,
                Some(hull),
                "start hull showroom: {id} is on stage"
            );
            assert!(
                staged.pieces > 0,
                "start hull showroom: {id} carries greeble pieces"
            );
            let style = staged.style.clone();
            info!(
                "start hull showroom: {id} wears {style}, {} pieces",
                staged.pieces
            );
            world.get_resource_or_init::<Worn>().0.push(style);
            shoot(world, &format!("start-hull-{}.png", local_name(id)));
        }
    }

    /// Six hulls, six styles.
    fn assert_six_styles(world: &mut World) {
        let worn = &world.resource::<Worn>().0;
        let mut distinct = worn.clone();
        distinct.sort();
        distinct.dedup();
        assert_eq!(
            (worn.len(), distinct.len()),
            (HULLS.len(), HULLS.len()),
            "start hull showroom: each start hull wears its own style, got {worn:?}"
        );
        info!("start hull showroom: PASS six hulls, six styles: {worn:?}");
    }

    /// The lineup's shot.
    const LINEUP_SHOT: &str = "start-hull-lineup.png";

    /// Each start hull up in the lineup, in [`HULLS`] order: the style it
    /// wears and the count of greeble pieces under its root. `None` while a
    /// hull or the style catalog is not in.
    fn lineup_hulls(world: &World) -> Option<Vec<(String, usize)>> {
        let styles = world.get_resource::<GameStyles>()?;
        let mut roots = world
            .try_query_filtered::<(Entity, &EntityId, &ShipStyle), With<SpaceshipRootMarker>>()?;
        let mut pieces = world.try_query_filtered::<Entity, With<ShipDecorMarker>>()?;
        let pieces: Vec<Entity> = pieces.iter(world).collect();
        let under = |mut entity: Entity, root: Entity| loop {
            if entity == root {
                return true;
            }
            match world.get::<ChildOf>(entity) {
                Some(parent) => entity = parent.parent(),
                None => return false,
            }
        };
        let up: Vec<_> = roots.iter(world).collect();
        HULLS
            .iter()
            .map(|(id, _)| {
                let (root, _, worn) = up.iter().find(|(_, each, _)| each.0 == stage_id(id))?;
                let style = worn.resolve(styles)?.style.id.clone();
                let count = pieces.iter().filter(|piece| under(**piece, *root)).count();
                Some((style, count))
            })
            .collect()
    }

    /// All six hulls are up with their pieces, and the load panel is down.
    fn lineup_staged() -> Arc<dyn Fn(&World) -> bool + Send + Sync> {
        Arc::new(|world: &World| {
            lineup_hulls(world).is_some_and(|hulls| hulls.iter().all(|(_, pieces)| *pieces > 0))
                && !ui_node_present(LOAD_PANEL)(world)
        })
    }

    /// Each hull carries pieces and the six wear six styles; then the lineup
    /// is shot with every overlay down.
    fn check_and_shoot_the_lineup(world: &mut World) {
        let hulls = lineup_hulls(world).expect("start hull showroom: the lineup is up");
        for ((id, _), (style, pieces)) in HULLS.iter().zip(&hulls) {
            assert!(
                *pieces > 0,
                "start hull showroom: {id} carries greeble pieces"
            );
            info!("start hull showroom: {id} wears {style}, {pieces} pieces");
        }
        world.insert_resource(Worn(hulls.into_iter().map(|(style, _)| style).collect()));
        assert_six_styles(world);
        hide_dev_overlays(world);
        if let Some(mut overlays) = world.get_resource_mut::<DebugOverlays>() {
            overlays.diagnostics = false;
        }
        hide_hud(world);
        shoot(world, LINEUP_SHOT);
    }

    /// Stand all six hulls at once.
    fn stand_the_lineup(world: &mut World) {
        world.resource_mut::<Lineup>().0 = true;
        world
            .run_system_cached(load_hull)
            .expect("the hull loader runs");
    }

    /// The lineup steps: all six up at once, checked, and shot together.
    fn lineup_steps(script: AutopilotPlugin<GameStates>) -> AutopilotPlugin<GameStates> {
        script
            .step("start hull showroom: stand the lineup")
            .on_enter(stand_the_lineup)
            .until(lineup_staged())
            .diagnose(describe_the_stage)
            .deadline(SETUP_SECS)
            .add()
            .step("start hull showroom: settle the lineup")
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("start hull showroom: check and shoot the lineup")
            .on_enter(check_and_shoot_the_lineup)
            .until(shot_written(LINEUP_SHOT))
            .deadline(SHOT_SECS)
            .add()
    }

    /// The smoke walk: each hull stands, carries pieces and is shot; the six
    /// wear six styles; then the lineup.
    pub(super) fn script() -> AutopilotPlugin<GameStates> {
        let mut script = AutopilotPlugin::<GameStates>::new()
            .step("start hull showroom: wait for the first hull")
            .until(first_hull_staged())
            .diagnose(describe_the_stage)
            .deadline(SETUP_SECS)
            .add();
        for (hull, (id, _)) in HULLS.into_iter().enumerate() {
            let shot = format!("start-hull-{}.png", local_name(id));
            script = script
                .step(format!("start hull showroom: stand {id}"))
                .on_enter(stand(hull))
                .until(staged(hull))
                .deadline(SETUP_SECS)
                .add()
                .step(format!("start hull showroom: settle {id}"))
                .until(frames(SETTLE_FRAMES))
                .add()
                .step(format!("start hull showroom: check and shoot {id}"))
                .on_enter(check(hull))
                .until(shot_written(&shot))
                .deadline(SHOT_SECS)
                .add();
        }
        lineup_steps(
            script
                .step("start hull showroom: six styles")
                .on_enter(assert_six_styles)
                .add(),
        )
    }
}

/// The id without its namespace, so a shot keeps one flat file name.
fn local_name(id: &str) -> &str {
    id.rsplit('/').next().unwrap_or(id)
}
