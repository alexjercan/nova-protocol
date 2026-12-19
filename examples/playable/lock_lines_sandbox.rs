//! lock_lines_sandbox: read the lock lines on the target inset: a combat
//! lock on a hostile ship, then a travel lock on a station, then the GOTO
//! that flies to it.
//!
//! The player's hull is the tender from `shared/docking_pair.rs`. It starts
//! in a void with a hostile and a station ahead. THE HOSTILE'S DAMAGE IS
//! DISCLOSED FIXTURE STATE:
//!
//! | What | Fixture |
//! | - | - |
//! | `RAIDER` | a tender hull, Enemy, nobody at its helm, 1.5 km ahead |
//! | `RAIDER` sections | at 60 % of their max integrity, so the hull bar reads part full |
//! | `DEPOT` | the shipped waystation, Neutral, 3 km ahead and to the right |
//!
//! What to do, watching the two lines at the bottom left of the target
//! inset:
//!
//! 1. hold the right mouse button to raise the weapons and hold Ctrl on the
//!    raider: line 1 reads `RAIDER  ENEMY` with the hull bar, line 2 the
//!    range and the closing speed;
//! 2. tap Ctrl to drop the combat lock, let the weapons down, and hold Ctrl on
//!    the depot: line 1 reads `DEPOT  STATION`, line 2 the range and no timer;
//! 3. press G: the GOTO flies to the depot and line 2 adds `ETA`.
//!
//! The diagnostics layer (F3) is on at start: the lock lines as the HUD
//! holds them.
//!
//! ```text
//! nix develop --command cargo run --example lock_lines_sandbox --features debug
//! ```
//!
//! No deadline ends the run unless `NOVA_AUTOPILOT=1` is set. Then a smoke
//! walk writes the combat lock the way the radar picker commits one, writes
//! the travel lock, presses the GOTO key, and asserts the lock lines in each
//! state. No torpedo flies here, so the combat lock shows no TTI.
//! `NOVA_CAPTURE=1` shoots each state in the phosphor and the hardware theme
//! as `locklines-<state>-<theme>.png`.

#[path = "shared/docking_pair.rs"]
#[expect(dead_code, reason = "the sandbox flies the tender and never the spar")]
mod docking_pair;
#[path = "../shared/waystation.rs"]
mod waystation;

use bevy::prelude::*;
use diagnostics::{DiagnosticsPanel, DiagnosticsSystems};
use nova_protocol::{nova_debug::diagnostics, prelude::*};

/// The hostile's park, meters: dead ahead, inside a combat lock's reach.
const RAIDER_POSITION: Meters3 = Meters3::new(0.0, 0.0, -1_500.0);
/// The hostile's scenario id and name.
const RAIDER_ID: &str = "base/raider";
const RAIDER_NAME: &str = "RAIDER";
/// The share of max integrity each hostile section keeps.
const RAIDER_HULL_SHARE: f32 = 0.6;
/// The station's park, meters: far enough that a GOTO to it flies a while.
const DEPOT_POSITION: Meters3 = Meters3::new(900.0, 0.0, -3_000.0);
/// The station's scenario id and name.
const DEPOT_ID: &str = "depot";
const DEPOT_NAME: &str = "DEPOT";
/// The player's ship name.
const PLAYER_NAME: &str = "Tender";
/// The scenario id of the hull the player flies.
const PLAYER_ID: &str = "player_spaceship";

/// The intro line.
const INTRO: &str =
    "Watch the inset's lock lines: raise (RMB) and lock the raider (Ctrl), tap Ctrl, lock the depot, GOTO (G).";

fn main() -> bevy::app::AppExit {
    let mut app = AppBuilder::new()
        .with_game_plugins(lock_lines_plugin)
        .build();
    app.add_plugins(diagnostics::DiagnosticsHintPlugin::new(INTRO));
    app.add_systems(
        PostUpdate,
        draw_the_lines
            .in_set(DiagnosticsSystems)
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

fn lock_lines_plugin(app: &mut App) {
    app.init_resource::<Staging>();
    app.add_systems(OnEnter(GameAssetsStates::Loaded), load_the_void);
    app.add_systems(
        Update,
        stage_the_damage.run_if(in_state(GameStates::Playing)),
    );
}

/// A ship scenario object `id` named `name` at `position`.
fn ship(id: &str, name: &str, position: Meters3, ship: SpaceshipConfig) -> ScenarioObjectConfig {
    ScenarioObjectConfig {
        base: BaseScenarioObjectConfig {
            id: id.to_string(),
            name: name.to_string(),
            position,
            rotation: Quat::IDENTITY,
        },
        kind: ScenarioObjectKind::Spaceship(ship),
    }
}

/// The depot: the shipped waystation, living and Neutral.
fn depot() -> ScenarioObjectConfig {
    ScenarioObjectConfig {
        base: BaseScenarioObjectConfig {
            id: DEPOT_ID.to_string(),
            name: DEPOT_NAME.to_string(),
            position: DEPOT_POSITION,
            rotation: Quat::IDENTITY,
        },
        kind: ScenarioObjectKind::Station(StationConfig {
            look: ShipLook::default(),
            market: None,
            design: StationDesignSource::Prototype("base/block_waystation".into()),
            advancement: waystation::ADVANCEMENT,
            inventory: waystation::stock(),
            credits: waystation::CREDITS,
            allegiance: Allegiance::Neutral,
            derelict: false,
            initial_velocity: MetersPerSecond3::ZERO,
        }),
    }
}

fn load_the_void(mut commands: Commands, game_assets: Res<GameAssets>) {
    let player = ship(
        PLAYER_ID,
        PLAYER_NAME,
        Meters3::ZERO,
        SpaceshipConfig {
            controller: SpaceshipController::Player(PlayerControllerConfig::default()),
            look: ShipLook::styled("base/industrial"),
            design: ShipDesignSource::Inline(docking_pair::tender()),
            ..default()
        },
    );
    let raider = ship(
        RAIDER_ID,
        RAIDER_NAME,
        RAIDER_POSITION,
        SpaceshipConfig {
            controller: SpaceshipController::None,
            look: ShipLook::styled("base/industrial"),
            design: ShipDesignSource::Inline(docking_pair::tender()),
            allegiance: Some(Allegiance::Enemy),
            ..default()
        },
    );
    let mut actions: Vec<EventActionConfig> = [player, raider, depot()]
        .into_iter()
        .map(EventActionConfig::SpawnScenarioObject)
        .collect();
    for (index, at) in [Meters3::ZERO, RAIDER_POSITION, DEPOT_POSITION]
        .into_iter()
        .enumerate()
    {
        actions.extend(ThreePointRig::around(&format!("rig_{index}"), at, 1.0).actions());
    }
    commands.trigger(LoadScenario::strict(ScenarioConfig {
        description: "Lock Lines Sandbox".to_string(),
        events: vec![ScenarioEventConfig {
            label: None,
            position: None,
            name: EventConfig::OnStart,
            once: None,
            filters: vec![],
            actions,
        }],
        ..ScenarioConfig::new(
            "lock_lines_sandbox".to_string(),
            "Lock Lines Sandbox".to_string(),
            game_assets.cubemap.clone().into(),
            ScenarioWorldType::void(&InterfaceFeatureType::VOID_WORLD),
        )
    }));
}

/// What the staging has done: `damaged` stops the damage once it landed.
#[derive(Resource, Default)]
struct Staging {
    damaged: bool,
}

/// The ship root with scenario id `id`, once it has spawned.
fn ship_root(world: &World, id: &str) -> Option<Entity> {
    world
        .try_query_filtered::<(Entity, &EntityId), With<SpaceshipRootMarker>>()
        .and_then(|mut query| {
            query
                .iter(world)
                .find(|(_, found)| found.0 == id)
                .map(|(entity, _)| entity)
        })
}

/// Hurt every hostile section, once, as soon as they carry their health.
fn stage_the_damage(world: &mut World) {
    if world.resource::<Staging>().damaged {
        return;
    }
    let Some(raider) = ship_root(world, RAIDER_ID) else {
        return;
    };
    let mut sections = world.query_filtered::<(Entity, &ChildOf), With<SectionMarker>>();
    let sections: Vec<Entity> = sections
        .iter(world)
        .filter(|(_, child)| child.parent() == raider)
        .map(|(entity, _)| entity)
        .collect();
    if sections.is_empty()
        || sections
            .iter()
            .any(|section| world.get::<Health>(*section).is_none())
    {
        return;
    }
    for section in sections {
        let mut health = world
            .get_mut::<Health>(section)
            .expect("lock_lines_sandbox: a section carries its health");
        health.current = health.max * RAIDER_HULL_SHARE;
    }
    world.resource_mut::<Staging>().damaged = true;
    info!("lock_lines_sandbox: hurt the raider to {RAIDER_HULL_SHARE}");
}

/// The panel: the lock lines as the HUD holds them.
fn draw_the_lines(mut panel: ResMut<DiagnosticsPanel>, q_slab: Query<&TargetInsetLockLines>) {
    let Some(slab) = q_slab.iter().next() else {
        return;
    };
    match &slab.0 {
        Some(lines) => {
            panel.line(format!(
                "Line 1: {:?} {} {}{}",
                lines.slot,
                lines.name,
                lines.status.map_or("-", LockStatusType::word),
                lines
                    .hull
                    .map(|hull| format!(", hull {:.0} %", hull * 100.0))
                    .unwrap_or_default()
            ));
            panel.line(format!(
                "Line 2: {} {} {}",
                lines.range,
                lines.closing.as_deref().unwrap_or("-"),
                lines
                    .timer
                    .map(|timer| format!("{} {}", timer.label(), timer.value()))
                    .unwrap_or_default()
            ));
        }
        None => panel.line("Lock lines: none"),
    }
    panel.hint("RMB", "raise the weapons: a combat lock");
    panel.hint("Ctrl", "hold on a target to lock it, tap to drop it");
    panel.hint("G", "GOTO");
}

mod smoke {
    use std::sync::Arc;

    use nova_protocol::nova_debug::harness::{AutopilotPlugin, Predicate, SHOT_DEADLINE_SECS};
    use nova_ui::theme::{ActiveUiTheme, SelectedUiTheme, HARDWARE_THEME_ID, PHOSPHOR_THEME_ID};

    use super::*;

    /// Seconds the walk gives the void to load and the damage to land.
    const LOAD_SECS: f32 = 120.0;
    /// Seconds any later beat may stall before the walk fails it.
    const BEAT_SECS: f32 = 120.0;
    /// Frames a state or a theme gets to settle before a shot.
    const SETTLE_FRAMES: u32 = 10;
    /// Frames a lock gets before the next press.
    const LOCK_FRAMES: u32 = 5;
    /// The themes each state is shot in, by id and file tag.
    const THEMES: [(&str, &str); 2] = [
        (PHOSPHOR_THEME_ID, "phosphor"),
        (HARDWARE_THEME_ID, "hardware"),
    ];

    fn when(check: impl Fn(&World) -> bool + Send + Sync + 'static) -> Arc<Predicate> {
        Arc::new(check)
    }

    /// The lock lines the inset shows, once the HUD is up.
    fn lines(world: &World) -> Option<LockLines> {
        world
            .try_query::<&TargetInsetLockLines>()
            .and_then(|mut query| query.iter(world).next().and_then(|slab| slab.0.clone()))
    }

    fn player(world: &World) -> Option<Entity> {
        world
            .try_query_filtered::<Entity, With<PlayerSpaceshipMarker>>()
            .and_then(|mut query| query.iter(world).next())
    }

    fn depot(world: &World) -> Option<Entity> {
        world
            .try_query_filtered::<(Entity, &EntityId), With<StationMarker>>()
            .and_then(|mut query| {
                query
                    .iter(world)
                    .find(|(_, found)| found.0 == DEPOT_ID)
                    .map(|(entity, _)| entity)
            })
    }

    /// Assert the lock lines for `what` with `check`, and log them.
    fn assert_lines(world: &mut World, what: &str, check: impl Fn(&LockLines) -> bool) {
        let shown = lines(world).expect("lock_lines_sandbox: the inset shows lock lines");
        assert!(
            check(&shown),
            "lock_lines_sandbox: the {what} lines read {shown:?}"
        );
        info!("lock_lines_sandbox: PASS the {what} lines read {shown:?}");
    }

    /// Assert the painted part `which` reads `want` and is shown.
    fn assert_part(world: &mut World, which: TargetInsetLockPartType, want: &str) {
        let mut parts = world.query::<(&TargetInsetLockPartType, &Text, &Node)>();
        let (text, display) = parts
            .iter(world)
            .find(|(part, ..)| **part == which)
            .map(|(_, text, node)| (text.0.clone(), node.display))
            .unwrap_or_else(|| panic!("lock_lines_sandbox: the {which:?} part exists"));
        assert!(
            text == want && display != Display::None,
            "lock_lines_sandbox: the {which:?} part reads {text:?} ({display:?}), not {want:?}"
        );
    }

    /// Shoot the inset in `state` in both themes, then go back to phosphor.
    fn shoot_both(
        script: AutopilotPlugin<GameStates>,
        state: &'static str,
    ) -> AutopilotPlugin<GameStates> {
        let mut script = script;
        for (theme, tag) in THEMES {
            let shot = format!("locklines-{state}-{tag}.png");
            let written = shot.clone();
            script = script
                .step(format!("lock lines sandbox: switch to {tag} for {state}"))
                .on_enter(move |world: &mut World| {
                    world.resource_mut::<SelectedUiTheme>().0 = theme.to_string();
                })
                .until(when(move |world| {
                    world.resource::<ActiveUiTheme>().id() == theme
                }))
                .deadline(BEAT_SECS)
                .add()
                .step(format!("lock lines sandbox: settle {tag} for {state}"))
                .until(frames(SETTLE_FRAMES))
                .add()
                .step(format!("lock lines sandbox: shoot {shot}"))
                .on_enter(move |world: &mut World| shoot(world, &shot))
                .until(shot_written(written))
                .deadline(SHOT_DEADLINE_SECS)
                .add();
        }
        script
            .step(format!(
                "lock lines sandbox: back to phosphor after {state}"
            ))
            .on_enter(|world: &mut World| {
                world.resource_mut::<SelectedUiTheme>().0 = PHOSPHOR_THEME_ID.to_string();
            })
            .until(when(|world| {
                world.resource::<ActiveUiTheme>().id() == PHOSPHOR_THEME_ID
            }))
            .deadline(BEAT_SECS)
            .add()
    }

    /// The smoke walk. Inert unless `NOVA_AUTOPILOT` is set.
    pub(super) fn script() -> AutopilotPlugin<GameStates> {
        let script = AutopilotPlugin::<GameStates>::new()
            .step("lock lines sandbox: load the void and stage the damage")
            .enter(GameStates::Loading)
            .until(when(|world| {
                world
                    .get_resource::<Staging>()
                    .is_some_and(|staging| staging.damaged)
                    && player(world).is_some()
                    && depot(world).is_some()
            }))
            .deadline(LOAD_SECS)
            .add()
            .step("lock lines sandbox: lock the raider")
            .on_enter(|world: &mut World| {
                let (Some(player), Some(raider)) = (player(world), ship_root(world, RAIDER_ID))
                else {
                    panic!("lock_lines_sandbox: the player and the raider stand");
                };
                world.entity_mut(player).insert(CombatLock(Some(raider)));
            })
            .until(when(|world| {
                lines(world).is_some_and(|lines| {
                    lines.slot == InsetSlotType::Combat
                        && lines.hull.is_some_and(|hull| hull < 0.99)
                })
            }))
            .deadline(BEAT_SECS)
            .add()
            .step("lock lines sandbox: settle the combat lock")
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("lock lines sandbox: check the combat lines")
            .on_enter(|world: &mut World| {
                assert_lines(world, "combat", |lines| {
                    lines.name == RAIDER_NAME
                        && lines.status == Some(LockStatusType::Hostility(HostilityType::Hostile))
                        && lines
                            .hull
                            .is_some_and(|hull| (hull - RAIDER_HULL_SHARE).abs() < 0.05)
                        && lines.range.ends_with("km")
                        && lines.closing.is_some()
                        && lines.timer.is_none()
                });
                assert_part(world, TargetInsetLockPartType::Name, RAIDER_NAME);
                assert_part(world, TargetInsetLockPartType::Status, "ENEMY");
            })
            .add();
        let script = shoot_both(script, "combat")
            .step("lock lines sandbox: drop the raider, lock the depot")
            .on_enter(|world: &mut World| {
                let (Some(player), Some(depot)) = (player(world), depot(world)) else {
                    panic!("lock_lines_sandbox: the player and the depot stand");
                };
                world
                    .entity_mut(player)
                    .insert((CombatLock(None), TravelLock(Some(depot))));
            })
            .until(when(|world| {
                lines(world).is_some_and(|lines| lines.slot == InsetSlotType::Travel)
            }))
            .deadline(BEAT_SECS)
            .add()
            .step("lock lines sandbox: settle the travel lock")
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("lock lines sandbox: check the travel lines")
            .on_enter(|world: &mut World| {
                assert_lines(world, "travel", |lines| {
                    lines.name == DEPOT_NAME
                        && lines.status == Some(LockStatusType::Station)
                        && lines.hull.is_none()
                        && lines.timer.is_none()
                });
                assert_part(world, TargetInsetLockPartType::Status, "STATION");
            })
            .add();
        let script = shoot_both(script, "travel")
            .step("lock lines sandbox: let the lock settle before GOTO")
            .until(frames(LOCK_FRAMES))
            .add()
            .step("lock lines sandbox: press GOTO")
            .on_enter(press_action("autopilot_goto"))
            .until(frames(1))
            .add()
            .step("lock lines sandbox: release GOTO and wait for the arrival")
            .on_enter(release_action("autopilot_goto"))
            .until(when(|world| {
                lines(world).is_some_and(|lines| matches!(lines.timer, Some(LockTimerType::Eta(_))))
            }))
            .deadline(BEAT_SECS)
            .add()
            .step("lock lines sandbox: settle the GOTO")
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("lock lines sandbox: check the GOTO lines")
            .on_enter(|world: &mut World| {
                assert_lines(world, "goto", |lines| {
                    lines.name == DEPOT_NAME
                        && matches!(lines.timer, Some(LockTimerType::Eta(seconds)) if seconds > 0.0)
                });
                assert_part(world, TargetInsetLockPartType::TimerLabel, "ETA");
                // The GOTO flies on while two shots take seconds on a
                // software GPU, so the clock holds for both shots.
                world.resource_mut::<Time<Virtual>>().pause();
            })
            .add();
        shoot_both(script, "goto")
    }
}
