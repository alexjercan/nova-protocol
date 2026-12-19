//! speed_chip_sandbox: fly the speed chip through its states: manual flight
//! with the RCS meter, an autopilot GOTO, a dock a station holds, a helm
//! fault, a running repair, an SOS call, and a hull strip running and held by
//! a full hold.
//!
//! The player's hull is the tender from `shared/docking_pair.rs`. It starts
//! in a void, 400 m off the shipped waystation's collar, with a lootable spar
//! wreck 4 km ahead. THE DAMAGE AND THE HOLD ARE DISCLOSED FIXTURE STATE:
//!
//! | What | Fixture |
//! | - | - |
//! | `bow`, `shoulder_port` | at 40 % of their max integrity |
//! | hold | 6 hull plates |
//! | wreck | the spar, lootable, nobody at its helm, 4 km ahead |
//!
//! The smoke walk also stages two states a hand-played run does not reach
//! here, and says so: a helm fault (the dock marked unmeasurable, as
//! `measure_docked_assemblies` marks a pair it cannot measure) and an SOS
//! call placed half run, with the game clock held for its shots.
//!
//! What to do, watching the chip beside the ship:
//!
//! 1. hold Shift and move the mouse: the RCS meter under the chip drains,
//!    and refills when you let go;
//! 2. hold Ctrl on the wreck to lock it and press G: the chip turns cyan with
//!    an inverted `AP`. Press Z to let go;
//! 3. lock the waystation and dock (D): the chip goes quiet with `DK`, as the
//!    station holds the helm. Press D to undock;
//! 4. press Tab, open the Hull tab and Repair the two hurt plates: close Tab
//!    and the chip shows a plus in a filling ring and `+1`;
//! 5. dock at the wreck, press Tab, and Strip it on the Inventory tab: close
//!    Tab and the chip shows the strip icon. Fill the hold and the icon turns
//!    amber while the strip holds.
//!
//! The diagnostics layer (F3) is on at start: the chip's look, its job and
//! the RCS magazine.
//!
//! ```text
//! nix develop --command cargo run --example speed_chip_sandbox --features debug
//! ```
//!
//! No deadline ends the run unless `NOVA_AUTOPILOT=1` is set. Then a smoke
//! walk flies each state through real input where the game has it (the
//! travel lock and the GOTO key, the dock request, the strip command) and
//! asserts the chip's [`SpeedChipState`] in each. The walk's own fixtures are
//! disclosed in the walk: it holds the RCS magazine 40 % spent for the manual
//! frame, puts two plate jobs on the hull as the Hull pane does, and fills the
//! hold with hull plates to hold the strip. `NOVA_CAPTURE=1` shoots each state
//! in the phosphor and the hardware theme as `speedchip-<state>-<theme>.png`.

#[path = "shared/docking_pair.rs"]
mod docking_pair;
#[path = "shared/open_world_stage.rs"]
mod open_world_stage;
#[path = "shared/station_void.rs"]
mod station_void;

use bevy::prelude::*;
use diagnostics::{DiagnosticsPanel, DiagnosticsSystems};
use nova_protocol::{nova_debug::diagnostics, prelude::*};

/// The waystation's park, meters: 400 m ahead of the tender's bow port.
const STATION_POSITION: Meters3 = Meters3::new(0.0, 0.0, -400.0);
/// The station's scenario id and name.
const STATION_ID: &str = "waystation";
const STATION_NAME: &str = "WAYSTATION";
/// The wreck's park, meters: far enough that a GOTO to it flies for a while.
const WRECK_POSITION: Meters3 = Meters3::new(600.0, 0.0, -4_000.0);
/// The wreck's scenario id.
const WRECK_ID: &str = "wreck";
/// The player's ship name.
const PLAYER_NAME: &str = "Tender";

/// The design ids of the plates the fixture hurts.
const HURT_SECTIONS: [&str; 2] = ["bow", "shoulder_port"];
/// The share of max integrity a hurt section keeps.
const HURT_SHARE: f32 = 0.4;
/// Hull plates in the hold.
const PLATES: u32 = 6;

/// The intro line.
const INTRO: &str =
    "Watch the chip beside the ship: RCS (Shift), GOTO the wreck (G), dock the station (D), repair, strip.";

fn main() -> bevy::app::AppExit {
    let mut app = AppBuilder::new()
        .with_game_plugins(speed_chip_plugin)
        .build();
    app.add_plugins(diagnostics::DiagnosticsHintPlugin::new(INTRO));
    app.add_systems(
        PostUpdate,
        draw_the_chip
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

fn speed_chip_plugin(app: &mut App) {
    app.init_resource::<Staging>();
    app.add_systems(OnEnter(GameAssetsStates::Loaded), load_the_void);
    app.add_systems(
        Update,
        (
            stage_the_damage,
            hold_the_rcs_spent,
            hold_the_helm_fault.before(NovaHudSystems),
        )
            .run_if(in_state(GameStates::Playing)),
    );
}

/// The lootable spar the walk strips.
fn wreck() -> ScenarioObjectConfig {
    ScenarioObjectConfig {
        base: BaseScenarioObjectConfig {
            id: WRECK_ID.to_string(),
            name: "Drifting spar".to_string(),
            position: WRECK_POSITION,
            rotation: Quat::IDENTITY,
        },
        kind: ScenarioObjectKind::Spaceship(SpaceshipConfig {
            controller: SpaceshipController::None,
            look: ShipLook::styled("base/industrial"),
            design: ShipDesignSource::Inline(docking_pair::spar()),
            allegiance: Some(Allegiance::Neutral),
            lootable: true,
            ..default()
        }),
    }
}

fn load_the_void(mut commands: Commands, game_assets: Res<GameAssets>) {
    let player = station_void::player(
        PLAYER_NAME,
        Meters3::ZERO,
        SpaceshipConfig {
            controller: SpaceshipController::Player(PlayerControllerConfig::default()),
            look: ShipLook::styled("base/industrial"),
            design: ShipDesignSource::Inline(docking_pair::tender()),
            inventory: station_void::stock(&[("base/HullPlate", PLATES)]),
            ..default()
        },
    );
    commands.trigger(LoadScenario::strict(station_void::void(
        "speed_chip_sandbox",
        "Speed Chip Sandbox",
        vec![
            station_void::waystation(STATION_ID, STATION_NAME, STATION_POSITION),
            wreck(),
            player,
        ],
        &[
            (Meters3::ZERO, 1.0),
            (STATION_POSITION, 1.0),
            (WRECK_POSITION, 1.0),
        ],
        &game_assets,
    )));
}

/// What the staging has done. `damaged` stops the damage once it landed,
/// so a repair is never undone; `rcs_spent` and `helm_fault` are the walk's
/// holds on the RCS magazine and the dock, off for a hand-played run.
#[derive(Resource, Default)]
struct Staging {
    damaged: bool,
    rcs_spent: bool,
    helm_fault: bool,
}

/// The live section of `player` with design id `id`.
fn section_of(world: &mut World, player: Entity, id: &str) -> Option<Entity> {
    let mut sections = world.query_filtered::<(Entity, &EntityId, &ChildOf), With<SectionMarker>>();
    sections
        .iter(world)
        .find(|(_, found, child)| found.0 == id && child.parent() == player)
        .map(|(entity, ..)| entity)
}

/// Hurt the two plates, once, as soon as the player's sections carry their
/// health.
fn stage_the_damage(world: &mut World) {
    if world.resource::<Staging>().damaged {
        return;
    }
    let Some(player) = station_void::player_root(world) else {
        return;
    };
    let mut targets = Vec::new();
    for id in HURT_SECTIONS {
        match section_of(world, player, id) {
            Some(section) if world.get::<Health>(section).is_some() => targets.push(section),
            _ => return,
        }
    }
    for section in targets {
        let mut health = world
            .get_mut::<Health>(section)
            .expect("speed_chip_sandbox: a section carries its health");
        health.current = health.max * HURT_SHARE;
    }
    world.resource_mut::<Staging>().damaged = true;
    info!("speed_chip_sandbox: hurt {HURT_SECTIONS:?}; the chip sits beside the ship");
}

/// While the walk holds it, keep the player's RCS magazine at least 40 %
/// spent, so the manual frame shows the meter without a refill racing the
/// shot.
fn hold_the_rcs_spent(
    staging: Res<Staging>,
    mut q_player: Query<&mut RcsBudget, With<PlayerSpaceshipMarker>>,
) {
    if !staging.rcs_spent {
        return;
    }
    for mut budget in &mut q_player {
        let floor = budget.capacity * 0.4;
        if budget.spent < floor {
            budget.spent = floor;
        }
    }
}

/// While the walk holds `helm_fault`, mark the player's dock unmeasurable, as
/// the `FixedUpdate` measure pass marks a pair it cannot measure. That pass
/// clears the mark each tick, so this writes it again before the HUD reads.
fn hold_the_helm_fault(
    staging: Res<Staging>,
    q_player: Query<&DockedShip, With<PlayerSpaceshipMarker>>,
    mut q_connections: Query<&mut DockingConnection>,
) {
    if !staging.helm_fault {
        return;
    }
    for docked in &q_player {
        if let Ok(mut connection) = q_connections.get_mut(docked.connection) {
            connection.measurement_fault = true;
        }
    }
}

/// The panel: the chip's look and mark, its job and the RCS magazine.
fn draw_the_chip(
    mut panel: ResMut<DiagnosticsPanel>,
    q_chip: Query<&SpeedChipState, With<SpeedChipUIMarker>>,
    q_player: Query<&RcsBudget, With<PlayerSpaceshipMarker>>,
) {
    let Some(state) = q_chip.iter().next() else {
        return;
    };
    panel.line(format!(
        "Chip: {:?}, mark {}",
        state.look,
        state.look.mark().unwrap_or("none")
    ));
    panel.line(match state.job {
        Some(job) => format!(
            "Job: {:?} {:?}, ring {:.0} %, +{}",
            job.kind,
            job.tone,
            job.ring * 100.0,
            job.more
        ),
        None => "Job: none".to_string(),
    });
    if let Ok(budget) = q_player.single() {
        panel.line(format!(
            "RCS: {:.0} % left, meter {}",
            budget.fraction() * 100.0,
            if state.rcs.is_some() {
                "shown"
            } else {
                "hidden"
            }
        ));
    }
    panel.hint("Shift", "RCS");
    panel.hint("Ctrl", "hold on a target to lock it");
    panel.hint("G", "GOTO");
    panel.hint("D", "dock");
}

mod smoke {
    use std::sync::Arc;

    use nova_protocol::{
        nova_debug::harness::{AutopilotPlugin, Predicate, SHOT_DEADLINE_SECS},
        nova_interface::inventory::HullStripCommand,
    };
    use nova_ui::theme::{
        ActiveUiTheme, SelectedUiTheme, UiColorType, HARDWARE_THEME_ID, PHOSPHOR_THEME_ID,
    };

    use super::*;

    /// Seconds the walk gives the void to load and the damage to land.
    const LOAD_SECS: f32 = 120.0;
    /// Seconds any later beat may stall before the walk fails it.
    const BEAT_SECS: f32 = 120.0;
    /// Frames a state or a theme gets to settle before a shot.
    const SETTLE_FRAMES: u32 = 10;
    /// Frames the travel lock gets before the GOTO press.
    const LOCK_FRAMES: u32 = 5;
    /// The plates each fixture repair job queues.
    const JOB_PLATES: u32 = 2;
    /// The share of its ring a job has filled when it is shot, so the arc
    /// reads against the track.
    const HALF_RING: f32 = 0.45;
    /// The themes each state is shot in, by id and file tag.
    const THEMES: [(&str, &str); 2] = [
        (PHOSPHOR_THEME_ID, "phosphor"),
        (HARDWARE_THEME_ID, "hardware"),
    ];

    fn when(check: impl Fn(&World) -> bool + Send + Sync + 'static) -> Arc<Predicate> {
        Arc::new(check)
    }

    /// The speed chip's state, once the HUD is up.
    fn chip(world: &World) -> Option<SpeedChipState> {
        world
            .try_query_filtered::<&SpeedChipState, With<SpeedChipUIMarker>>()
            .and_then(|mut query| query.iter(world).next().copied())
    }

    /// The scenario object `id`'s ship root.
    fn root(world: &World, id: &str) -> Option<Entity> {
        world
            .try_query_filtered::<(Entity, &EntityId), With<SpaceshipRootMarker>>()
            .and_then(|mut query| {
                query
                    .iter(world)
                    .find(|(_, found)| found.0 == id)
                    .map(|(entity, _)| entity)
            })
    }

    fn player(world: &World) -> Option<Entity> {
        world
            .try_query_filtered::<Entity, With<PlayerSpaceshipMarker>>()
            .and_then(|mut query| query.iter(world).next())
    }

    /// The ship root the player is docked with.
    fn partner(world: &World) -> Option<Entity> {
        let player = player(world)?;
        let connection = world.get::<DockedShip>(player)?.connection;
        let connection = world.get::<DockingConnection>(connection)?;
        Some(if connection.first_ship == player {
            connection.second_ship
        } else {
            connection.first_ship
        })
    }

    /// Whether the player is docked with the scenario object `id`.
    fn docked_with(world: &World, id: &str) -> bool {
        partner(world).is_some_and(|partner| root(world, id) == Some(partner))
    }

    /// Put the player on the berth of `id` and, once the hull stands there,
    /// ask to dock. Called each frame until the dock holds.
    fn dock_with(world: &mut World, id: &str) {
        if docked_with(world, id) {
            return;
        }
        let (Some(player), Some(target)) = (player(world), root(world, id)) else {
            return;
        };
        if open_world_stage::free_ports(world, player).is_empty()
            || open_world_stage::outward_port(world, target).is_none()
        {
            return;
        }
        if open_world_stage::berth(world, player, target) {
            world.trigger(DockingConnectionRequest {
                entity: player,
                target,
            });
        }
    }

    fn undock(world: &mut World) {
        let player = player(world).expect("speed_chip_sandbox: a player");
        world.trigger(DockingReleaseRequest { entity: player });
    }

    /// The fixture plate jobs on the hurt sections, as the Hull pane's
    /// Repair queues them.
    fn queue_the_repairs(world: &mut World) {
        let player = player(world).expect("speed_chip_sandbox: a player");
        let mut jobs = ShipRepairJobs::default();
        for (id, code) in HURT_SECTIONS.into_iter().zip(["HULL-1", "HULL-2"]) {
            let section = section_of(world, player, id)
                .unwrap_or_else(|| panic!("speed_chip_sandbox: {id} is live"));
            let config = world
                .get::<SectionBuildConfig>(section)
                .expect("speed_chip_sandbox: live section has a build config");
            let rule =
                resolve_repair_rule(&config.0.base.id, Some(world.resource::<GameHullRepairs>()));
            jobs.push(RepairJob::plates(
                id.to_string(),
                section,
                code.to_string(),
                JOB_PLATES,
                rule,
            ));
        }
        world.entity_mut(player).insert(jobs);
    }

    /// Place an SOS call half run, as the Hull pane's Call SOS places one,
    /// and hold the game clock so its ring stays put over the shots. Nobody
    /// answers here: the walk cancels it before the clock runs again.
    fn call_an_sos(world: &mut World) {
        let player = player(world).expect("speed_chip_sandbox: a player");
        let mut call = ShipRescueCall::new(
            GeneratedBodyId::new(SectorCoord::ORIGIN, "waystation", 0),
            CivilizationId {
                world_seed: 0,
                node: [0, 0, 0],
            },
            STATION_POSITION,
            Vec::new(),
        );
        call.elapsed_secs = RESCUE_SECS * 0.5;
        world.entity_mut(player).insert(call);
        world.resource_mut::<Time<Virtual>>().pause();
    }

    /// Assert the mark's word is in the theme's inverse ink.
    fn assert_mark_ink(world: &mut World) {
        let ink = world
            .resource::<ActiveUiTheme>()
            .color(UiColorType::TextInverse);
        let mut words = world.query::<(&SpeedChipPartType, &TextColor)>();
        let word = words
            .iter(world)
            .find(|(kind, _)| **kind == SpeedChipPartType::MarkWord)
            .map(|(_, color)| color.0)
            .expect("speed_chip_sandbox: the mark has its word");
        assert_eq!(
            word, ink,
            "speed_chip_sandbox: the mark word wears the inverse ink"
        );
        info!("speed_chip_sandbox: PASS the mark word wears the inverse ink {ink:?}");
    }

    /// Fill the hold with hull plates, so the next section the strip takes
    /// has no room and the strip holds.
    fn fill_the_hold(world: &mut World) {
        let items = world.resource::<GameItems>().clone();
        let player = player(world).expect("speed_chip_sandbox: a player");
        let plate = items
            .design(&ItemDesignId::from("base/HullPlate"))
            .id
            .clone();
        let mut hold = world
            .get_mut::<ShipInventory>(player)
            .expect("speed_chip_sandbox: the player carries a hold");
        let free = hold.free_g(&items) / items.design(&plate).mass_g.max(1);
        hold.add(&items, &plate, free);
    }

    fn strip(world: &World) -> Option<HullStripJob> {
        player(world).and_then(|player| world.get::<HullStripJob>(player).cloned())
    }

    /// Assert the chip's state for `what` with `check`, and log it.
    fn assert_chip(world: &mut World, what: &str, check: impl Fn(&SpeedChipState) -> bool) {
        let state = chip(world).expect("speed_chip_sandbox: the speed chip is up");
        assert!(
            check(&state),
            "speed_chip_sandbox: the {what} chip reads {state:?}"
        );
        info!("speed_chip_sandbox: PASS the {what} chip reads {state:?}");
    }

    /// Shoot the chip in `state` in both themes, then go back to phosphor.
    fn shoot_both(
        script: AutopilotPlugin<GameStates>,
        state: &'static str,
    ) -> AutopilotPlugin<GameStates> {
        let mut script = script;
        for (theme, tag) in THEMES {
            let shot = format!("speedchip-{state}-{tag}.png");
            let written = shot.clone();
            script = script
                .step(format!("speed chip sandbox: switch to {tag} for {state}"))
                .on_enter(move |world: &mut World| {
                    world.resource_mut::<SelectedUiTheme>().0 = theme.to_string();
                })
                .until(when(move |world| {
                    world.resource::<ActiveUiTheme>().id() == theme
                }))
                .deadline(BEAT_SECS)
                .add()
                .step(format!("speed chip sandbox: settle {tag} for {state}"))
                .until(frames(SETTLE_FRAMES))
                .add()
                .step(format!("speed chip sandbox: shoot {shot}"))
                .on_enter(move |world: &mut World| shoot(world, &shot))
                .until(shot_written(written))
                .deadline(SHOT_DEADLINE_SECS)
                .add();
        }
        script
            .step(format!(
                "speed chip sandbox: back to phosphor after {state}"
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
            .step("speed chip sandbox: load the void and stage the damage")
            .enter(GameStates::Loading)
            .until(when(|world| {
                world
                    .get_resource::<Staging>()
                    .is_some_and(|staging| staging.damaged)
                    && chip(world).is_some_and(|state| state.speed.is_some())
                    && root(world, WRECK_ID).is_some()
            }))
            .deadline(LOAD_SECS)
            .add()
            .step("speed chip sandbox: hold the RCS magazine spent")
            .on_enter(|world: &mut World| world.resource_mut::<Staging>().rcs_spent = true)
            .until(when(|world| {
                chip(world).is_some_and(|state| state.rcs.is_some())
            }))
            .deadline(BEAT_SECS)
            .add()
            .step("speed chip sandbox: check the manual chip")
            .on_enter(|world: &mut World| {
                assert_chip(world, "manual", |state| {
                    state.look == SpeedChipLookType::Manual
                        && state.job.is_none()
                        && state.rcs.is_some_and(|left| left <= 0.6 + 1e-3)
                });
            })
            .until(frames(SETTLE_FRAMES))
            .add();
        let script = shoot_both(script, "manual")
            .step("speed chip sandbox: let the RCS magazine refill")
            .on_enter(|world: &mut World| world.resource_mut::<Staging>().rcs_spent = false)
            .until(when(|world| {
                chip(world).is_some_and(|state| state.rcs.is_none())
            }))
            .deadline(BEAT_SECS)
            .add()
            .step("speed chip sandbox: lock the wreck")
            .on_enter(|world: &mut World| {
                let (player, wreck) = (player(world), root(world, WRECK_ID));
                let (Some(player), Some(wreck)) = (player, wreck) else {
                    panic!("speed_chip_sandbox: the player and the wreck stand");
                };
                world.entity_mut(player).insert(TravelLock(Some(wreck)));
            })
            .until(frames(LOCK_FRAMES))
            .add()
            .step("speed chip sandbox: press GOTO")
            .on_enter(press_action("autopilot_goto"))
            .until(frames(1))
            .add()
            .step("speed chip sandbox: release GOTO and fly")
            .on_enter(release_action("autopilot_goto"))
            .until(when(|world| {
                chip(world).is_some_and(|state| state.look == SpeedChipLookType::Autopilot)
            }))
            .deadline(BEAT_SECS)
            .add()
            .step("speed chip sandbox: check the autopilot chip")
            .on_enter(|world: &mut World| {
                assert_chip(world, "autopilot", |state| {
                    state.look == SpeedChipLookType::Autopilot && state.look.mark() == Some("AP")
                });
                assert_mark_ink(world);
            })
            .until(frames(SETTLE_FRAMES))
            .add();
        let script = shoot_both(script, "autopilot")
            .step("speed chip sandbox: press autopilot off")
            .on_enter(press_action("autopilot_off"))
            .until(frames(1))
            .add()
            .step("speed chip sandbox: release autopilot off")
            .on_enter(release_action("autopilot_off"))
            .until(when(|world| {
                chip(world).is_some_and(|state| state.look == SpeedChipLookType::Manual)
            }))
            .deadline(BEAT_SECS)
            .add()
            .step("speed chip sandbox: dock at the waystation")
            .each(|world, _, _| dock_with(world, STATION_ID))
            .until(when(|world| docked_with(world, STATION_ID)))
            .deadline(BEAT_SECS)
            .add()
            .step("speed chip sandbox: settle the dock")
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("speed chip sandbox: check the docked chip")
            .on_enter(|world: &mut World| {
                assert_chip(world, "docked", |state| {
                    state.look == SpeedChipLookType::Docked && state.look.mark() == Some("DK")
                });
            })
            .add();
        let script = shoot_both(script, "docked")
            .step("speed chip sandbox: fault the helm")
            .on_enter(|world: &mut World| world.resource_mut::<Staging>().helm_fault = true)
            .until(when(|world| {
                chip(world).is_some_and(|state| state.look == SpeedChipLookType::HelmFault)
            }))
            .deadline(BEAT_SECS)
            .add()
            .step("speed chip sandbox: check the fault chip")
            .on_enter(|world: &mut World| {
                assert_chip(world, "fault", |state| {
                    state.look == SpeedChipLookType::HelmFault && state.look.mark() == Some("DK")
                });
                assert_mark_ink(world);
            })
            .until(frames(SETTLE_FRAMES))
            .add();
        let script = shoot_both(script, "fault")
            .step("speed chip sandbox: clear the helm fault")
            .on_enter(|world: &mut World| world.resource_mut::<Staging>().helm_fault = false)
            .until(when(|world| {
                chip(world).is_some_and(|state| state.look == SpeedChipLookType::Docked)
            }))
            .deadline(BEAT_SECS)
            .add()
            .step("speed chip sandbox: undock")
            .on_enter(undock)
            .until(when(|world| partner(world).is_none()))
            .deadline(BEAT_SECS)
            .add()
            .step("speed chip sandbox: queue two plate repairs")
            .on_enter(queue_the_repairs)
            .until(when(|world| {
                chip(world).is_some_and(|state| state.job.is_some_and(|job| job.ring >= HALF_RING))
            }))
            .deadline(BEAT_SECS)
            .add()
            .step("speed chip sandbox: check the repair chip")
            .on_enter(|world: &mut World| {
                assert_chip(world, "repair", |state| {
                    state.look == SpeedChipLookType::Manual
                        && state.job.is_some_and(|job| {
                            job.kind == ShipJobType::Repair
                                && job.tone == ShipJobToneType::Plain
                                && job.more == 1
                                && (HALF_RING..0.65).contains(&job.ring)
                        })
                });
                // Plate jobs end within seconds of sim time and a lavapipe
                // shot pair takes longer, so the clock holds for both shots.
                world.resource_mut::<Time<Virtual>>().pause();
            })
            .add();
        let script = shoot_both(script, "repair")
            .step("speed chip sandbox: let the repairs run out")
            .on_enter(|world: &mut World| world.resource_mut::<Time<Virtual>>().unpause())
            .until(when(|world| {
                chip(world).is_some_and(|state| state.job.is_none())
            }))
            .deadline(BEAT_SECS)
            .add()
            .step("speed chip sandbox: call an SOS")
            .on_enter(call_an_sos)
            .until(when(|world| {
                chip(world).is_some_and(|state| state.job.is_some())
            }))
            .deadline(BEAT_SECS)
            .add()
            .step("speed chip sandbox: check the SOS chip")
            .on_enter(|world: &mut World| {
                assert_chip(world, "sos", |state| {
                    state.job.is_some_and(|job| {
                        job.kind == ShipJobType::Rescue
                            && job.tone == ShipJobToneType::Alarm
                            && job.more == 0
                    })
                });
            })
            .until(frames(SETTLE_FRAMES))
            .add();
        let script = shoot_both(script, "sos")
            .step("speed chip sandbox: cancel the SOS")
            .on_enter(|world: &mut World| {
                let player = player(world).expect("speed_chip_sandbox: a player");
                world.entity_mut(player).remove::<ShipRescueCall>();
                world.resource_mut::<Time<Virtual>>().unpause();
            })
            .until(when(|world| {
                chip(world).is_some_and(|state| state.job.is_none())
            }))
            .deadline(BEAT_SECS)
            .add()
            .step("speed chip sandbox: dock at the wreck")
            .each(|world, _, _| dock_with(world, WRECK_ID))
            .until(when(|world| docked_with(world, WRECK_ID)))
            .deadline(BEAT_SECS)
            .add()
            .step("speed chip sandbox: settle the wreck dock")
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("speed chip sandbox: strip the wreck")
            .on_enter(|world: &mut World| {
                world.write_message(HullStripCommand);
            })
            .until(when(|world| strip(world).is_some()))
            .deadline(BEAT_SECS)
            .add()
            .step("speed chip sandbox: settle the strip")
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("speed chip sandbox: check the strip chip")
            .on_enter(|world: &mut World| {
                assert_chip(world, "strip", |state| {
                    state.job.is_some_and(|job| {
                        job.kind == ShipJobType::Strip && job.tone == ShipJobToneType::Plain
                    })
                });
            })
            .add();
        let script = shoot_both(script, "strip")
            .step("speed chip sandbox: fill the hold")
            .on_enter(fill_the_hold)
            .until(when(|world| {
                strip(world).is_some_and(|job| job.paused.is_some())
            }))
            .deadline(BEAT_SECS)
            .add()
            .step("speed chip sandbox: settle the held strip")
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("speed chip sandbox: check the held chip")
            .on_enter(|world: &mut World| {
                assert_chip(world, "held", |state| {
                    state.job.is_some_and(|job| {
                        job.kind == ShipJobType::Strip && job.tone == ShipJobToneType::Held
                    })
                });
            })
            .add();
        shoot_both(script, "held")
    }
}
