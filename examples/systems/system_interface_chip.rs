//! system_interface_chip: the held first-step chip names the interface key
//! and leaves on the first interface open.
//!
//! The open world posts its first step, Take a job, as a held objective chip
//! and completes it from `OnInterfaceOpened`. This range authors the same
//! three pieces on a void: one `OnStart` posts the objective and holds its
//! chip, and one `once` `OnInterfaceOpened` handler completes it. A player
//! ship stands at the origin; the objective stack grows on it.
//!
//! The walk reads the chip past its dwell (the Tab keycap picture leads it,
//! the diamond and the stack footer are gone), shoots it in each theme,
//! presses the interface key, and reads the chip and its objective gone. It
//! closes the interface and reads them still gone. That a save after the open
//! does not bring the chip back is the `open_world` builder's unit test.
//!
//! ```text
//! NOVA_AUTOPILOT=1 cargo run --example system_interface_chip --features debug
//! # with NOVA_CAPTURE=1 it also writes interface-chip-{phosphor,hardware}.png
//! ```

use std::{collections::BTreeMap, sync::Arc};

use bevy::prelude::*;
use clap::Parser;
use nova_probe::fixtures::{self, prelude::*};
use nova_protocol::{
    nova_debug::harness::{press_action, release_action, shoot, AutopilotPlugin, Predicate},
    prelude::*,
};
use nova_ui::theme::{ActiveUiTheme, SelectedUiTheme};

#[derive(Parser)]
#[command(name = "system_interface_chip")]
#[command(version = "1.0.0")]
#[command(
    about = "A held objective chip names the interface key and leaves on the first interface open",
    long_about = None
)]
struct Cli;

/// The scenario this example builds and loads.
const SCENARIO_ID: &str = "interface_chip";

/// The held objective, as the open world posts it.
const OBJECTIVE: &str = "take_a_job";
const MESSAGE: &str = "Take a job";
/// What the chip must read: the stack upper-cases the message.
const LABEL: &str = "TAKE A JOB";

/// Real seconds the load and each beat may take on a software rasterizer.
const LOAD_DEADLINE: f32 = 600.0;
const BEAT_DEADLINE: f32 = 300.0;
/// Frames the chip gets to lay out, and a theme switch to re-tint.
const SETTLE_FRAMES: u32 = 6;
/// The themes the chip is shot in, by id and file tag.
const THEMES: [(&str, &str); 2] = [
    (nova_ui::theme::PHOSPHOR_THEME_ID, "phosphor"),
    (nova_ui::theme::HARDWARE_THEME_ID, "hardware"),
];

fn main() -> bevy::app::AppExit {
    let _ = Cli::parse();
    let mut app = AppBuilder::new()
        .with_game_plugins(|app: &mut App| {
            app.add_systems(OnEnter(GameAssetsStates::Loaded), load_the_range);
        })
        .build();
    if std::env::var_os("NOVA_AUTOPILOT").is_some() {
        app.insert_resource(bevy::ecs::error::FallbackErrorHandler(
            bevy::ecs::error::panic,
        ));
        app.add_systems(
            Startup,
            nova_protocol::nova_debug::harness::force_capture_resolution,
        );
    }
    app.add_plugins(nova_probe::NovaProbePlugin::default().without_frametime());
    app.add_plugins(script());
    app.run()
}

fn load_the_range(mut commands: Commands, sections: Res<GameSections>, assets: Res<GameAssets>) {
    commands.trigger(LoadScenario::strict(range(&sections, &assets)));
}

/// One player ship, the held objective, and the handler that completes it on
/// the first interface open.
fn range(sections: &GameSections, assets: &GameAssets) -> ScenarioConfig {
    let player = fixtures::ship(
        sections,
        SpaceshipController::Player(PlayerControllerConfig {
            input_mapping: BTreeMap::new(),
            docked_at: None,
        }),
        &[
            SectionSpec::new("helm", "base/basic_controller_section", Vec3::ZERO),
            SectionSpec::new(
                "plate",
                "base/reinforced_hull_section",
                Vec3::new(0.0, 0.0, 1.0),
            ),
        ],
    );
    let mut start = vec![EventActionConfig::SpawnScenarioObject(
        ScenarioObjectConfig {
            base: BaseScenarioObjectConfig {
                id: "player".to_string(),
                name: "Player".to_string(),
                position: Meters3::ZERO,
                rotation: Quat::IDENTITY,
            },
            kind: ScenarioObjectKind::Spaceship(player),
        },
    )];
    start.extend(ThreePointRig::around(SCENARIO_ID, Meters3::ZERO, 20.0).actions());
    start.push(EventActionConfig::Objective(ObjectiveActionConfig::new(
        OBJECTIVE, MESSAGE,
    )));
    start.push(EventActionConfig::ObjectiveChipHold(
        ObjectiveChipHoldActionConfig {
            id: OBJECTIVE.to_string(),
        },
    ));
    ScenarioConfig {
        description: "A held objective chip and the first interface open".to_string(),
        events: vec![
            ScenarioEventConfig {
                label: None,
                position: None,
                name: EventConfig::OnStart,
                once: Some("start".into()),
                filters: vec![],
                actions: start,
            },
            ScenarioEventConfig {
                label: None,
                position: None,
                name: EventConfig::OnInterfaceOpened,
                once: Some("interface_opened".into()),
                filters: vec![],
                actions: vec![EventActionConfig::ObjectiveComplete(
                    ObjectiveCompleteActionConfig {
                        id: OBJECTIVE.to_string(),
                    },
                )],
            },
        ],
        ..ScenarioConfig::new(
            SCENARIO_ID.to_string(),
            "Interface Chip".to_string(),
            assets.cubemap.clone().into(),
            ScenarioWorldType::void(&InterfaceFeatureType::VOID_WORLD),
        )
    }
}

fn when(check: impl Fn(&World) -> bool + Send + Sync + 'static) -> Arc<Predicate> {
    Arc::new(check)
}

/// The names of every UI node, for the chip's parts.
fn names(world: &World) -> Vec<String> {
    world
        .try_query::<&Name>()
        .map(|mut names| names.iter(world).map(|name| name.to_string()).collect())
        .unwrap_or_default()
}

/// The chip has laid out with its label.
fn chip_on_screen(world: &World) -> bool {
    world
        .try_query::<(&Name, &Text)>()
        .is_some_and(|mut labels| {
            labels
                .iter(world)
                .any(|(name, text)| name.as_str() == "ObjectiveStackLabel" && text.0 == LABEL)
        })
}

fn pause_is(state: PauseStates) -> Arc<Predicate> {
    when(move |world| {
        world
            .get_resource::<State<PauseStates>>()
            .is_some_and(|pause| *pause.get() == state)
    })
}

/// Where the virtual clock stood when the chip was first read on screen.
#[derive(Resource)]
struct PostedAt(f32);

fn virtual_secs(world: &World) -> f32 {
    world.resource::<Time<Virtual>>().elapsed_secs()
}

/// Past the dwell, the chip is up, led by the Tab keycap picture, with no
/// diamond and no footer.
fn assert_the_held_chip(world: &mut World) {
    let notifications = world.resource::<ObjectiveNotifications>();
    assert!(
        notifications.is_unread(OBJECTIVE),
        "interface chip: the held chip left before the interface opened"
    );
    let mut keys = world.query::<(&Name, Option<&ImageNode>)>();
    let key_caps = keys
        .iter(world)
        .filter(|(name, _)| name.as_str() == "ObjectiveStackKey")
        .map(|(_, image)| image.is_some())
        .collect::<Vec<_>>();
    assert_eq!(
        key_caps,
        vec![true],
        "interface chip: the chip leads with one keycap picture"
    );
    let names = names(world);
    assert!(
        !names.iter().any(|name| name == "ObjectiveStackDiamond"),
        "interface chip: the key takes the diamond's place"
    );
    assert!(
        !names.iter().any(|name| name == "ObjectiveStackTab"),
        "interface chip: no footer repeats the key"
    );
    nova_probe::probe_marker(
        world,
        "outcome: a fresh start shows the held chip with the interface key",
        serde_json::json!({ "label": LABEL }),
    );
    info!("interface chip: PASS the held chip shows the Tab keycap past its dwell");
}

/// The chip and its objective are gone. `marker` is the invariant's
/// `outcome:` marker.
fn assert_the_chip_is_gone(world: &mut World, marker: &str) {
    assert!(
        !world
            .resource::<ObjectiveNotifications>()
            .contains(OBJECTIVE),
        "interface chip: the chip is still up ({marker})"
    );
    assert!(
        world.resource::<GameObjectives>().objectives.is_empty(),
        "interface chip: the objective is still active ({marker})"
    );
    nova_probe::probe_marker(world, marker, serde_json::json!({}));
    info!("interface chip: PASS {marker}");
}

fn tap(
    script: AutopilotPlugin<GameStates>,
    label: &str,
    landed: Arc<Predicate>,
) -> AutopilotPlugin<GameStates> {
    script
        .step(format!(
            "interface chip: press the interface key to {label}"
        ))
        .on_enter(press_action("interface_toggle"))
        .until(frames(1))
        .add()
        .step(format!("interface chip: let the key up to {label}"))
        .on_enter(release_action("interface_toggle"))
        .until(landed)
        .deadline(BEAT_DEADLINE)
        .add()
}

fn script() -> AutopilotPlugin<GameStates> {
    let mut script = AutopilotPlugin::<GameStates>::new()
        .step("interface chip: load the range")
        .enter(GameStates::Loading)
        .until(and(
            and(state_is(GameStates::Playing), player_ship_present()),
            when(chip_on_screen),
        ))
        .deadline(LOAD_DEADLINE)
        .add()
        .step("interface chip: wait out the dwell")
        .on_enter(|world: &mut World| {
            let at = virtual_secs(world);
            world.insert_resource(PostedAt(at));
        })
        .until(when(|world| {
            virtual_secs(world) - world.resource::<PostedAt>().0 > OBJECTIVE_DWELL_SECS + 1.0
        }))
        .deadline(BEAT_DEADLINE)
        .add()
        .step("interface chip: read the held chip")
        .on_enter(assert_the_held_chip)
        .until(frames(1))
        .add();
    for (theme, tag) in THEMES {
        let shot = format!("interface-chip-{tag}.png");
        let written = shot.clone();
        script = script
            .step(format!("interface chip: switch to {tag}"))
            .on_enter(move |world: &mut World| {
                world.resource_mut::<SelectedUiTheme>().0 = theme.to_string();
            })
            .until(when(move |world| {
                world.resource::<ActiveUiTheme>().id() == theme
            }))
            .deadline(BEAT_DEADLINE)
            .add()
            .step(format!("interface chip: settle {tag}"))
            .until(frames(SETTLE_FRAMES))
            .add()
            .step(format!("interface chip: shoot {shot}"))
            .on_enter(move |world: &mut World| shoot(world, &shot))
            .until(shot_written(written))
            .deadline(BEAT_DEADLINE)
            .add();
    }
    let script = script
        .step("interface chip: back to the default theme")
        .on_enter(|world: &mut World| {
            *world.resource_mut::<SelectedUiTheme>() = SelectedUiTheme::default();
        })
        .until(frames(SETTLE_FRAMES))
        .add();
    let script = tap(
        script,
        "open the interface",
        pause_is(PauseStates::Interface),
    )
    .step("interface chip: let the open land")
    .until(frames(SETTLE_FRAMES))
    .add()
    .step("interface chip: read the open")
    .on_enter(|world: &mut World| {
        assert_the_chip_is_gone(
            world,
            "outcome: the first interface open takes the chip and its objective",
        );
    })
    .until(frames(1))
    .add();
    tap(
        script,
        "close the interface",
        pause_is(PauseStates::Unpaused),
    )
    .step("interface chip: fly on")
    .until(frames(SETTLE_FRAMES))
    .add()
    .step("interface chip: read the flight HUD")
    .on_enter(|world: &mut World| {
        assert_the_chip_is_gone(
            world,
            "outcome: closing the interface does not bring the chip back",
        );
    })
    .until(frames(1))
    .add()
}
