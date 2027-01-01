//! Scenario load, unload, and teardown: the observers that swap one running
//! scenario for the next, plus the scenario-liveness system gating.

use std::collections::BTreeSet;

use bevy::prelude::*;
use bevy_enhanced_input::prelude::*;
use bevy_rand::prelude::{ForkableRng, GlobalRng, WyRand};
use nova_events::{engine::GameEventQueue, prelude::*};
use nova_gameplay::prelude::*;
use nova_hud::prelude::*;
use nova_input::prelude::*;
use nova_ship::prelude::*;
use nova_sound::prelude::*;

use super::{scenario_is_live, GlobalEventHandlers, ScenarioLoaded};
use crate::prelude::*;

/// Ships act only while a scenario is live: gate the spaceship input/section
/// sets on [`scenario_is_live`]. Owned here rather than by the editor (which
/// used to gate these on its private Scenario state): scenario-liveness is
/// the gate's real meaning, and it holds for every consumer - editor sandbox,
/// menu ambience, examples. Composes by AND with nova_gameplay's pause
/// gating (run conditions from separate configure_sets calls compose).
/// Factored out so the tests below exercise the production wiring, same as
/// nova_gameplay's configure_pause_gating.
pub(crate) fn configure_scenario_gating(app: &mut App) {
    app.configure_sets(
        Update,
        (SpaceshipInputSystems, SpaceshipSectionSystems)
            .run_if(scenario_is_live.and_then(scenario_play_is_free)),
    );
    app.configure_sets(
        FixedUpdate,
        (SpaceshipInputSystems, SpaceshipSectionSystems)
            .run_if(scenario_is_live.and_then(scenario_play_is_free)),
    );
    // The camera is held on the same gate, in both of its rigs. Holding the
    // CLOCKS alone is not enough: a chase camera reads mouse look, and a WASD
    // camera reads held keys, so a load with a frozen world still handed the
    // player a camera to swing around a scene that was still arriving. The
    // rigs stay ungated outside a scenario - the editor's stage and the menu
    // backdrop own their own cameras.
    app.configure_sets(Update, NovaCameraSystems.run_if(scenario_play_is_free));
    app.configure_sets(
        PostUpdate,
        WASDCameraSystems::Sync.run_if(scenario_play_is_free),
    );
    // FixedPostUpdate carries the torpedo fuze, which sits after avian's step
    // because it is a spatial test against a body physics has just moved. It
    // needs the same gate as the rest: without this the fuze would be the one
    // section system that keeps running with no scenario live.
    app.configure_sets(
        FixedPostUpdate,
        SpaceshipSectionSystems.run_if(scenario_is_live),
    );
    // Deliberately NOT gated: the PostUpdate instance of
    // SpaceshipSectionSystems (the turret aim chain). It was never gated by
    // the old editor-state gate either (parity), and it is read-only pose
    // math feeding cosmetics/HUD - gating it is a separate decision.
}

/// Tear down the currently-loaded scenario: clear the event world and despawn every
/// scenario-scoped entity (despawn is recursive, so their children go too). Shared by
/// both the unload path and the load path (which tears the old scenario down before
/// spawning the next), so teardown is identical no matter how a scenario ends.
fn teardown_scenario_entities(
    commands: &mut Commands,
    q_scoped: &Query<Entity, With<ScenarioScopedMarker>>,
    world: &mut NovaEventWorld,
    emphasis: Option<&mut HintEmphasis>,
    outcome: Option<&mut CurrentOutcome>,
    objectives: Option<&mut GameObjectives>,
    story_feed: Option<&mut StoryFeed>,
    cheats: Option<&mut RunCheats>,
) {
    world.clear();
    // The features are the scenario's: with none running, the interface
    // does not open. A load inserts the next scenario's set after this.
    commands.remove_resource::<InterfaceFeatures>();
    commands.insert_resource(RibbonKeys::default());
    commands.queue(resume_player_control);
    // A sever spans two schedules - `Update` queues the cut, `FixedPostUpdate`
    // applies the motion - so a scenario that ends between them leaves a batch
    // naming bodies this sweep is about to despawn. Cleared here for the same
    // reason the event world is: whatever the last scenario had in flight is
    // not the next one's.
    commands.queue(clear_pending_severs);
    // A mark on a generated body is the scenario's, like its objectives: the
    // next scenario streams its own world and owes the old one no chips. The
    // spent-handler record goes with it; a resumed load seeds its own after
    // this command, in the same queue. The chip holds go too: `OnResume` sets
    // them again for an objective the save still has. The keybind ribbon
    // starts the next world: shown for its world-start window, with Tab not
    // opened yet. A resumed load puts the saved latch back after this, and
    // the saved show window on its apply frame.
    commands.queue(|world: &mut World| {
        if let Some(mut show) = world.get_resource_mut::<RibbonShow>() {
            show.set_if_neq(RibbonShow::world_start());
        }
        if let Some(mut latch) = world.get_resource_mut::<RibbonTabLatch>() {
            latch.set_if_neq(RibbonTabLatch::default());
        }
        if let Some(mut marks) = world.get_resource_mut::<GeneratedMarks>() {
            if !marks.is_empty() {
                marks.clear();
            }
        }
        if let Some(mut spent) = world.get_resource_mut::<SpentHandlers>() {
            if !spent.0.is_empty() {
                spent.0.clear();
            }
        }
        if let Some(mut spent) = world.get_resource_mut::<SpentGlobalHandlers>() {
            if !spent.0.is_empty() {
                spent.0.clear();
            }
        }
        if let Some(mut holds) = world.get_resource_mut::<ObjectiveChipHolds>() {
            holds.clear_all();
        }
        // The world sounds' repeat gaps are the old world's: a gap's group
        // names one of its bodies or cells. A Load restores its own after
        // this command.
        if let Some(mut repeat) = world.get_resource_mut::<SoundRepeat>() {
            repeat.forget_world();
        }
    });
    // The objectives HUD mirror dies with the scenario too (same reset class as
    // the event world / emphasis / outcome above). The panel rides the player
    // ship, so it is despawned and rebuilt EMPTY on every (re)load, and bcs
    // only repaints it when `GameObjectives` is `resource_changed`. Without
    // this reset, restarting the SAME scenario re-posts identical objectives,
    // the write-on-diff sync (`state_to_world_system`) sees no change, the
    // resource never re-flags, and the fresh panel stays blank - the objective
    // still works but its text is gone. Guarded so an already-empty mirror is
    // not spuriously re-flagged (mirrors the sync's write-on-diff discipline).
    if let Some(objectives) = objectives {
        if !objectives.objectives.is_empty() {
            objectives.objectives.clear();
        }
    }
    // The comms mirror dies with the scenario for the SAME reason: the sync's
    // write-on-diff is length-only, so a retry whose reload pushes as many
    // lines as the old scenario had (clear + repush inside one sync window)
    // would never rewrite the feed and the new scenario's OPENING story line
    // would silently vanish. Reset the queue too: it may not see an empty
    // feed between two scenarios, and its indexes belong to the old story.
    if let Some(story_feed) = story_feed {
        if !story_feed.0.is_empty() {
            story_feed.0.clear();
        }
    }
    commands.queue(reset_comms_display);
    // Scenario-driven HUD emphasis dies with the scenario: a leaked emphasis
    // would pulse a verb row into the next scenario (or the menu's death gap)
    // with nothing left to clear it - the same reset class as the objectives
    // diff. Optional: headless rigs run without the HUD.
    if let Some(emphasis) = emphasis {
        emphasis.clear_all();
    }
    // The declared outcome dies with the scenario too (same reset class):
    // a leaked Victory/Defeat would re-show the overlay over the next
    // scenario or the menu. Optional for rigs without the loader resource.
    if let Some(outcome) = outcome {
        outcome.0 = None;
    }
    // Arming and the cheat mark belong to ONE attempt, so every road out of a
    // scenario clears them: `scenario load`, Retry, Next scenario and New Game
    // all arrive here. Doing it anywhere else leaves a road that carries an
    // armed run into a fresh one.
    if let Some(cheats) = cheats {
        cheats.begin_new_run();
    }
    for entity in q_scoped.iter() {
        // try_despawn, not despawn: a scenario can end on the same frame its
        // ship dies, and the death path has already queued that root. The
        // sweep's own despawn is recursive too, so a scoped descendant can go
        // the same way. Bare `despawn` warns on the second one, and the
        // probe's clean pass fails a run that logs it. Same reason
        // `integrity::explode` reaches for it.
        commands.entity(entity).try_despawn();
    }
    commands.remove_resource::<ActiveEngineRules>();
    // Last, so it takes what the despawns above fired too. The queue holds
    // events while a scenario builds, so one that is replaced before it is
    // live leaves its `OnStart` behind, and that would start the next one a
    // second time.
    commands.queue(|world: &mut World| {
        if let Some(mut queue) = world.get_resource_mut::<GameEventQueue<NovaEventWorld>>() {
            queue.events.clear();
        }
    });
}

fn end_scenario_music(commands: &mut Commands) {
    commands.queue(|world: &mut World| {
        if let Some(mut music) = world.get_resource_mut::<ScenarioMusic>() {
            *music = ScenarioMusic::default();
        }
        let stop = world
            .get_resource_mut::<MusicDirector>()
            .is_some_and(|mut director| director.end_scenario_playlist());
        if stop {
            if let Some(mut deck) = world.get_resource_mut::<MusicDeck>() {
                deck.stop(std::time::Duration::from_secs_f32(
                    MusicContextType::ScenarioPlaylist.fade_out_secs(),
                ));
            }
        }
    });
}

pub(super) fn unload_scenario(
    _: On<UnloadScenario>,
    mut commands: Commands,
    q_scoped: Query<Entity, With<ScenarioScopedMarker>>,
    mut current_scenario: ResMut<CurrentScenario>,
    mut world: ResMut<NovaEventWorld>,
    mut emphasis: Option<ResMut<HintEmphasis>>,
    mut outcome: Option<ResMut<CurrentOutcome>>,
    mut objectives: Option<ResMut<GameObjectives>>,
    mut story_feed: Option<ResMut<StoryFeed>>,
    mut cheats: Option<ResMut<RunCheats>>,
) {
    end_scenario_music(&mut commands);
    teardown_scenario_entities(
        &mut commands,
        &q_scoped,
        &mut world,
        emphasis.as_deref_mut(),
        outcome.as_deref_mut(),
        objectives.as_deref_mut(),
        story_feed.as_deref_mut(),
        cheats.as_deref_mut(),
    );
    **current_scenario = None;
}

/// The merged content the start gate lints a scenario against, as one system
/// parameter rather than six: they are read together, in one place, and the
/// observer is already near Bevy's parameter ceiling.
///
/// Every one is optional because a rig that merged no content still loads
/// scenarios - the editor's sandbox and the headless tests both do.
#[derive(bevy::ecs::system::SystemParam)]
pub(super) struct ContentGate<'w> {
    issues: Option<Res<'w, ContentIssues>>,
    sections: Option<Res<'w, GameSections>>,
    ships: Option<Res<'w, GameShipDesigns>>,
    stations: Option<Res<'w, GameStationDesigns>>,
    scenarios: Option<Res<'w, GameScenarios>>,
    items: Option<Res<'w, GameItems>>,
    styles: Option<Res<'w, GameStyles>>,
    research: Option<Res<'w, GameResearchTree>>,
    nova: Option<Res<'w, GameNovaWorld>>,
    music: Option<Res<'w, GameMusicTracks>>,
}

/// The Error-level findings against a scenario about to start: what the merge
/// filed under this id, and a lint of the config in hand, judged for the
/// launch `admission` names.
///
/// Two sources because they cover different callers. The merge's table is the
/// only place a finding about a SHIP or a campaign is filed, and it is filled
/// once for everything on disk. The lint of the config is the only thing that
/// sees a scenario which never went through the merge - the editor builds one
/// and triggers `LoadScenario` with it, so a table lookup alone passes content
/// the same bytes would be refused for after a save.
fn start_errors(
    scenario: &ScenarioConfig,
    admission: HullAdmissionType,
    gate: &ContentGate,
) -> Vec<String> {
    let mut messages: Vec<String> = gate
        .issues
        .as_deref()
        .map(|issues| {
            issues
                .errors(&scenario.id)
                .iter()
                .map(|issue| issue.message.clone())
                .collect()
        })
        .unwrap_or_default();

    let known_sections = KnownSections::from_configs(
        gate.sections
            .as_deref()
            .map_or(&[][..], |registry| &registry.0),
    );
    let known_ships = KnownShipDesigns::from_configs(
        gate.ships
            .as_deref()
            .map_or(&[][..], |registry| &registry.0),
    );
    let no_research = GameResearchTree::default();
    let known_stations = KnownStationDesigns::from_configs(
        gate.stations
            .as_deref()
            .map_or(&[][..], |registry| &registry.0),
        gate.research.as_deref().unwrap_or(&no_research),
    );
    let mut known_scenarios: std::collections::HashSet<String> = gate
        .scenarios
        .as_deref()
        .map(|registry| registry.0.keys().cloned().collect())
        .unwrap_or_default();
    // A scenario always resolves its own id: the retry a range queues names
    // itself, and the editor's sandbox is absent from the registry on a rig
    // that never merged content.
    known_scenarios.insert(scenario.id.clone());

    let no_items = GameItems::default();
    let known_items = gate.items.as_deref().unwrap_or(&no_items);
    let no_styles = GameStyles::default();
    let known_styles = gate.styles.as_deref().unwrap_or(&no_styles);
    let known_asteroids = gate
        .nova
        .as_deref()
        .map(|nova| KnownAsteroidDesigns::from_world(&nova.0))
        .unwrap_or_default();
    messages.extend(
        lint_scenario_for_launch(
            scenario,
            admission,
            &known_sections,
            &known_ships,
            &known_stations,
            &known_scenarios,
            known_items,
            known_styles,
            &known_asteroids,
        )
        .into_iter()
        .filter(|issue| issue.severity == LintSeverity::Error)
        .map(|issue| issue.message),
    );
    let no_music = GameMusicTracks::default();
    messages.extend(
        lint_scenario_music(scenario, gate.music.as_deref().unwrap_or(&no_music))
            .into_iter()
            .map(|issue| issue.message),
    );
    let mut seen = std::collections::HashSet::new();
    messages.retain(|message| seen.insert(message.clone()));
    messages
}

/// Where the scenario camera stands when no scenario spawns a player: 100 m up
/// and 200 m back from the origin, looking at it.
///
/// A scene with nobody to chase - a menu backdrop, an observed set piece - is
/// framed by its own `SetCamera` action if it cares. This is what it opens on
/// until then.
const UNCREWED_VIEW: (Meters3, Vec3) = (Meters3::new(0.0, 100.0, 200.0), Vec3::ZERO);

/// The pose the scenario camera opens on: behind the player hull it is about to
/// spawn, at the chase rig's own distance for that hull's size and the session
/// `zoom` level.
///
/// Read off the AUTHORED spawn rather than the live entity, because the camera
/// is spawned before any of the scenario's objects are: a camera that waited
/// for the hull would render the first frame from somewhere else. The same walk
/// `scenario_render_meshes` makes, for the same reason - a spawn action carries
/// its object's full config, so the player's position, heading and hull are all
/// readable from authored data plus the two catalogs.
///
/// The FIRST player-driven spawn wins. A scenario with two is already a lint
/// error, and the camera has to pick one either way.
fn opening_view(
    scenario: &ScenarioConfig,
    ships: Option<&GameShipDesigns>,
    sections: Option<&GameSections>,
    zoom: f32,
) -> Transform {
    let Some((base, spaceship)) = player_spawn(scenario) else {
        let (at, look) = UNCREWED_VIEW;
        return Transform::from_translation(at.to_engine()).looking_at(look, Vec3::Y);
    };
    // An inline design needs no catalog, and a rig that never merged content
    // has none to give: the empty stand-ins keep both cases on one path.
    let designs = GameShipDesigns::default();
    let parts = GameSections::default();
    let (design, _) = resolve_ship_design(
        &spaceship.design,
        ships.unwrap_or(&designs),
        sections.unwrap_or(&parts),
    );
    let envelope = hull_envelope(&design);
    // Engine boundary: a Bevy transform counts world units.
    chase_camera_opening_pose(base.position.to_engine(), base.rotation, envelope, zoom)
}

/// The scenario's player spawn, if it has one.
///
/// Through [`EventActionConfig::walk`], so a player staged from inside a
/// `Sequence` or `Cinematic` beat is found as well: a scenario that opens on a
/// scripted approach still has one ship the camera will end up chasing, and
/// falling back to [`UNCREWED_VIEW`] would open it somewhere else entirely.
///
/// First in WALK order: an action before anything nested inside it, and a whole
/// top-level action's chain before the next top-level action.
fn player_spawn(
    scenario: &ScenarioConfig,
) -> Option<(&BaseScenarioObjectConfig, &SpaceshipConfig)> {
    let mut found = None;
    for action in scenario.events.iter().flat_map(|event| &event.actions) {
        action.walk(&mut |action| {
            if found.is_some() {
                return;
            }
            let EventActionConfig::SpawnScenarioObject(object) = action else {
                return;
            };
            let ScenarioObjectKind::Spaceship(spaceship) = &object.kind else {
                return;
            };
            if matches!(spaceship.controller, SpaceshipController::Player(_)) {
                found = Some((&object.base, spaceship));
            }
        });
        if found.is_some() {
            break;
        }
    }
    found
}

/// How far a hull's furthest section collider reaches from its root, world
/// units: the authored form of the live
/// [`HullEnvelopeRadius`](nova_ship::prelude::HullEnvelopeRadius).
///
/// Measured from the ROOT rather than the centre of mass, which no config
/// knows: the live rig re-measures on its first pass, and the opening frame
/// only has to stand outside the hull. A section that resolves to nothing
/// contributes nothing - the spawn reports that miss, and lint reports it
/// first.
fn hull_envelope(design: &ResolvedShipDesign) -> f32 {
    design
        .sections
        .iter()
        .map(|section| {
            section
                .config
                .base
                .collider
                .unwrap_or_default()
                // Engine boundary: a section's mount is authored in build-grid
                // cells, which are world units.
                .furthest_distance(section.position, section.rotation, Vec3::ZERO)
        })
        .fold(0.0, f32::max)
}

pub(super) fn on_load_scenario(
    load: On<LoadScenario>,
    mut commands: Commands,
    mut current_scenario: ResMut<CurrentScenario>,
    q_scoped: Query<Entity, With<ScenarioScopedMarker>>,
    mut world: ResMut<NovaEventWorld>,
    mut emphasis: Option<ResMut<HintEmphasis>>,
    mut outcome: Option<ResMut<CurrentOutcome>>,
    mut objectives: Option<ResMut<GameObjectives>>,
    mut story_feed: Option<ResMut<StoryFeed>>,
    asset_server: Res<AssetServer>,
    gate: ContentGate,
    mut failure: Option<ResMut<ScenarioStartFailure>>,
    mut cheats: Option<ResMut<RunCheats>>,
    bindings: Res<InputBindings>,
    // Absent in a scenario-only app, which has no chase camera to zoom.
    zoom: Option<Res<ChaseZoom>>,
    // A Load's saved scenario state, taken by the load whose id it names.
    resumed: Option<Res<ResumedScenario>>,
) {
    // The runtime content gate: a scenario with Error-level findings REFUSES to
    // start - better a clear failure than a silently half-spawned scene.
    //
    // A refusal ENDS the scenario it was asked to replace, so the teardown
    // happens first and `CurrentScenario` goes with it. The scenario that was
    // running is not a fallback: the report is a dead end with Main Menu as its
    // only way out, and leaving the old leg live behind it means a simulation
    // ticking under a blocking modal, with the cursor still grabbed for a ship
    // the player can neither see nor fly. The teardown also clears the stale
    // outcome, so the FAILED TO START modal cannot stack under a Victory one.
    // Recorded before the gate, so a retry from either outcome keeps it.
    commands.insert_resource(LaunchAdmission(load.1));
    let messages = start_errors(&load.0, load.1, &gate);
    if !messages.is_empty() {
        error!(
            "on_load_scenario: refusing to start '{}' ({} content error(s)):",
            load.0.id,
            messages.len()
        );
        for message in &messages {
            error!("  {message}");
        }
        end_scenario_music(&mut commands);
        teardown_scenario_entities(
            &mut commands,
            &q_scoped,
            &mut world,
            emphasis.as_deref_mut(),
            outcome.as_deref_mut(),
            objectives.as_deref_mut(),
            story_feed.as_deref_mut(),
            cheats.as_deref_mut(),
        );
        **current_scenario = None;
        if let Some(failure) = failure.as_deref_mut() {
            failure.0 = Some(ScenarioStartFailureReport {
                scenario_name: load.0.name.clone(),
                messages,
            });
        }
        return;
    }

    let retrying_lesson = load.0.role == ScenarioRole::Lesson
        && current_scenario
            .0
            .as_ref()
            .is_some_and(|previous| previous.id == load.0.id)
        && outcome
            .as_ref()
            .and_then(|current| current.0.as_ref())
            .is_some_and(|result| result.outcome == ScenarioOutcomeKind::Defeat);
    if !retrying_lesson {
        end_scenario_music(&mut commands);
    }
    teardown_scenario_entities(
        &mut commands,
        &q_scoped,
        &mut world,
        emphasis.as_deref_mut(),
        outcome.as_deref_mut(),
        objectives.as_deref_mut(),
        story_feed.as_deref_mut(),
        cheats.as_deref_mut(),
    );

    let scenario = (**load).clone();
    super::configure_scenario_shape(&mut world, &scenario);
    // Derived from content, not saved: a Load reads the same list again from
    // the scenario its save names.
    commands.insert_resource(scenario.world.interface_features());
    commands.insert_resource(RibbonKeys(scenario.keys.clone()));
    **current_scenario = Some(scenario.clone());
    debug!("on_load_scenario: scenario {:?}", scenario.name);

    // The saved state is for ONE scenario. A load of any other drops it and
    // starts fresh, loudly: a Load that reached the wrong scenario is a
    // menu fault, and resuming the saved objectives over it would be worse
    // than the fresh start.
    let resumed = match resumed {
        Some(resumed) if resumed.0.scenario_id == scenario.id => {
            commands.remove_resource::<ResumedScenario>();
            Some(resumed.0.clone())
        }
        Some(resumed) => {
            error!(
                "on_load_scenario: the save names scenario '{}' but '{}' is loading; the saved \
                 scenario state is dropped and OnStart fires",
                resumed.0.scenario_id, scenario.id
            );
            commands.remove_resource::<ResumedScenario>();
            None
        }
        None => None,
    };

    // `SfxListenerMarker` makes this the explicit
    // SFX/juice listener (attenuation, camera shake, flash facing); the editor
    // camera deliberately never carries it.
    //
    // The skybox goes on DEFERRED (PendingSkyboxSwap, the SetSkybox action's
    // applier): the skybox setup observer is an `On<Insert<SkyboxConfig>>`, so
    // it reads the image out of `Assets<Image>` once, at insert time, and
    // gives up with a logged error on a not-yet-loaded handle - it is never
    // re-run for that camera, which would leave the scenario skyless for its
    // whole lifetime. Preloaded cubemaps (the GameAssets set) apply on the next
    // frame; a cubemap the collection does NOT preload - broadside's alt sky,
    // any mod shipping its own - loads in and applies when ready.
    commands.spawn((
        ScenarioScopedMarker,
        ScenarioCameraMarker,
        SfxListenerMarker,
        Name::new("Scenario Camera"),
        Camera3d::default(),
        PostProcessingCamera,
        opening_view(
            &scenario,
            gate.ships.as_deref(),
            gate.sections.as_deref(),
            zoom.map_or(1.0, |zoom| zoom.manual()),
        ),
        PendingSkyboxSwap {
            cubemap: scenario.cubemap.resolve(&asset_server),
            brightness: Some(scenario.skybox_brightness),
        },
    ));

    // No engine light. A scene is lit by the `Light` objects it authors
    // (`objects/light.rs`); one that authors none renders black, which is an
    // authoring mistake the eye catches rather than a state to paper over.

    commands.spawn((
        ScenarioScopedMarker,
        Name::new(format!("Scenario Input Context: {}", scenario.name)),
        ScenarioInputMarker,
        related!(
            Actions<ScenarioInputMarker>[(
                Name::new("Input: Next Scenario"),
                Action::<NextScenarioInput>::new(),
                bindings.bundle("scenario_advance")
            )]
        ),
    ));

    let loaded = ScenarioLoaded::from_config(&scenario);
    debug!(
        "on_load_scenario: loaded scenario '{}' with {} handler(s) and {} object(s)",
        loaded.scenario_id, loaded.handler_count, loaded.object_count
    );
    commands.trigger(loaded);
    // Queued behind teardown's clear of the marks and the spent record, so a
    // resumed load's restore lands after it.
    commands.queue(move |world: &mut World| open_scenario_run(world, &scenario, resumed));
}

/// Spawn the scenario's handlers into `world`: one per authored event, a
/// `once` one wearing its [`ScenarioHandlerId`], plus the engine's own gate
/// handlers, plus one per [`GlobalEventHandlers`] entry that
/// [`SpentGlobalHandlers`] does not list, a `once` one wearing its
/// [`GlobalHandlerId`]. Returns how many authored handlers were skipped.
///
/// `resumed` is the spent record of a resumed run, or `None` for a fresh
/// one. A resumed run skips the handlers it lists. `OnResume` handlers are
/// built only for a resumed run: only a Load fires `OnResume`, so a fresh
/// run that kept one would hold a handler the Load of its own save does not.
/// The lint makes each one `once`, and it wears no id, so it retires on
/// the Load that fired it and is never listed as spent: the next Load needs
/// it again.
///
/// The loader and every headless rig go through here, so a handler kind or a
/// component the loader adds is not one a rig quietly does without.
pub(crate) fn spawn_scenario_handlers(
    world: &mut World,
    scenario: &ScenarioConfig,
    resumed: Option<&BTreeSet<HandlerDesignId>>,
) -> usize {
    let rules = world
        .get_resource::<GameNovaWorld>()
        .map_or_else(ActiveEngineRules::default, |nova| {
            nova.rules_for(&scenario.id, scenario.world.needs_session())
        });
    world.insert_resource(rules);
    let mut skipped = 0;
    for event in &scenario.events {
        if event.name == EventConfig::OnResume {
            if resumed.is_some() {
                world.spawn((
                    ScenarioScopedMarker,
                    Name::new(format!("Event Handler: {:?}", event.name)),
                    event.build_handler(),
                ));
            }
        // A `once` handler the save lists as spent is not rebuilt: it fired
        // in the saved run, and what it did is in the saved state.
        } else if let Some(id) = event
            .once
            .as_ref()
            .filter(|id| resumed.is_some_and(|spent| spent.contains(*id)))
        {
            debug!(
                "spawn_scenario_handlers: handler '{id}' ({:?}) is spent in the save; not rebuilt",
                event.name
            );
            skipped += 1;
        } else {
            let mut handler = world.spawn((
                ScenarioScopedMarker,
                Name::new(format!("Event Handler: {:?}", event.name)),
                event.build_handler(),
            ));
            if let Some(id) = &event.once {
                handler.insert(ScenarioHandlerId(id.clone()));
            }
        }
        // A gated `Sequence` step is woken by a handler of its own, registered
        // up front and live for the whole run: the step it belongs to may be
        // many beats away, and the gate has to still be listening when the
        // cursor gets there.
        for gate in event.gate_handlers() {
            world.spawn((
                ScenarioScopedMarker,
                Name::new("Event Handler: Sequence Gate"),
                gate,
            ));
        }
    }
    if !scenario.world.needs_session() {
        return skipped;
    }
    let globals = world
        .get_resource::<GlobalEventHandlers>()
        .map(|globals| globals.0.clone())
        .unwrap_or_default();
    // A headless rig without the loader plugin has no set: nothing spent.
    let spent = world
        .get_resource::<SpentGlobalHandlers>()
        .map(|spent| spent.0.clone())
        .unwrap_or_default();
    for global in globals.iter().filter(|global| {
        global
            .config
            .once
            .as_ref()
            .is_none_or(|id| !spent.contains(id))
    }) {
        let mut handler = world.spawn((
            ScenarioScopedMarker,
            Name::new(format!("Global Event Handler: {:?}", global.config.name)),
            global.config.build_handler(),
        ));
        if let Some(id) = &global.config.once {
            handler.insert(GlobalHandlerId(id.clone()));
        }
    }
    skipped
}

/// Open the loaded scenario's run: build its handlers and fire the event
/// that starts it.
///
/// A fresh load builds every handler and fires `OnStart`. A resumed load
/// (`resumed` is the save's state for this scenario) skips the spent
/// handlers, puts the clock, the variables, the objectives, the story, the
/// readouts, the timers and every sequence and cinematic at its step back
/// into the event world, writes the HUD's objective mirror so the first frame
/// draws them, seeds the spent record and the generated marks, puts back the
/// emphasized dock chips, the held objective chips, a beat's hold on the
/// player's helm and the area occupants, and fires `OnResume` instead.
pub(crate) fn open_scenario_run(
    world: &mut World,
    scenario: &ScenarioConfig,
    resumed: Option<SavedScenario>,
) {
    crate::objects::area::resume_area_occupants(
        world,
        resumed.as_ref().map_or(&[], |saved| saved.areas.as_slice()),
    );
    if resumed
        .as_ref()
        .is_none_or(|saved| saved.pick_rng.is_none())
    {
        arm_picks(world, scenario);
    }
    let Some(saved) = resumed else {
        // A fresh run starts with no global `once` handler spent, whatever
        // the previous run spent.
        if let Some(mut spent) = world.get_resource_mut::<SpentGlobalHandlers>() {
            spent.0.clear();
        }
        spawn_scenario_handlers(world, scenario, None);
        world.trigger(GameEvent::new(
            OnStartEvent::name(),
            OnStartEventInfo.into(),
        ));
        return;
    };
    // Put back once the camera and the shot's subjects stand: an open world
    // streams them in after this.
    match saved.camera.clone() {
        Some(shot) => world.insert_resource(super::ResumedCameraShot::new(shot)),
        None => {
            world.remove_resource::<super::ResumedCameraShot>();
        }
    }
    let spent: BTreeSet<HandlerDesignId> = saved.spent_handlers.iter().cloned().collect();
    // Before the spawn, which skips the global `once` handlers the save
    // spent. Required: without the set a resume would rebuild them.
    world.resource_mut::<SpentGlobalHandlers>().0 =
        saved.spent_global_handlers.iter().cloned().collect();
    let skipped = spawn_scenario_handlers(world, scenario, Some(&spent));
    world.resource_mut::<NovaEventWorld>().restore(&saved);
    restore_comms_display(world, crate::world::story_feed(&saved.story), &saved.comms);
    if let Some(mut objectives) = world.get_resource_mut::<GameObjectives>() {
        objectives.objectives = saved
            .objectives
            .iter()
            .map(|objective| Objective::new(&objective.id, &objective.message))
            .collect();
    }
    if let Some(mut live) = world.get_resource_mut::<SpentHandlers>() {
        live.0 = spent;
    }
    if let Some(mut marks) = world.get_resource_mut::<GeneratedMarks>() {
        marks.0 = saved.marks.iter().cloned().collect();
    }
    if let Some(mut emphasis) = world.get_resource_mut::<HintEmphasis>() {
        emphasis.clear_all();
        for verb in &saved.hint_emphasis {
            emphasis.set(verb);
        }
    }
    if let Some(mut latch) = world.get_resource_mut::<RibbonTabLatch>() {
        latch.set_if_neq(RibbonTabLatch(saved.ribbon_tab_latch));
    }
    if let Some(mut holds) = world.get_resource_mut::<ObjectiveChipHolds>() {
        holds.clear_all();
        for id in &saved.chip_holds {
            holds.hold(id);
        }
    }
    // The chips keep their pop, dwell and fade, and the restored objectives
    // post none again.
    if let Some(mut notifications) = world.get_resource_mut::<ObjectiveNotifications>() {
        notifications.restore(
            saved
                .objective_chips
                .iter()
                .map(|chip| {
                    (
                        chip.id.clone(),
                        chip.message.clone(),
                        chip.age_secs,
                        chip.read_secs,
                    )
                })
                .collect(),
            saved.objectives_posted.clone(),
        );
    }
    // The resource alone: the saved helm state lands on the ship as saved,
    // and the suspend that cleared its intent ran before the save.
    world.insert_resource(PlayerControlSuspended(saved.control_suspended));
    info!(
        "open_scenario_run: resumed '{}' at {:.1} s: {} variable(s), {} objective(s), {} story \
         line(s), {} readout(s), {} timer(s), {skipped} spent handler(s) skipped, {} mark(s); \
         OnResume fires",
        scenario.id,
        saved.elapsed,
        saved.variables.len(),
        saved.objectives.len(),
        saved.story.len(),
        saved.readouts.len(),
        saved.timers.len(),
        saved.marks.len(),
    );
    world.trigger(GameEvent::new(
        OnResumeEvent::name(),
        OnResumeEventInfo.into(),
    ));
}

/// Fork the stream `PickOne` draws from off the seeded `GlobalRng`, when a
/// handler of this run holds one. Any other scenario takes no draw.
fn arm_picks(world: &mut World, scenario: &ScenarioConfig) {
    let globals = world
        .get_resource::<GlobalEventHandlers>()
        .filter(|_| scenario.world.needs_session())
        .map_or(&[][..], |globals| &globals.0);
    let mut picks = false;
    for action in scenario
        .events
        .iter()
        .chain(globals.iter().map(|global| &global.config))
        .flat_map(|event| &event.actions)
    {
        action.walk(&mut |action| picks |= matches!(action, EventActionConfig::PickOne(_)));
    }
    if !picks {
        return;
    }
    let Ok(rng) = world
        .query_filtered::<&mut WyRand, With<GlobalRng>>()
        .single_mut(world)
        .map(|mut global| global.fork_rng())
    else {
        error!(
            "scenario '{}': no single seeded GlobalRng; its PickOne actions cannot run",
            scenario.id
        );
        return;
    };
    world.resource_mut::<NovaEventWorld>().set_pick_rng(rng);
}

/// Register what a live scenario CLAIMS: a TRANSIENT belongs to the scenario
/// that spawned it, so teardown takes it.
///
/// [`TempEntity`] is the rule for timed transients. It is what every countdown
/// transient the game spawns already rides - torpedoes and their detonation
/// blasts, turret rounds, debris, the blast cosmetics - and it is precisely
/// the set that has no other owner: a projectile is parented to nothing, so
/// nothing else can delete it. Scoping on the LIFETIME rather than on a list
/// of markers is what makes the leak class impossible instead of one-off
/// closed. The list it replaced named three projectile/debris markers and
/// missed the torpedo blast, which then outlived a Retry and destroyed the
/// reloaded scenario's asteroid; a leaked lifetime is not even bounded by its
/// own timer, because the outcome overlay pauses the clock that would have
/// expired it.
///
/// [`ShipWreckFragmentMarker`] is the persistent counterpart: a severed hull
/// has no timer but still belongs to the scenario whose ship produced it.
/// [`CargoCanister`] is another: a jettisoned canister is parented to nothing
/// and drifts until an intake takes it.
///
/// [`SfxAudioMarker`] is the same rule for the second lifetime class: an audio
/// one-shot's despawn rides its audio sink (`PlaybackSettings::DESPAWN`),
/// which plays on the WALL clock - no pause can pin it, but no teardown could
/// reach it either, so a clip still sounding when the scenario died kept
/// playing into the next one (audible on Retry and scenario switches). Same
/// leak, different lifetime carrier.
///
/// Factored out so the tests exercise the production wiring, same as
/// [`configure_scenario_gating`].
pub(crate) fn register_scenario_scoping(app: &mut App) {
    app.add_observer(on_add_entity_with::<TempEntity>);
    app.add_observer(on_add_entity_with::<SfxAudioMarker>);
    app.add_observer(on_add_entity_with::<ShipWreckFragmentMarker>);
    app.add_observer(on_add_entity_with::<CargoCanister>);
}

pub(super) fn on_add_entity_with<T: Component>(
    add: On<Add<T>>,
    mut commands: Commands,
    current_scenario: Res<CurrentScenario>,
) {
    if let Some(scenario) = &**current_scenario {
        trace!(
            "on_add_entity_with: Added entity {:?} in scenario {:?}",
            add.entity,
            scenario.name
        );

        commands.entity(add.entity).insert(ScenarioScopedMarker);
    }
}

#[derive(Component, Debug, Clone)]
pub(super) struct ScenarioInputMarker;

#[derive(InputAction)]
#[action_output(bool)]
pub(super) struct NextScenarioInput;

/// The scenario layer's own action: advance past the beat on screen.
///
/// DPadDown, not South: South is ORBIT on the flight rig, and one pad press
/// must not both skip the scenario and park the ship.
///
/// `Flight` context, not one of its own: the beat is on screen while the
/// player flies, and the key goes quiet with the rest of the rig when the
/// interface takes the screen. Sharing the context is also what lets the
/// conflict check see Enter against the flight keys.
pub fn scenario_bindings() -> Vec<ActionBinding> {
    vec![
        ActionBinding::new("scenario_advance", "SCENARIO", "Advance")
            .context(ActionContext::Flight)
            .keyboard([InputSource::Keyboard(KeyCode::Enter)])
            .gamepad([InputSource::Gamepad(GamepadButton::DPadDown)]),
        // One gesture read two ways: Advance past the beat you are on, and
        // leave the scene playing beats at you. Registered AFTER the action it
        // follows, which is how a rebind carries it along.
        ActionBinding::new(CINEMATIC_SKIP_ACTION, "SCENARIO", "Skip Scene")
            .follows("scenario_advance")
            .context(ActionContext::Flight)
            .keyboard([InputSource::Keyboard(KeyCode::Enter)])
            .gamepad([InputSource::Gamepad(GamepadButton::DPadDown)]),
        // The same key again, on the message the player is reading. In a scene
        // a short press goes to the next message and a held one skips.
        ActionBinding::new(MESSAGE_NEXT_ACTION, "SCENARIO", "Next Message")
            .follows("scenario_advance")
            .context(ActionContext::Flight)
            .keyboard([InputSource::Keyboard(KeyCode::Enter)])
            .gamepad([InputSource::Gamepad(GamepadButton::DPadDown)]),
    ]
}

/// Rebuild the scenario rig when the table moves, for the same reason the
/// flight and camera rigs are rebuilt: the rig SNAPSHOTS the registry at load,
/// and the pause overlay rebinds while a run is live. Without this, Advance
/// moved off Enter in the settings row and the game kept skipping the beat on
/// Enter until the next load.
///
/// `scenario_advance` is a press with no held state, so there is nothing to
/// release before the swap.
pub(crate) fn rebuild_scenario_input_on_rebind(
    mut commands: Commands,
    bindings: Res<InputBindings>,
    q_rig: Query<(Entity, &Name), With<ScenarioInputMarker>>,
) {
    for (rig, name) in &q_rig {
        commands.entity(rig).try_despawn();
        commands.spawn((
            ScenarioScopedMarker,
            name.clone(),
            ScenarioInputMarker,
            related!(
                Actions<ScenarioInputMarker>[(
                    Name::new("Input: Next Scenario"),
                    Action::<NextScenarioInput>::new(),
                    bindings.bundle("scenario_advance")
                )]
            ),
        ));
    }
}

/// What the scenario-advance input does, given the current state. Extracted
/// from the observer so the decision table is unit-testable (synthesizing a
/// bevy_enhanced_input `Start<>` trigger in a rig is not worth the harness).
#[derive(Debug, PartialEq, Eq)]
enum AdvanceDecision {
    /// A lingering `NextScenario` is queued: release it.
    ReleaseQueued,
    /// Nothing queued but an outcome is declared (victory at the end of
    /// content): let the menu choose the fallback action.
    AdvanceOutcome,
    /// Nothing to advance; the key does nothing mid-scenario.
    Ignore,
}

fn decide_advance(paused: bool, has_queued: bool, has_outcome: bool) -> AdvanceDecision {
    // A shown outcome frame pauses the sim, but its [Enter] advance is exactly
    // the input we want live under that pause - the overlay is a paused modal
    // with its own Continue/Retry route. A plain pause-menu pause (no outcome)
    // still swallows the key, so ESC mid-scenario cannot skip ahead.
    if paused && !has_outcome {
        return AdvanceDecision::Ignore;
    }
    if has_queued {
        return AdvanceDecision::ReleaseQueued;
    }
    if has_outcome {
        return AdvanceDecision::AdvanceOutcome;
    }
    AdvanceDecision::Ignore
}

pub(super) fn on_next_input(
    _: On<Start<NextScenarioInput>>,
    mut world: ResMut<crate::world::NovaEventWorld>,
    pause: Res<State<PauseStates>>,
    outcome: Option<Res<CurrentOutcome>>,
    talk: Option<Res<CommsQueue>>,
    mut commands: Commands,
) {
    // Observers bypass system-set gating; freeze intent changes while the pause
    // overlay is up. Releases stay ungated so held keys clear cleanly during a
    // pause.
    let paused = pause.get().blocks_flight();
    let has_queued = world.next_scenario.is_some();
    let has_outcome = outcome.map(|o| o.0.is_some()).unwrap_or(false);

    // The key takes the next message first: a player who reads on must not be
    // thrown into the next scenario by the same press.
    // Under an outcome the key is Continue or Retry, also while a line is up.
    if !paused && !has_outcome && talk.is_some_and(|talk| talk.line_is_up()) {
        return;
    }
    // Between two lines of a won scenario the key is nobody's: Continue comes
    // with the overlay.
    if world.outcome_waits() {
        return;
    }

    match decide_advance(paused, has_queued, has_outcome) {
        AdvanceDecision::ReleaseQueued => {
            world.release_lingering_next();
        }
        AdvanceDecision::AdvanceOutcome => {
            commands.trigger(super::AdvanceUnqueuedOutcome);
        }
        AdvanceDecision::Ignore => {}
    }
}

/// Marks the scenario's camera, spawned by `on_load_scenario`. A player ship
/// puts the chase camera on it. Without a player ship it holds its last pose,
/// or flies free in an app with [`ScenarioFreeCamera`]. The `SetCamera`
/// scenario action ([`SetCameraActionConfig`]) queries this to pose the camera.
#[derive(Component, Debug, Clone)]
pub struct ScenarioCameraMarker;

/// Gives the scenario camera the free-fly [`WASDCameraController`] while no
/// player ship holds it. For examples and debugging: the game never inserts
/// it, so a dead player watches from where the camera was.
#[derive(Resource, Debug, Default, Clone, Copy)]
pub struct ScenarioFreeCamera;

pub(super) fn free_the_scenario_camera(
    add: On<Add<ScenarioCameraMarker>>,
    mut commands: Commands,
    free: Option<Res<ScenarioFreeCamera>>,
) {
    if free.is_some() {
        commands.entity(add.entity).insert(WASDCameraController);
    }
}

pub(super) fn on_player_spaceship_spawned(
    add: On<Add<PlayerSpaceshipMarker>>,
    mut commands: Commands,
    camera: Single<Entity, With<ScenarioCameraMarker>>,
    switching: Option<Res<PlayerControlSwitch>>,
) {
    trace!("on_player_spaceship_spawned: {:?}", add.entity);
    // A Switch keeps the chase camera: it follows the hull taken.
    if switching.is_some_and(|switch| switch.active()) {
        return;
    }

    let camera = camera.into_inner();

    commands
        .entity(camera)
        .remove::<WASDCameraController>()
        .insert(SpaceshipCameraController);
}

pub(super) fn on_player_spaceship_destroyed(
    _remove: On<Remove<PlayerSpaceshipMarker>>,
    mut commands: Commands,
    camera: Single<Entity, With<SpaceshipCameraController>>,
    switching: Option<Res<PlayerControlSwitch>>,
    free: Option<Res<ScenarioFreeCamera>>,
) {
    trace!("on_player_spaceship_destroyed: taking the chase rig off the camera");
    if switching.is_some_and(|switch| switch.active()) {
        return;
    }

    let camera = camera.into_inner();

    // Plain remove/insert are safe here even during the unload sweep: this
    // observer's commands apply BEFORE the queue's remaining despawns (pinned by
    // `a_player_ships_despawn_does_not_race_the_cameras`), and the `Single` only
    // resolves a live camera; when the camera's despawn applied first, the
    // observer skips entirely. Only commands targeting the entity
    // whose OWN despawn triggered the observer race - that is
    // remove_maneuver_telemetry's case, not this one.
    let mut camera = commands.entity(camera);
    camera.remove::<SpaceshipCameraController>();
    if free.is_some() {
        camera.insert(WASDCameraController);
    }
}

#[cfg(test)]
mod pick_tests {
    use rand::SeedableRng as _;

    use super::*;

    /// A scenario with a pick forks its stream off the seeded one, wherever the
    /// pick stands. Any other scenario leaves the seeded one where it was.
    #[test]
    fn only_a_scenario_with_a_pick_takes_a_draw_from_the_seeded_stream() {
        let after = |actions: Vec<EventActionConfig>| {
            let mut world = World::new();
            world.init_resource::<NovaEventWorld>();
            world.spawn((WyRand::from_seed(7u64.to_ne_bytes()), GlobalRng));
            let scenario = super::super::fixtures::scenario_with(
                "picks",
                vec![ScenarioEventConfig {
                    label: None,
                    position: None,
                    name: EventConfig::OnStart,
                    once: None,
                    filters: Vec::new(),
                    actions,
                }],
            );
            arm_picks(&mut world, &scenario);
            let global = world
                .query_filtered::<&WyRand, With<GlobalRng>>()
                .single(&world)
                .expect("the one seeded stream")
                .clone();
            (global, world.resource::<NovaEventWorld>().saved_pick_rng())
        };
        let seeded = WyRand::from_seed(7u64.to_ne_bytes());
        let line = || {
            EventActionConfig::DebugMessage(DebugMessageActionConfig {
                message: String::new(),
            })
        };
        assert_eq!(after(vec![line()]), (seeded.clone(), None));

        let buried = || {
            vec![EventActionConfig::Sequence(SequenceActionConfig {
                key: "run".to_string(),
                steps: vec![SequenceStepConfig {
                    actions: vec![EventActionConfig::PickOne(PickOneActionConfig {
                        choices: vec![line()],
                    })],
                    ..default()
                }],
            })]
        };
        let (global, picks) = after(buried());
        assert_ne!(global, seeded);
        assert!(picks.is_some());
        assert_eq!(after(buried()), (global, picks), "one seed, one fork");
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use bevy::ecs::system::RunSystemOnce;

    use super::*;
    use crate::loader::fixtures::*;

    /// A player-driven ship of `cells` cubic cells, spawned at `at` facing
    /// `rotation`.
    fn player_at(at: Meters3, rotation: Quat, cells: i32) -> ScenarioEventConfig {
        let sections = (0..cells)
            .map(|cell| SpaceshipSectionConfig {
                id: format!("hull_{cell}"),
                // Build-grid cells: one cell is one world unit.
                position: Vec3::new(0.0, 0.0, cell as f32),
                rotation: Quat::IDENTITY,
                source: SectionSource::Inline(SectionConfig {
                    base: BaseSectionConfig {
                        id: "plate".to_string(),
                        ..default()
                    },
                    kind: SectionKind::Hull(HullSectionConfig::default()),
                }),
            })
            .collect();
        ScenarioEventConfig {
            label: None,
            position: None,
            name: EventConfig::OnStart,
            once: None,
            filters: vec![],
            actions: vec![EventActionConfig::SpawnScenarioObject(
                ScenarioObjectConfig {
                    base: BaseScenarioObjectConfig {
                        id: "player".to_string(),
                        name: "Player".to_string(),
                        position: at,
                        rotation,
                    },
                    kind: ScenarioObjectKind::Spaceship(SpaceshipConfig {
                        controller: SpaceshipController::Player(PlayerControllerConfig::default()),
                        design: ShipDesignSource::Inline(ShipDesign {
                            sections,
                            ..default()
                        }),
                        ..default()
                    }),
                },
            )],
        }
    }

    /// The opening frame is BEHIND the player, wherever the player is. A fixed
    /// pose at the origin opened a scenario whose player is kilometres out on
    /// empty space, with the ship a speck somewhere off screen.
    #[test]
    fn the_camera_opens_behind_a_player_spawned_far_from_the_origin() {
        let out_there = Meters3::new(4_000.0, 0.0, -12_000.0);
        let scenario = scenario_with("far_player", vec![player_at(out_there, Quat::IDENTITY, 1)]);

        let view = opening_view(&scenario, None, None, 1.0);

        let spawn = out_there.to_engine();
        assert!(
            view.translation.distance(spawn) < 100.0,
            "the camera stands with the ship, not at the origin (got {:?})",
            view.translation
        );
        assert!(
            view.translation.z > spawn.z,
            "and behind it, since the hull faces -Z (got {:?})",
            view.translation
        );
        assert!(
            view.forward().dot((spawn - view.translation).normalize()) > 0.9,
            "looking at it"
        );
    }

    /// A player staged behind a `Sequence` beat is still the player the camera
    /// opens on. Reading only each handler's own action list found none and
    /// opened on the uncrewed pose, kilometres from the ship.
    #[test]
    fn the_camera_opens_on_a_player_spawned_from_inside_a_sequence_step() {
        let out_there = Meters3::new(0.0, 0.0, -9_000.0);
        let staged = player_at(out_there, Quat::IDENTITY, 1);
        let scenario = scenario_with(
            "staged_player",
            vec![event_with(vec![EventActionConfig::Sequence(
                SequenceActionConfig {
                    key: "opening".to_string(),
                    steps: vec![SequenceStepConfig {
                        after: Some(2.0),
                        actions: staged.actions,
                        ..default()
                    }],
                },
            )])],
        );

        let view = opening_view(&scenario, None, None, 1.0);

        assert!(
            view.translation.distance(out_there.to_engine()) < 100.0,
            "the camera stands with the staged player, not at the uncrewed pose (got {:?})",
            view.translation
        );
    }

    /// A big hull pushes the camera out to clear itself. The fixed 200 m this
    /// replaced opened a carrier from inside its own plate.
    #[test]
    fn a_large_player_hull_starts_with_the_camera_outside_it() {
        let at = Meters3::new(0.0, 0.0, 0.0);
        let reach = |cells| {
            let scenario = scenario_with("hull", vec![player_at(at, Quat::IDENTITY, cells)]);
            opening_view(&scenario, None, None, 1.0)
                .translation
                .length()
        };
        let (carrier, skiff) = (reach(30), reach(1));

        // The hull runs 30 cells down +Z from its root, so the furthest point
        // of its last cell is what the camera has to stand clear of.
        let envelope = SectionCollider::default().furthest_distance(
            Vec3::new(0.0, 0.0, 29.0),
            Quat::IDENTITY,
            Vec3::ZERO,
        );

        assert!(
            carrier > envelope,
            "the camera stands outside the hull it opens on ({carrier} u against a {envelope} u reach)"
        );
        assert!(
            carrier > skiff,
            "and a carrier is framed from further out than a skiff ({carrier} u against {skiff} u)"
        );
    }

    /// The opening frame measures the section [`SectionSource::resolve`] names,
    /// and a prototype no catalog holds contributes nothing - the miss the
    /// spawn reports and lint reports first. Asserted against the resolver
    /// rather than a written-out number, so an envelope that grew a lookup of
    /// its own would disagree here.
    #[test]
    fn the_opening_envelope_measures_the_section_the_resolver_names() {
        let catalog = GameSections(vec![SectionConfig {
            base: BaseSectionConfig {
                id: "drive".to_string(),
                name: "drive".to_string(),
                collider: Some(SectionCollider::Cuboid {
                    size: Vec3::new(3.0, 3.0, 2.0),
                }),
                ..default()
            },
            kind: SectionKind::Hull(HullSectionConfig::default()),
        }]);
        let source = SectionSource::prototype("drive");
        // Build-grid cells: one cell is one world unit.
        let stern = Vec3::new(0.0, 0.0, 4.0);
        let hull = ShipDesign {
            sections: vec![SpaceshipSectionConfig {
                id: "stern".to_string(),
                position: stern,
                rotation: Quat::IDENTITY,
                source: source.clone(),
            }],
            ..default()
        };

        let reach = source
            .resolve(Some(&catalog))
            .expect("the catalog holds the prototype")
            .base
            .collider
            .unwrap_or_default()
            .furthest_distance(stern, Quat::IDENTITY, Vec3::ZERO);

        let resolve = |sections: &GameSections| {
            let (design, _) = resolve_ship_design(
                &ShipDesignSource::Inline(hull.clone()),
                &GameShipDesigns::default(),
                sections,
            );
            hull_envelope(&design)
        };

        assert_eq!(resolve(&catalog), reach);
        assert_eq!(
            resolve(&GameSections::default()),
            0.0,
            "a section that resolves to nothing contributes nothing"
        );
    }

    /// A scene with nobody to chase keeps the pose it always had, so a menu
    /// backdrop that poses its own camera is unaffected.
    #[test]
    fn a_scenario_with_no_player_opens_on_the_origin() {
        let view = opening_view(&scenario_with("empty", vec![]), None, None, 1.0);

        assert_eq!(
            view.translation,
            Meters3::new(0.0, 100.0, 200.0).to_engine()
        );
        assert!(
            view.forward().dot(-view.translation.normalize()) > 0.999,
            "looking at the origin"
        );
    }

    #[test]
    fn a_persistent_wreck_fragment_is_scoped_to_its_scenario() {
        let mut app = App::new();
        app.insert_resource(CurrentScenario(Some(scenario_with("wreck_scope", vec![]))));
        register_scenario_scoping(&mut app);

        let fragment = app.world_mut().spawn(ShipWreckFragmentMarker).id();
        app.world_mut().flush();

        assert!(
            app.world().get::<ScenarioScopedMarker>(fragment).is_some(),
            "persistent wrecks must leave with the scenario despite having no timer"
        );
    }

    /// The runtime content gate: an Error-flagged scenario REFUSES to start -
    /// nothing scenario-scoped spawns, the failure report is set for the
    /// overlay, and a stale outcome is cleared so its overlay cannot stack
    /// under the modal. The clean control proves the same rig DOES load without
    /// the flag (delivery guard).
    #[test]
    fn error_flagged_scenario_refuses_to_start() {
        let build_app = |issues: ContentIssues| {
            let mut app = App::new();
            app.add_plugins((MinimalPlugins, bevy::asset::AssetPlugin::default()));
            app.init_asset::<Image>();
            app.add_plugins(GameEventsPlugin::<NovaEventWorld>::default());
            app.init_resource::<NovaEventWorld>();
            app.init_resource::<CurrentScenario>();
            app.init_resource::<GameObjectives>();
            app.insert_resource(issues);
            app.init_resource::<ScenarioStartFailure>();
            app.insert_resource(CurrentOutcome(Some(OutcomeActionConfig {
                outcome: ScenarioOutcomeKind::Victory,
                message: None,
                auto_advance_secs: None,
            })));
            app.register_input_actions(scenario_bindings());
            app.add_observer(on_load_scenario);
            app
        };
        let scenario = ScenarioConfig {
            description: "gate pin".to_string(),
            events: vec![],
            ..ScenarioConfig::new(
                "broken".to_string(),
                "Broken Chapter".to_string(),
                AssetRef::from("textures/x.png".to_string()),
                ScenarioWorldType::void(&InterfaceFeatureType::VOID_WORLD),
            )
        };

        // Control: no issues -> the scenario loads (scoped entities exist).
        let mut clean = build_app(ContentIssues::default());
        clean
            .world_mut()
            .trigger(LoadScenario::strict(scenario.clone()));
        clean.update();
        let loaded = clean
            .world_mut()
            .query_filtered::<(), With<ScenarioScopedMarker>>()
            .iter(clean.world())
            .count();
        assert!(
            loaded > 0,
            "delivery guard: the clean load spawns the scene"
        );

        // Gate: an Error finding refuses the load.
        let mut issues = ContentIssues::default();
        issues.0.insert(
            "broken".to_string(),
            vec![LintIssue {
                severity: LintSeverity::Error,
                scenario: "broken".to_string(),
                message: "unknown section prototype 'ghost_hull'".to_string(),
            }],
        );
        let mut app = build_app(issues);
        app.world_mut().trigger(LoadScenario::strict(scenario));
        app.update();

        let spawned = app
            .world_mut()
            .query_filtered::<(), With<ScenarioScopedMarker>>()
            .iter(app.world())
            .count();
        assert_eq!(spawned, 0, "a refused start must spawn nothing");
        let failure = app.world().resource::<ScenarioStartFailure>();
        let report = failure.0.as_ref().expect("the refusal sets the report");
        assert_eq!(report.scenario_name, "Broken Chapter");
        assert!(report.messages[0].contains("ghost_hull"));
        assert!(
            app.world().resource::<CurrentOutcome>().0.is_none(),
            "a stale outcome is cleared so its overlay cannot stack"
        );
        assert!(
            app.world().resource::<CurrentScenario>().is_none(),
            "the refused scenario never becomes current"
        );
    }

    /// A refusal ENDS the scenario it was asked to replace. The campaign case:
    /// a chapter chains on to a next one whose content is refused, and what the
    /// player is left with is the report - not the previous chapter still
    /// simulating behind a modal it cannot dismiss.
    #[test]
    fn a_refused_scenario_tears_down_the_one_it_replaces() {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, bevy::asset::AssetPlugin::default()));
        app.init_asset::<Image>();
        app.add_plugins(GameEventsPlugin::<NovaEventWorld>::default());
        app.init_resource::<NovaEventWorld>();
        app.init_resource::<CurrentScenario>();
        app.init_resource::<GameObjectives>();
        app.init_resource::<StoryFeed>();
        app.init_resource::<ScenarioStartFailure>();
        let mut issues = ContentIssues::default();
        issues.0.insert(
            "broken".to_string(),
            vec![LintIssue {
                severity: LintSeverity::Error,
                scenario: "broken".to_string(),
                message: "NextScenario targets unknown scenario 'gone'".to_string(),
            }],
        );
        app.insert_resource(issues);
        app.register_input_actions(scenario_bindings());
        app.add_observer(on_load_scenario);

        let chapter = |id: &str, name: &str| ScenarioConfig {
            description: "a chapter".to_string(),
            events: vec![],
            ..ScenarioConfig::new(
                id.to_string(),
                name.to_string(),
                AssetRef::from("textures/x.png".to_string()),
                ScenarioWorldType::void(&InterfaceFeatureType::VOID_WORLD),
            )
        };

        // The leg the player is on: live, with a HUD mirror of its own.
        app.world_mut()
            .trigger(LoadScenario::strict(chapter("live", "Live Chapter")));
        app.update();
        let live = app
            .world_mut()
            .query_filtered::<(), With<ScenarioScopedMarker>>()
            .iter(app.world())
            .count();
        assert!(live > 0, "delivery guard: the first chapter is really up");
        app.world_mut()
            .resource_mut::<GameObjectives>()
            .objectives
            .push(Objective::new("hold", "Hold the line"));
        app.world_mut()
            .resource_mut::<NovaEventWorld>()
            .insert_variable("on_the_leg".to_string(), VariableLiteral::Number(1.0));

        // ...and the chapter it chains to is refused.
        app.world_mut()
            .trigger(LoadScenario::strict(chapter("broken", "Broken Chapter")));
        app.update();

        let left = app
            .world_mut()
            .query_filtered::<(), With<ScenarioScopedMarker>>()
            .iter(app.world())
            .count();
        assert_eq!(
            left, 0,
            "the refused start ends the leg it replaces: {left} scoped entities live on"
        );
        assert!(
            app.world().resource::<CurrentScenario>().is_none(),
            "nothing is current after a refusal, so `scenario_is_live` is false"
        );
        assert_eq!(
            app.world().resource::<NovaEventWorld>().variables().count(),
            0,
            "the event world goes with the scenario"
        );
        assert!(
            app.world()
                .resource::<GameObjectives>()
                .objectives
                .is_empty(),
            "so does the objectives mirror"
        );
        assert!(
            app.world().resource::<ScenarioStartFailure>().0.is_some(),
            "and the player is told why"
        );
    }

    #[test]
    fn the_loader_allows_rough_editor_hulls_but_refuses_invalid_ids_and_refs() {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, bevy::asset::AssetPlugin::default()));
        app.init_asset::<Image>();
        app.add_plugins(GameEventsPlugin::<NovaEventWorld>::default());
        app.init_resource::<NovaEventWorld>();
        app.init_resource::<CurrentScenario>();
        app.init_resource::<GameObjectives>();
        app.init_resource::<ScenarioStartFailure>();
        app.init_resource::<LaunchAdmission>();
        app.register_input_actions(scenario_bindings());
        app.add_observer(on_load_scenario);

        let section = |id: &str, position: Vec3, size: Vec3, link_points: Vec<LinkPoint>| {
            SpaceshipSectionConfig {
                id: id.to_string(),
                position,
                rotation: Quat::IDENTITY,
                source: SectionSource::Inline(SectionConfig {
                    base: BaseSectionConfig {
                        id: id.to_string(),
                        collider: Some(SectionCollider::Cuboid { size }),
                        link_points,
                        health: 1.0,
                        ..default()
                    },
                    kind: SectionKind::Hull(HullSectionConfig::default()),
                }),
            }
        };
        let pod_socket = vec![LinkPoint {
            id: "negative_x".to_string(),
            position: Vec3::NEG_X * 0.5,
            normal: Vec3::NEG_X,
        }];
        let hull = ShipDesign {
            sections: vec![
                section("core", Vec3::ZERO, Vec3::ONE, unit_cube_link_points()),
                section("aft", Vec3::Z, Vec3::ONE, unit_cube_link_points()),
                section("pod", Vec3::X, Vec3::new(1.0, 1.0, 1.4), pod_socket),
                section(
                    "arm",
                    Vec3::new(1.0, 0.0, 1.0),
                    Vec3::ONE,
                    unit_cube_link_points(),
                ),
                section("embedded", Vec3::X, Vec3::ONE, vec![]),
                section("detached", Vec3::X * 50.0, Vec3::ONE, vec![]),
            ],
            ..default()
        };
        let range = ScenarioConfig {
            description: "a range with a rough hull".to_string(),
            events: vec![ScenarioEventConfig {
                label: None,
                position: None,
                name: EventConfig::OnStart,
                once: None,
                filters: vec![],
                actions: vec![EventActionConfig::SpawnScenarioObject(
                    ScenarioObjectConfig {
                        base: BaseScenarioObjectConfig {
                            id: "pod_ship".to_string(),
                            name: "Pod Ship".to_string(),
                            position: Meters3::ZERO,
                            rotation: Quat::IDENTITY,
                        },
                        kind: ScenarioObjectKind::Spaceship(SpaceshipConfig {
                            design: ShipDesignSource::Inline(hull),
                            ..default()
                        }),
                    },
                )],
            }],
            ..ScenarioConfig::new(
                "rough_range".to_string(),
                "Rough Range".to_string(),
                AssetRef::from("textures/x.png".to_string()),
                ScenarioWorldType::void(&InterfaceFeatureType::VOID_WORLD),
            )
        };

        // No update: the gate's verdict and the recorded launch are all this
        // asks about, and the OnStart spawn needs a ship rig this app lacks.
        app.world_mut().trigger(LoadScenario::strict(range.clone()));
        app.world_mut().flush();
        let report = app
            .world_mut()
            .resource_mut::<ScenarioStartFailure>()
            .0
            .take()
            .expect("a strict load refuses the overlap");
        assert_eq!(
            report
                .messages
                .iter()
                .filter(|message| message.contains("overlap (collider"))
                .count(),
            2,
            "{:?}",
            report.messages
        );
        assert!(
            report
                .messages
                .iter()
                .any(|message| message.contains("disconnected")),
            "{:?}",
            report.messages
        );
        assert!(app.world().resource::<CurrentScenario>().is_none());

        app.world_mut()
            .trigger(LoadScenario(range.clone(), HullAdmissionType::EditorPlay));
        app.world_mut().flush();
        assert!(
            app.world().resource::<ScenarioStartFailure>().0.is_none(),
            "{:?}",
            app.world().resource::<ScenarioStartFailure>().0
        );
        assert!(app.world().resource::<CurrentScenario>().is_some());
        assert_eq!(
            *app.world().resource::<LaunchAdmission>(),
            LaunchAdmission(HullAdmissionType::EditorPlay)
        );

        for (mutate, expected) in [
            (
                |hull: &mut ShipDesign| hull.sections[1].id = hull.sections[0].id.clone(),
                "section 'core' is used twice",
            ),
            (
                |hull: &mut ShipDesign| {
                    hull.sections[2].source = SectionSource::prototype("missing_part")
                },
                "missing_part",
            ),
        ] as [(fn(&mut ShipDesign), &str); 2]
        {
            let mut invalid = range.clone();
            let EventActionConfig::SpawnScenarioObject(object) = &mut invalid.events[0].actions[0]
            else {
                unreachable!()
            };
            let ScenarioObjectKind::Spaceship(ship) = &mut object.kind else {
                unreachable!()
            };
            let ShipDesignSource::Inline(hull) = &mut ship.design else {
                unreachable!()
            };
            mutate(hull);
            app.world_mut()
                .trigger(LoadScenario(invalid, HullAdmissionType::EditorPlay));
            app.world_mut().flush();
            let report = app
                .world_mut()
                .resource_mut::<ScenarioStartFailure>()
                .0
                .take()
                .expect("invalid payload is refused");
            assert!(
                report
                    .messages
                    .iter()
                    .any(|message| message.contains(expected)),
                "{:?}",
                report.messages
            );
            assert!(app.world().resource::<CurrentScenario>().is_none());
        }
    }

    /// The other half of the gate, and the one the editor needs. A scenario the
    /// merge never saw has no entry in `ContentIssues`, so the table lookup
    /// alone passes it - the editor builds a config and triggers `LoadScenario`
    /// with it directly. Linting the config in hand is what refuses a handler
    /// naming an object the document does not spawn, which is the same content
    /// the game refuses after a save.
    #[test]
    fn a_scenario_the_merge_never_saw_is_linted_on_load() {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, bevy::asset::AssetPlugin::default()));
        app.init_asset::<Image>();
        app.add_plugins(GameEventsPlugin::<NovaEventWorld>::default());
        app.init_resource::<NovaEventWorld>();
        app.init_resource::<CurrentScenario>();
        app.init_resource::<GameObjectives>();
        app.init_resource::<ScenarioStartFailure>();
        // Deliberately no ContentIssues: nothing has filed a finding under this
        // id, which is exactly the editor's position.
        app.register_input_actions(scenario_bindings());
        app.add_observer(on_load_scenario);

        let scenario = ScenarioConfig {
            description: "a range whose picket was deleted".to_string(),
            events: vec![ScenarioEventConfig {
                label: None,
                position: None,
                name: EventConfig::OnDestroyed,
                once: None,
                filters: vec![EventFilterConfig::Entity(EntityFilterConfig {
                    id: Some("ghost_picket".to_string()),
                    ..default()
                })],
                actions: vec![],
            }],
            ..ScenarioConfig::new(
                "saved_range".to_string(),
                "Saved Range".to_string(),
                AssetRef::from("textures/x.png".to_string()),
                ScenarioWorldType::void(&InterfaceFeatureType::VOID_WORLD),
            )
        };

        app.world_mut().trigger(LoadScenario::strict(scenario));
        app.update();

        let spawned = app
            .world_mut()
            .query_filtered::<(), With<ScenarioScopedMarker>>()
            .iter(app.world())
            .count();
        assert_eq!(spawned, 0, "a refused start must spawn nothing");
        let failure = app.world().resource::<ScenarioStartFailure>();
        let report = failure.0.as_ref().expect("the refusal sets the report");
        assert!(
            report
                .messages
                .iter()
                .any(|message| message.contains("ghost_picket")),
            "the refusal names the id nothing spawns: {:?}",
            report.messages
        );
    }

    /// A scenario that spawns a rock of a kind nobody ships refuses to start,
    /// even when no merge filed a finding for it: the load lints the config in
    /// hand, so a typo reaches the player as a refusal naming the id, not as
    /// an invisible rock.
    #[test]
    fn a_scenario_spawning_an_unknown_asteroid_kind_refuses_to_start() {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, bevy::asset::AssetPlugin::default()));
        app.init_asset::<Image>();
        app.add_plugins(GameEventsPlugin::<NovaEventWorld>::default());
        app.init_resource::<NovaEventWorld>();
        app.init_resource::<CurrentScenario>();
        app.init_resource::<GameObjectives>();
        app.init_resource::<ScenarioStartFailure>();
        app.register_input_actions(scenario_bindings());
        app.add_observer(on_load_scenario);

        let rock = ScenarioObjectConfig {
            base: BaseScenarioObjectConfig {
                id: "rock".to_string(),
                name: "Rock".to_string(),
                position: Meters3::ZERO,
                rotation: Quat::IDENTITY,
            },
            kind: ScenarioObjectKind::Asteroid(AsteroidConfig {
                design: "base/granit".into(),
                kind: "granit".into(),
                destroy_sound: None,
                radius: Meters(20.0),
                texture: AssetRef::from("textures/asteroid.png"),
                initial_velocity: MetersPerSecond3::ZERO,
                seed: None,
                lock_signature: None,
            }),
        };
        let scenario = ScenarioConfig {
            description: "a belt with a typo in it".to_string(),
            events: vec![ScenarioEventConfig {
                label: None,
                position: None,
                name: EventConfig::OnStart,
                once: Some("once_1".into()),
                filters: vec![],
                actions: vec![EventActionConfig::SpawnScenarioObject(rock)],
            }],
            ..ScenarioConfig::new(
                "typo_belt".to_string(),
                "Typo Belt".to_string(),
                AssetRef::from("textures/x.png".to_string()),
                ScenarioWorldType::void(&InterfaceFeatureType::VOID_WORLD),
            )
        };

        app.world_mut().trigger(LoadScenario::strict(scenario));
        app.update();

        let spawned = app
            .world_mut()
            .query_filtered::<(), With<ScenarioScopedMarker>>()
            .iter(app.world())
            .count();
        assert_eq!(spawned, 0, "a refused start must spawn nothing");
        let failure = app.world().resource::<ScenarioStartFailure>();
        let report = failure.0.as_ref().expect("the refusal sets the report");
        assert!(
            report
                .messages
                .iter()
                .any(|message| message.contains("granit")),
            "the refusal names the unknown kind: {:?}",
            report.messages
        );
    }

    /// A scenario naming ITSELF in a retry loads: the id it chains to is the
    /// one id that is certainly loadable, and the editor's sandbox is absent
    /// from `GameScenarios` on a rig that never merged content.
    #[test]
    fn a_scenario_that_chains_to_itself_still_starts() {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, bevy::asset::AssetPlugin::default()));
        app.init_asset::<Image>();
        app.add_plugins(GameEventsPlugin::<NovaEventWorld>::default());
        app.init_resource::<NovaEventWorld>();
        app.init_resource::<CurrentScenario>();
        app.init_resource::<GameObjectives>();
        app.init_resource::<ScenarioStartFailure>();
        app.register_input_actions(scenario_bindings());
        app.add_observer(on_load_scenario);

        let scenario = ScenarioConfig {
            description: "the sandbox offers itself again".to_string(),
            events: vec![ScenarioEventConfig {
                label: None,
                position: None,
                name: EventConfig::OnDestroyed,
                once: None,
                filters: vec![],
                actions: vec![EventActionConfig::NextScenario(NextScenarioActionConfig {
                    scenario_id: "sandbox".to_string(),
                    linger: true,
                    delay: None,
                })],
            }],
            ..ScenarioConfig::new(
                "sandbox".to_string(),
                "Sandbox".to_string(),
                AssetRef::from("textures/x.png".to_string()),
                ScenarioWorldType::void(&InterfaceFeatureType::VOID_WORLD),
            )
        };

        app.world_mut().trigger(LoadScenario::strict(scenario));
        app.update();

        assert!(
            app.world().resource::<ScenarioStartFailure>().0.is_none(),
            "a self-chaining retry is not a dangling target"
        );
    }

    /// The loader's skybox install is DEFERRED: the bcs setup observer fires
    /// once on `SkyboxConfig` insert and, for any cubemap not already sitting
    /// in `Assets<Image>` - which is every non-preloaded scenario/mod sky -
    /// logs an error and never retries, leaving that camera skyless. Pin
    /// the invariant at the loader's own boundary: after a load, the camera
    /// carries `PendingSkyboxSwap` and NOT `SkyboxConfig`.
    #[test]
    fn scenario_load_defers_the_skybox_install() {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, bevy::asset::AssetPlugin::default()));
        app.init_asset::<Image>();
        app.add_plugins(GameEventsPlugin::<NovaEventWorld>::default());
        app.init_resource::<NovaEventWorld>();
        app.init_resource::<CurrentScenario>();
        // state_to_world_system mirrors objectives unconditionally.
        app.init_resource::<GameObjectives>();
        app.register_input_actions(scenario_bindings());
        app.add_observer(on_load_scenario);

        app.world_mut()
            .trigger(LoadScenario::strict(ScenarioConfig {
                description: "deferred skybox pin".to_string(),
                events: vec![],
                ..ScenarioConfig::new(
                    "sky_test".to_string(),
                    "Sky Test".to_string(),
                    AssetRef::from("textures/never_preloaded.png".to_string()),
                    ScenarioWorldType::void(&InterfaceFeatureType::VOID_WORLD),
                )
            }));
        app.update();

        let mut q = app.world_mut().query_filtered::<(
            Option<&PendingSkyboxSwap>,
            Option<&SkyboxConfig>,
        ), With<ScenarioCameraMarker>>();
        let (pending, installed) = q.single(app.world()).expect("scenario camera spawned");
        assert!(
            pending.is_some(),
            "the loader hands the skybox to the deferred applier"
        );
        assert!(
            installed.is_none(),
            "no eager SkyboxConfig: the skybox observer runs once and would give up on an unloaded image"
        );
    }

    /// A scenario says how bright its sky comes up, and the number it says
    /// travels: the loader hands the authored lux to the deferred applier
    /// rather than the one literal every scenario used to get.
    #[test]
    fn a_scenario_lights_its_own_sky() {
        fn brightness_after(config: ScenarioConfig) -> Option<f32> {
            let mut app = App::new();
            app.add_plugins((MinimalPlugins, bevy::asset::AssetPlugin::default()));
            app.init_asset::<Image>();
            app.add_plugins(GameEventsPlugin::<NovaEventWorld>::default());
            app.init_resource::<NovaEventWorld>();
            app.init_resource::<CurrentScenario>();
            app.init_resource::<GameObjectives>();
            app.register_input_actions(scenario_bindings());
            app.add_observer(on_load_scenario);
            app.world_mut().trigger(LoadScenario::strict(config));
            app.update();

            let mut q = app
                .world_mut()
                .query_filtered::<&PendingSkyboxSwap, With<ScenarioCameraMarker>>();
            q.single(app.world())
                .expect("scenario camera spawned")
                .brightness
        }

        let sky = || {
            ScenarioConfig::new(
                "sky_test".to_string(),
                "Sky Test".to_string(),
                AssetRef::from("textures/never_preloaded.png".to_string()),
                ScenarioWorldType::void(&InterfaceFeatureType::VOID_WORLD),
            )
        };

        assert_eq!(
            brightness_after(ScenarioConfig {
                skybox_brightness: 250.0,
                ..sky()
            }),
            Some(250.0),
            "a dim range comes up dim"
        );
        assert_eq!(
            brightness_after(sky()),
            Some(DEFAULT_SKYBOX_BRIGHTNESS),
            "and a scenario that authors none comes up at the shipped default"
        );
    }

    /// The rig snapshots the table at load, so a rebind made mid-run has to
    /// rebuild it. Without this the settings row moved Advance and the game
    /// kept answering on Enter until the next load.
    #[test]
    fn a_rebind_made_mid_run_reaches_the_scenario_rig() {
        let mut app = App::new();
        let shipped = InputBindings::from_actions(scenario_bindings());
        app.world_mut().spawn((
            Name::new("Scenario Input Context: test"),
            ScenarioInputMarker,
            related!(
                Actions<ScenarioInputMarker>[(
                    Name::new("Input: Next Scenario"),
                    Action::<NextScenarioInput>::new(),
                    shipped.bundle("scenario_advance")
                )]
            ),
        ));
        app.insert_resource(shipped);
        app.world_mut().flush();

        app.world_mut().resource_mut::<InputBindings>().rebind(
            "scenario_advance",
            BindingSpec {
                keyboard: vec![InputSource::Keyboard(KeyCode::KeyP)],
                gamepad: vec![],
            },
        );
        app.world_mut()
            .run_system_once(rebuild_scenario_input_on_rebind)
            .unwrap();
        app.world_mut().flush();

        let keys: Vec<KeyCode> = app
            .world_mut()
            .query::<&Binding>()
            .iter(app.world())
            .filter_map(|binding| match binding {
                Binding::Keyboard { key, .. } => Some(*key),
                _ => None,
            })
            .collect();
        assert_eq!(
            keys,
            vec![KeyCode::KeyP],
            "the rebuilt rig answers the new key and only that one"
        );
    }

    /// The scenario-advance decision table. A plain pause (pause menu, no
    /// outcome) always wins; a queued switch beats the outcome fallback (a
    /// Defeat with a queued retry must retry, not exit); an outcome with
    /// nothing queued hands off to the menu; bare Enter mid-scenario stays inert.
    /// The outcome frame now FREEZES the sim (it enters Paused), so its Enter
    /// advance must stay live UNDER that pause - `paused && has_outcome` is no
    /// longer ignored.
    #[test]
    fn advance_decision_table() {
        // A plain pause (no outcome) swallows the key regardless of a queue.
        for queued in [false, true] {
            assert_eq!(
                decide_advance(true, queued, false),
                AdvanceDecision::Ignore,
                "a plain pause ignores the advance key (queued={queued})"
            );
        }
        // The outcome frame's own pause does NOT swallow it: the advance is
        // the intended input under the outcome modal. Both paused and unpaused
        // (the pre-freeze phase) resolve the same way.
        for paused in [false, true] {
            assert_eq!(
                decide_advance(paused, true, true),
                AdvanceDecision::ReleaseQueued,
                "a queued retry/continue beats the exit fallback (paused={paused})"
            );
            assert_eq!(
                decide_advance(paused, false, true),
                AdvanceDecision::AdvanceOutcome,
                "an unqueued outcome hands off to the menu (paused={paused})"
            );
        }
        assert_eq!(
            decide_advance(false, true, false),
            AdvanceDecision::ReleaseQueued
        );
        assert_eq!(decide_advance(false, false, false), AdvanceDecision::Ignore);
    }

    #[test]
    fn playlist_policy_music_survives_lesson_retry_and_ends_on_other_loads() {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, bevy::asset::AssetPlugin::default()));
        app.init_asset::<Image>();
        app.add_plugins(GameEventsPlugin::<NovaEventWorld>::default());
        app.init_resource::<NovaEventWorld>();
        app.init_resource::<CurrentScenario>();
        app.init_resource::<CurrentOutcome>();
        app.init_resource::<GameObjectives>();
        app.init_resource::<ScenarioMusic>();
        app.register_input_actions(scenario_bindings());
        app.add_observer(on_load_scenario);

        let mut lesson = scenario_with("retry_music", vec![]);
        lesson.role = ScenarioRole::Lesson;
        lesson.keys = Some(vec!["STOP".to_string()]);
        app.world_mut()
            .trigger(LoadScenario::strict(lesson.clone()));
        app.update();
        assert_eq!(
            app.world()
                .resource::<CurrentScenario>()
                .0
                .as_ref()
                .map(|scenario| &scenario.id),
            Some(&lesson.id),
        );
        let song = ScenarioSong {
            sound: Handle::default(),
            fade_in: std::time::Duration::ZERO,
            then: MusicThenType::Loop,
            in_combat: MusicInCombatType::Keep,
        };
        let mut playing = ScenarioMusic::default();
        playing.play(song);
        app.world_mut().insert_resource(playing.clone());
        app.world_mut().resource_mut::<CurrentOutcome>().0 = Some(OutcomeActionConfig {
            outcome: ScenarioOutcomeKind::Defeat,
            message: None,
            auto_advance_secs: None,
        });

        app.world_mut().trigger(LoadScenario::strict(lesson));
        app.update();
        assert_eq!(*app.world().resource::<ScenarioMusic>(), playing);
        assert!(app.world().resource::<CurrentOutcome>().0.is_none());

        app.world_mut()
            .trigger(LoadScenario::strict(scenario_with("next_scene", vec![])));
        app.update();
        assert_eq!(
            *app.world().resource::<ScenarioMusic>(),
            ScenarioMusic::default()
        );
    }

    #[test]
    fn a_load_over_an_unstarted_scenario_starts_once() {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, bevy::asset::AssetPlugin::default()));
        app.init_asset::<Image>();
        app.add_plugins(GameEventsPlugin::<NovaEventWorld>::default());
        app.init_resource::<CurrentScenario>();
        app.init_resource::<GameObjectives>();
        app.register_input_actions(scenario_bindings());
        app.add_observer(unload_scenario);
        app.add_observer(on_load_scenario);
        let chapter = |id: &str| ScenarioConfig {
            description: "a chapter".to_string(),
            events: vec![],
            ..ScenarioConfig::new(
                id.to_string(),
                id.to_string(),
                AssetRef::from("textures/x.png".to_string()),
                ScenarioWorldType::void(&InterfaceFeatureType::VOID_WORLD),
            )
        };

        app.world_mut()
            .trigger(LoadScenario::strict(chapter("dropped")));
        app.world_mut()
            .trigger(LoadScenario::strict(chapter("kept")));
        app.world_mut().flush();

        let queued: Vec<_> = app
            .world()
            .resource::<GameEventQueue<NovaEventWorld>>()
            .events
            .iter()
            .map(GameEvent::name)
            .collect();
        assert_eq!(queued, [OnStartEvent::name()]);

        app.world_mut().trigger(UnloadScenario);
        app.world_mut().flush();
        assert!(
            app.world()
                .resource::<GameEventQueue<NovaEventWorld>>()
                .events
                .is_empty(),
            "an unload leaves no event for the next load"
        );
    }

    /// A declared outcome dies with its scenario: the unload teardown resets
    /// `CurrentOutcome` alongside the scoped-entity sweep.
    #[test]
    fn teardown_clears_the_declared_outcome() {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins);
        app.init_resource::<NovaEventWorld>();
        app.init_resource::<CurrentScenario>();
        app.init_resource::<CurrentOutcome>();
        app.add_observer(unload_scenario);

        app.world_mut().resource_mut::<CurrentOutcome>().0 = Some(OutcomeActionConfig {
            outcome: ScenarioOutcomeKind::Defeat,
            message: None,
            auto_advance_secs: None,
        });
        let scoped = app.world_mut().spawn(ScenarioScopedMarker).id();
        app.update();

        app.world_mut().trigger(UnloadScenario);
        app.update();

        assert_eq!(
            app.world().resource::<CurrentOutcome>().0,
            None,
            "unload clears the declared outcome"
        );
        assert!(
            app.world().get_entity(scoped).is_err(),
            "the scoped sweep still runs (the teardown grew a param, not a fork)"
        );
    }

    #[test]
    fn teardown_always_restores_player_control() {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins);
        app.init_resource::<NovaEventWorld>();
        app.init_resource::<CurrentScenario>();
        app.insert_resource(PlayerControlSuspended(true));
        app.add_observer(unload_scenario);

        app.world_mut().trigger(UnloadScenario);
        app.update();

        assert!(
            !app.world()
                .resource::<PlayerControlSuspended>()
                .is_suspended(),
            "a scenario must not leak cinematic authority into the menu or next run"
        );
    }

    /// THE reported bug: a torpedo blast that kills the player outlives Retry
    /// and applies its damage into the FRESH scenario.
    ///
    /// The whole chain runs on production pieces. The torpedo section plugin's
    /// own fuze spawns the blast - a Static sensor sphere carrying a short
    /// `TempEntity`. The Defeat overlay then freezes `Time<Virtual>` and
    /// `Time<Physics>` (`nova_menu`'s `pause_clocks`), so the blast's
    /// self-cleanup never ticks and its sensor never resolves. Retry re-triggers
    /// `LoadScenario`, whose teardown despawns the scoped scene. The reloaded
    /// scenario spawns its asteroid where the player died, the clocks resume,
    /// and avian raises a fresh `CollisionStart` between the SURVIVING blast and
    /// the brand-new rock - `on_nova_blast_collision` then destroys it.
    ///
    /// The rule this pins: a transient (anything carrying `TempEntity`) belongs
    /// to the scenario that spawned it, so teardown takes it.
    #[test]
    fn a_detonation_blast_cannot_damage_the_next_scenario() {
        use avian3d::{
            prelude::{Collider, ColliderDensity, Physics, RigidBody},
            schedule::PhysicsTime,
        };
        use bevy::audio::AudioSource;
        use nova_gameplay::test_support::{settle, unfinished_integrity_physics_app};

        /// Where the torpedo goes off, and where the reloaded scenario puts its
        /// asteroid: dead centre of the blast, so a leaked volume deals its full
        /// undiminished damage and the assert cannot pass on falloff.
        const DETONATION: Vec3 = Vec3::new(0.0, 0.0, -40.0);

        let mut app = unfinished_integrity_physics_app();
        app.init_asset::<Image>();
        // NovaDamagePlugin builds the engine's impact bank, which loads four
        // samples; the rig carries no AudioPlugin to register the asset type.
        app.init_asset::<AudioSource>();
        app.add_plugins(GameEventsPlugin::<NovaEventWorld>::default());
        // TempEntityPlugin owns the transient countdown; NovaDamagePlugin owns
        // the blast collision observer. Neither comes with the integrity rig.
        app.add_plugins((TempEntityPlugin, NovaDamagePlugin));
        app.init_resource::<NovaEventWorld>();
        app.init_resource::<CurrentScenario>();
        app.init_resource::<GameObjectives>();
        // The real gate + the real fuze: the detonate system runs in
        // SpaceshipSectionSystems, which only ticks while a scenario is live.
        configure_scenario_gating(&mut app);
        app.add_plugins(TorpedoSectionPlugin { render: false });
        app.register_input_actions(scenario_bindings());
        app.add_observer(on_load_scenario);
        register_scenario_scoping(&mut app);
        app.finish();

        app.world_mut()
            .trigger(LoadScenario::strict(scenario_with("rust_tally", vec![])));
        settle(&mut app);

        // An armed torpedo sitting on its target: the production fuze detonates
        // it and spawns the blast.
        //
        // `settle` rather than one update, because the fuze is sampled on the
        // FIXED clock - it is a spatial test against a body physics moves, so it
        // has to tick with physics - and one `app.update()` need not carry the
        // manual clock as far as a fixed step.
        // The launcher is a real body the arming pass can measure against:
        // the fuze holds a warhead cold until it is clear of the ship that
        // fired it, and this one is authored with no clearance to demand.
        let firing_ship = app
            .world_mut()
            .spawn(Transform::from_translation(Vec3::ZERO))
            .id();
        app.world_mut().spawn((
            TorpedoProjectileMarker,
            Transform::from_translation(DETONATION),
            TorpedoTargetPosition(DETONATION),
            TorpedoArming::new(0.0, 0.0, DETONATION, 0.0),
            ProjectileOwner(firing_ship),
            TorpedoBlast {
                radius: 30.0,
                damage: 500.0,
            },
            TorpedoSectionPartOf(firing_ship),
            TempEntity(6.0),
        ));
        settle(&mut app);

        let mut q_blast = app.world_mut().query_filtered::<Entity, With<NovaBlast>>();
        let blast = q_blast
            .single(app.world())
            .expect("delivery guard: the production fuze spawned exactly one blast");

        // The Defeat overlay freezes the sim, exactly as `pause_clocks` does.
        // This is what keeps the blast alive across the retry: its `TempEntity`
        // countdown runs on the virtual clock.
        app.world_mut().resource_mut::<Time<Virtual>>().pause();
        app.world_mut().resource_mut::<Time<Physics>>().pause();
        app.update();

        // Retry: the same scenario loads again, tearing the old one down.
        app.world_mut()
            .trigger(LoadScenario::strict(scenario_with("rust_tally", vec![])));
        app.update();

        // The reloaded scenario spawns its asteroid where the player died.
        let rock_body = app
            .world_mut()
            .spawn((
                ScenarioScopedMarker,
                RigidBody::Dynamic,
                Transform::from_translation(DETONATION),
            ))
            .id();
        let rock = app
            .world_mut()
            .spawn((
                ChildOf(rock_body),
                Collider::sphere(1.0),
                ColliderDensity(1.0),
                Health::new(100.0),
            ))
            .id();

        app.world_mut().resource_mut::<Time<Virtual>>().unpause();
        app.world_mut().resource_mut::<Time<Physics>>().unpause();
        settle(&mut app);

        // The reported symptom first, the ownership rule behind it second.
        let left = app.world().get::<Health>(rock).map(|health| health.current);
        assert_eq!(
            left,
            Some(100.0),
            "the previous scenario's blast damaged the reloaded scenario's \
             asteroid (health left: {left:?})"
        );
        assert!(
            app.world().get_entity(blast).is_err(),
            "the teardown must take the detonation blast with it - a scenario \
             must not leave a live damage volume in the world"
        );
    }

    /// The audio flavour of the blast leak: an SFX one-shot's only self-owner
    /// is its audio sink (`PlaybackSettings::DESPAWN`), which plays on the
    /// wall clock and is never created headless, so a clip still sounding at
    /// teardown kept playing into the next scenario (audible on Retry). The
    /// rule this pins: the one-shot a live scenario spawns is a scenario
    /// transient, so teardown takes it. The control pins the boundary: a
    /// one-shot fired with NO scenario live belongs to the menu and is not
    /// the scenario's to take.
    #[test]
    fn a_one_shot_cannot_play_into_the_next_scenario() {
        use bevy::audio::AudioSource;

        let mut app = App::new();
        app.add_plugins((MinimalPlugins, bevy::asset::AssetPlugin::default()));
        app.init_asset::<Image>();
        app.init_asset::<AudioSource>();
        app.add_plugins(GameEventsPlugin::<NovaEventWorld>::default());
        app.init_resource::<NovaEventWorld>();
        app.init_resource::<CurrentScenario>();
        app.init_resource::<GameObjectives>();
        // The production spawner and the production scoping wiring.
        app.add_plugins(NovaSoundPlugin);
        app.register_input_actions(scenario_bindings());
        app.add_observer(on_load_scenario);
        register_scenario_scoping(&mut app);
        // The first manual-Time frame runs at dt 0; warm up before asserting.
        app.update();

        // Two clips: one Ui voice per sound, so a second play of the same
        // clip would retire the first itself.
        let clips = app.world().resource::<Assets<AudioSource>>();
        let (menu_clip, scenario_clip) = (clips.reserve_handle(), clips.reserve_handle());
        let ui = |sound| PlaySound::ui(sound, SoundCategoryType::UiClick);

        // Menu control: fired before any scenario is live.
        app.world_mut().trigger(ui(menu_clip));
        app.update();
        let menu_sfx = app
            .world_mut()
            .query_filtered::<Entity, With<SfxAudioMarker>>()
            .single(app.world())
            .expect("delivery guard: the plugin spawned the menu one-shot");

        app.world_mut()
            .trigger(LoadScenario::strict(scenario_with("sfx_scope", vec![])));
        app.update();
        assert!(
            app.world().get_entity(menu_sfx).is_ok(),
            "a menu one-shot is not the scenario's to take"
        );

        // Fired DURING the scenario. Headless there is no audio device, so no
        // sink ever despawns it: the teardown is its only possible owner.
        app.world_mut().trigger(ui(scenario_clip));
        app.update();
        let scenario_sfx = app
            .world_mut()
            .query_filtered::<Entity, With<SfxAudioMarker>>()
            .iter(app.world())
            .find(|entity| *entity != menu_sfx)
            .expect("delivery guard: the plugin spawned the scenario one-shot");

        // Retry: the same scenario loads again, tearing the old one down.
        app.world_mut()
            .trigger(LoadScenario::strict(scenario_with("sfx_scope", vec![])));
        app.update();

        assert!(
            app.world().get_entity(scenario_sfx).is_err(),
            "the teardown must take the scenario's SFX one-shot - a clip must \
             not keep playing into the next scenario"
        );
        assert!(
            app.world().get_entity(menu_sfx).is_ok(),
            "scoping claims only what a live scenario spawns"
        );
    }

    /// A world sound's repeat gap belongs to the world that played it. A gap
    /// the menu backdrop left over went into the next world's first save.
    #[test]
    fn the_next_scenario_keeps_no_world_sound_repeat_gap() {
        use bevy::audio::AudioSource;

        let mut app = App::new();
        app.add_plugins((MinimalPlugins, bevy::asset::AssetPlugin::default()));
        app.init_asset::<Image>();
        app.init_asset::<AudioSource>();
        app.add_plugins(GameEventsPlugin::<NovaEventWorld>::default());
        app.init_resource::<NovaEventWorld>();
        app.init_resource::<CurrentScenario>();
        app.init_resource::<GameObjectives>();
        app.add_plugins(NovaSoundPlugin);
        app.register_input_actions(scenario_bindings());
        app.add_observer(on_load_scenario);
        register_scenario_scoping(&mut app);
        // The first manual-Time frame runs at dt 0; warm up before asserting.
        app.update();

        app.world_mut()
            .trigger(LoadScenario::strict(scenario_with("repeat_scope", vec![])));
        app.update();
        let clip = app
            .world()
            .resource::<Assets<AudioSource>>()
            .reserve_handle();
        let now = app.world().resource::<Time<Virtual>>().elapsed();
        app.world_mut()
            .resource_mut::<SoundRepeat>()
            .restore_world(now, [(clip, VoiceGroup::Cell(IVec3::ZERO), Duration::ZERO)]);
        assert_eq!(
            app.world().resource::<SoundRepeat>().world_ages(now).len(),
            1,
            "delivery guard: the scenario played one world sound"
        );

        app.world_mut()
            .trigger(LoadScenario::strict(scenario_with("next_world", vec![])));
        app.update();

        let now = app.world().resource::<Time<Virtual>>().elapsed();
        assert_eq!(
            app.world().resource::<SoundRepeat>().world_ages(now),
            Vec::new(),
            "the next scenario starts with no world sound repeat gap"
        );
    }

    /// In-memory log sink for asserting on command warns (duplicate of
    /// nova_gameplay's crate-private `test_log::CapturedLog` - a shared
    /// test-util crate is not worth one 20-line helper). `remove`/`despawn`
    /// bake in the WARN handler at queue time, so warns are only observable
    /// through the log.
    #[derive(Clone, Default)]
    struct CapturedLog(std::sync::Arc<std::sync::Mutex<Vec<u8>>>);

    impl CapturedLog {
        fn contents(&self) -> String {
            String::from_utf8_lossy(&self.0.lock().unwrap()).into_owned()
        }
        fn clear(&self) {
            self.0.lock().unwrap().clear();
        }
    }

    impl std::io::Write for CapturedLog {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            self.0.lock().unwrap().extend_from_slice(buf);
            Ok(buf.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    /// ORDERING PIN: cross-entity observer commands do NOT race the unload
    /// sweep. Sweep-style queue [despawn(ship), despawn(camera)]: the ship's
    /// despawn fires `on_player_spaceship_destroyed` while the camera is still
    /// live, and bevy applies the observer's remove+insert BEFORE the camera's
    /// pending despawn - probed by sabotage: the plain commands
    /// produced NO warn in this exact rig, refuting the assumed race (and when
    /// the camera despawns first, the `Single` fails and the observer skips).
    /// The plain commands in the observer are therefore correct; if bevy ever
    /// moves observer commands behind the pending queue (breadth-first), this
    /// test fails with "Entity despawned" and the observer needs try_ variants.
    #[test]
    fn a_player_ships_despawn_does_not_race_the_cameras() {
        use bevy::log::tracing_subscriber::{self, util::SubscriberInitExt};

        let log = CapturedLog::default();
        let writer = log.clone();
        let _guard = tracing_subscriber::fmt()
            .with_writer(move || writer.clone())
            .set_default();

        let mut app = App::new();
        app.add_plugins(MinimalPlugins);
        app.init_resource::<ScenarioFreeCamera>();
        app.add_observer(free_the_scenario_camera);
        app.add_observer(on_player_spaceship_spawned);
        app.add_observer(on_player_spaceship_destroyed);

        // Delivery guard 1: the capture sees this warn class.
        let stale = app.world_mut().spawn_empty().id();
        app.world_mut().entity_mut(stale).despawn();
        app.world_mut()
            .commands()
            .entity(stale)
            .remove::<SpaceshipCameraController>();
        app.update();
        assert!(
            log.contents().contains("Entity despawned"),
            "the log capture must see a deliberate stale-command warn; got: {}",
            log.contents()
        );

        // A WASD camera hands control to the ship camera on player spawn
        // (delivery guard 2: both observers demonstrably rewire a LIVE
        // camera).
        let camera = app.world_mut().spawn(ScenarioCameraMarker).id();
        app.update();
        let ship = app.world_mut().spawn(PlayerSpaceshipMarker).id();
        app.update();
        assert!(
            app.world()
                .get::<SpaceshipCameraController>(camera)
                .is_some(),
            "player spawn hands the camera to the ship controller"
        );

        // The race: sweep-style queued despawns, ship first, camera second.
        log.clear();
        app.world_mut().commands().entity(ship).despawn();
        app.world_mut().commands().entity(camera).despawn();
        app.update();
        assert!(
            !log.contents().contains("Entity despawned"),
            "teardown must not race stale camera commands; got: {}",
            log.contents()
        );
    }

    /// The camera after the player's ship died, in an app with or without
    /// [`ScenarioFreeCamera`].
    fn camera_after_the_player_died(free: bool) -> (App, Entity) {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins);
        if free {
            app.init_resource::<ScenarioFreeCamera>();
        }
        app.add_observer(free_the_scenario_camera);
        app.add_observer(on_player_spaceship_spawned);
        app.add_observer(on_player_spaceship_destroyed);
        let camera = app
            .world_mut()
            .spawn((ScenarioCameraMarker, Transform::from_xyz(1.0, 2.0, 3.0)))
            .id();
        app.update();
        assert_eq!(
            app.world().get::<WASDCameraController>(camera).is_some(),
            free,
            "only an app that asks for it opens on the free camera"
        );
        let ship = app.world_mut().spawn(PlayerSpaceshipMarker).id();
        app.update();
        assert!(app
            .world()
            .get::<SpaceshipCameraController>(camera)
            .is_some());
        app.world_mut().despawn(ship);
        app.update();
        assert!(app
            .world()
            .get::<SpaceshipCameraController>(camera)
            .is_none());
        (app, camera)
    }

    /// The death shot is a still one: no rig is left that reads the mouse or
    /// the flight keys.
    #[test]
    fn a_dead_players_camera_holds_its_last_pose() {
        let (app, camera) = camera_after_the_player_died(false);
        assert!(app.world().get::<WASDCameraController>(camera).is_none());
        assert_eq!(
            app.world().get::<Transform>(camera),
            Some(&Transform::from_xyz(1.0, 2.0, 3.0))
        );
    }

    #[test]
    fn an_app_with_the_free_camera_flies_it_after_the_player_died() {
        let (app, camera) = camera_after_the_player_died(true);
        assert!(app.world().get::<WASDCameraController>(camera).is_some());
    }

    /// Scenario teardown clears the HUD hint emphasis: a leaked emphasis would
    /// pulse a verb row into the next scenario with nothing left to clear it.
    /// Driven through the real UnloadScenario observer; scoped entities and the
    /// event world are cleared by the same helper, so the emphasis assert is
    /// the new behavior under test.
    #[test]
    fn teardown_clears_hint_emphasis() {
        use nova_hud::prelude::HintEmphasis;

        let mut app = App::new();
        app.add_plugins(MinimalPlugins);
        app.init_resource::<NovaEventWorld>();
        app.init_resource::<CurrentScenario>();
        app.init_resource::<HintEmphasis>();
        app.add_observer(unload_scenario);

        app.world_mut().resource_mut::<HintEmphasis>().set("GOTO");
        assert!(
            app.world().resource::<HintEmphasis>().contains("GOTO"),
            "delivery guard: the emphasis is set before teardown"
        );

        app.world_mut().trigger(UnloadScenario);
        app.update();

        assert!(
            app.world().resource::<HintEmphasis>().is_empty(),
            "unloading the scenario drops every emphasis"
        );
    }

    /// Scenario teardown starts the next world's ribbon: Tab not opened yet,
    /// and the world-start show window.
    #[test]
    fn teardown_starts_the_ribbon_of_a_new_world() {
        use nova_hud::prelude::{RibbonShow, RibbonTabLatch};

        let mut app = App::new();
        app.add_plugins(MinimalPlugins);
        app.init_resource::<NovaEventWorld>();
        app.init_resource::<CurrentScenario>();
        app.init_resource::<RibbonShow>();
        app.insert_resource(RibbonTabLatch(true));
        app.add_observer(unload_scenario);

        app.world_mut().trigger(UnloadScenario);
        app.update();

        assert!(
            !app.world().resource::<RibbonTabLatch>().0,
            "Tab lights again"
        );
        assert_eq!(
            *app.world().resource::<RibbonShow>(),
            RibbonShow::world_start()
        );
    }

    /// Restarting the SAME scenario must re-show its objective text. The
    /// objectives panel is despawned+respawned on every (re)load (it rides the
    /// player ship), and the objectives panel repaints its lines only when
    /// `GameObjectives` is `resource_changed` (see
    /// `world::tests::unchanged_objectives_do_not_flag_the_resource`). A restart
    /// re-posts IDENTICAL objectives, so unless teardown resets `GameObjectives`
    /// the write-on-diff sync sees no change, never re-flags the resource, and
    /// the freshly-spawned panel stays blank - the objective still works, but
    /// its text is gone (the reported UI bug). Teardown must reset the objectives
    /// mirror, the same reset class as the event world / emphasis / outcome.
    ///
    /// Driven through the real load path (on_load_scenario fires OnStart, whose
    /// Objective action posts through the event pipeline into `GameObjectives`);
    /// the repaint proxy counts `resource_changed::<GameObjectives>` the way the
    /// bcs panel does.
    #[test]
    fn objective_text_repaints_after_restarting_the_same_scenario() {
        use nova_events::prelude::GameEventsPlugin;
        use nova_gameplay::prelude::GameObjectives;

        #[derive(Resource, Default)]
        struct ObjectiveRepaints(usize);

        let mut app = App::new();
        app.add_plugins((MinimalPlugins, bevy::asset::AssetPlugin::default()));
        app.init_asset::<Image>();
        app.add_plugins(GameEventsPlugin::<NovaEventWorld>::default());
        app.init_resource::<NovaEventWorld>();
        app.init_resource::<CurrentScenario>();
        app.init_resource::<GameObjectives>();
        app.init_resource::<ObjectiveRepaints>();
        app.register_input_actions(scenario_bindings());
        app.add_observer(on_load_scenario);
        app.add_systems(
            Update,
            (|mut n: ResMut<ObjectiveRepaints>| n.0 += 1)
                .run_if(resource_changed::<GameObjectives>),
        );

        let scenario = scenario_with(
            "arena",
            vec![event_with(vec![EventActionConfig::Objective(
                ObjectiveActionConfig::new("clear_arena", "Destroy the three derelict rocks."),
            )])],
        );

        // Fresh load: the OnStart objective syncs into GameObjectives and paints.
        app.world_mut()
            .trigger(LoadScenario::strict(scenario.clone()));
        for _ in 0..8 {
            app.update();
        }
        assert_eq!(
            app.world().resource::<GameObjectives>().objectives.len(),
            1,
            "delivery guard: a fresh load posts the objective"
        );
        let painted_on_fresh = app.world().resource::<ObjectiveRepaints>().0;
        assert!(
            painted_on_fresh >= 1,
            "delivery guard: the fresh load repainted the objectives panel"
        );

        // Restart the same scenario: the panel is rebuilt, so it must repaint
        // from the (identical) objective - or it stays blank.
        app.world_mut().trigger(LoadScenario::strict(scenario));
        for _ in 0..8 {
            app.update();
        }
        assert_eq!(
            app.world().resource::<GameObjectives>().objectives.len(),
            1,
            "the objective is active again after the restart"
        );
        let painted_on_restart = app.world().resource::<ObjectiveRepaints>().0;
        assert!(
            painted_on_restart > painted_on_fresh,
            "restarting the same scenario must repaint the objective panel; a \
             teardown that leaves GameObjectives stale makes the identical re-post \
             a no-op and the panel stays blank ({painted_on_fresh} -> {painted_on_restart})"
        );
    }

    /// 1: the comms mirror must be CLEARED at teardown, or a reload that pushes
    /// as many story lines as the old scenario had (retry, or chapter chain
    /// with equal counts) slips the sync's length-only diff and the NEW
    /// scenario's opening line never reaches the HUD. Two scenarios, one line
    /// each, different text: the feed must say the second scenario's line after
    /// the switch.
    #[test]
    fn scenario_switch_replaces_an_equal_length_story_feed() {
        use nova_hud::prelude::{StoryFeed, StoryLine};

        let mut app = App::new();
        app.add_plugins(MinimalPlugins);
        app.add_plugins(nova_events::prelude::GameEventsPlugin::<NovaEventWorld>::default());
        app.init_resource::<NovaEventWorld>();
        app.init_resource::<nova_gameplay::prelude::GameObjectives>();
        app.init_resource::<StoryFeed>();
        app.init_resource::<CurrentScenario>();
        app.add_observer(unload_scenario);

        // Scenario A's line is on screen (simulate the synced state).
        app.world_mut()
            .resource_mut::<NovaEventWorld>()
            .push_narrative_cue(NarrativeCueActionConfig {
                hint: None,
                speaker: "Alpha".to_string(),
                text: "alpha".to_string(),
                dwell: None,
                icon: None,
            });
        app.world_mut()
            .resource_mut::<StoryFeed>()
            .0
            .push(StoryLine {
                hint: None,
                speaker: "Alpha".to_string(),
                text: "alpha".to_string(),
                dwell: None,
                icon: None,
                said_at: None,
            });
        app.insert_resource(CurrentScenario(Some(scenario_with("a", vec![]))));
        app.update();

        // The aliasing window: teardown AND scenario B's equal-count push
        // land before any sync frame runs (production's on_load_scenario
        // clears the world and fires OnStart in one observer chain). The
        // trigger runs the unload observer synchronously; push B's line
        // immediately after, THEN let the sync run. Without the teardown
        // feed-clear the sync sees len 1 == len 1 and never rewrites -
        // scenario B opens showing scenario A's line (the sabotage shape
        // this test was tightened against: an intermediate update here
        // masks the bug).
        app.world_mut().trigger(UnloadScenario);
        assert!(
            app.world().resource::<StoryFeed>().0.is_empty(),
            "the unload observer itself must clear the comms mirror"
        );
        app.world_mut()
            .resource_mut::<NovaEventWorld>()
            .push_narrative_cue(NarrativeCueActionConfig {
                hint: None,
                speaker: "Speaker One".to_string(),
                text: "beta".to_string(),
                dwell: None,
                icon: None,
            });
        app.update();
        app.update();
        let feed = app.world().resource::<StoryFeed>();
        assert_eq!(feed.0.len(), 1);
        assert_eq!(feed.0[0].text, "beta", "the new scenario's line displays");
    }

    /// Ticks counted per gated set, so each probe proves its own schedule's
    /// gate.
    #[derive(Resource, Default)]
    struct Ticks {
        input: u32,
        input_fixed: u32,
        sections: u32,
        sections_fixed: u32,
    }

    /// A minimal app with the PRODUCTION gating wiring
    /// (configure_scenario_gating) and one probe system in each gated set.
    fn gated_app() -> App {
        let mut app = App::new();
        app.init_resource::<CurrentScenario>();
        app.init_resource::<Ticks>();
        configure_scenario_gating(&mut app);
        app.add_systems(
            Update,
            (|mut t: ResMut<Ticks>| t.input += 1).in_set(SpaceshipInputSystems),
        );
        app.add_systems(
            Update,
            (|mut t: ResMut<Ticks>| t.sections += 1).in_set(SpaceshipSectionSystems),
        );
        // Point defense still runs in FixedUpdate SpaceshipInputSystems;
        // teardown must gate that pass as well as the Update input pass.
        app.add_systems(
            FixedUpdate,
            (|mut t: ResMut<Ticks>| t.input_fixed += 1).in_set(SpaceshipInputSystems),
        );
        app.add_systems(
            FixedUpdate,
            (|mut t: ResMut<Ticks>| t.sections_fixed += 1).in_set(SpaceshipSectionSystems),
        );
        app
    }

    /// One Update pass plus one manual FixedUpdate pass (headless apps have
    /// no time accumulation to drive FixedUpdate on its own).
    fn step(app: &mut App) {
        app.update();
        app.world_mut().run_schedule(FixedUpdate);
    }

    fn ticks(app: &App) -> (u32, u32, u32, u32) {
        let t = app.world().resource::<Ticks>();
        (t.input, t.input_fixed, t.sections, t.sections_fixed)
    }

    /// The spaceship sets run exactly while a scenario is live. The live
    /// phase in the middle is the delivery guard for the two frozen phases:
    /// the same probes demonstrably CAN run in this app.
    #[test]
    fn spaceship_sets_run_only_while_a_scenario_is_live() {
        let mut app = gated_app();

        step(&mut app);
        assert_eq!(ticks(&app), (0, 0, 0, 0), "no scenario: all sets frozen");

        app.world_mut()
            .resource_mut::<CurrentScenario>()
            .replace(scenario_with("live", vec![]));
        step(&mut app);
        assert_eq!(ticks(&app), (1, 1, 1, 1), "live scenario: all sets run");

        app.world_mut().resource_mut::<CurrentScenario>().take();
        step(&mut app);
        assert_eq!(ticks(&app), (1, 1, 1, 1), "unloaded again: all sets frozen");
    }

    /// The same gate driven through the real load/unload observers, so the
    /// whole delivery chain is covered: LoadScenario -> CurrentScenario ->
    /// sets run; UnloadScenario -> sets freeze.
    #[test]
    fn load_and_unload_scenario_drive_the_gate() {
        let mut app = gated_app();
        // on_load_scenario resolves the scenario cubemap through the
        // AssetServer, so the load path needs the asset plugin present.
        app.add_plugins((
            bevy::app::TaskPoolPlugin::default(),
            bevy::asset::AssetPlugin::default(),
        ));
        app.init_resource::<NovaEventWorld>();
        app.register_input_actions(scenario_bindings());
        app.add_observer(on_load_scenario);
        app.add_observer(unload_scenario);

        step(&mut app);
        assert_eq!(ticks(&app), (0, 0, 0, 0), "nothing loaded yet");

        app.world_mut()
            .trigger(LoadScenario::strict(scenario_with("ambience", vec![])));
        assert!(
            app.world().resource::<CurrentScenario>().is_some(),
            "LoadScenario must set CurrentScenario"
        );
        step(&mut app);
        assert_eq!(ticks(&app), (1, 1, 1, 1), "loaded: sets run");

        app.world_mut().trigger(UnloadScenario);
        assert!(
            app.world().resource::<CurrentScenario>().is_none(),
            "UnloadScenario must clear CurrentScenario"
        );
        step(&mut app);
        assert_eq!(ticks(&app), (1, 1, 1, 1), "unloaded: sets frozen again");
    }

    /// D-T7 id-rule gate, revision 3: a Rust caller can skip authoring lint,
    /// but `on_load_scenario`'s own `lint_scenario` call still catches a bad
    /// inline design (here, a repeated section id) and refuses the start - no
    /// ship root and no section entity ever spawns.
    #[test]
    fn a_scenario_with_a_bad_inline_design_spawns_no_ship() {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, bevy::asset::AssetPlugin::default()));
        app.init_asset::<Image>();
        app.add_plugins(GameEventsPlugin::<NovaEventWorld>::default());
        app.init_resource::<NovaEventWorld>();
        app.init_resource::<CurrentScenario>();
        app.init_resource::<GameObjectives>();
        app.init_resource::<ContentIssues>();
        app.init_resource::<ScenarioStartFailure>();
        app.register_input_actions(scenario_bindings());
        app.add_observer(on_load_scenario);

        let dup_section = |id: &str| SpaceshipSectionConfig {
            id: id.to_string(),
            position: Vec3::ZERO,
            rotation: Quat::IDENTITY,
            source: SectionSource::Inline(SectionConfig {
                base: BaseSectionConfig {
                    id: "plate".to_string(),
                    ..default()
                },
                kind: SectionKind::Hull(HullSectionConfig::default()),
            }),
        };
        let scenario = scenario_with(
            "bad_inline_design",
            vec![event_with(vec![EventActionConfig::SpawnScenarioObject(
                ScenarioObjectConfig {
                    base: BaseScenarioObjectConfig {
                        id: "player".to_string(),
                        name: "Player".to_string(),
                        position: Meters3::ZERO,
                        rotation: Quat::IDENTITY,
                    },
                    kind: ScenarioObjectKind::Spaceship(SpaceshipConfig {
                        controller: SpaceshipController::Player(PlayerControllerConfig::default()),
                        design: ShipDesignSource::Inline(ShipDesign {
                            sections: vec![dup_section("dup"), dup_section("dup")],
                            ..default()
                        }),
                        ..default()
                    }),
                },
            )])],
        );

        app.world_mut().trigger(LoadScenario::strict(scenario));
        app.update();

        assert_eq!(
            app.world_mut()
                .query_filtered::<(), With<SpaceshipRootMarker>>()
                .iter(app.world())
                .count(),
            0,
            "a refused start must spawn no ship root"
        );
        assert_eq!(
            app.world_mut()
                .query_filtered::<(), With<EntityId>>()
                .iter(app.world())
                .count(),
            0,
            "a refused start must spawn no section entity either"
        );
        let failure = app.world().resource::<ScenarioStartFailure>();
        let report = failure.0.as_ref().expect("the refusal sets the report");
        assert!(
            report
                .messages
                .iter()
                .any(|message| message.contains("dup")),
            "the refusal names the repeated section id: {:?}",
            report.messages
        );
    }

    /// A resumed load is the saved run picked up, not a second start: the
    /// `once` handlers that fired in the saved run are not rebuilt, the saved
    /// objectives and variables are back before the first event, and that
    /// event is `OnResume`, never `OnStart`.
    ///
    /// Fail-first: a loader that rebuilt every handler would list three
    /// handlers and fire the spent `OnStart` work twice; one that fired
    /// `OnStart` on a resume would count it twice.
    #[test]
    fn a_resumed_load_skips_spent_handlers_and_fires_on_resume_not_on_start() {
        #[derive(Resource, Default)]
        struct Seen(Vec<&'static str>);

        fn watch(event: On<GameEvent>, mut seen: ResMut<Seen>) {
            seen.0.push(event.name());
        }

        fn rig() -> App {
            let mut app = App::new();
            app.add_plugins(MinimalPlugins);
            app.add_plugins(GameEventsPlugin::<NovaEventWorld>::default());
            app.init_resource::<GameObjectives>();
            app.init_resource::<SpentHandlers>();
            app.init_resource::<SpentGlobalHandlers>();
            app.init_resource::<GeneratedMarks>();
            app.init_resource::<Seen>();
            app.add_observer(crate::resume::record_spent_handler);
            app.add_observer(watch);
            app
        }

        fn set(key: &str, value: f64) -> EventActionConfig {
            EventActionConfig::VariableSet(VariableSetActionConfig {
                key: key.to_string(),
                expression: VariableExpressionNode::new_term(VariableTermNode::new_factor(
                    VariableFactorNode::new_literal(VariableLiteral::Number(value)),
                )),
            })
        }

        fn once(
            id: &str,
            name: EventConfig,
            actions: Vec<EventActionConfig>,
        ) -> ScenarioEventConfig {
            ScenarioEventConfig {
                once: Some(id.into()),
                name,
                ..event_with(actions)
            }
        }

        let objective = once(
            "objective",
            EventConfig::OnStart,
            vec![EventActionConfig::Objective(ObjectiveActionConfig::new(
                "find_the_wreck",
                "Find the wreck",
            ))],
        );
        let resume = once("resume", EventConfig::OnResume, vec![set("resumes", 1.0)]);
        let stage = once("stage", EventConfig::OnStart, vec![set("stage", 2.0)]);
        let scenario = scenario_with(
            "resumable",
            vec![objective.clone(), resume.clone(), stage.clone()],
        );
        let ids = |ids: &[&str]| -> BTreeSet<HandlerDesignId> {
            ids.iter().map(|id| (*id).into()).collect()
        };

        // The saved run: a fresh open, which fires OnStart and spends both
        // OnStart handlers.
        let mut app = rig();
        {
            let mut world = app.world_mut().resource_mut::<NovaEventWorld>();
            super::super::configure_scenario_shape(&mut world, &scenario);
        }
        let on_resume_handlers = |app: &mut App| {
            let world = app.world_mut();
            world
                .query::<&Name>()
                .iter(world)
                .filter(|name| name.as_str() == "Event Handler: OnResume")
                .count()
        };
        open_scenario_run(app.world_mut(), &scenario, None);
        assert_eq!(
            on_resume_handlers(&mut app),
            0,
            "a fresh run builds no OnResume handler: only a Load fires one"
        );
        app.update();
        app.update();
        assert_eq!(app.world().resource::<Seen>().0, vec!["onstart"]);
        assert_eq!(
            app.world().resource::<SpentHandlers>().0,
            ids(&["objective", "stage"]),
            "both once OnStart handlers retired and were recorded by id"
        );
        let saved = SavedScenario::capture(&scenario, app.world(), default());
        assert_eq!(
            saved.spent_handlers,
            Vec::from_iter(ids(&["objective", "stage"]))
        );
        assert_eq!(saved.objectives.len(), 1);

        // The resumed run, in a fresh process.
        let mut app = rig();
        {
            let mut world = app.world_mut().resource_mut::<NovaEventWorld>();
            super::super::configure_scenario_shape(&mut world, &scenario);
        }
        open_scenario_run(app.world_mut(), &scenario, Some(saved.clone()));
        let rebuilt: Vec<HandlerDesignId> = app
            .world_mut()
            .query::<&ScenarioHandlerId>()
            .iter(app.world())
            .map(|id| id.0.clone())
            .collect();
        assert_eq!(
            rebuilt,
            Vec::<HandlerDesignId>::new(),
            "no spent handler is rebuilt, and the OnResume handler wears no id"
        );
        assert_eq!(
            on_resume_handlers(&mut app),
            1,
            "the resumed run builds its OnResume handler"
        );
        app.update();
        app.update();

        assert_eq!(
            app.world().resource::<Seen>().0,
            vec!["onresume"],
            "OnResume fires instead of OnStart"
        );
        let world = app.world();
        let events = world.resource::<NovaEventWorld>();
        assert_eq!(
            events.get_variable("stage"),
            Some(&VariableLiteral::Number(2.0)),
            "the spent handler's work came back from the save, not from a rerun"
        );
        assert_eq!(
            events.get_variable("resumes"),
            Some(&VariableLiteral::Number(1.0)),
            "the OnResume handler ran"
        );
        assert_eq!(events.objectives().len(), 1);
        assert_eq!(
            world
                .resource::<GameObjectives>()
                .objectives
                .iter()
                .map(|objective| objective.id.as_str())
                .collect::<Vec<_>>(),
            vec!["find_the_wreck"],
            "the HUD mirror is written on the resume, not left for the next objective action"
        );
        assert_eq!(
            world.resource::<SpentHandlers>().0,
            ids(&["objective", "stage"]),
            "the OnResume handler retired unrecorded"
        );
        let saved_again = SavedScenario::capture(&scenario, world, default());
        assert_eq!(
            saved_again.spent_handlers,
            Vec::from_iter(ids(&["objective", "stage"])),
            "a save of the resumed run never lists OnResume as spent: the next resume needs it"
        );

        // The same save under content that inserted a new `once` handler
        // first and reordered the rest. Index keys would now skip the new
        // handler and rebuild `stage`; ids skip exactly the spent handlers.
        let fresh = once("fresh", EventConfig::OnStart, vec![set("fresh", 1.0)]);
        let edited = scenario_with("resumable", vec![fresh, stage, resume, objective]);
        let mut app = rig();
        {
            let mut world = app.world_mut().resource_mut::<NovaEventWorld>();
            super::super::configure_scenario_shape(&mut world, &edited);
        }
        open_scenario_run(app.world_mut(), &edited, Some(saved));
        let rebuilt: BTreeSet<HandlerDesignId> = app
            .world_mut()
            .query::<&ScenarioHandlerId>()
            .iter(app.world())
            .map(|id| id.0.clone())
            .collect();
        assert_eq!(
            rebuilt,
            ids(&["fresh"]),
            "only the inserted handler is built; the spent ones stay spent wherever they moved"
        );
        app.update();
        app.update();
        assert_eq!(app.world().resource::<Seen>().0, vec!["onresume"]);
        assert_eq!(
            app.world().resource::<NovaEventWorld>().objectives().len(),
            1,
            "the spent objective handler did not post a second objective"
        );
        assert_eq!(
            SavedScenario::capture(&edited, app.world(), default()).spent_handlers,
            Vec::from_iter(ids(&["objective", "stage"]))
        );
    }

    /// A global `once` handler is spent for one scenario run, keyed by its
    /// authored id. Two identical `once` handlers spend apart, a handler
    /// without `once` never spends, a save keeps what was spent wherever the
    /// handlers then stand, and a fresh run spends nothing.
    ///
    /// Fail-first: a loader that rebuilt every global on a Load would count
    /// `first` twice; one that kept the spent set into a fresh run would
    /// build neither identical handler there.
    #[test]
    fn world_handlers_run_only_in_session_worlds_and_once_ids_survive_load() {
        fn rig(globals: &GlobalEventHandlers) -> App {
            let mut app = App::new();
            app.add_plugins(MinimalPlugins);
            app.add_plugins(GameEventsPlugin::<NovaEventWorld>::default());
            app.init_resource::<GameObjectives>();
            app.init_resource::<SpentHandlers>();
            app.init_resource::<SpentGlobalHandlers>();
            app.init_resource::<GeneratedMarks>();
            app.insert_resource(globals.clone());
            app.add_observer(crate::resume::record_spent_handler);
            app
        }

        fn number(value: f64) -> VariableExpressionNode {
            VariableExpressionNode::new_term(VariableTermNode::new_factor(
                VariableFactorNode::new_literal(VariableLiteral::Number(value)),
            ))
        }

        fn set(key: &str, expression: VariableExpressionNode) -> EventActionConfig {
            EventActionConfig::VariableSet(VariableSetActionConfig {
                key: key.to_string(),
                expression,
            })
        }

        fn bump(key: &str) -> EventActionConfig {
            set(
                key,
                VariableExpressionNode::new_add(
                    VariableTermNode::new_factor(VariableFactorNode::new_name(key)),
                    number(1.0),
                ),
            )
        }

        fn global(once: Option<&str>, key: &str) -> GlobalEventHandler {
            GlobalEventHandler {
                config: ScenarioEventConfig {
                    once: once.map(HandlerDesignId::from),
                    name: EventConfig::OnDestroyed,
                    ..event_with(vec![bump(key)])
                },
            }
        }

        fn open(app: &mut App, scenario: &ScenarioConfig, saved: Option<SavedScenario>) {
            {
                let mut world = app.world_mut().resource_mut::<NovaEventWorld>();
                super::super::configure_scenario_shape(&mut world, scenario);
            }
            open_scenario_run(app.world_mut(), scenario, saved);
            app.update();
            app.update();
        }

        fn destroy(app: &mut App) {
            app.world_mut()
                .run_system_once(|mut commands: Commands| {
                    commands.fire::<OnDestroyedEvent>(OnDestroyedEventInfo {
                        id: "raider".to_string(),
                        type_name: "spaceship".to_string(),
                        controlled: false,
                    });
                })
                .expect("fire OnDestroyed");
            app.update();
            app.update();
        }

        /// The ids of the `once` globals built, and how many globals were
        /// built in all.
        fn built(app: &mut App) -> (BTreeSet<&'static str>, usize) {
            let world = app.world_mut();
            let ids = world
                .query::<&GlobalHandlerId>()
                .iter(world)
                .map(|id| match id.0.as_str() {
                    "test/first" => "first",
                    "test/second" => "second",
                    other => panic!("unexpected global {other}"),
                })
                .collect();
            let all = world
                .query::<&Name>()
                .iter(world)
                .filter(|name| name.as_str().starts_with("Global Event Handler"))
                .count();
            (ids, all)
        }

        fn counts(app: &App) -> [Option<f64>; 3] {
            let events = app.world().resource::<NovaEventWorld>();
            ["first", "second", "every"].map(|key| match events.get_variable(key) {
                Some(VariableLiteral::Number(value)) => Some(*value),
                _ => None,
            })
        }

        fn spent(app: &App) -> BTreeSet<HandlerDesignId> {
            app.world().resource::<SpentGlobalHandlers>().0.clone()
        }

        let both: BTreeSet<HandlerDesignId> = ["test/first", "test/second"]
            .map(HandlerDesignId::from)
            .into();
        let globals = GlobalEventHandlers(vec![
            global(Some("test/first"), "first"),
            global(Some("test/second"), "second"),
            global(None, "every"),
        ]);
        let generated = |seed| {
            ScenarioWorldType::Generated(GeneratedWorldConfig {
                seed,
                bounds: None,
                extent: WorldExtentType::Unbounded,
                interface: InterfaceFeatureType::ALL.to_vec(),
            })
        };
        let mut scenario = scenario_with(
            "global_once",
            vec![event_with(vec![
                set("first", number(0.0)),
                set("second", number(0.0)),
                set("every", number(0.0)),
            ])],
        );
        for shape in [ScenarioWorldType::void(&[]), generated(Some(42))] {
            scenario.world = shape;
            let mut app = rig(&globals);
            open(&mut app, &scenario, None);
            assert_eq!(built(&mut app), (BTreeSet::new(), 0));
            destroy(&mut app);
            assert_eq!(counts(&app), [Some(0.0); 3]);
        }
        scenario.world = generated(None);

        let mut app = rig(&globals);
        open(&mut app, &scenario, None);
        assert_eq!(built(&mut app), (BTreeSet::from(["first", "second"]), 3));
        let before_firing = SavedScenario::capture(&scenario, app.world(), default());
        assert!(before_firing.spent_global_handlers.is_empty());

        destroy(&mut app);
        assert_eq!(counts(&app), [Some(1.0), Some(1.0), Some(1.0)]);
        assert_eq!(
            spent(&app),
            both,
            "each identical once handler spends under its own id; the non-once one never"
        );
        destroy(&mut app);
        assert_eq!(
            counts(&app),
            [Some(1.0), Some(1.0), Some(2.0)],
            "a spent handler is gone for the run; the non-once one fires again"
        );
        let after_firing = SavedScenario::capture(&scenario, app.world(), default());
        assert_eq!(
            after_firing.spent_global_handlers,
            Vec::from_iter(both.clone())
        );

        // A Load of the save taken before firing builds both once handlers.
        let mut app = rig(&globals);
        open(&mut app, &scenario, Some(before_firing));
        assert!(spent(&app).is_empty());
        assert_eq!(built(&mut app), (BTreeSet::from(["first", "second"]), 3));
        destroy(&mut app);
        assert_eq!(counts(&app), [Some(1.0), Some(1.0), Some(1.0)]);
        assert_eq!(spent(&app), both);

        // A Load of the save taken after firing builds only the non-once one.
        let mut app = rig(&globals);
        open(&mut app, &scenario, Some(after_firing.clone()));
        assert_eq!(spent(&app), both);
        assert_eq!(built(&mut app), (BTreeSet::new(), 1));
        destroy(&mut app);
        assert_eq!(
            counts(&app),
            [Some(1.0), Some(1.0), Some(3.0)],
            "the spent handlers stay spent across the Load"
        );
        assert_eq!(
            SavedScenario::capture(&scenario, app.world(), default()).spent_global_handlers,
            Vec::from_iter(both.clone())
        );

        // The same save under content that reordered the globals and
        // inserted a repeating one first still builds only the repeating
        // ones: the ids, not the positions, name the spent handlers.
        let reordered = GlobalEventHandlers(vec![
            global(None, "every"),
            global(Some("test/second"), "second"),
            global(None, "every"),
            global(Some("test/first"), "first"),
        ]);
        let mut moved = rig(&reordered);
        open(&mut moved, &scenario, Some(after_firing.clone()));
        assert_eq!(built(&mut moved), (BTreeSet::new(), 2));
        destroy(&mut moved);
        assert_eq!(
            counts(&moved),
            [Some(1.0), Some(1.0), Some(4.0)],
            "neither spent global fires again after the reorder; both repeating ones do"
        );

        // A fresh run of the same app spends nothing, whatever the last run
        // spent.
        let scoped: Vec<Entity> = app
            .world_mut()
            .query_filtered::<Entity, With<ScenarioScopedMarker>>()
            .iter(app.world())
            .collect();
        for entity in scoped {
            app.world_mut().despawn(entity);
        }
        open(&mut app, &scenario, None);
        assert_eq!(spent(&app), BTreeSet::new());
        assert_eq!(built(&mut app), (BTreeSet::from(["first", "second"]), 3));
        destroy(&mut app);
        assert_eq!(counts(&app), [Some(1.0), Some(1.0), Some(1.0)]);
        assert_eq!(spent(&app), both);
    }

    /// A resumed run keeps what the scenario's beats set on the HUD and the
    /// helm: the emphasized dock chips, the held objective chips, the
    /// ribbon's Tab latch and a suspended player helm. A Load that dropped
    /// them would hand the player the helm mid-scene, stop the pulse the
    /// scenario pointed at, or light Tab again in a world that opened it. A
    /// second save equals the first.
    #[test]
    fn a_resumed_run_keeps_the_emphasis_the_chip_holds_and_a_suspended_helm() {
        use nova_hud::prelude::{HintEmphasis, ObjectiveChipHolds, RibbonTabLatch};
        use nova_ship::prelude::PlayerControlSuspended;

        fn rig() -> App {
            let mut app = App::new();
            app.add_plugins(MinimalPlugins);
            app.add_plugins(GameEventsPlugin::<NovaEventWorld>::default());
            app.init_resource::<GameObjectives>();
            app.init_resource::<SpentHandlers>();
            app.init_resource::<SpentGlobalHandlers>();
            app.init_resource::<GeneratedMarks>();
            app.init_resource::<HintEmphasis>();
            app.init_resource::<ObjectiveChipHolds>();
            app.init_resource::<RibbonTabLatch>();
            app.init_resource::<PlayerControlSuspended>();
            app.add_observer(crate::resume::record_spent_handler);
            app
        }

        let scenario = scenario_with(
            "held",
            vec![ScenarioEventConfig {
                once: Some("once_2".into()),
                name: EventConfig::OnStart,
                ..event_with(vec![EventActionConfig::Objective(
                    ObjectiveActionConfig::new("dock", "Dock at the station"),
                )])
            }],
        );
        let capture = |app: &App| SavedScenario::capture(&scenario, app.world(), default());

        let mut app = rig();
        {
            let mut world = app.world_mut().resource_mut::<NovaEventWorld>();
            super::super::configure_scenario_shape(&mut world, &scenario);
        }
        open_scenario_run(app.world_mut(), &scenario, None);
        app.update();
        app.update();
        app.world_mut().resource_mut::<HintEmphasis>().set("DOCK");
        app.world_mut()
            .resource_mut::<ObjectiveChipHolds>()
            .hold("dock");
        app.world_mut().insert_resource(RibbonTabLatch(true));
        app.world_mut()
            .insert_resource(PlayerControlSuspended(true));
        let saved = capture(&app);

        let mut app = rig();
        {
            let mut world = app.world_mut().resource_mut::<NovaEventWorld>();
            super::super::configure_scenario_shape(&mut world, &scenario);
        }
        open_scenario_run(app.world_mut(), &scenario, Some(saved.clone()));
        app.update();
        app.update();
        let world = app.world();
        assert!(
            world.resource::<HintEmphasis>().contains("DOCK"),
            "the emphasized chip pulses on after the Load"
        );
        assert!(
            world.resource::<ObjectiveChipHolds>().contains("dock"),
            "the held objective chip stays up after the Load"
        );
        assert!(
            world.resource::<RibbonTabLatch>().0,
            "a world that opened Tab does not light it again after the Load"
        );
        assert!(
            world.resource::<PlayerControlSuspended>().0,
            "the scene keeps the helm after the Load"
        );
        assert_eq!(
            format!("{:?}", capture(&app)),
            format!("{saved:?}"),
            "a second save equals the first"
        );
    }
}
