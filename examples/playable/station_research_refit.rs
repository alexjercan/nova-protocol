//! station_research_refit: research the twin PDC on a small station you
//! own, fly the station and fire its gun, then fit the twin PDC to the ship
//! docked there.
//!
//! The void is `shared/ships_stations_void.rs`'s base cast, whose module
//! doc lists the DISCLOSED FIXTURE STATE: SHOP, a living station on your
//! side that you dock at, and HOME, a station you own 4 km off. Your tender
//! spawns on SHOP's one collar and docks. On top of that, once you buy SHOP
//! (it then reads `Owned station`):
//!
//! - SHOP holds the T1 core only, and your research holds the T1 core and
//!   Point Defence, so SHOP's Catalogue lists the single PDC and no twin
//!   PDC;
//! - SHOP takes [`PACKS`] Research packs, [`ROUNDS`] PDC rounds and the
//!   parts of one PDC into its hold, and its balance is [`SHOP_CREDITS`];
//!   the tender takes the parts of one twin PDC into its hold;
//! - the world's tree restates Twin PDC and Ammo Craft Speed I as a mod restates
//!   a base node: [`UNITS`] units of [`UNIT_SECS`] s each, so the queue
//!   ends within minutes.
//!
//! What to try:
//!
//! 1. `Tab`, the Stations tab: buy SHOP. The Research tab: pick Twin PDC
//!    and press Research, then Ammo Craft Speed I and Research, and First on
//!    Ammo Craft Speed I: it runs first. The tender's hold has no packs, so the head
//!    waits;
//! 2. the Stations tab: Switch on SHOP. The queue runs, each unit paid
//!    from SHOP's hold, while you fly SHOP. RCS moves it. The Hull tab's
//!    Catalogue fits a PDC to SHOP from SHOP's books; raise the weapons
//!    (RMB) and fire (LMB);
//! 3. once Twin PDC is Done, the Ships tab: Switch on the tender's row. The
//!    tender's Hull tab Catalogue lists the twin PDC from your research:
//!    fit it. Rename the tender with the pen beside its name on the Hull
//!    tab;
//! 4. the Stations tab: Switch on SHOP flies SHOP again.
//!
//! ```text
//! nix develop --command cargo run --example station_research_refit --features debug
//! ```
//!
//! No deadline ends the run unless `NOVA_AUTOPILOT=1` is set. Then a smoke
//! walk buys SHOP through the Stations pane's deal and stages its research,
//! queues Twin PDC, then Ammo Craft Speed I, by Research and moves it
//! First, and checks the queue. It clicks Switch on SHOP's detail and checks
//! the camera on SHOP, holds an RCS command until SHOP moves and another
//! until it stops, and fits a kinetic PDC to SHOP from its own Catalogue
//! with the ghost. It raises the weapons and holds the trigger until a round
//! leaves, waits on SHOP for both nodes to end, Ammo Craft Speed I first, then
//! clicks Switch on the tender's Ships row. It fits the twin PDC to the tender,
//! renames it, and clicks Switch on SHOP's detail. Holding the RCS command
//! and the trigger writes what the player's keys write. With
//! `NOVA_CAPTURE=1` it shoots each stage in both themes:
//! `research-refit-queue-<theme>.png` (SHOP's tree and queue),
//! `research-refit-fire-<theme>.png` (SHOP firing its PDC),
//! `research-refit-done-<theme>.png` (both nodes Done),
//! `research-refit-twin-<theme>.png` (the twin PDC on the tender),
//! `research-refit-rename-<theme>.png`, `research-refit-named-<theme>.png`
//! and `research-refit-back-<theme>.png` (SHOP flown again).

#[expect(dead_code, reason = "this example flies the tender and moors no spar")]
#[path = "shared/docking_pair.rs"]
mod docking_pair;
#[path = "../screenshots/shared/kit.rs"]
mod kit;
#[path = "shared/open_world_stage.rs"]
mod open_world_stage;
#[path = "shared/ships_stations_void.rs"]
mod ships_stations_void;
#[path = "shared/station_void.rs"]
mod station_void;

use bevy::prelude::*;
use clap::Parser;
use nova_protocol::{nova_debug::diagnostics, prelude::*};

#[derive(Parser)]
#[command(name = "station_research_refit")]
#[command(version = "1.0.0")]
#[command(
    about = "Research the twin PDC on a station you own, fly the station, fit the twin PDC to a ship",
    long_about = None
)]
struct Cli {
    /// Capture the refitted ship at SHOP for the landing page.
    #[arg(long)]
    landing_build: bool,
}

/// The Research packs SHOP takes into its hold: one a unit, two spare.
const PACKS: u32 = 2 * UNITS + 2;
/// The PDC rounds SHOP takes into its hold for the gun the walk fits.
const ROUNDS: u32 = 400;
/// SHOP's balance once bought: its own refit pays from it.
const SHOP_CREDITS: u32 = 200_000;
/// The units the restated Twin PDC and Ammo Craft Speed I take.
const UNITS: u32 = 2;
/// The seconds one unit takes.
const UNIT_SECS: f32 = 10.0;
/// The nodes the walk queues.
const TWIN: &str = "base/twin_pdc";
const AMMO: &str = "base/ammo_time_1";
/// The node your research holds past the root, which opens the single PDC.
const POINT_DEFENCE: &str = "base/pdc_ammo";
/// The parts the walk fits.
const PDC: &str = "base/pdc_kinetic_turret_section";
const TWIN_PDC: &str = "base/pdc_twin_kinetic_turret_section";

fn main() -> bevy::app::AppExit {
    let cli = Cli::parse();
    let mut app = AppBuilder::new()
        .with_game_plugins(ships_stations_void::plugin)
        .build();
    if std::env::var_os("NOVA_AUTOPILOT").is_none() {
        app.add_plugins(diagnostics::DiagnosticsHintPlugin::new(
            "Tab, Stations: buy SHOP. Research: Twin PDC, Ammo Craft Speed I, First. Switch to SHOP, fire, Switch back, fit the twin PDC.",
        ));
    } else {
        app.insert_resource(bevy::ecs::error::FallbackErrorHandler(
            bevy::ecs::error::panic,
        ));
        app.add_systems(
            Startup,
            nova_protocol::nova_debug::harness::force_capture_resolution,
        );
    }
    app.init_resource::<smoke::Walk>()
        .add_observer(smoke::count_rounds)
        .add_systems(FixedPreUpdate, smoke::hold_rcs)
        .add_systems(
            Update,
            (smoke::hold_the_trigger, smoke::record_landings).run_if(in_state(GameStates::Playing)),
        );
    app.add_plugins(smoke::script(cli.landing_build));
    app.run()
}

/// SHOP's research and stock, once it is yours: the T1 core only, the
/// packs, rounds, PDC parts and credits, and the restated nodes; your
/// research holds Point Defence; and the twin PDC's parts in the tender's
/// hold.
fn stage_shop(world: &mut World, shop: Entity) {
    let tree = world.resource::<GameResearchTree>().clone();
    let restated = [TWIN, AMMO].map(|id| {
        let mut node = tree
            .get(&id.into())
            .expect("station_research_refit: the base tree holds the queued nodes")
            .clone();
        for line in &mut node.costs {
            line.count = UNITS;
            line.duration_secs = UNIT_SECS;
        }
        node
    });
    let tree = GameResearchTree::new(tree.iter().cloned().chain(restated));
    let root: std::collections::BTreeSet<ResearchNodeDesignId> = [tree
        .starting_nodes()
        .next()
        .expect("station_research_refit: the merged tree has a root")
        .id
        .clone()]
    .into();
    let mut research = world.resource_mut::<PlayerResearch>();
    research.done.insert(POINT_DEFENCE.into());
    let own = StationResearch(root);
    let set = research.at_station(&own);
    let builds = StationBuilds(tree.sections(world.resource::<GameRecipes>(), &set));
    world.entity_mut(shop).insert((builds, own));
    world.insert_resource(tree);
    let items = world.resource::<GameItems>().clone();
    let parts_of = |world: &World, id: &str| -> Vec<(ItemDesignId, u32)> {
        world
            .resource::<GameRecipes>()
            .section_recipe(id)
            .expect("station_research_refit: the fitted part has an assembly recipe")
            .inputs
            .clone()
    };
    let (pdc, twin) = (parts_of(world, PDC), parts_of(world, TWIN_PDC));
    if let Some(mut hold) = world.get_mut::<ShipInventory>(shop) {
        hold.add(&items, &"base/ResearchPack".into(), PACKS);
        hold.add(&items, &"base/PdcRound".into(), ROUNDS);
        for (part, count) in &pdc {
            hold.add(&items, part, *count);
        }
    }
    let tender = world
        .query_filtered::<Entity, With<PlayerSpaceshipMarker>>()
        .iter(world)
        .next();
    if let Some(mut hold) = tender.and_then(|tender| world.get_mut::<ShipInventory>(tender)) {
        for (part, count) in &twin {
            hold.add(&items, part, *count);
        }
    }
    if let Some(mut credits) = world.get_mut::<ShipCredits>(shop) {
        credits.0 = SHOP_CREDITS;
    }
}

mod smoke {
    use std::sync::Arc;

    use avian3d::prelude::{ComputedCenterOfMass, LinearVelocity};
    use bevy::input::keyboard::Key;
    use nova_protocol::{
        nova_debug::harness::{
            press_action, release_action, shoot, AutopilotPlugin, Predicate, SHOT_DEADLINE_SECS,
        },
        nova_interface::{
            deals::prelude::StationBuyCommand,
            hull::{
                prelude::{
                    hull_ghost_aim, hull_view_window_px, HULL_PART_FILTER_PREFIX, HULL_PART_PREFIX,
                    HULL_VIEW_PREFIX,
                },
                HullRuntime,
            },
            pane::InterfacePaneType,
            prelude::{HULL_RENAME, HULL_RENAME_FIELD},
            research::prelude::{ResearchRuntime, RESEARCH_FIRST, RESEARCH_START, RESEARCH_TREE},
            ships::prelude::{ShipJobFilterType, ShipKeyType, ShipsRuntime, SHIPS_SWITCH},
            stations::prelude::{StationPickType, StationsRuntime, STATIONS_SWITCH},
        },
        nova_ship::{
            prelude::{live_structure_anchor, ChaseCameraInput, RcsIntent},
            sections::turret_section::RoundFired,
        },
    };
    use nova_ui::{
        prelude::{DetailName, EllipsisText, TextFieldFocused, TextFieldValue},
        theme::{ActiveUiTheme, SelectedUiTheme},
    };
    use ships_stations_void::{body_id, books, staged, Staging, SHOP_ID};

    use super::*;

    /// Seconds the walk gives the void to load, land and dock.
    const LOAD_SECS: f32 = 240.0;
    /// Seconds one beat gets.
    const BEAT_SECS: f32 = 120.0;
    /// Seconds the queue gets to end.
    const QUEUE_SECS: f32 = 600.0;
    /// Frames a pane or the camera gets to settle before a check or a shot.
    const SETTLE_FRAMES: u32 = 20;
    /// Frames the pointer rests on one socket pose before the next.
    const AIM_FRAMES: u32 = 6;
    /// How far an aim sits from a socket toward its section's centre, as a
    /// share of the way.
    const AIM_INSET: f32 = 0.15;
    /// The quarter turns a part may take at one socket.
    const ROLLS: u32 = 4;
    /// How far the chase anchor may stand from its subject's, engine units.
    const ANCHOR_SLACK: f32 = 0.05;
    /// The speed SHOP reaches on the held RCS command, engine units a
    /// second, before the walk lets go.
    const PUSH_SPEED: f32 = 0.5;
    /// The speed under which the walk counts SHOP stopped again.
    const STOP_SPEED: f32 = 0.2;
    /// The name the walk gives the tender.
    const SHIP_NAME: &str = "Kestrel";
    /// The themes each stage is shot in, by id and file tag.
    const THEMES: [(&str, &str); 2] = [
        (nova_ui::theme::PHOSPHOR_THEME_ID, "phosphor"),
        (nova_ui::theme::HARDWARE_THEME_ID, "hardware"),
    ];

    /// What the walk holds and records.
    #[derive(Resource, Default, Debug)]
    pub(super) struct Walk {
        /// The tender's root, recorded while it holds the control: parked,
        /// it loses its scenario id.
        tender: Option<Entity>,
        /// The RCS command held on the controlled root.
        rcs: Option<Vec3>,
        /// While braking: the world direction SHOP moved in when the brake
        /// began. The command stops on the tick SHOP stops moving that way.
        brake: Option<Vec3>,
        /// The trigger is held.
        trigger: bool,
        /// Rounds fired while the trigger is held.
        rounds: u32,
        /// The queued nodes in the order they joined your research.
        landed: Vec<String>,
        /// The part fit under way.
        fit: Option<Fit>,
    }

    /// One part fit: the controlled hull's section count before it, the
    /// hull-local points the pointer aims through, the one it is on
    /// (`usize::MAX` before the first) and the pose steps taken there.
    #[derive(Clone, Debug)]
    struct Fit {
        sections: usize,
        aims: Vec<Vec3>,
        aiming: usize,
        steps: u32,
    }

    /// Write the held RCS command into the controlled root's intent each
    /// tick, as a held key writes it. A brake lets go on the tick the root
    /// stops moving the way it moved when the brake began.
    pub(super) fn hold_rcs(
        mut walk: ResMut<Walk>,
        mut q_player: Query<(&mut RcsIntent, &LinearVelocity), With<PlayerSpaceshipMarker>>,
    ) {
        let Some(command) = walk.rcs else {
            return;
        };
        for (mut intent, velocity) in &mut q_player {
            if walk.brake.is_some_and(|way| velocity.0.dot(way) <= 0.0) {
                walk.rcs = None;
                walk.brake = None;
                intent.0 = Vec3::ZERO;
                continue;
            }
            intent.0 = command;
        }
    }

    /// While the walk holds the trigger: press the combat stance each frame,
    /// and once the safety reads hot, hold the controlled root's turret
    /// triggers. A press while cold never latches.
    pub(super) fn hold_the_trigger(world: &mut World) {
        if !world.resource::<Walk>().trigger {
            return;
        }
        drive_action(world, "combat_stance", InputPhase::Press);
        let Some(player) = player(world) else {
            return;
        };
        if !world.get::<WeaponsHot>(player).is_some_and(|hot| hot.0) {
            return;
        }
        let mut turrets = world.query::<(&ChildOf, &mut TurretSectionInput)>();
        for (&ChildOf(hull), mut input) in turrets.iter_mut(world) {
            if hull == player && !input.0 {
                input.0 = true;
            }
        }
    }

    /// Count each round that leaves a muzzle while the trigger is held.
    pub(super) fn count_rounds(_: On<RoundFired>, mut walk: ResMut<Walk>) {
        if walk.trigger {
            walk.rounds += 1;
        }
    }

    /// Record each queued node as it joins your research.
    pub(super) fn record_landings(world: &mut World) {
        let Some(research) = world.get_resource::<PlayerResearch>() else {
            return;
        };
        let new: Vec<String> = [AMMO, TWIN]
            .into_iter()
            .filter(|node| research.holds(&ResearchNodeDesignId::from(*node)))
            .map(str::to_string)
            .filter(|node| !world.resource::<Walk>().landed.contains(node))
            .collect();
        world.resource_mut::<Walk>().landed.extend(new);
    }

    fn when(check: impl Fn(&World) -> bool + Send + Sync + 'static) -> Arc<Predicate> {
        Arc::new(check)
    }

    /// The controlled root.
    fn player(world: &World) -> Option<Entity> {
        let mut players = world.try_query_filtered::<Entity, With<PlayerSpaceshipMarker>>()?;
        players.single(world).ok()
    }

    /// SHOP's root.
    fn shop(world: &World) -> Entity {
        staged(world, SHOP_ID).expect("station_research_refit: SHOP stands")
    }

    /// The tender: the hull the void spawns the player in.
    fn tender(world: &World) -> Entity {
        world
            .resource::<Walk>()
            .tender
            .expect("station_research_refit: the tender is recorded")
    }

    /// Your research queue, as ids.
    fn research_queue(world: &World) -> Vec<String> {
        world
            .get_resource::<PlayerResearch>()
            .map_or_else(Vec::new, |research| {
                research.queue.iter().map(ToString::to_string).collect()
            })
    }

    /// Whether your research holds `node`.
    fn holds(world: &World, node: &str) -> bool {
        world
            .get_resource::<PlayerResearch>()
            .is_some_and(|research| research.holds(&ResearchNodeDesignId::from(node)))
    }

    /// Whether SHOP's catalogue builds `part`.
    fn shop_builds(world: &World, part: &str) -> bool {
        world
            .get::<StationBuilds>(shop(world))
            .is_some_and(|builds| builds.0.iter().any(|each| each == part))
    }

    /// SHOP's speed, engine units a second.
    fn shop_speed(world: &World) -> f32 {
        world
            .get::<LinearVelocity>(shop(world))
            .map_or(0.0, |velocity| velocity.0.length())
    }

    /// Whether the chase camera anchors on `root`'s live centre of mass.
    fn camera_on(world: &mut World, root: Entity) -> bool {
        let at = live_structure_anchor(
            world
                .get::<Transform>(root)
                .expect("a root has a transform"),
            world.get::<ComputedCenterOfMass>(root),
        );
        let mut cameras = world.query::<&ChaseCameraInput>();
        cameras
            .single(world)
            .is_ok_and(|input| input.anchor_pos.distance(at) < ANCHOR_SLACK)
    }

    /// The sections of the controlled root that build `part`.
    fn parts_on_player(world: &World, part: &str) -> usize {
        let Some(mut designs) =
            world.try_query_filtered::<&ShipDesignSections, With<PlayerSpaceshipMarker>>()
        else {
            return 0;
        };
        designs.iter(world).next().map_or(0, |design| {
            design
                .0
                .iter()
                .filter(|section| section.config.base.id == part)
                .count()
        })
    }

    /// The live sections of the controlled root.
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

    /// A point beside each free socket of each live section of the
    /// controlled root, in design order, where the pointer aims the ghost.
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

    fn ghost_is_valid(world: &World) -> bool {
        hull_ghost_aim(world).is_some_and(|(_, _, valid)| valid)
    }

    /// Point at the free sockets in turn and, at each, step the part's
    /// mating socket and roll it, `AIM_FRAMES` frames a pose, until the
    /// ghost stands valid.
    fn aim_the_ghost(world: &mut World, _elapsed: f32, frame: u32) {
        if frame % AIM_FRAMES == 1 {
            release_action("hull_part_socket")(world);
            release_action("hull_part_roll")(world);
        }
        if ghost_is_valid(world) || !frame.is_multiple_of(AIM_FRAMES) {
            return;
        }
        let Some(fit) = world.resource::<Walk>().fit.clone() else {
            return;
        };
        let sockets = world
            .resource::<HeldPart>()
            .id()
            .and_then(|part| world.resource::<GameSections>().get_section(part))
            .map_or(1, |part| part.base.link_points.len().max(1) as u32);
        if fit.aiming < fit.aims.len() && fit.steps + 1 < sockets * ROLLS {
            let action = if (fit.steps + 1).is_multiple_of(sockets) {
                "hull_part_roll"
            } else {
                "hull_part_socket"
            };
            press_action(action)(world);
            if let Some(fit) = world.resource_mut::<Walk>().fit.as_mut() {
                fit.steps += 1;
            }
            return;
        }
        let aiming = fit.aiming.wrapping_add(1) % fit.aims.len().max(1);
        if let Some(fit) = world.resource_mut::<Walk>().fit.as_mut() {
            fit.aiming = aiming;
            fit.steps = 0;
        }
        if let Some(pixel) = fit
            .aims
            .get(aiming)
            .and_then(|&aim| hull_view_window_px(world, aim))
        {
            move_cursor(pixel)(world);
        }
    }

    /// Replace the open title field's name with `name` by real keys: End,
    /// one Backspace per character there, then the characters.
    fn type_name(world: &mut World, name: &str) {
        let held = world
            .query::<(&Name, &TextFieldValue)>()
            .iter(world)
            .find(|(each, _)| each.as_str() == HULL_RENAME_FIELD)
            .map_or(0, |(_, value)| value.0.chars().count());
        press_edit_key(Key::End)(world);
        for _ in 0..held {
            press_edit_key(Key::Backspace)(world);
        }
        type_text(name)(world);
    }

    /// The name the open pane's title shows.
    fn title_shown(world: &World) -> Option<String> {
        world
            .try_query_filtered::<&EllipsisText, With<DetailName>>()?
            .iter(world)
            .next()
            .map(|text| text.0.clone())
    }

    /// Whether the open pane's title field has the caret.
    fn title_editing(world: &World) -> bool {
        world
            .try_query::<(&Name, Has<TextFieldFocused>)>()
            .is_some_and(|mut fields| {
                fields
                    .iter(world)
                    .any(|(each, focused)| each.as_str() == HULL_RENAME_FIELD && focused)
            })
    }

    /// Shoot the frame as it stands in each of [`THEMES`] as
    /// `research-refit-{stage}-{theme}.png`, then go back to the default
    /// theme.
    fn shoot_in_themes(
        mut script: AutopilotPlugin<GameStates>,
        stage: &'static str,
    ) -> AutopilotPlugin<GameStates> {
        for (theme, tag) in THEMES {
            let shot = format!("research-refit-{stage}-{tag}.png");
            let wait = shot.clone();
            script = script
                .step(format!("research refit: {stage} in {tag}"))
                .on_enter(move |world: &mut World| {
                    world.resource_mut::<SelectedUiTheme>().0 = theme.to_string();
                })
                .until(when(move |world| {
                    world.resource::<ActiveUiTheme>().id() == theme
                }))
                .deadline(BEAT_SECS)
                .add()
                .step(format!("research refit: settle {stage} in {tag}"))
                .until(frames(SETTLE_FRAMES))
                .add()
                .step(format!("research refit: shoot {shot}"))
                .on_enter(move |world: &mut World| shoot(world, &shot))
                .until(shot_written(&wait))
                .deadline(SHOT_DEADLINE_SECS)
                .add();
        }
        script
            .step(format!("research refit: {stage} back to the default theme"))
            .on_enter(|world: &mut World| {
                *world.resource_mut::<SelectedUiTheme>() = SelectedUiTheme::default();
            })
            .until(frames(SETTLE_FRAMES))
            .add()
    }

    /// Close the interface: the world runs and the camera follows again.
    fn close(script: AutopilotPlugin<GameStates>, label: &str) -> AutopilotPlugin<GameStates> {
        script
            .step(format!("research refit: close the interface {label}"))
            .on_enter(|world: &mut World| {
                world
                    .resource_mut::<NextState<PauseStates>>()
                    .set(PauseStates::Unpaused);
            })
            .until(when(|world| {
                !station_void::interface_up(world.get_resource::<State<PauseStates>>())
            }))
            .deadline(BEAT_SECS)
            .add()
            .step(format!("research refit: settle {label}"))
            .until(frames(SETTLE_FRAMES))
            .add()
    }

    /// Pick `node` on the Research tab and press Research, until your queue
    /// reads `queue`.
    fn research(
        script: AutopilotPlugin<GameStates>,
        node: &'static str,
        queue: &'static [&'static str],
    ) -> AutopilotPlugin<GameStates> {
        script
            .step(format!("research refit: pick {node}"))
            .on_enter(move |world: &mut World| {
                world.resource_mut::<ResearchRuntime>().picked = Some(node.into());
                station_void::open_pane(world, InterfacePaneType::Research);
            })
            .until(ui_node_present(RESEARCH_START))
            .deadline(BEAT_SECS)
            .add()
            .step(format!("research refit: settle {node}"))
            .until(frames(SETTLE_FRAMES))
            .add()
            .click_named(
                &format!("research refit: Research {node}"),
                RESEARCH_START,
                when(move |world| research_queue(world) == queue),
                BEAT_SECS,
            )
    }

    /// Fit `part` to the controlled root from its Hull tab's Catalogue: pick
    /// its row, press Place, aim the ghost until it stands valid and click.
    fn fit(
        script: AutopilotPlugin<GameStates>,
        part: &'static str,
        filter: &'static str,
    ) -> AutopilotPlugin<GameStates> {
        let catalogue = format!("{HULL_VIEW_PREFIX}Catalogue");
        let tile = format!("{HULL_PART_PREFIX}{part}");
        let tile_up = tile.clone();
        script
            .step(format!("research refit: open the Hull tab for {part}"))
            .on_enter(|world: &mut World| {
                station_void::open_pane(world, InterfacePaneType::Hull);
            })
            .until(ui_node_present(catalogue.clone()))
            .deadline(BEAT_SECS)
            .add()
            .step(format!("research refit: note the hull before {part}"))
            .on_enter(|world: &mut World| {
                let fit = Fit {
                    sections: player_sections(world),
                    aims: free_socket_aims(world),
                    aiming: usize::MAX,
                    steps: 0,
                };
                world.resource_mut::<Walk>().fit = Some(fit);
            })
            .until(frames(1))
            .add()
            .click_named(
                &format!("research refit: open the Catalogue for {part}"),
                &catalogue,
                ui_node_present(format!("{HULL_PART_FILTER_PREFIX}{filter}")),
                BEAT_SECS,
            )
            .click_named(
                &format!("research refit: filter the Catalogue to {filter}"),
                &format!("{HULL_PART_FILTER_PREFIX}{filter}"),
                when(move |world| {
                    world.resource::<HullRuntime>().catalogue_filter().label() == filter
                        && ui_node_present(tile_up.clone())(world)
                }),
                BEAT_SECS,
            )
            .click_named(
                &format!("research refit: pick the {part} row"),
                &tile,
                when(move |world| world.resource::<HullRuntime>().catalogue_picked() == Some(part)),
                BEAT_SECS,
            )
            .click_named(
                &format!("research refit: place {part}"),
                "HullPlace",
                when(move |world| world.resource::<HeldPart>().id() == Some(part)),
                BEAT_SECS,
            )
            .step(format!("research refit: aim {part} at a free socket"))
            .each(aim_the_ghost)
            .until(when(ghost_is_valid))
            .diagnose(|world| {
                format!(
                    "{:?}, aim {:?}",
                    world.resource::<Walk>().fit,
                    hull_ghost_aim(world)
                )
            })
            .deadline(BEAT_SECS * 2.0)
            .add()
            .step(format!("research refit: let the pose keys up for {part}"))
            .on_enter(|world: &mut World| {
                release_action("hull_part_roll")(world);
                release_action("hull_part_socket")(world);
            })
            .until(frames(SETTLE_FRAMES))
            .add()
            .step(format!("research refit: press on the {part} ghost"))
            .on_enter(press_mouse(MouseButton::Left))
            .until(pointer_pressed())
            .deadline(BEAT_SECS)
            .add()
            .step(format!("research refit: release on the {part} ghost"))
            .on_enter(release_mouse(MouseButton::Left))
            .until(when(|world| {
                world
                    .resource::<Walk>()
                    .fit
                    .as_ref()
                    .is_some_and(|fit| player_sections(world) > fit.sections)
            }))
            .diagnose(|world| format!("{:?}", world.resource::<Walk>().fit))
            .deadline(BEAT_SECS)
            .add()
            .step(format!("research refit: settle {part}"))
            .until(frames(SETTLE_FRAMES))
            .add()
            .step(format!("research refit: check {part}"))
            .on_enter(move |world: &mut World| {
                let count = parts_on_player(world, part);
                assert!(
                    count > 0,
                    "station_research_refit: the controlled hull carries {part}"
                );
                world.resource_mut::<Walk>().fit = None;
                info!("station_research_refit: PASS the Catalogue fits {part}");
            })
            .until(frames(1))
            .add()
    }

    /// Show `ship` on the Ships tab.
    fn ships_on(world: &mut World, ship: Entity) {
        let mut runtime = world.resource_mut::<ShipsRuntime>();
        runtime.show(ShipJobFilterType::All, None);
        runtime.picked = Some(ShipKeyType::Ship(ship));
        station_void::open_pane(world, InterfacePaneType::Ships);
    }

    /// The smoke walk. Inert unless `NOVA_AUTOPILOT` is set.
    pub(super) fn script(landing_build: bool) -> AutopilotPlugin<GameStates> {
        let script = AutopilotPlugin::<GameStates>::new()
            .step("research refit: load the void and dock at SHOP")
            .enter(GameStates::Loading)
            .until(when(|world| {
                world
                    .get_resource::<Staging>()
                    .is_some_and(|staging| staging.docked && staging.owned)
            }))
            .diagnose(|world| format!("{:?}", world.get_resource::<Staging>()))
            .deadline(LOAD_SECS)
            .add()
            .step("research refit: buy SHOP")
            .on_enter(|world: &mut World| {
                world.write_message(StationBuyCommand);
            })
            .until(when(|world| {
                world.get::<OwnedStationMarker>(shop(world)).is_some()
                    && books(world, SHOP_ID).is_some()
            }))
            .deadline(BEAT_SECS)
            .add()
            .step("research refit: stage SHOP's research")
            .on_enter(|world: &mut World| {
                world.resource_mut::<Walk>().tender = player(world);
                stage_shop(world, shop(world));
            })
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("research refit: check SHOP holds the core only")
            .on_enter(|world: &mut World| {
                assert!(
                    !holds(world, TWIN) && !shop_builds(world, TWIN_PDC),
                    "station_research_refit: you hold no Twin PDC and SHOP builds no twin PDC"
                );
                assert!(
                    shop_builds(world, PDC),
                    "station_research_refit: SHOP builds the kinetic PDC from Point Defence"
                );
                info!("station_research_refit: PASS SHOP builds the single PDC and no twin PDC");
            })
            .until(frames(1))
            .add();
        let script = research(script, TWIN, &[TWIN]);
        let script = research(script, AMMO, &[TWIN, AMMO])
            .click_named(
                "research refit: First on Ammo Craft Speed I",
                RESEARCH_FIRST,
                when(|world| research_queue(world) == [AMMO, TWIN]),
                BEAT_SECS,
            )
            .step("research refit: settle the queue")
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("research refit: check the queue")
            .on_enter(|world: &mut World| {
                info!(
                    "station_research_refit: PASS First runs Ammo Craft Speed I ahead of Twin PDC: {:?}",
                    research_queue(world)
                );
            })
            .until(frames(1))
            .add();
        let script = shoot_in_themes(script, "queue")
            .step("research refit: open SHOP on the Stations tab")
            .on_enter(|world: &mut World| {
                world.resource_mut::<StationsRuntime>().picked =
                    Some(StationPickType::Owned(body_id(SHOP_ID)));
                station_void::open_pane(world, InterfacePaneType::Stations);
            })
            .until(ui_node_present(STATIONS_SWITCH))
            .deadline(BEAT_SECS)
            .add()
            .step("research refit: settle SHOP's detail")
            .until(frames(SETTLE_FRAMES))
            .add()
            .click_named(
                "research refit: switch to SHOP",
                STATIONS_SWITCH,
                when(|world| player(world) == Some(shop(world))),
                BEAT_SECS,
            );
        let script = close(script, "on SHOP")
            .step("research refit: check the control on SHOP")
            .on_enter(|world: &mut World| {
                let (shop, tender) = (shop(world), tender(world));
                assert!(
                    camera_on(world, shop) && !camera_on(world, tender),
                    "station_research_refit: the chase camera orbits SHOP"
                );
                info!("station_research_refit: PASS the Switch moves the control onto SHOP");
            })
            .until(frames(1))
            .add()
            .step("research refit: push SHOP on RCS")
            .on_enter(|world: &mut World| {
                world.resource_mut::<Walk>().rcs = Some(Vec3::X);
            })
            .until(when(|world| shop_speed(world) > PUSH_SPEED))
            .diagnose(|world| format!("SHOP speed {}", shop_speed(world)))
            .deadline(BEAT_SECS)
            .add()
            .step("research refit: brake SHOP on RCS")
            .on_enter(|world: &mut World| {
                let speed = shop_speed(world);
                info!("station_research_refit: PASS RCS moves SHOP at {speed}");
                let way = world
                    .get::<LinearVelocity>(shop(world))
                    .map_or(Vec3::ZERO, |velocity| velocity.0.normalize_or_zero());
                let mut walk = world.resource_mut::<Walk>();
                walk.brake = Some(way);
                walk.rcs = Some(Vec3::NEG_X);
            })
            .until(when(|world| {
                world.resource::<Walk>().rcs.is_none() && shop_speed(world) < STOP_SPEED
            }))
            .diagnose(|world| format!("SHOP speed {}", shop_speed(world)))
            .deadline(BEAT_SECS)
            .add()
            .step("research refit: let go of RCS")
            .on_enter(|world: &mut World| {
                world.resource_mut::<Walk>().rcs = None;
                if let Some(player) = player(world) {
                    if let Some(mut intent) = world.get_mut::<RcsIntent>(player) {
                        intent.0 = Vec3::ZERO;
                    }
                }
            })
            .until(frames(SETTLE_FRAMES))
            .add();
        let script = fit(script, PDC, "Weapons");
        let script = close(script, "with SHOP's PDC")
            .step("research refit: fire SHOP's PDC")
            .on_enter(|world: &mut World| {
                let mut walk = world.resource_mut::<Walk>();
                walk.trigger = true;
                walk.rounds = 0;
            })
            .until(when(|world| world.resource::<Walk>().rounds > 0))
            .diagnose(|world| {
                let player = player(world);
                format!(
                    "rounds {}, hot {:?}",
                    world.resource::<Walk>().rounds,
                    player.and_then(|player| world.get::<WeaponsHot>(player).map(|hot| hot.0))
                )
            })
            .deadline(BEAT_SECS)
            .add();
        let script = shoot_in_themes(script, "fire")
            .step("research refit: let go of the trigger")
            .on_enter(|world: &mut World| {
                let mut walk = world.resource_mut::<Walk>();
                walk.trigger = false;
                let rounds = walk.rounds;
                let player = player(world);
                let mut turrets = world.query::<(&ChildOf, &mut TurretSectionInput)>();
                for (&ChildOf(hull), mut input) in turrets.iter_mut(world) {
                    if Some(hull) == player {
                        input.0 = false;
                    }
                }
                drive_action(world, "combat_stance", InputPhase::Release);
                info!("station_research_refit: PASS SHOP's PDC fires {rounds} rounds");
            })
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("research refit: let the queue end")
            .until(when(|world| holds(world, TWIN) && holds(world, AMMO)))
            .diagnose(|world| {
                format!(
                    "queue {:?}, landed {:?}",
                    research_queue(world),
                    world.resource::<Walk>().landed
                )
            })
            .deadline(QUEUE_SECS)
            .add()
            .step("research refit: check the queue ended")
            .on_enter(|world: &mut World| {
                let landed = world.resource::<Walk>().landed.clone();
                assert_eq!(
                    landed,
                    [AMMO, TWIN],
                    "station_research_refit: Ammo Craft Speed I ends first, then Twin PDC"
                );
                assert!(
                    research_queue(world).is_empty() && shop_builds(world, TWIN_PDC),
                    "station_research_refit: the queue is empty and SHOP builds the twin PDC"
                );
                info!(
                    "station_research_refit: PASS Ammo Craft Speed I, then Twin PDC end; SHOP builds \
                     the twin PDC"
                );
            })
            .until(frames(1))
            .add()
            .step("research refit: pick the tender on the Ships tab, on SHOP")
            .on_enter(|world: &mut World| {
                let ship = tender(world);
                ships_on(world, ship);
            })
            .until(ui_node_present(SHIPS_SWITCH))
            .deadline(BEAT_SECS)
            .add()
            .step("research refit: settle the tender's row, on SHOP")
            .until(frames(SETTLE_FRAMES))
            .add()
            .click_named(
                "research refit: switch from SHOP to the tender",
                SHIPS_SWITCH,
                when(|world| player(world) == Some(tender(world))),
                BEAT_SECS,
            );
        let script = close(script, "on the tender")
            .step("research refit: open your research")
            .on_enter(|world: &mut World| {
                world.resource_mut::<ResearchRuntime>().picked = None;
                station_void::open_pane(world, InterfacePaneType::Research);
            })
            .until(ui_node_present(RESEARCH_TREE))
            .deadline(BEAT_SECS)
            .add();
        let script = shoot_in_themes(script, "done");
        let script = fit(script, TWIN_PDC, "Weapons");
        if landing_build {
            return close(script, "after the refit")
                .step("frame the refitted tender at SHOP")
                .on_enter(|world| {
                    use nova_protocol::nova_debug::harness::{
                        hide_dev_overlays, hide_hud, pose_camera,
                    };

                    let ship = player(world).expect("the refitted tender is the player ship");
                    assert!(world.get::<DockedShip>(ship).is_some());
                    let hull = world
                        .get::<GlobalTransform>(ship)
                        .expect("the tender has a world pose");
                    let station = world
                        .get::<GlobalTransform>(shop(world))
                        .expect("SHOP has a world pose");
                    let toward_ship = (hull.translation() - station.translation()).normalize();
                    let wing = hull.rotation() * Vec3::X;
                    let side = if wing.dot(toward_ship) >= 0.0 {
                        wing
                    } else {
                        -wing
                    };
                    let eye = hull.translation()
                        + side * 10.0
                        + toward_ship * 4.0
                        + (hull.rotation() * Vec3::Y) * 5.0;
                    let aim = hull.translation() - toward_ship * 2.0;
                    hide_dev_overlays(world);
                    hide_hud(world);
                    pose_camera(world, Meters3::from_engine(eye), Meters3::from_engine(aim));
                })
                .until(frames(SETTLE_FRAMES))
                .add()
                .step("capture the refitted tender")
                .on_enter(|world| shoot(world, "landing-build.png"))
                .until(shot_written("landing-build.png"))
                .deadline(BEAT_SECS)
                .add();
        }
        let script = shoot_in_themes(script, "twin")
            .step("research refit: open the tender's title on the Hull tab")
            .on_enter(|world: &mut World| {
                station_void::open_pane(world, InterfacePaneType::Hull);
            })
            .until(ui_node_present(HULL_RENAME))
            .deadline(BEAT_SECS)
            .add()
            .click_named(
                "research refit: press the pen beside the tender's name",
                HULL_RENAME,
                when(title_editing),
                BEAT_SECS,
            )
            .step(format!("research refit: type {SHIP_NAME}"))
            .on_enter(|world: &mut World| type_name(world, SHIP_NAME))
            .until(when(|world| {
                world
                    .try_query::<(&Name, &TextFieldValue)>()
                    .is_some_and(|mut fields| {
                        fields.iter(world).any(|(each, value)| {
                            each.as_str() == HULL_RENAME_FIELD && value.0 == SHIP_NAME
                        })
                    })
            }))
            .deadline(BEAT_SECS)
            .add();
        let script = shoot_in_themes(script, "rename")
            .step(format!(
                "research refit: Enter renames the tender to {SHIP_NAME}"
            ))
            .on_enter(press_edit_key(Key::Enter))
            .until(when(|world| {
                world.get::<Name>(tender(world)).map(Name::as_str) == Some(SHIP_NAME)
            }))
            .deadline(BEAT_SECS)
            .add();
        let script = script
            .step("research refit: settle the renamed tender")
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("research refit: check the renamed tender")
            .on_enter(|world: &mut World| {
                assert!(
                    !title_editing(world),
                    "station_research_refit: the title closes once the tender is {SHIP_NAME}"
                );
                assert_eq!(
                    title_shown(world).as_deref(),
                    Some(SHIP_NAME),
                    "station_research_refit: the redrawn title shows {SHIP_NAME}"
                );
                info!("station_research_refit: PASS Rename names the tender {SHIP_NAME}");
            })
            .until(frames(1))
            .add();
        let script = shoot_in_themes(script, "named")
            .step("research refit: open SHOP on the Stations tab, from the tender")
            .on_enter(|world: &mut World| {
                world.resource_mut::<StationsRuntime>().picked =
                    Some(StationPickType::Owned(body_id(SHOP_ID)));
                station_void::open_pane(world, InterfacePaneType::Stations);
            })
            .until(ui_node_present(STATIONS_SWITCH))
            .deadline(BEAT_SECS)
            .add()
            .step("research refit: settle SHOP's detail, from the tender")
            .until(frames(SETTLE_FRAMES))
            .add()
            .click_named(
                "research refit: switch back to SHOP",
                STATIONS_SWITCH,
                when(|world| player(world) == Some(shop(world))),
                BEAT_SECS,
            );
        let script = close(script, "back on SHOP")
            .step("research refit: check the control back on SHOP")
            .on_enter(|world: &mut World| {
                let (shop, tender) = (shop(world), tender(world));
                assert!(
                    camera_on(world, shop) && world.get::<PlayerSpaceshipMarker>(tender).is_none(),
                    "station_research_refit: SHOP holds the control; the tender holds none"
                );
                info!("station_research_refit: PASS Switch on SHOP's detail flies it again");
            })
            .until(frames(1))
            .add();
        shoot_in_themes(script, "back")
    }
}
