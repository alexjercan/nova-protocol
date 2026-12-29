//! system_interface_head: the interface's top row shows every part, in
//! order, inside the window, in a real open-world game.
//!
//! Boots the shipped app (via [`editor_app`]), starts New Game on a pinned
//! seed the way the Create World modal does, and lets the start dock the
//! player at its starting station. The walk opens the interface and reads
//! the top row at 1920x1080, 1280x720 and 2560x1440, in the Phosphor and
//! Hardware themes, docked and then undocked. Docked, it also pays the player
//! and raises the balance count-up, and at 1920x1080 it clicks every tab.
//! Before that it clicks every tab of the smallest window, 640x600, at the
//! largest UI scale, 150%.
//!
//! THE GAIN IS DISCLOSED FIXTURE STATE: the walk adds [`GAIN_CR`] to the
//! player balance and raises [`BalanceCountUp`], as a job hand-in does.
//!
//! | # | marker | claim |
//! | - | - | - |
//! | 1 | `outcome: the head row shows every part in order` | at every size, theme, dock state and tab, every tab of the row is laid out at full size; the row's shown parts stand left to right without overlap, inside the window; each part's text lies inside its part; docked, the mode tags show `Docked` and the station name in full; undocked, none; the clock shows |
//! | 2 | `outcome: the gain stands clear of the tabs and the balance` | the `+N` gain shows, inside the row, right of the tabs and left of the balance, without overlap |
//! | 3 | `outcome: the smallest window reaches every pane` | at 640x600 and 150%, in both themes, every tab, the balance and Close show whole and apart inside the row; a click on each tab opens its pane; the Map view, with nothing picked, keeps at least [`COMPACT_MAP_MIN`] |
//!
//! ```text
//! NOVA_AUTOPILOT=1 NOVA_AUTOPILOT_DEADLINE=3600 \
//!   cargo run --example system_interface_head --features debug
//! # look for: `interface head: PASS`, `autopilot: cycle complete, no panic`
//! ```
//! Add `NOVA_CAPTURE=1 NOVA_CAPTURE_DIR=<dir>` to shoot every state as
//! `head-<theme>-<w>x<h>-<state>.png`.

use bevy::prelude::*;
use clap::Parser;

#[derive(Parser)]
#[command(name = "system_interface_head")]
#[command(version = "1.0.0")]
#[command(
    about = "New Game, then read the interface's top row at three sizes, in both themes, docked \
             and undocked, with a gain and on every tab. Autopilot-only correctness range",
    long_about = None
)]
struct Cli;

fn main() -> bevy::app::AppExit {
    let _ = Cli::parse();

    // This run's own settings and saved worlds: Create makes a world.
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
    if std::env::var_os("NOVA_AUTOPILOT").is_some() {
        app.insert_resource(bevy::ecs::error::FallbackErrorHandler(
            bevy::ecs::error::panic,
        ));
    }
    app.add_plugins(nova_probe::NovaProbePlugin::default().without_frametime());
    app.init_resource::<walk::HeadFaults>();
    app.add_plugins(walk::script());
    app.run()
}

mod walk {
    use std::sync::Arc;

    use bevy::{ui::UiGlobalTransform, window::PrimaryWindow};
    use nova_protocol::{
        nova_debug::harness::{
            press_action, release_action, shoot, AutopilotPlugin, Predicate, BEAT_DEADLINE_SECS,
            SHOT_DEADLINE_SECS,
        },
        nova_interface::pane::{BalanceCountUp, INTERFACE_MODE_TAGS, INTERFACE_PANE_GAIN},
        prelude::*,
    };
    use nova_ui::{
        theme::{ActiveUiTheme, SelectedUiTheme, HARDWARE_THEME_ID, PHOSPHOR_THEME_ID},
        widget::TextFieldValue,
    };

    use super::*;

    /// The seed the walk plays.
    const SEED: u32 = 10;

    const NEW_GAME_BUTTON: &str = "New Game Button";
    const WORLD_NAME_FIELD: &str = "World Name Field";
    const SEED_FIELD: &str = "World Seed Field";
    const CREATE_WORLD_BUTTON: &str = "Create World Button";
    const WORLD_NEXT_BUTTON: &str = "World Next Button";
    const START_ROLE_BUTTON: &str = "Start Role Button: base/scavenger";

    /// The top row's `Name`.
    const HEAD: &str = "InterfacePaneHead";
    /// The `Name` of the row's parts after the tabs.
    const HEAD_LINE: &str = "InterfaceHeadLine";
    /// The prefix of every tab's `Name`.
    const TAB_PREFIX: &str = "InterfaceTab";

    /// The window sizes the row is read at.
    const SIZES: [(u32, u32); 3] = [(1920, 1080), (1280, 720), (2560, 1440)];
    /// The themes the row is read in, by id and file tag.
    const THEMES: [(&str, &str); 2] = [
        (PHOSPHOR_THEME_ID, "phosphor"),
        (HARDWARE_THEME_ID, "hardware"),
    ];
    /// The smallest window and the largest UI scale.
    const COMPACT_SIZE: (u32, u32) = (640, 600);
    const COMPACT_SCALE: f32 = 1.5;
    /// The least the Map view keeps there with nothing picked, in logical px.
    const COMPACT_MAP_MIN: Vec2 = Vec2::new(300.0, 200.0);
    /// The tab labels the walk clicks at the first size.
    const TABS: [&str; 10] = [
        "Map",
        "Hull",
        "Inventory",
        "Jobs",
        "Ships",
        "Stations",
        "Production",
        "Research",
        "Factions",
        "Comms",
    ];

    /// The disclosed fixture gain.
    const GAIN_CR: u32 = 1_460;

    /// Real seconds a load or a stream gets on a software rasterizer.
    const SESSION_SECS: f32 = 600.0;
    /// Frames a resize, a theme switch or a click gets to lay out.
    const SETTLE_FRAMES: u32 = 4;
    /// A rounding slack on layout rects, in physical px.
    const SLACK: f32 = 1.0;

    /// Every fault the walk read, so one run shoots the whole matrix before
    /// the report fails it.
    #[derive(Resource, Default)]
    pub(super) struct HeadFaults(Vec<String>);

    macro_rules! fault {
        ($world:expr, $ok:expr, $($message:tt)+) => {
            let ok: bool = $ok;
            if !ok {
                let message = format!($($message)+);
                error!("{message}");
                $world.resource_mut::<HeadFaults>().0.push(message);
            }
        };
    }

    fn when(check: impl Fn(&World) -> bool + Send + Sync + 'static) -> Arc<Predicate> {
        Arc::new(check)
    }

    fn the_player(world: &World) -> Option<Entity> {
        let mut players = world.try_query_filtered::<Entity, With<PlayerSpaceshipMarker>>()?;
        let mut players = players.iter(world);
        let player = players.next()?;
        players.next().is_none().then_some(player)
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

    fn interface_open() -> Arc<Predicate> {
        when(|world| *world.resource::<State<PauseStates>>().get() == PauseStates::Interface)
    }

    fn interface_shut() -> Arc<Predicate> {
        when(|world| *world.resource::<State<PauseStates>>().get() != PauseStates::Interface)
    }

    fn set_field_text(world: &mut World, name: &str, text: &str) {
        let mut fields = world.query::<(&Name, &mut TextFieldValue)>();
        let (_, mut value) = fields
            .iter_mut(world)
            .find(|(found, _)| found.as_str() == name)
            .unwrap_or_else(|| panic!("interface head: no field named '{name}'"));
        value.0 = text.to_string();
    }

    fn named(world: &World, name: &str) -> Option<Entity> {
        world
            .try_query::<(Entity, &Name)>()?
            .iter(world)
            .find(|(_, found)| found.as_str() == name)
            .map(|(entity, _)| entity)
    }

    /// A node's laid-out rect in physical px, or `None` while it is hidden
    /// or takes no room.
    fn rect(world: &World, entity: Entity) -> Option<Rect> {
        let node = world.get::<ComputedNode>(entity)?;
        let transform = world.get::<UiGlobalTransform>(entity)?;
        let shown = world
            .get::<InheritedVisibility>(entity)
            .is_none_or(|visibility| visibility.get());
        let size = node.size();
        (shown && size.x > 0.0 && size.y > 0.0)
            .then(|| Rect::from_center_size(transform.translation, size))
    }

    fn inside(outer: Rect, inner: Rect) -> bool {
        inner.min.x >= outer.min.x - SLACK
            && inner.max.x <= outer.max.x + SLACK
            && inner.min.y >= outer.min.y - SLACK
            && inner.max.y <= outer.max.y + SLACK
    }

    fn text_of(world: &World, entity: Entity) -> String {
        world
            .get::<Text>(entity)
            .map(|text| text.0.clone())
            .unwrap_or_default()
    }

    /// Every text descendant of `root`, with its rect, that shows, left to
    /// right.
    fn shown_texts(world: &World, root: Entity) -> Vec<(Entity, Rect)> {
        let mut out = Vec::new();
        let mut stack = vec![root];
        while let Some(entity) = stack.pop() {
            if world.get::<Text>(entity).is_some() && !text_of(world, entity).is_empty() {
                if let Some(found) = rect(world, entity) {
                    out.push((entity, found));
                }
            }
            if let Some(children) = world.get::<Children>(entity) {
                stack.extend(children.iter());
            }
        }
        out.sort_by(|a, b| a.1.min.x.total_cmp(&b.1.min.x));
        out
    }

    /// Claim 1 for one state: every part of the row is shown in full, in
    /// order, inside the window.
    fn assert_the_row(world: &mut World, state: &str, docked: bool) {
        let window = {
            let mut windows = world.query_filtered::<&Window, With<PrimaryWindow>>();
            let window = windows.single(world).expect("one primary window");
            Rect::new(
                0.0,
                0.0,
                window.physical_width() as f32,
                window.physical_height() as f32,
            )
        };
        let head = named(world, HEAD).expect("interface head: the top row stands");
        let head_rect = rect(world, head).expect("interface head: the top row is laid out");
        fault!(
            world,
            inside(window, head_rect),
            "interface head: {state}: the row {head_rect:?} leaves the window {window:?}"
        );

        // Every tab, at full size, inside the row, apart from the next.
        let mut tabs: Vec<(String, Rect)> = Vec::new();
        for label in TABS {
            let name = format!("{TAB_PREFIX}{label}");
            let tab = named(world, &name);
            let found = tab.and_then(|tab| rect(world, tab));
            fault!(
                world,
                found.is_some(),
                "interface head: {state}: tab {label} is missing or not shown"
            );
            let (Some(tab), Some(found)) = (tab, found) else {
                continue;
            };
            fault!(
                world,
                inside(head_rect, found),
                "interface head: {state}: tab {label} {found:?} leaves the row {head_rect:?}"
            );
            for (text, text_rect) in shown_texts(world, tab) {
                fault!(
                    world,
                    inside(found, text_rect),
                    "interface head: {state}: tab {label}'s text {:?} is clipped",
                    text_of(world, text)
                );
            }
            tabs.push((label.to_string(), found));
        }
        for pair in tabs.windows(2) {
            fault!(
                world,
                pair[0].1.max.x <= pair[1].1.min.x + SLACK,
                "interface head: {state}: tab {} overlaps tab {}",
                pair[0].0,
                pair[1].0
            );
        }

        // The row's parts, left to right, apart, each holding its text.
        let children = |parent: Entity| {
            world
                .get::<Children>(parent)
                .expect("the row has parts")
                .to_vec()
        };
        let line = named(world, HEAD_LINE).expect("the row has the line after the tabs");
        let parts: Vec<Entity> = children(head)
            .into_iter()
            .filter(|part| *part != line)
            .chain(children(line))
            .collect();
        let mut last: Option<(String, Rect)> = None;
        for part in parts {
            let Some(part_rect) = rect(world, part) else {
                continue;
            };
            let label = world
                .get::<Name>(part)
                .map_or_else(|| format!("{part}"), |name| name.as_str().to_string());
            fault!(
                world,
                inside(head_rect, part_rect),
                "interface head: {state}: {label} {part_rect:?} leaves the row {head_rect:?}"
            );
            for (text, text_rect) in shown_texts(world, part) {
                if world
                    .get::<Name>(text)
                    .is_some_and(|name| name.as_str() == INTERFACE_PANE_GAIN)
                {
                    continue;
                }
                fault!(
                    world,
                    inside(part_rect, text_rect),
                    "interface head: {state}: {label}'s text {:?} {text_rect:?} is clipped by \
                     {part_rect:?}",
                    text_of(world, text)
                );
            }
            if let Some((before, before_rect)) = &last {
                fault!(
                    world,
                    before_rect.max.x <= part_rect.min.x + SLACK,
                    "interface head: {state}: {before} {before_rect:?} overlaps {label} \
                     {part_rect:?}"
                );
            }
            last = Some((label, part_rect));
        }

        // The mode tags.
        let tags = named(world, INTERFACE_MODE_TAGS).expect("the row has its mode tags");
        let words: Vec<String> = shown_texts(world, tags)
            .into_iter()
            .map(|(text, _)| text_of(world, text))
            .collect();
        if docked {
            fault!(
                world,
                words.len() == 2 && words[0] == "DOCKED",
                "interface head: {state}: docked, the tags must read DOCKED and the station, \
                 read {words:?}"
            );
        } else {
            fault!(
                world,
                words.is_empty(),
                "interface head: {state}: undocked, no tag may show, read {words:?}"
            );
        }

        let clock = named(
            world,
            nova_protocol::nova_interface::pane::INTERFACE_PANE_CLOCK,
        )
        .expect("the row has its clock");
        fault!(
            world,
            !text_of(world, clock).is_empty() && rect(world, clock).is_some(),
            "interface head: {state}: the armed world's clock must show"
        );
        info!("interface head: {state}: row {head_rect:?}, tags {words:?}");
    }

    /// Claim 2: the gain stands right of the tabs, left of the balance.
    fn assert_the_gain(world: &mut World, state: &str) {
        let gain = named(world, INTERFACE_PANE_GAIN).expect("the row has its gain");
        let text = text_of(world, gain);
        fault!(
            world,
            text.starts_with('+'),
            "interface head: {state}: the gain must show, read {text:?}"
        );
        let gain_rect = rect(world, gain).expect("interface head: the gain is laid out");
        let head = named(world, HEAD).expect("the row stands");
        let head_rect = rect(world, head).expect("the row is laid out");
        fault!(
            world,
            inside(head_rect, gain_rect),
            "interface head: {state}: the gain {gain_rect:?} leaves the row"
        );
        let last_tab = TABS
            .iter()
            .filter_map(|label| named(world, &format!("{TAB_PREFIX}{label}")))
            .filter_map(|tab| rect(world, tab))
            .fold(f32::MIN, |right, tab| right.max(tab.max.x));
        fault!(
            world,
            gain_rect.min.x >= last_tab - SLACK,
            "interface head: {state}: the gain {gain_rect:?} overlaps the tabs {last_tab:?}"
        );
        let balance = named(
            world,
            nova_protocol::nova_interface::pane::INTERFACE_PANE_BALANCE,
        )
        .and_then(|balance| rect(world, balance))
        .expect("the balance is laid out");
        fault!(
            world,
            gain_rect.max.x <= balance.min.x + SLACK,
            "interface head: {state}: the gain {gain_rect:?} overlaps the balance {balance:?}"
        );
        info!("interface head: {state}: gain {text} at {gain_rect:?}");
    }

    fn gain_shows() -> Arc<Predicate> {
        when(|world| world.resource::<BalanceCountUp>().gain_cr().is_some())
    }

    fn gain_gone() -> Arc<Predicate> {
        when(|world| world.resource::<BalanceCountUp>().gain_cr().is_none())
    }

    fn pay_the_gain(world: &mut World) {
        let player = the_player(world).expect("interface head: one player ship");
        world
            .get_mut::<ShipCredits>(player)
            .expect("the player has a balance")
            .0 += GAIN_CR;
        world.resource_mut::<BalanceCountUp>().raise();
    }

    fn resize(width: u32, height: u32) -> impl Fn(&mut World) + Send + Sync + 'static {
        move |world: &mut World| {
            let mut windows = world.query_filtered::<&mut Window, With<PrimaryWindow>>();
            let mut window = windows.single_mut(world).expect("one primary window");
            window.resolution.set(width as f32, height as f32);
        }
    }

    fn window_is(width: u32, height: u32) -> Arc<Predicate> {
        when(move |world| {
            world
                .try_query_filtered::<&Window, With<PrimaryWindow>>()
                .and_then(|mut windows| windows.single(world).ok().cloned())
                .is_some_and(|window| {
                    window.physical_width() == width && window.physical_height() == height
                })
        })
    }

    fn theme_is(theme: &'static str) -> Arc<Predicate> {
        when(move |world| world.resource::<ActiveUiTheme>().id() == theme)
    }

    /// Press and release the interface key.
    fn tap_tab(
        script: AutopilotPlugin<GameStates>,
        label: &str,
        landed: Arc<Predicate>,
    ) -> AutopilotPlugin<GameStates> {
        script
            .step(format!("interface head: press TAB {label}"))
            .on_enter(press_action("interface_toggle"))
            .until(frames(1))
            .add()
            .step(format!("interface head: let TAB up {label}"))
            .on_enter(release_action("interface_toggle"))
            .until(landed)
            .deadline(SESSION_SECS)
            .add()
    }

    /// Settle, assert the row, and shoot it.
    fn read(
        script: AutopilotPlugin<GameStates>,
        state: String,
        docked: bool,
    ) -> AutopilotPlugin<GameStates> {
        let path = format!("head-{state}.png");
        let wait = path.clone();
        let label = state.clone();
        script
            .step(format!("interface head: settle {state}"))
            .on_enter(move_cursor(Vec2::new(8.0, 400.0)))
            .until(frames(SETTLE_FRAMES))
            .add()
            .step(format!("interface head: read and shoot {state}"))
            .on_enter(move |world: &mut World| {
                assert_the_row(world, &label, docked);
                shoot(world, &path);
            })
            .until(shot_written(wait))
            .deadline(SHOT_DEADLINE_SECS * 10.0)
            .add()
    }

    /// Claim 3 for one pane: the row holds every tab, the balance and Close,
    /// whole and apart, `label`'s pane shows, and the Map view keeps its room.
    fn assert_the_compact_row(world: &mut World, state: &str, label: &str) {
        let head = named(world, HEAD).expect("interface head: the top row stands");
        let head_rect = rect(world, head).expect("interface head: the top row is laid out");
        let window = Rect::new(0.0, 0.0, COMPACT_SIZE.0 as f32, COMPACT_SIZE.1 as f32);
        fault!(
            world,
            inside(window, head_rect),
            "interface head: {state}: the row {head_rect:?} leaves the window"
        );
        let names = TABS
            .iter()
            .map(|label| format!("{TAB_PREFIX}{label}"))
            .chain([
                nova_protocol::nova_interface::pane::INTERFACE_PANE_BALANCE.to_string(),
                "InterfaceClose".to_string(),
            ]);
        let mut parts: Vec<(String, Rect)> = Vec::new();
        for name in names {
            let Some(found) = named(world, &name).and_then(|part| rect(world, part)) else {
                fault!(
                    world,
                    false,
                    "interface head: {state}: {name} does not show"
                );
                continue;
            };
            fault!(
                world,
                inside(head_rect, found),
                "interface head: {state}: {name} {found:?} leaves the row {head_rect:?}"
            );
            for (other, other_rect) in &parts {
                let overlap = other_rect.intersect(found);
                fault!(
                    world,
                    overlap.width() <= SLACK || overlap.height() <= SLACK,
                    "interface head: {state}: {name} overlaps {other}"
                );
            }
            parts.push((name, found));
        }
        let tab = named(world, &format!("{TAB_PREFIX}{label}"));
        fault!(
            world,
            tab.is_some_and(|tab| world.get::<nova_ui::widget::Selected>(tab).is_some()),
            "interface head: {state}: a click on {label} must open its pane"
        );
        if label == "Map" {
            let view = named(world, "MapViewport")
                .and_then(|view| rect(world, view))
                .map_or(Vec2::ZERO, |view| view.size() / COMPACT_SCALE);
            fault!(
                world,
                view.cmpge(COMPACT_MAP_MIN).all(),
                "interface head: {state}: the Map view is {view}, under {COMPACT_MAP_MIN}"
            );
            info!("interface head: {state}: Map view {view}");
        }
    }

    /// Click every tab of the smallest window at the largest UI scale, in
    /// both themes, then put the scale back.
    fn read_the_compact_row(
        mut script: AutopilotPlugin<GameStates>,
    ) -> AutopilotPlugin<GameStates> {
        let (width, height) = COMPACT_SIZE;
        script = script
            .step("interface head: the smallest window at the largest scale")
            .on_enter(move |world: &mut World| {
                resize(width, height)(world);
                world.insert_resource(UiScale(COMPACT_SCALE));
            })
            .until(and(window_is(width, height), frames(SETTLE_FRAMES)))
            .deadline(SESSION_SECS)
            .add();
        for (theme, tag) in THEMES {
            script = script
                .step(format!("interface head: compact, switch to {tag}"))
                .on_enter(move |world: &mut World| {
                    world.resource_mut::<SelectedUiTheme>().0 = theme.to_string();
                })
                .until(theme_is(theme))
                .deadline(SESSION_SECS)
                .add();
            for label in TABS {
                let state = format!("{tag}-{width}x{height}-150-{}", label.to_lowercase());
                let path = format!("head-{state}.png");
                let wait = path.clone();
                script = script
                    .click_named(
                        &format!("interface head: compact, click {label} ({tag})"),
                        &format!("{TAB_PREFIX}{label}"),
                        pointer_released(),
                        BEAT_DEADLINE_SECS * 10.0,
                    )
                    .step(format!("interface head: settle {state}"))
                    .until(frames(SETTLE_FRAMES * 3))
                    .add()
                    .step(format!("interface head: read and shoot {state}"))
                    .on_enter(move |world: &mut World| {
                        assert_the_compact_row(world, &state, label);
                        shoot(world, &path);
                    })
                    .until(shot_written(wait))
                    .deadline(SHOT_DEADLINE_SECS * 10.0)
                    .add();
            }
        }
        script
            .click_named(
                "interface head: compact, back to Map",
                &format!("{TAB_PREFIX}Map"),
                pointer_released(),
                BEAT_DEADLINE_SECS * 10.0,
            )
            .step("interface head: put the scale back")
            .on_enter(|world: &mut World| world.insert_resource(UiScale(1.0)))
            .until(frames(SETTLE_FRAMES))
            .add()
    }

    /// Every size and theme of one dock state; docked, also the gain and, at
    /// the first size, every tab.
    fn read_the_matrix(
        mut script: AutopilotPlugin<GameStates>,
        docked: bool,
    ) -> AutopilotPlugin<GameStates> {
        let dock = if docked { "docked" } else { "undocked" };
        for (index, (width, height)) in SIZES.into_iter().enumerate() {
            script = script
                .step(format!("interface head: resize to {width}x{height}"))
                .on_enter(resize(width, height))
                .until(and(window_is(width, height), frames(SETTLE_FRAMES)))
                .deadline(SESSION_SECS)
                .add();
            for (theme, tag) in THEMES {
                script = script
                    .step(format!("interface head: switch to {tag}"))
                    .on_enter(move |world: &mut World| {
                        world.resource_mut::<SelectedUiTheme>().0 = theme.to_string();
                    })
                    .until(theme_is(theme))
                    .deadline(SESSION_SECS)
                    .add();
                let base = format!("{tag}-{width}x{height}-{dock}");
                if docked && index == 0 {
                    for label in TABS {
                        script = script.click_named(
                            &format!("interface head: click {label}"),
                            &format!("{TAB_PREFIX}{label}"),
                            pointer_released(),
                            BEAT_DEADLINE_SECS * 10.0,
                        );
                        script = read(script, format!("{base}-{}", label.to_lowercase()), true);
                    }
                    script = script.click_named(
                        "interface head: back to Map",
                        &format!("{TAB_PREFIX}Map"),
                        pointer_released(),
                        BEAT_DEADLINE_SECS * 10.0,
                    );
                } else {
                    script = read(script, base.clone(), docked);
                }
                if docked {
                    let state = format!("{base}-gain");
                    let label = state.clone();
                    let path = format!("head-{state}.png");
                    let wait = path.clone();
                    script = script
                        .step(format!("interface head: pay the gain ({state})"))
                        .on_enter(pay_the_gain)
                        .until(and(gain_shows(), frames(2)))
                        .deadline(SESSION_SECS)
                        .add()
                        .step(format!("interface head: read and shoot {state}"))
                        .on_enter(move |world: &mut World| {
                            assert_the_gain(world, &label);
                            shoot(world, &path);
                        })
                        .until(shot_written(wait))
                        .deadline(SHOT_DEADLINE_SECS * 10.0)
                        .add()
                        .step(format!("interface head: the gain ends ({state})"))
                        .until(gain_gone())
                        .deadline(SESSION_SECS)
                        .add();
                }
            }
        }
        script
    }

    /// The walk. Every beat waits on a world value.
    pub(super) fn script() -> AutopilotPlugin<GameStates> {
        let script = AutopilotPlugin::<GameStates>::new()
            .step("interface head: reach the main menu")
            .until(ui_node_present(NEW_GAME_BUTTON))
            .deadline(SESSION_SECS)
            .add()
            .click_named(
                "interface head: click New Game",
                NEW_GAME_BUTTON,
                ui_node_present(WORLD_NEXT_BUTTON),
                BEAT_DEADLINE_SECS * 3.0,
            )
            .step("interface head: name the world and enter the seed")
            .on_enter(|world: &mut World| {
                set_field_text(world, WORLD_NAME_FIELD, "Interface Head World");
                set_field_text(world, SEED_FIELD, &SEED.to_string());
            })
            .until(frames(2))
            .add()
            .step("interface head: the seed is drawn")
            .until(world_seed_drawn())
            .deadline(SESSION_SECS)
            .add()
            .click_named(
                "interface head: click Next",
                WORLD_NEXT_BUTTON,
                ui_node_present(CREATE_WORLD_BUTTON),
                BEAT_DEADLINE_SECS * 3.0,
            )
            .click_named(
                "interface head: pick the start role",
                START_ROLE_BUTTON,
                pointer_released(),
                BEAT_DEADLINE_SECS * 3.0,
            )
            .click_named(
                "interface head: click Create",
                CREATE_WORLD_BUTTON,
                state_is(GameStates::Playing),
                SESSION_SECS,
            )
            .step("interface head: the start docks the player")
            .until(and(
                and(player_docked(), scenario_is_built()),
                frames(SETTLE_FRAMES),
            ))
            .deadline(SESSION_SECS)
            .add();
        let script = tap_tab(script, "to open the interface", interface_open());
        let script = read_the_compact_row(script);
        let script = read_the_matrix(script, true);
        let script = tap_tab(script, "to close the interface", interface_shut());
        let script = script
            .step("interface head: undock")
            .on_enter(|world: &mut World| {
                let player = the_player(world).expect("interface head: one player ship");
                world.trigger(DockingReleaseRequest { entity: player });
            })
            .until(and(player_free(), frames(SETTLE_FRAMES)))
            .deadline(SESSION_SECS)
            .add();
        let script = tap_tab(script, "to open the interface again", interface_open());
        read_the_matrix(script, false)
            .step("interface head: report")
            .on_enter(|world: &mut World| {
                let faults = &world.resource::<HeadFaults>().0;
                assert!(
                    faults.is_empty(),
                    "interface head: {} faults:\n{}",
                    faults.len(),
                    faults.join("\n")
                );
                nova_probe::probe_marker(
                    world,
                    "outcome: the head row shows every part in order",
                    serde_json::json!({ "sizes": SIZES.len(), "themes": THEMES.len() }),
                );
                nova_probe::probe_marker(
                    world,
                    "outcome: the gain stands clear of the tabs and the balance",
                    serde_json::json!({ "gain_cr": GAIN_CR }),
                );
                nova_probe::probe_marker(
                    world,
                    "outcome: the smallest window reaches every pane",
                    serde_json::json!({ "panes": TABS.len(), "themes": THEMES.len() }),
                );
                info!("interface head: PASS");
            })
            .add()
    }
}
