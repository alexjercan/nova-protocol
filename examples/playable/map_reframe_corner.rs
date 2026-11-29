//! map_reframe_corner: the Map's Reframe button in one place, by hand.
//!
//! Boots the shipped app (via [`editor_app`]), enables the example mod and
//! starts its void `example_arena`: a scenario with no Sectors view. Back to
//! Main Menu then starts its generated `example_survey`, which has one.
//!
//! Try: in `example_arena`, TAB, Map: Reframe sits in the top right of the
//! view and no Local / Sectors switch shows. Back to Main Menu starts
//! `example_survey`: TAB, Map: the switch is top left and Reframe is in the
//! same top-right place. `C` for Sectors: the layer stepper shows directly
//! left of Reframe, and Reframe does not move.
//!
//! With `NOVA_AUTOPILOT=1` a smoke walk opens the Map in each world and
//! reads Reframe's laid-out rect: it must be the same in the arena, in Local
//! and in Sectors, and in Sectors the stepper must end one gap left of it.
//! `NOVA_CAPTURE=1` shoots `reframe-scenario-*.png`, `reframe-local-*.png`
//! and `reframe-sectors-*.png`, each in Phosphor and Hardware. Unset, no
//! walk and no deadline run.

use bevy::{prelude::*, ui::UiGlobalTransform};
use clap::Parser;
use nova_protocol::{nova_debug::diagnostics, prelude::*};

#[derive(Parser)]
#[command(name = "map_reframe_corner")]
#[command(version = "1.0.0")]
#[command(
    about = "The Map's Reframe button keeps one top-right place in a void scenario, in Local and \
             in Sectors",
    long_about = None
)]
struct Cli;

/// The mod the two worlds come from.
const EXAMPLE_MOD: &str = "example";
/// A void scenario: its Map has no Sectors view.
const VOID_SCENARIO: &str = "example_arena";
/// A generated world: its Map has a Sectors view with more than one layer.
const GENERATED_SCENARIO: &str = "example_survey";

/// What the sandbox is for, for the diagnostics intro.
const INTRO: &str = "TAB, Map: Reframe is top right. Back to Main Menu starts a generated world.";

/// The scenarios still to start from the main menu, in order.
#[derive(Resource)]
struct StartQueue(Vec<&'static str>);

fn main() -> bevy::app::AppExit {
    let _ = Cli::parse();

    // This run's own settings: the example mod starts disabled on a fresh
    // profile, and no player's enabled set or saved world may be in the way.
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
    app.add_plugins(diagnostics::DiagnosticsHintPlugin::new(INTRO));
    app.insert_resource(StartQueue(vec![VOID_SCENARIO, GENERATED_SCENARIO]));
    app.add_systems(
        Update,
        start_the_next.run_if(in_state(GameStates::MainMenu)),
    );
    if std::env::var_os("NOVA_AUTOPILOT").is_some() {
        app.insert_resource(bevy::ecs::error::FallbackErrorHandler(
            bevy::ecs::error::panic,
        ));
        app.add_systems(
            Startup,
            nova_protocol::nova_debug::harness::force_capture_resolution,
        );
    }
    app.add_plugins(smoke::script());
    app.run()
}

/// Enable the example mod on the first menu frame, then start the next
/// scenario of [`StartQueue`] as the Scenarios list does once the merge
/// registers it. With the queue empty the menu stays.
fn start_the_next(world: &mut World) {
    let Some(&next) = world.resource::<StartQueue>().0.first() else {
        return;
    };
    if !world.resource::<EnabledMods>().0.contains(EXAMPLE_MOD) {
        world
            .resource_mut::<EnabledMods>()
            .0
            .insert(EXAMPLE_MOD.to_string());
        return;
    }
    if world.resource::<GameScenarios>().get(next).is_none() {
        return;
    }
    world.resource_mut::<StartQueue>().0.remove(0);
    world.resource_mut::<NewGameScenario>().0 = Some(next.to_string());
    *world.resource_mut::<GameMode>() = GameMode::NewGame;
    world
        .resource_mut::<NextState<GameStates>>()
        .set(GameStates::Playing);
}

mod smoke {
    use std::sync::Arc;

    use nova_protocol::{
        nova_debug::harness::{shoot, AutopilotPlugin, Predicate, SHOT_DEADLINE_SECS},
        nova_interface::pane::InterfacePaneType,
    };
    use nova_ui::{
        prelude::{metrics, Selected},
        theme::{SelectedUiTheme, HARDWARE_THEME_ID, PHOSPHOR_THEME_ID},
    };
    use nova_world::prelude::{SectorRoot, WorldConfig};

    use super::*;

    /// Seconds a load or a stream gets on a software-rendered GPU.
    const LOAD_SECS: f32 = 240.0;
    /// Seconds one UI beat gets.
    const BEAT_SECS: f32 = 120.0;
    /// Frames a view gets to settle before its check and its shot.
    const VIEW_FRAMES: u32 = 20;
    /// Frames a theme switch gets to repaint.
    const THEME_FRAMES: u32 = 30;
    /// How many cells the open world keeps live: radius 2 is a 5x5x5 window.
    const LIVE_SECTORS: usize = 125;

    /// Reframe's laid-out rect in the first world, which every later view
    /// must match.
    #[derive(Resource, Clone, Copy, Debug)]
    struct ReframeRect(Rect);

    fn when(check: impl Fn(&World) -> bool + Send + Sync + 'static) -> Arc<Predicate> {
        Arc::new(check)
    }

    /// The scenario loading screen is down: it stays up while the scenario
    /// settles, longer on a software-rendered GPU, and would cover a shot.
    fn the_load_screen_is_down() -> Arc<Predicate> {
        when(|world| {
            world.try_query::<&Name>().is_some_and(|mut names| {
                !names
                    .iter(world)
                    .any(|name| name.as_str() == "Scenario Loading Screen")
            })
        })
    }

    /// The view switch lights `name`: `MapViewLocal` or `MapViewSectors`.
    fn the_view_is(name: &'static str) -> Arc<Predicate> {
        when(move |world| {
            world
                .try_query::<(&Name, Has<Selected>)>()
                .is_some_and(|mut options| {
                    options
                        .iter(world)
                        .any(|(each, lit)| each.as_str() == name && lit)
                })
        })
    }

    /// The laid-out rect, in physical px, of the one node named `name`, or of
    /// the parent of that node with `parent`; zero-sized while hidden.
    fn rect_named(world: &mut World, name: &str, parent: bool) -> Option<Rect> {
        node_named(world, name, parent).map(|(rect, _)| rect)
    }

    /// [`rect_named`] and the node's logical px per physical px.
    fn node_named(world: &mut World, name: &str, parent: bool) -> Option<(Rect, f32)> {
        let mut named = world.query::<(Entity, &Name, Option<&ChildOf>)>();
        let found: Vec<Entity> = named
            .iter(world)
            .filter(|(_, each, _)| each.as_str() == name)
            .filter_map(|(entity, _, child_of)| {
                if parent {
                    child_of.map(ChildOf::parent)
                } else {
                    Some(entity)
                }
            })
            .collect();
        let [entity] = found[..] else {
            panic!("map_reframe: {} nodes named {name}", found.len());
        };
        let node = world.get::<ComputedNode>(entity)?;
        let xf = world.get::<UiGlobalTransform>(entity)?;
        Some((
            Rect::from_center_size(xf.translation, node.size()),
            node.inverse_scale_factor(),
        ))
    }

    fn reframe(world: &mut World) -> Rect {
        rect_named(world, "MapReframe", false).expect("map_reframe: Reframe is laid out")
    }

    fn theme(id: &'static str) -> impl Fn(&mut World) {
        move |world: &mut World| {
            world.resource_mut::<SelectedUiTheme>().0 = id.to_string();
        }
    }

    fn open_the_map(world: &mut World) {
        *world.resource_mut::<InterfacePaneType>() = InterfacePaneType::Map;
        world
            .resource_mut::<NextState<PauseStates>>()
            .set(PauseStates::Interface);
    }

    /// Shoot `<stem>-phosphor.png`, switch to Hardware, shoot
    /// `<stem>-hardware.png`, switch back.
    fn shoot_both(
        script: AutopilotPlugin<GameStates>,
        stem: &'static str,
    ) -> AutopilotPlugin<GameStates> {
        let phosphor: &'static str = format!("{stem}-phosphor.png").leak();
        let hardware: &'static str = format!("{stem}-hardware.png").leak();
        script
            .step(format!("map_reframe: shoot {phosphor}"))
            .on_enter(move |world: &mut World| shoot(world, phosphor))
            .until(shot_written(phosphor))
            .deadline(SHOT_DEADLINE_SECS)
            .add()
            .step("map_reframe: switch to the Hardware theme")
            .on_enter(theme(HARDWARE_THEME_ID))
            .until(frames(THEME_FRAMES))
            .add()
            .step(format!("map_reframe: shoot {hardware}"))
            .on_enter(move |world: &mut World| shoot(world, hardware))
            .until(shot_written(hardware))
            .deadline(SHOT_DEADLINE_SECS)
            .add()
            .step("map_reframe: switch back to the Phosphor theme")
            .on_enter(theme(PHOSPHOR_THEME_ID))
            .until(frames(THEME_FRAMES))
            .add()
    }

    /// The smoke walk. Inert unless `NOVA_AUTOPILOT` is set.
    pub(super) fn script() -> AutopilotPlugin<GameStates> {
        let script = AutopilotPlugin::<GameStates>::new();
        if std::env::var_os("NOVA_AUTOPILOT").is_none() {
            return script;
        }
        let script = script
            .step("map_reframe: start the void scenario")
            .until(state_is(GameStates::Playing))
            .deadline(LOAD_SECS)
            .add()
            .step("map_reframe: let the scenario settle")
            .until(and(the_load_screen_is_down(), frames(SETTLE_FRAMES)))
            .deadline(LOAD_SECS)
            .add()
            .step("map_reframe: open the Map in the void scenario")
            .on_enter(open_the_map)
            .until(and(the_view_is("MapViewLocal"), frames(VIEW_FRAMES)))
            .deadline(BEAT_SECS)
            .add()
            .step("map_reframe: Reframe stands top right with no switch")
            .on_enter(assert_the_scenario)
            .add();
        let script = shoot_both(script, "reframe-scenario")
            .step("map_reframe: back to the main menu")
            .on_enter(|world: &mut World| {
                world
                    .resource_mut::<NextState<PauseStates>>()
                    .set(PauseStates::Unpaused);
                world
                    .resource_mut::<NextState<GameStates>>()
                    .set(GameStates::MainMenu);
            })
            .until(state_is(GameStates::MainMenu))
            .deadline(LOAD_SECS)
            .add()
            .step("map_reframe: start the generated world")
            .until(state_is(GameStates::Playing))
            .deadline(LOAD_SECS)
            .add()
            .step("map_reframe: the window streams round the player")
            .until(when(|world| {
                world.contains_resource::<WorldConfig<NovaLayeredWorld>>()
                    && world
                        .try_query_filtered::<(), With<SectorRoot>>()
                        .is_some_and(|mut roots| roots.iter(world).count() == LIVE_SECTORS)
            }))
            .deadline(LOAD_SECS)
            .add()
            .step("map_reframe: let the world settle")
            .until(and(the_load_screen_is_down(), frames(SETTLE_FRAMES)))
            .deadline(LOAD_SECS)
            .add()
            .step("map_reframe: open the Map in the generated world")
            .on_enter(open_the_map)
            .until(and(the_view_is("MapViewLocal"), frames(VIEW_FRAMES)))
            .deadline(BEAT_SECS)
            .add()
            .step("map_reframe: Local keeps Reframe's place")
            .on_enter(assert_local)
            .add();
        let script = shoot_both(script, "reframe-local")
            .step("map_reframe: press map_chart")
            .on_enter(press_action("map_chart"))
            .until(frames(1))
            .add()
            .step("map_reframe: let map_chart up")
            .on_enter(release_action("map_chart"))
            .until(and(the_view_is("MapViewSectors"), frames(VIEW_FRAMES)))
            .deadline(BEAT_SECS)
            .add()
            .step("map_reframe: Sectors keeps Reframe's place beside the stepper")
            .on_enter(assert_sectors)
            .add();
        shoot_both(script, "reframe-sectors")
    }

    /// Reframe stands [`metrics::GAP_L`] in from the view's top-right corner,
    /// and the scenario shows no view switch.
    fn assert_the_scenario(world: &mut World) {
        let (rect, logical) = node_named(world, "MapReframe", false).expect("map_reframe: Reframe");
        let view = rect_named(world, "MapViewport", false).expect("map_reframe: the Map view");
        info!("map_reframe: Reframe {rect:?} in view {view:?}");
        let inset = Vec2::new(view.max.x - rect.max.x, rect.min.y - view.min.y) * logical;
        assert!(
            (inset - Vec2::splat(metrics::GAP_L)).abs().max_element() < 0.5,
            "map_reframe: Reframe stands {inset:?} logical px in from the view's top right"
        );
        let switch = rect_named(world, "MapViewSwitch", false);
        assert_eq!(
            switch.map(|rect| rect.size()),
            Some(Vec2::ZERO),
            "map_reframe: a void scenario shows no view switch"
        );
        world.insert_resource(ReframeRect(rect));
        info!("map_reframe: PASS a void scenario keeps Reframe top right with no switch");
    }

    fn assert_local(world: &mut World) {
        let first = world.resource::<ReframeRect>().0;
        assert_eq!(reframe(world), first, "map_reframe: Local moves Reframe");
        info!("map_reframe: PASS Local keeps Reframe where the scenario had it");
    }

    fn assert_sectors(world: &mut World) {
        let first = world.resource::<ReframeRect>().0;
        let rect = reframe(world);
        assert_eq!(rect, first, "map_reframe: Sectors moves Reframe");
        let stepper = rect_named(world, "MapLayer", true).expect("map_reframe: the stepper");
        assert!(
            stepper.width() > 0.0,
            "map_reframe: Sectors shows no stepper"
        );
        info!("map_reframe: stepper {stepper:?}, Reframe {rect:?}");
        assert!(
            stepper.max.x < rect.min.x && stepper.min.y == rect.min.y,
            "map_reframe: the stepper does not stand directly left of Reframe"
        );
        info!("map_reframe: PASS Sectors keeps Reframe's place with the stepper left of it");
    }
}
