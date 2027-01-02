//! Reference and pacing checks over one scenario or campaign config.

use std::collections::{HashMap, HashSet};

use nova_events::prelude::{GeneratedBodyId, WorldExtentType, LOCK_ALIAS, PLAYER_ALIAS};
use nova_gameplay::prelude::{
    is_job_post_key, GameItems, GravitySettings, GravityWell, ItemDesignId, SectionClass,
    StationPriceMultiplier, CARGO_CANISTER_MAX_MASS_G,
};
use nova_input::prelude::{message_goal, InputSource};
use nova_ship::prelude::GameStyles;
use nova_sound::prelude::SoundBus;

use super::{
    ship::check_object_prototypes, HullAdmissionType, KnownSections, KnownShipDesigns,
    KnownStationDesigns, LintIssue,
};
use crate::prelude::*;

/// Everything a scenario's actions can DECLARE, collected in one pass:
/// spawnable entity ids (spawns + areas), scatter prefixes, set variables,
/// posted objective ids.
#[derive(Default)]
struct Declared {
    spawn_ids: Vec<String>,
    scatter_prefixes: Vec<String>,
    set_vars: HashSet<String>,
    timer_keys: HashSet<String>,
    order_keys: HashSet<String>,
    cinematic_keys: HashSet<String>,
    objective_ids: HashSet<String>,
    completed_objectives: HashSet<String>,
    /// The ships this scenario spawns BY NAME, so a check can ask what one of
    /// them is built from and who drives it. Scattered ships are absent on
    /// purpose: their ids are `<prefix><n>`, minted at runtime, so nothing
    /// static can resolve one.
    spawned_ships: HashMap<String, SpawnedShip>,
    /// Every id this scenario gives BY NAME to a ship root: the keys of
    /// `spawned_ships` and each spawned station. The `SpawnStartRole` ship
    /// has no authored id. A station is a ship root with a purse and a hold. A
    /// named spawn absent from here is an asteroid, an area or another body
    /// with neither.
    ship_ids: HashSet<String>,
    /// Ids of living stations this scenario spawns by name.
    station_ids: HashSet<String>,
    /// Whether any beat takes the controls from the player.
    suspends_player_control: bool,
}

/// Everything OUTSIDE this scenario that its references must resolve against:
/// the merged content the caller assembled, base plus every enabled bundle. A
/// scenario's own declarations live in [`Declared`]; these are the ids it can
/// only borrow.
struct Catalog<'a> {
    /// The launch the scenario's inline ship hulls are judged for.
    admission: HullAdmissionType,
    asteroids: &'a KnownAsteroidDesigns,
    sections: &'a KnownSections,
    ships: &'a KnownShipDesigns,
    stations: &'a KnownStationDesigns,
    scenarios: &'a HashSet<String>,
    items: &'a GameItems,
    styles: &'a GameStyles,
}

/// Check a scenario's playlist against the merged music catalog.
pub fn lint_scenario_music(scenario: &ScenarioConfig, catalog: &GameMusicTracks) -> Vec<LintIssue> {
    let Some(ScenarioMusicPolicy::Playlist { tracks, .. }) = &scenario.music else {
        return Vec::new();
    };
    let id = scenario.id.as_str();
    if scenario.role.is_backdrop() {
        return vec![LintIssue::error(
            id,
            "menu backdrop cannot declare music".to_string(),
        )];
    }
    let mut issues = Vec::new();
    let mut seen = HashSet::new();
    for track in tracks {
        if !seen.insert(track) {
            issues.push(LintIssue::error(
                id,
                format!("music repeats track '{track}'"),
            ));
        } else if catalog.get(track).is_none() {
            issues.push(LintIssue::error(
                id,
                format!("music names unknown track '{track}'"),
            ));
        }
    }
    issues
}

/// What the lint knows about one ship a spawn declares.
struct SpawnedShip {
    design: ShipDesignSource,
    controller: SpaceshipController,
}

/// Lint one campaign against the scenarios the caller knows about
/// (`scenarios`, by id, normally base + all installed bundles). A campaign
/// owns an ordered `scenarios` list; each member must resolve to a real
/// scenario, or the picker would render a header row that launches nothing.
/// Findings are keyed (via [`LintIssue::scenario`]) by the CAMPAIGN id, since
/// a campaign is the element the finding is about.
///
/// Checks:
/// - a member id absent from `scenarios` is a DANGLING reference (Error) -
///   the same class as a `NextScenario` targeting a missing scenario;
/// - a member the picker lists no row for ([`ScenarioConfig::picker_lists`])
///   is an Error: a campaign member is a player-launchable chapter, while a
///   backdrop is scenery that poses its own camera, a lesson range belongs to
///   one lesson's Practice action, and a generated world with no fixed seed
///   takes its seed from New Game, which a campaign cannot supply;
/// - a member id listed more than once in the campaign is a duplicate (Warn) -
///   almost certainly an authoring slip, but the campaign still lists.
pub fn lint_campaign(
    campaign: &CampaignConfig,
    scenarios: &HashMap<String, &ScenarioConfig>,
) -> Vec<LintIssue> {
    let id = campaign.id.as_str();
    let mut issues = Vec::new();
    let mut seen: HashSet<&str> = HashSet::new();
    for member in &campaign.scenarios {
        match scenarios.get(member) {
            None => {
                issues.push(LintIssue::error(
                    id,
                    format!(
                        "campaign '{id}' lists member scenario '{member}', which no bundle \
                         provides"
                    ),
                ));
            }
            Some(scenario) if !scenario.picker_lists() => {
                let what = match scenario.role {
                    ScenarioRole::Backdrop => "a menu backdrop (`role: Backdrop`)",
                    ScenarioRole::Lesson => "a lesson practice range (`role: Lesson`)",
                    ScenarioRole::Chapter => {
                        "a generated world seeded by New Game (`world: Generated((seed: \
                         None))`), which a campaign cannot seed"
                    }
                };
                issues.push(LintIssue::error(
                    id,
                    format!(
                        "campaign '{id}' lists member scenario '{member}', which is {what}; a \
                         campaign member is a launchable chapter, and the Scenarios picker \
                         renders no row for it"
                    ),
                ));
            }
            Some(_) => {}
        }
        if !seen.insert(member.as_str()) {
            issues.push(LintIssue::warn(
                id,
                format!("campaign '{id}' lists member scenario '{member}' more than once"),
            ));
        }
    }
    issues
}

/// Lint one scenario against the identifier sets the caller knows about:
/// `sections` (the section-prototype catalog visible to this scenario's
/// bundle), `ships` (the ship catalog it may spawn by id), `stations` (the
/// station catalog it may spawn by id), `known_scenarios` (every scenario id
/// a `NextScenario` may target), `items` (every item a ship's stock may
/// name), `styles` (every style an inline design may wear), `asteroids`
/// (every `.nova` asteroid a rock may be).
/// They are normally
/// base + all installed bundles.
///
/// Strict ([`HullAdmissionType::Strict`]): the rule every content gate, merge,
/// Package and non-editor load applies. [`lint_scenario_for_launch`] judges
/// the scenario's inline ship hulls for one named launch.
pub fn lint_scenario(
    scenario: &ScenarioConfig,
    sections: &KnownSections,
    ships: &KnownShipDesigns,
    stations: &KnownStationDesigns,
    known_scenarios: &HashSet<String>,
    items: &GameItems,
    styles: &GameStyles,
    asteroids: &KnownAsteroidDesigns,
) -> Vec<LintIssue> {
    lint_scenario_for_launch(
        scenario,
        HullAdmissionType::Strict,
        sections,
        ships,
        stations,
        known_scenarios,
        items,
        styles,
        asteroids,
    )
}

/// [`lint_scenario`], with its ship hulls judged for the launch
/// `admission` names.
pub fn lint_scenario_for_launch(
    scenario: &ScenarioConfig,
    admission: HullAdmissionType,
    sections: &KnownSections,
    ships: &KnownShipDesigns,
    stations: &KnownStationDesigns,
    known_scenarios: &HashSet<String>,
    items: &GameItems,
    styles: &GameStyles,
    asteroids: &KnownAsteroidDesigns,
) -> Vec<LintIssue> {
    if admission == HullAdmissionType::EditorPlay && scenario.world.is_generated() {
        return vec![LintIssue::error(
            &scenario.id,
            "Editor Play requires a Void world".to_string(),
        )];
    }
    let catalog = Catalog {
        admission,
        asteroids,
        sections,
        ships,
        stations,
        scenarios: known_scenarios,
        items,
        styles,
    };
    let id = scenario.id.as_str();
    let mut issues = Vec::new();

    // A menu backdrop poses its OWN camera (the SetCamera contract): the
    // menu strips the loader's flyable camera and shows nothing until the
    // backdrop's scripted pose lands, so a poseless backdrop would sit on a
    // blank camera forever. An ERROR on purpose: erroring scenarios are
    // filtered out of the menu draw, so the broken backdrop degrades to
    // "not in the rotation" instead of "menu with no picture".
    if scenario.role.is_backdrop()
        && !scenario
            .events
            .iter()
            .flat_map(|event| &event.actions)
            .any(|action| matches!(action, EventActionConfig::SetCamera(_)))
    {
        issues.push(LintIssue::error(
            id,
            "menu backdrop authors no SetCamera; the menu camera would never be posed".to_string(),
        ));
    }

    check_station_posts(scenario, id, &mut issues);
    check_generated_world_only(scenario, id, &mut issues);
    super::interface::check_interface_features(scenario, id, &mut issues);
    super::keys::check_scenario_keys(scenario, id, &mut issues);

    // The menu owns the backdrop rotation: a backdrop reports that its act is
    // finished with BackdropDone and never names its successor. All three are
    // ERRORS for the same reason as the camera rule: an erroring backdrop
    // leaves the menu draw, and an erroring chapter refuses to start.
    let mut reports_done = false;
    let mut names_successor = false;
    let mut plays_music = false;
    for action in scenario.events.iter().flat_map(|event| &event.actions) {
        action.walk(&mut |action| match action {
            EventActionConfig::BackdropDone(_) => reports_done = true,
            EventActionConfig::NextScenario(_) => names_successor = true,
            EventActionConfig::PlayMusic(_) | EventActionConfig::StopMusic(_) => {
                plays_music = true;
            }
            _ => {}
        });
    }
    // Behind the menu the menu theme plays; the director never hands a
    // backdrop the deck, so its music beat would be silent on every run.
    if scenario.role.is_backdrop() && plays_music {
        issues.push(LintIssue::error(
            id,
            "menu backdrop authors PlayMusic or StopMusic; the menu theme plays behind the menu"
                .to_string(),
        ));
    }
    if scenario.role.is_backdrop() {
        if !reports_done {
            issues.push(LintIssue::error(
                id,
                "menu backdrop authors no BackdropDone; the menu would never turn to the next \
                 backdrop"
                    .to_string(),
            ));
        }
        if names_successor {
            issues.push(LintIssue::error(
                id,
                "menu backdrop authors NextScenario; the menu chooses the next backdrop - \
                 author BackdropDone instead"
                    .to_string(),
            ));
        }
    } else if reports_done {
        issues.push(LintIssue::error(
            id,
            "BackdropDone outside a menu backdrop (`role: Backdrop`); nothing reads it".to_string(),
        ));
    }

    // A generated world streams around the ONE player ship the scenario spawns
    // at start. With none the generator would never arm and the scenario
    // would play as a void; with two `nova_world_base` refuses to arm at all.
    // An Error at author time rather than a silent void or a runtime panic.
    if scenario.world.is_generated() {
        let players = player_spawns(scenario, EventConfig::OnStart);
        if players != 1 {
            issues.push(LintIssue::error(
                id,
                format!(
                    "generated world (`world: Generated`) spawns {players} player ships in \
                     OnStart; the world streams around exactly one"
                ),
            ));
        }
    }

    // A session-seeded world is the one that saves, and a Load fires
    // `OnResume` instead of `OnStart` over the restored state. Without an
    // `OnResume` handler a Load would stream a world around no player ship;
    // with two players `nova_world_base` refuses to arm. A scenario that
    // cannot save never fires `OnResume`, so a handler there is dead content.
    let has_resume = scenario
        .events
        .iter()
        .any(|event| event.name == EventConfig::OnResume);
    if scenario.world.needs_session() {
        if has_resume {
            let players = player_spawns(scenario, EventConfig::OnResume);
            if players != 1 {
                issues.push(LintIssue::error(
                    id,
                    format!(
                        "`world: Generated((seed: None))` spawns {players} player ships in \
                         OnResume; a resumed load streams around exactly one"
                    ),
                ));
            }
        } else {
            issues.push(LintIssue::error(
                id,
                "`world: Generated((seed: None))` saves and loads, and a Load fires OnResume \
                 instead of OnStart; author an OnResume handler that spawns the player ship \
                 and the lights"
                    .to_string(),
            ));
        }
    } else if has_resume {
        issues.push(LintIssue::warn(
            id,
            "OnResume on a scenario that cannot be saved (only `world: Generated((seed: \
             None))` saves); it never fires"
                .to_string(),
        ));
    }
    // A Load builds its OnResume handlers and fires them once. One that
    // stayed after it fired would be a handler the world that never exited
    // does not hold.
    if scenario
        .events
        .iter()
        .any(|event| event.name == EventConfig::OnResume && event.once.is_none())
    {
        issues.push(LintIssue::error(
            id,
            "an OnResume handler must be `once`: a Load fires it once, and a handler \
             left after it differs from the world that never exited"
                .to_string(),
        ));
    }
    // A save records a spent `once` handler by its id, so the id is a local
    // name no other handler of the scenario shares.
    let mut once_ids = std::collections::BTreeSet::new();
    for event in &scenario.events {
        let Some(once) = &event.once else {
            continue;
        };
        if !super::is_local_id(once.as_str()) {
            issues.push(LintIssue::error(
                id,
                format!(
                    "the {:?} handler has the `once` id '{once}'; a scenario handler id is a local name",
                    event.name
                ),
            ));
        } else if !once_ids.insert(once) {
            issues.push(LintIssue::error(
                id,
                format!("two handlers share the `once` id '{once}'"),
            ));
        }
    }

    // The start role comes from the session New Game's Create and Load
    // insert, and only a session-seeded world has one: anywhere else the
    // action would spawn no player ship.
    if !scenario.world.needs_session() {
        let mut start_roles = 0;
        for action in scenario.events.iter().flat_map(|event| &event.actions) {
            action.walk(&mut |action| {
                if matches!(action, EventActionConfig::SpawnStartRole(_)) {
                    start_roles += 1;
                }
            });
        }
        if start_roles > 0 {
            issues.push(LintIssue::error(
                id,
                "SpawnStartRole outside a `world: Generated((seed: None))` scenario; only New \
                 Game's session names a start role"
                    .to_string(),
            ));
        }
    }

    // Only New Game's Create and Load carry the typed seed, and both load a
    // chapter: the menu draws a backdrop and the handbook starts a practice
    // range with no session, so either would reach the generator with no seed.
    // An Error here keeps the backdrop out of the menu draw and the range off
    // the handbook's launch, instead of the arming panic at runtime.
    if scenario.world.needs_session() && scenario.role != ScenarioRole::Chapter {
        issues.push(LintIssue::error(
            id,
            format!(
                "`world: Generated((seed: None))` on a `role: {:?}` scenario; only a chapter \
                 started by New Game takes the typed seed - give it a fixed seed",
                scenario.role
            ),
        ));
    }

    // A generated world's extent. The start gate runs this lint, so each
    // Error here also refuses the load. A faulty list streams a world the
    // author did not write: a gap is a hole of empty cells inside it. A
    // bounded world is a scenario, and only the open world saves, so it
    // needs a fixed seed. A bounded world with no `bounds` lets the player
    // fly on into empty space with nothing to answer it (Warn).
    if let ScenarioWorldType::Generated(config) = &scenario.world {
        for fault in config.extent.faults() {
            issues.push(LintIssue::error(id, fault.to_string()));
        }
        if config.extent.cells().is_some() {
            if config.seed.is_none() {
                issues.push(LintIssue::error(
                    id,
                    "`world: Generated((seed: None))` with `extent: Sectors(..)`; only the open \
                     world saves, and it is `Unbounded` - give a bounded world a fixed seed"
                        .to_string(),
                ));
            }
            if config.bounds.is_none() {
                issues.push(LintIssue::warn(
                    id,
                    "`extent: Sectors(..)` with no `bounds`; the player can fly on past the \
                     extent into empty space and nothing happens"
                        .to_string(),
                ));
            }
        }
    }

    let mut watch_names = HashSet::new();
    for watch in &scenario.watches {
        if watch.variable.trim().is_empty() {
            issues.push(LintIssue::error(
                id,
                "watch has an empty variable name".to_string(),
            ));
        }
        if !watch_names.insert(watch.variable.clone()) {
            issues.push(LintIssue::error(
                id,
                format!("duplicate watch variable '{}'", watch.variable),
            ));
        }
        if let QueryConfig::Entity(query) = &watch.query {
            if query.filter.id.trim().is_empty() {
                issues.push(LintIssue::error(
                    id,
                    format!("watch '{}' has an empty entity id", watch.variable),
                ));
            }
        }
    }

    // Pass 1: what the scenario declares. Spawn ids and sequence keys are
    // tracked per event so the duplicate checks can tell a definite bug from a
    // branch pattern.
    let mut declared = Declared::default();
    let mut spawns_per_event: Vec<Vec<String>> = Vec::new();
    let mut sequences_per_event: Vec<Vec<String>> = Vec::new();
    let answered_scenes = scenario.scenes_with_a_skip_handler();
    for event in &scenario.events {
        let mut event_spawns = Vec::new();
        let mut event_sequences = Vec::new();
        for action in &event.actions {
            event_spawns.extend(run_names(action, &|action| match action {
                EventActionConfig::SpawnScenarioObject(config) => Some(config.base.id.as_str()),
                EventActionConfig::CreateScenarioArea(config) => Some(config.id.as_str()),
                _ => None,
            }));
            event_sequences.extend(run_names(action, &|action| {
                action
                    .step_chain()
                    .map(|(key, _)| key)
                    .filter(|key| !key.trim().is_empty())
            }));
            action.walk(&mut |action| {
                collect_declared(action, &mut declared);
                if let Some((key, steps)) = action.step_chain() {
                    check_step_chain(action.tag().label(), key, steps, id, &mut issues);
                }
                match action {
                    EventActionConfig::Cinematic(scene)
                        if scene.skippable && !answered_scenes.contains(&scene.key) =>
                    {
                        check_skippable_scene(scene, id, &mut issues);
                    }
                    EventActionConfig::PickOne(pick) if pick.choices.is_empty() => {
                        issues.push(LintIssue::error(id, "PickOne has no choices".to_string()));
                    }
                    _ => {}
                }
            });
        }
        spawns_per_event.push(event_spawns);
        sequences_per_event.push(event_sequences);
    }

    // Duplicate spawned ids: within ONE handler's action list two objects
    // definitely answer one id (Error); across handlers the spawns may sit
    // in mutually exclusive branches (e.g. a choice fork spawning the same
    // boss id either way), which is fine IF only one can fire - flag it for
    // eyes, do not fail the gate (Warn). An OnStart and an OnResume spawner
    // of one id are exclusive by the loader's contract (one opening event
    // per run), so that pair is not flagged.
    for event_spawns in &spawns_per_event {
        let mut seen = HashSet::new();
        for spawn_id in event_spawns {
            if !seen.insert(spawn_id.as_str()) {
                issues.push(LintIssue::error(
                    id,
                    format!("duplicate spawned object id '{spawn_id}' within one handler"),
                ));
            }
        }
    }
    let mut seen_across: HashMap<&str, &EventConfig> = HashMap::new();
    let mut warned: HashSet<&str> = HashSet::new();
    for (event, event_spawns) in scenario.events.iter().zip(&spawns_per_event) {
        for spawn_id in event_spawns.iter().collect::<HashSet<_>>() {
            let Some(first) = seen_across.insert(spawn_id.as_str(), &event.name) else {
                continue;
            };
            let openings = [EventConfig::OnStart, EventConfig::OnResume];
            let exclusive_openings =
                first != &event.name && openings.contains(first) && openings.contains(&event.name);
            if !exclusive_openings && warned.insert(spawn_id.as_str()) {
                issues.push(LintIssue::warn(
                    id,
                    format!(
                        "object id '{spawn_id}' is spawned by more than one handler - fine only if the handlers are mutually exclusive"
                    ),
                ));
            }
        }
    }

    // Duplicate sequence keys, within ONE handler's action list only: two starts
    // there definitely race for one cursor and the engine refuses the second.
    //
    // Across handlers a shared key is the INTENDED shape, not a smell: every win
    // variant of a scenario starts the same outro chain, and only one of them
    // can ever fire. Nothing static can tell that apart from a real collision,
    // so the runtime holds that half - `start_sequence` refuses a live key and
    // says so - and the gate stays quiet rather than warning on the pattern the
    // mainline uses everywhere.
    for event_sequences in &sequences_per_event {
        let mut seen = HashSet::new();
        for key in event_sequences {
            if !seen.insert(key.as_str()) {
                issues.push(LintIssue::error(
                    id,
                    format!(
                        "duplicate Sequence key '{key}' within one handler; the engine \
                         holds ONE cursor per key, so the second start is refused"
                    ),
                ));
            }
        }
    }

    let mut spawned_ships: Vec<_> = declared.spawned_ships.iter().collect();
    spawned_ships.sort_by_key(|(ship, _)| ship.as_str());
    for (ship, spawned) in spawned_ships {
        check_player_mining_bindings(
            id,
            &catalog,
            ship,
            &spawned.design,
            &spawned.controller,
            &mut issues,
        );
        check_docked_start(id, &scenario.world, ship, &spawned.controller, &mut issues);
    }

    // A generated world's `bounds` block spawns the area `bounds` at load,
    // before any handler runs, so it is a declared id every filter may read.
    // A handler spawning the same id answers it twice (Error, like a duplicate
    // within one handler). A `bounds` no `OnExit` reads is a sensor with no
    // outcome (Warn, like a deadline with nothing to wait for): the player
    // leaves and nothing happens, which is what the block exists to author.
    if let ScenarioWorldType::Generated(GeneratedWorldConfig {
        bounds: Some(_), ..
    }) = &scenario.world
    {
        declared.spawn_ids.push(BOUNDS_AREA_ID.to_string());
        if spawns_per_event
            .iter()
            .flatten()
            .any(|spawn_id| spawn_id == BOUNDS_AREA_ID)
        {
            issues.push(LintIssue::error(
                id,
                format!(
                    "a handler spawns object id '{BOUNDS_AREA_ID}', which the generated \
                     world's `bounds` block already spawns at load"
                ),
            ));
        }
        if !exits_bounds(scenario) {
            issues.push(LintIssue::warn(
                id,
                format!(
                    "`bounds` is set but no OnExit handler filters on area \
                     '{BOUNDS_AREA_ID}'; leaving the bounds does nothing"
                ),
            ));
        }
    }

    // A generated id is judged by its cell alone: a spawn that spells one is an
    // error of its own and does not make the id one an author may name.
    let satisfiable = |target: &str| {
        if target.parse::<GeneratedBodyId>().is_ok() {
            stands_in_a_fixed_cell(target, &scenario.world)
        } else {
            object_reference_resolves(target, &declared.spawn_ids, &declared.scatter_prefixes)
        }
    };

    for watch in &scenario.watches {
        check_query(
            &watch.query,
            id,
            &satisfiable,
            &declared,
            &catalog,
            &mut issues,
        );
    }
    for query in scenario.inline_queries() {
        check_query(query, id, &satisfiable, &declared, &catalog, &mut issues);
    }

    // Pass 2: what the scenario references.
    let mut used_vars: HashSet<String> = HashSet::new();
    for event in &scenario.events {
        check_payload_reads(event, id, &mut issues);
        for filter in &event.filters {
            check_filter(
                filter,
                id,
                &satisfiable,
                &declared,
                &mut used_vars,
                &mut issues,
            );
        }
        for action in &event.actions {
            action.walk_filters(&mut |filter| {
                check_filter(
                    filter,
                    id,
                    &satisfiable,
                    &declared,
                    &mut used_vars,
                    &mut issues,
                );
            });
            action.walk(&mut |action| {
                check_action(
                    action,
                    id,
                    &catalog,
                    &satisfiable,
                    &declared,
                    &mut used_vars,
                    &mut issues,
                );
            });
        }
    }

    // Errors: at runtime an unknown id is the same no-op as an objective that
    // already ended, so a typo would leave the objective up or the cue fading
    // with nothing to say why.
    for completed in &declared.completed_objectives {
        if !declared.objective_ids.contains(completed) {
            issues.push(LintIssue::error(
                id,
                format!(
                    "ObjectiveComplete '{completed}' has no matching Objective in this scenario"
                ),
            ));
        }
    }

    // The beat-sheet convention, mechanized: (a) one story line per beat - a
    // multi-line handler reads as one burst even through the paced queue. The
    // handler that posts a task may say all of its lines: the message box drops
    // the ones still waiting when the task is done, and a sequence would go on
    // saying them; (b) a NarrativeCue beside a Defeat is a DEAD line - the overlay comes at once,
    // pauses the comms queue, and the chained teardown drops it unread. Fold it into the
    // overlay message or move it to an earlier beat. A Victory waits for the talk.
    for group in scenario.events.iter().flat_map(|e| e.action_groups()) {
        let variants = pick_variants(&group);
        let lines_of = |variant: &[&EventActionConfig]| {
            variant
                .iter()
                .filter(|a| matches!(a, EventActionConfig::NarrativeCue(_)))
                .count()
        };
        let story_lines = variants
            .iter()
            .filter(|variant| !variant.iter().copied().any(gives_an_objective))
            .map(|variant| lines_of(variant))
            .max()
            .unwrap_or(0);
        if story_lines > 1 {
            issues.push(LintIssue::warn(
                id,
                format!(
                    "{story_lines} NarrativeCues in one handler: space beats with the \
                     scenario clock (one line per beat; the comms queue is the safety \
                     net, not the style)"
                ),
            ));
        }
        if variants.iter().any(|variant| {
            lines_of(variant) > 0
                && variant.iter().any(|a| {
                    matches!(a, EventActionConfig::Outcome(outcome)
                        if outcome.outcome == ScenarioOutcomeKind::Defeat)
                })
        }) {
            issues.push(LintIssue::warn(
                id,
                "a NarrativeCue beside a Defeat is never read (frozen behind the \
                 overlay, dropped by the chained teardown) - fold it into the \
                 overlay's message or move it to an earlier beat"
                    .to_string(),
            ));
        }
    }

    // Outcome + non-lingering NextScenario in ONE handler: the switch replaces
    // the outcome screen, so the player never sees the outcome. Pair Outcome
    // with linger: true (+ auto_advance_secs for a timed banner), or drop the
    // Outcome for a pure cut.
    for group in scenario.events.iter().flat_map(|e| e.action_groups()) {
        if pick_variants(&group).iter().any(|variant| {
            variant
                .iter()
                .any(|a| matches!(a, EventActionConfig::Outcome(_)))
                && variant
                    .iter()
                    .any(|a| matches!(a, EventActionConfig::NextScenario(next) if !next.linger))
        }) {
            issues.push(LintIssue::warn(
                id,
                "an Outcome and a non-lingering NextScenario in one handler: the \
                 switch replaces the outcome screen, which never shows - use \
                 linger: true with the Outcome, or drop the Outcome for a pure cut"
                    .to_string(),
            ));
        }
    }

    // The regression rule stage 2 pays for. An `OnUpdate` handler whose filters
    // read NOTHING but the scenario clock is a hand-rolled delay: the pulse
    // walks it every frame to ask a question the engine now answers itself -
    // `after:` on a `Sequence` step for a beat in a chain, a keyed timer for a
    // one-off wait. Only pure clock polling is flagged; a value-gated milestone
    // (a tally, a distance) is a legitimate `OnUpdate` and stays silent.
    let clock_watches: HashSet<&str> = scenario
        .watches
        .iter()
        .filter(|watch| {
            matches!(&watch.query, QueryConfig::Scenario(query)
                if query.property == ScenarioProperty::Elapsed)
        })
        .map(|watch| watch.variable.as_str())
        .collect();
    for event in &scenario.events {
        if !matches!(event.name, EventConfig::OnUpdate) || event.filters.is_empty() {
            continue;
        }
        let mut names = HashSet::new();
        let mut queries = Vec::new();
        let mut expressions_only = true;
        for filter in &event.filters {
            match filter {
                EventFilterConfig::Expression(config) => {
                    collect_condition_vars(&config.0, &mut names);
                    collect_condition_queries(&config.0, &mut queries);
                }
                _ => expressions_only = false,
            }
        }
        let reads_only_the_clock = names
            .iter()
            .all(|name| clock_watches.contains(name.as_str()))
            && queries.iter().all(|query| {
                matches!(query, QueryConfig::Scenario(query)
                    if query.property == ScenarioProperty::Elapsed)
            });
        if expressions_only && reads_only_the_clock && !(names.is_empty() && queries.is_empty()) {
            issues.push(LintIssue::warn(
                id,
                "an OnUpdate handler filtered on nothing but the scenario clock is a \
                 hand-rolled delay walked every frame - use a Sequence step's `after`, \
                 or a keyed timer with OnTimerEnd"
                    .to_string(),
            ));
        }

        // The other half of the same regression, which the rule above cannot
        // see because these handlers read real state too: comparing the clock
        // against anything but a LITERAL is a stopwatch written by hand - a
        // `deadline = now + 3.5` stamp somewhere else, and this filter watching
        // for it. A keyed timer says it in one action and one event, and
        // nothing has to poll the clock to find out.
        if event
            .filters
            .iter()
            .any(|filter| compares_the_clock_to_a_non_literal(filter, &clock_watches))
        {
            issues.push(LintIssue::warn(
                id,
                "an OnUpdate handler comparing the scenario clock against a variable is a \
                 hand-rolled stopwatch - start a keyed timer and react to OnTimerEnd"
                    .to_string(),
            ));
        }
    }

    for var in &used_vars {
        if matches!(var.as_str(), "scenario_elapsed" | "player_speed") && !watch_names.contains(var)
        {
            issues.push(LintIssue::error(
                id,
                format!(
                    "legacy engine variable '{var}'; declare a typed watch with this variable name"
                ),
            ));
            continue;
        }
        if !declared.set_vars.contains(var) && !watch_names.contains(var) {
            issues.push(LintIssue::warn(
                id,
                format!(
                    "expression variable '{var}' is never set in this scenario \
                     (filters on it fail closed)"
                ),
            ));
        }
    }

    for name in declared.set_vars.intersection(&watch_names) {
        issues.push(LintIssue::error(
            id,
            format!("VariableSet writes watched variable '{name}'"),
        ));
    }

    issues
}

/// Every action list that runs as ONE beat: a handler's own list, and each
/// `Sequence` step's, at any depth.
///
/// The beat-sheet checks count per group rather than per handler. A five-step
/// sequence is five beats spaced by the scenario clock, so its five story lines
/// are the convention being followed, not broken.
/// Check one `Sequence`'s own shape: a non-empty key, at least one step, and a
/// deadline on every step that waits for an event.
///
/// Key UNIQUENESS is not decided here - it needs the whole scenario, and it
/// reads per handler (see the duplicate rules in [`lint_scenario`]).
/// One spawned rock says what it is made of, and says something real.
///
/// There is no default kind and no fallback for an unknown one, so an id this
/// build does not ship is a rock that does not spawn. Catching it here names
/// the object before the scenario refuses to start.
fn check_asteroid_kind(
    config: &ScenarioObjectConfig,
    scenario: &str,
    asteroids: &KnownAsteroidDesigns,
    issues: &mut Vec<LintIssue>,
) {
    let ScenarioObjectKind::Asteroid(asteroid) = &config.kind else {
        return;
    };
    if !is_asteroid_kind(&asteroid.kind) {
        issues.push(LintIssue::error(
            scenario,
            format!(
                "asteroid '{}': '{}' is not a kind - author one of {:?}",
                config.base.id, asteroid.kind, ASTEROID_KINDS
            ),
        ));
    }
    check_asteroid_design(
        &config.base.id,
        &asteroid.design,
        &asteroid.kind,
        scenario,
        asteroids,
        issues,
    );
}

/// A rock's `.nova` asteroid is declared, and the rock shades as that
/// asteroid's kind. `what` names the rock or the scatter entry.
fn check_asteroid_design(
    what: &str,
    design: &AsteroidDesignId,
    kind: &AsteroidKindId,
    scenario: &str,
    asteroids: &KnownAsteroidDesigns,
    issues: &mut Vec<LintIssue>,
) {
    match asteroids.kind(design) {
        None => issues.push(LintIssue::error(
            scenario,
            format!("asteroid '{what}': design '{design}' is not a declared `.nova` asteroid"),
        )),
        Some(declared) if declared != kind => issues.push(LintIssue::error(
            scenario,
            format!(
                "asteroid '{what}': kind '{kind}' is not the kind '{declared}' its design \
                 '{design}' declares"
            ),
        )),
        Some(_) => {}
    }
}

/// A ship, station or asteroid's authored initial motion, a ship's spin
/// included, must be one the physics step can integrate. Zero means an authored stationary start; a NaN
/// or infinite component would hand avian a velocity it cannot advance.
fn check_initial_velocity(
    config: &ScenarioObjectConfig,
    scenario: &str,
    issues: &mut Vec<LintIssue>,
) {
    let (object, velocity) = match &config.kind {
        ScenarioObjectKind::Spaceship(ship) => ("ship", ship.initial_velocity),
        ScenarioObjectKind::Station(station) => ("station", station.initial_velocity),
        ScenarioObjectKind::Asteroid(asteroid) => ("asteroid", asteroid.initial_velocity),
        _ => return,
    };
    if !velocity.is_finite() {
        issues.push(LintIssue::error(
            scenario,
            format!(
                "{object} '{}' authors an initial_velocity of {:?} m/s; it must be finite - \
                 author Vec3::ZERO for a stationary start",
                config.base.id,
                velocity.get()
            ),
        ));
    }
    if let ScenarioObjectKind::Spaceship(ship) = &config.kind {
        if !ship.initial_spin_degrees.is_finite() {
            issues.push(LintIssue::error(
                scenario,
                format!(
                    "ship '{}' authors an initial_spin_degrees of {:?}; it must be finite - \
                     omit it for no spin",
                    config.base.id, ship.initial_spin_degrees
                ),
            ));
        }
    }
}

/// Every directly spawned station has a post ([`derive_station_post`]): in
/// the well that holds it ([`station_well`]) it rides the circular orbit
/// the generator authors with [`station_orbit_velocity`], out of every well
/// it stands at rest. Anything else has no post and the spawn panics, so
/// the lint names the file first.
///
/// The wells are every Planet and Anchor the scenario spawns, wherever in
/// its events; the physics reads the same figures through
/// [`GravityWell::from_mass`] under the default [`GravitySettings`]. The
/// lint does not order triggers: a station's well must be up when the
/// station spawns (the same event or an earlier one), and a station spawned
/// before its well flies straight and panics at its first fixed tick. A
/// scattered station template has no authored position and is not checked.
fn check_station_posts(config: &ScenarioConfig, scenario: &str, issues: &mut Vec<LintIssue>) {
    let settings = GravitySettings::default();
    let mut wells = Vec::new();
    let mut stations = Vec::new();
    for action in config.events.iter().flat_map(|event| &event.actions) {
        action.walk(&mut |action| {
            let EventActionConfig::SpawnScenarioObject(object) = action else {
                return;
            };
            let position = object.base.position.to_engine();
            match &object.kind {
                ScenarioObjectKind::Planet(planet) if planet.validate().is_ok() => wells.push((
                    position,
                    GravityWell::from_mass(
                        planet.mass,
                        planet.body_radius().to_engine(),
                        &settings,
                    ),
                )),
                ScenarioObjectKind::Anchor(anchor) => wells.push((
                    position,
                    GravityWell::from_mass(
                        anchor.mass.unwrap_or(0.0),
                        anchor.body_radius.to_engine(),
                        &settings,
                    ),
                )),
                ScenarioObjectKind::Station(station) if station.initial_velocity.is_finite() => {
                    stations.push((
                        object.base.id.as_str(),
                        position,
                        station.initial_velocity.to_engine(),
                    ));
                }
                _ => {}
            }
        });
    }
    for (id, position, velocity) in stations {
        let well = station_well(position, &wells, &settings);
        if let Err(fault) = derive_station_post(position, velocity, well) {
            issues.push(LintIssue::error(
                scenario,
                format!("station '{id}' {fault}"),
            ));
        }
    }
}

/// A scattered asteroid field's mix: present, weighted, and made of declared
/// designs at their own kinds.
///
/// A mix on a template that is not an asteroid is an error too, not a harmless
/// no-op: it is an author who believes they said something about their field.
fn check_scatter_kind_mix(
    config: &ScatterObjectsConfig,
    scenario: &str,
    asteroids: &KnownAsteroidDesigns,
    issues: &mut Vec<LintIssue>,
) {
    let field = &config.id_prefix;
    if !matches!(config.template.kind, ScenarioObjectKind::Asteroid(_)) {
        if !config.asteroid_designs.is_empty() {
            issues.push(LintIssue::error(
                scenario,
                format!(
                    "ScatterObjects '{field}' authors an asteroid mix on a template \
                     that is not an asteroid, so the mix does nothing"
                ),
            ));
        }
        return;
    }

    if config.asteroid_designs.is_empty() {
        issues.push(LintIssue::error(
            scenario,
            format!(
                "ScatterObjects '{field}' scatters asteroids with no `asteroid_designs` mix - \
                 a field says what it is made of; author at least one declared asteroid"
            ),
        ));
        return;
    }

    for (design, kind, weight) in &config.asteroid_designs {
        if !is_asteroid_kind(kind) {
            issues.push(LintIssue::error(
                scenario,
                format!(
                    "ScatterObjects '{field}': '{kind}' is not a kind - \
                     author one of {ASTEROID_KINDS:?}"
                ),
            ));
        }
        check_asteroid_design(field, design, kind, scenario, asteroids, issues);
        if *weight == 0 {
            issues.push(LintIssue::error(
                scenario,
                format!(
                    "ScatterObjects '{field}': '{design}' is weighted 0, so it never appears - \
                     give it a share or take it out"
                ),
            ));
        }
    }
}

/// The names one run of `action` can give, however deeply nested. The choices
/// of a pick share names: only one of them runs, so a name counts as often as
/// the choice that gives it most.
fn run_names<'a>(
    action: &'a EventActionConfig,
    name: &impl Fn(&'a EventActionConfig) -> Option<&'a str>,
) -> Vec<String> {
    let mut names: Vec<String> = name(action).map(str::to_string).into_iter().collect();
    if let EventActionConfig::PickOne(pick) = action {
        for choice in &pick.choices {
            let mut free = names.clone();
            for given in run_names(choice, name) {
                match free.iter().position(|held| *held == given) {
                    Some(at) => {
                        free.swap_remove(at);
                    }
                    None => names.push(given),
                }
            }
        }
    }
    if let Some((_, steps)) = action.step_chain() {
        for action in steps.iter().flat_map(|step| &step.actions) {
            names.extend(run_names(action, name));
        }
    }
    names
}

/// Check one keyed beat chain - a `Sequence` or a `Cinematic`. `kind` is the
/// action's own label, so a finding names the thing the author wrote.
fn check_step_chain(
    kind: &str,
    key: &str,
    steps: &[SequenceStepConfig],
    scenario: &str,
    issues: &mut Vec<LintIssue>,
) {
    if key.trim().is_empty() {
        issues.push(LintIssue::error(
            scenario,
            format!("{kind} has an empty key"),
        ));
    }
    if steps.is_empty() {
        issues.push(LintIssue::error(
            scenario,
            format!("{kind} '{key}' has no steps"),
        ));
    }
    for (index, step) in steps.iter().enumerate() {
        if step.until.is_some() && step.deadline.is_none() {
            issues.push(LintIssue::error(
                scenario,
                format!(
                    "{kind} '{key}' step {index} waits for an event with no deadline; \
                     a gate that never opens is a silent soft-lock"
                ),
            ));
        }
        for field in [("after", step.after), ("deadline", step.deadline)] {
            if let (name, Some(secs)) = field {
                if !secs.is_finite() || secs < 0.0 {
                    issues.push(LintIssue::error(
                        scenario,
                        format!(
                            "{kind} '{key}' step {index} has a {name} of {secs}s; \
                             it must be a finite, non-negative number of seconds"
                        ),
                    ));
                }
            }
        }
        if step.until.is_none() && step.deadline.is_some() {
            issues.push(LintIssue::warn(
                scenario,
                format!(
                    "{kind} '{key}' step {index} has a deadline but nothing to wait \
                     for; the deadline is dead unless the step has an `until` gate"
                ),
            ));
        }
    }
}

/// Check a scene authored skippable that no `OnCinematicSkipped` handler
/// answers for: the game takes the skip away when a beat leaves something
/// behind.
fn check_skippable_scene(
    scene: &CinematicActionConfig,
    scenario: &str,
    issues: &mut Vec<LintIssue>,
) {
    let mut lasting: Vec<&str> = scene
        .steps
        .iter()
        .flat_map(|step| &step.actions)
        .flat_map(EventActionConfig::outcomes)
        .filter(|action| !action.is_scene_dressing())
        .map(|action| action.tag().label())
        .collect();
    lasting.sort_unstable();
    lasting.dedup();
    if !lasting.is_empty() {
        issues.push(LintIssue::warn(
            scenario,
            format!(
                "Cinematic '{}' is `skippable` and its steps run {}, which a skip would \
                 lose; the player cannot skip it until an OnCinematicSkipped handler \
                 answers for it",
                scene.key,
                lasting.join(", ")
            ),
        ));
    }
}

/// Whether an `OnExit` handler, or a `Sequence` gate waiting on `OnExit`,
/// filters on the bounds area.
fn exits_bounds(scenario: &ScenarioConfig) -> bool {
    let on_bounds = |name: EventConfig, filters: &[EventFilterConfig]| {
        matches!(name, EventConfig::OnExit)
            && filters
                .iter()
                .any(|filter| filter_names_area(filter, BOUNDS_AREA_ID))
    };
    scenario.events.iter().any(|event| {
        on_bounds(event.name, &event.filters)
            || event.actions.iter().any(|action| {
                let mut found = false;
                action.walk(&mut |action| {
                    if let Some((_, steps)) = action.step_chain() {
                        found |= steps
                            .iter()
                            .filter_map(|step| step.until.as_ref())
                            .any(|gate| on_bounds(gate.name, &gate.filters));
                    }
                });
                found
            })
    })
}

/// Whether `filter` matches the event's primary entity against `area`, under
/// any conditional wrapping.
fn filter_names_area(filter: &EventFilterConfig, area: &str) -> bool {
    match filter {
        EventFilterConfig::Entity(config) => config.id.as_deref() == Some(area),
        EventFilterConfig::Conditional(ConditionalFilterConfig::Not(inner)) => {
            filter_names_area(inner, area)
        }
        EventFilterConfig::Conditional(
            ConditionalFilterConfig::And(left, right) | ConditionalFilterConfig::Or(left, right),
        ) => filter_names_area(left, area) || filter_names_area(right, area),
        EventFilterConfig::Expression(_)
        | EventFilterConfig::Timer(_)
        | EventFilterConfig::ShipOrder(_)
        | EventFilterConfig::Cinematic(_) => false,
    }
}

fn collect_declared(action: &EventActionConfig, declared: &mut Declared) {
    match action {
        EventActionConfig::SpawnScenarioObject(config) => {
            declared.spawn_ids.push(config.base.id.clone());
            if matches!(
                config.kind,
                ScenarioObjectKind::Spaceship(_) | ScenarioObjectKind::Station(_)
            ) {
                declared.ship_ids.insert(config.base.id.clone());
            }
            if matches!(&config.kind, ScenarioObjectKind::Station(station) if !station.derelict) {
                declared.station_ids.insert(config.base.id.clone());
            }
            if let ScenarioObjectKind::Spaceship(ship) = &config.kind {
                declared.spawned_ships.insert(
                    config.base.id.clone(),
                    SpawnedShip {
                        design: ship.design.clone(),
                        controller: ship.controller.clone(),
                    },
                );
            }
        }
        EventActionConfig::ScatterObjects(config) => {
            declared.scatter_prefixes.push(config.id_prefix.clone());
        }
        EventActionConfig::CreateScenarioArea(config) => {
            declared.spawn_ids.push(config.id.clone());
        }
        EventActionConfig::VariableSet(config) => {
            declared.set_vars.insert(config.key.clone());
        }
        EventActionConfig::TimerStart(config) => {
            declared.timer_keys.insert(config.key.clone());
        }
        EventActionConfig::SuspendPlayerControl(_) => {
            declared.suspends_player_control = true;
        }
        EventActionConfig::MoveShipTo(config) => {
            declared.order_keys.insert(config.order.clone());
        }
        EventActionConfig::ForceAlign(config) => {
            declared.order_keys.insert(config.order.clone());
        }
        EventActionConfig::StopShip(config) => {
            declared.order_keys.insert(config.order.clone());
        }
        EventActionConfig::PatrolShip(config) => {
            declared.order_keys.insert(config.order.clone());
        }
        EventActionConfig::OrbitShip(config) => {
            declared.order_keys.insert(config.order.clone());
        }
        EventActionConfig::Cinematic(config) => {
            declared.cinematic_keys.insert(config.key.clone());
        }
        EventActionConfig::Objective(config) => {
            declared.objective_ids.insert(config.id.clone());
        }
        EventActionConfig::ObjectiveComplete(config) => {
            declared.completed_objectives.insert(config.id.clone());
        }
        EventActionConfig::NarrativeCue(config) => {
            declared.objective_ids.extend(config.objective.clone());
        }
        _ => {}
    }
}

/// Whether `action` posts an objective, alone or as part of a message.
fn gives_an_objective(action: &EventActionConfig) -> bool {
    match action {
        EventActionConfig::Objective(_) => true,
        EventActionConfig::NarrativeCue(config) => config.objective.is_some(),
        _ => false,
    }
}

/// A music action's fade must be a finite number of seconds, zero or more.
fn check_music_fade(
    action: &str,
    field: &str,
    seconds: f32,
    scenario: &str,
    issues: &mut Vec<LintIssue>,
) {
    if !music_fade_is_valid(seconds) {
        issues.push(LintIssue::error(
            scenario,
            format!("{action} {field} {seconds} s is not a fade; it is 0 or more seconds"),
        ));
    }
}

/// Everything one action owns BEYOND the ids it names: ranges, keys, counts,
/// controller classes - the half no field attribute can state.
///
/// The references are [`check_object_names`], read off the field itself, which
/// is why the catch-all at the end of the match is not a hole in the name
/// vocabulary: an action added with a `Names::Object` field is resolved whether
/// or not anyone writes an arm here. What falls through is an action with
/// nothing else to check, which is most of them.
fn check_action(
    action: &EventActionConfig,
    scenario: &str,
    catalog: &Catalog<'_>,
    satisfiable: &dyn Fn(&str) -> bool,
    declared: &Declared,
    used_vars: &mut HashSet<String>,
    issues: &mut Vec<LintIssue>,
) {
    check_object_names(action, scenario, satisfiable, issues);
    match action {
        EventActionConfig::SpawnScenarioObject(config) => {
            check_object_prototypes(
                config,
                catalog.admission,
                scenario,
                catalog.sections,
                catalog.ships,
                catalog.stations,
                catalog.items,
                catalog.styles,
                issues,
            );
            check_spawned_arrival_standoff(config, scenario, issues);
            check_spawned_ai_directives(config, scenario, issues);
            check_asteroid_kind(config, scenario, catalog.asteroids, issues);
            check_asteroid_lock_signature(config, scenario, issues);
            check_initial_velocity(config, scenario, issues);
            check_planet(config, scenario, issues);
            check_ice_field(config, scenario, issues);
            check_cloud(config, scenario, issues);
        }
        EventActionConfig::ScatterObjects(config) => {
            // The template is a full object config too - a scattered ship with
            // a bad prototype is the same bug one wrapper deeper.
            check_object_prototypes(
                &config.template,
                catalog.admission,
                scenario,
                catalog.sections,
                catalog.ships,
                catalog.stations,
                catalog.items,
                catalog.styles,
                issues,
            );
            check_spawned_arrival_standoff(&config.template, scenario, issues);
            check_spawned_ai_directives(&config.template, scenario, issues);
            if let ScenarioObjectKind::Spaceship(ship) = &config.template.kind {
                check_player_mining_bindings(
                    scenario,
                    catalog,
                    &config.id_prefix,
                    &ship.design,
                    &ship.controller,
                    issues,
                );
            }
            check_scatter_kind_mix(config, scenario, catalog.asteroids, issues);
            check_asteroid_lock_signature(&config.template, scenario, issues);
            check_initial_velocity(&config.template, scenario, issues);
            check_planet(&config.template, scenario, issues);
            check_ice_field(&config.template, scenario, issues);
            check_cloud(&config.template, scenario, issues);
            // The runtime clamps rather than OOMs, but a clamped field is not
            // the field the author wrote - say so before it ships.
            if config.count > MAX_SCATTER_COUNT {
                issues.push(LintIssue::error(
                    scenario,
                    format!(
                        "ScatterObjects '{}' count {} exceeds the {MAX_SCATTER_COUNT} cap \
                         and will be clamped at runtime",
                        config.id_prefix, config.count
                    ),
                ));
            }
        }
        EventActionConfig::PlaySound(config) => {
            // The engine drops a cue whose category cannot play where it is
            // put. Caught here, so the load refuses it instead of a beat that
            // is silent on every run.
            let category = config.category;
            let fault = match config.fault() {
                None => None,
                Some(SoundActionFault::LoopCategory) => Some(format!(
                    "PlaySound category {category:?} is a loop; the action plays a one-shot"
                )),
                Some(SoundActionFault::MusicCategory) => Some(format!(
                    "PlaySound category {category:?} is background music; the action plays a cue"
                )),
                Some(SoundActionFault::BusMismatch) if category.bus() == SoundBus::Ui => {
                    Some(format!(
                        "PlaySound category {category:?} is an interface sound; it plays at \
                         Ui, not at a body"
                    ))
                }
                Some(SoundActionFault::BusMismatch) => Some(format!(
                    "PlaySound category {category:?} is a world sound; it plays at a body, \
                     not at Ui"
                )),
            };
            if let Some(fault) = fault {
                issues.push(LintIssue::error(scenario, fault));
            }
        }
        EventActionConfig::PlayMusic(config) => {
            match config.sound.path() {
                Some(path) => {
                    if let Some(fault) = music_format_fault(path) {
                        issues.push(LintIssue::error(scenario, format!("PlayMusic: {fault}")));
                    }
                }
                None => issues.push(LintIssue::error(
                    scenario,
                    "PlayMusic names no sound file".to_string(),
                )),
            }
            check_music_fade("PlayMusic", "fade_in", config.fade_in, scenario, issues);
        }
        EventActionConfig::StopMusic(config) => {
            check_music_fade("StopMusic", "fade_out", config.fade_out, scenario, issues);
        }
        EventActionConfig::Outcome(config) => {
            if let Some(secs) = config.auto_advance_secs {
                // Half-open at zero, as the message says: `Some(0.0)` builds a
                // Timer that finishes on its first tick, which is a different
                // scenario from the `None` the author meant.
                if !secs.is_finite() || secs <= 0.0 || secs > OUTCOME_AUTO_ADVANCE_MAX_SECS {
                    issues.push(LintIssue::warn(
                        scenario,
                        format!(
                            "Outcome auto_advance_secs {secs}s is outside (0, \
                             {OUTCOME_AUTO_ADVANCE_MAX_SECS}]s"
                        ),
                    ));
                }
            }
        }
        EventActionConfig::VariableSet(config) => {
            collect_expression_vars(&config.expression, used_vars);
        }
        EventActionConfig::TimerStart(config) => {
            if config.key.trim().is_empty() {
                issues.push(LintIssue::error(
                    scenario,
                    "TimerStart has an empty key".to_string(),
                ));
            }
            if let Some(seconds) = direct_number_literal(&config.seconds) {
                if !seconds.is_finite() || seconds <= 0.0 {
                    issues.push(LintIssue::error(
                        scenario,
                        format!(
                            "TimerStart '{}' duration must be a positive finite number, got {seconds}",
                            config.key
                        ),
                    ));
                }
            }
            collect_expression_vars(&config.seconds, used_vars);
        }
        EventActionConfig::TimerCancel(config) => {
            if config.key.trim().is_empty() {
                issues.push(LintIssue::error(
                    scenario,
                    "TimerCancel has an empty key".to_string(),
                ));
            } else if !declared.timer_keys.contains(&config.key) {
                issues.push(LintIssue::warn(
                    scenario,
                    format!(
                        "TimerCancel references timer '{}', which no TimerStart creates",
                        config.key
                    ),
                ));
            }
        }
        EventActionConfig::CancelCinematic(config) => {
            if config.key.trim().is_empty() {
                issues.push(LintIssue::error(
                    scenario,
                    "CancelCinematic has an empty key".to_string(),
                ));
            } else if !declared.cinematic_keys.contains(&config.key) {
                issues.push(LintIssue::warn(
                    scenario,
                    format!(
                        "CancelCinematic ends scene '{}', which no Cinematic action \
                         in this scenario plays",
                        config.key
                    ),
                ));
            }
        }
        EventActionConfig::ObjectiveMarkerAttach(config)
            if config.next && payload_binding(&config.target_id).is_some() =>
        {
            issues.push(LintIssue::error(
                scenario,
                format!(
                    "ObjectiveMarkerAttach `next` is for an object of the scenario, and '{}' \
                     can be a generated body",
                    config.target_id
                ),
            ));
        }
        EventActionConfig::ShipScan(config) => {
            if let Some(fault) = config.fault() {
                issues.push(LintIssue::error(
                    scenario,
                    format!("ShipScan by '{}' {fault}", config.ship),
                ));
            }
        }
        EventActionConfig::ScreenEffect(config) => {
            if let Some(fault) = config.fault() {
                issues.push(LintIssue::error(
                    scenario,
                    format!("ScreenEffect {:?} {fault}", config.effect),
                ));
            }
        }
        EventActionConfig::SetRibbonKeys(config) => {
            super::keys::check_ribbon_keys(&config.keys, "SetRibbonKeys", scenario, issues);
        }
        EventActionConfig::CinematicTitle(config) => {
            // The hold IS the card: nothing takes a title card down, it expires
            // on its own age (`NovaEventWorld::cinematic_title`). A zero or
            // negative hold expires the frame it is posted - an invisible card
            // and a shot with no title - and a NaN compares false against every
            // age, so the card NEVER expires and rides into the next scene and
            // the menu behind it. Neither is a look an author can ask for.
            if !config.seconds.is_finite() || config.seconds <= 0.0 {
                issues.push(LintIssue::error(
                    scenario,
                    format!(
                        "CinematicTitle '{}' must hold for a positive finite number of \
                         seconds, got {}",
                        config.location, config.seconds
                    ),
                ));
            }
        }
        EventActionConfig::NarrativeCue(config) => {
            super::keys::check_message_text(
                scenario,
                &format!("the message {:?}", config.text),
                &config.text,
                issues,
            );
            match (&config.objective, message_goal(&config.text)) {
                (Some(id), None) => issues.push(LintIssue::error(
                    scenario,
                    format!(
                        "the message {:?} gives objective '{id}' and has no objective words; \
                         put them in {{goal}}..{{/goal}}",
                        config.text
                    ),
                )),
                (None, Some(words)) => issues.push(LintIssue::error(
                    scenario,
                    format!(
                        "the message {:?} marks {words:?} as an objective and names none; add \
                         `objective: Some(\"an_id\")`",
                        config.text
                    ),
                )),
                _ => {}
            }
            if let Some(hint) = &config.hint {
                super::keys::check_message_text(
                    scenario,
                    &format!("the hint {hint:?}"),
                    hint,
                    issues,
                );
                if message_goal(hint).is_some() {
                    issues.push(LintIssue::error(
                        scenario,
                        format!(
                            "the hint {hint:?} holds an objective; put {{goal}}..{{/goal}} in \
                             the `text` of the message"
                        ),
                    ));
                }
                if hint.trim().is_empty() {
                    issues.push(LintIssue::warn(
                        scenario,
                        format!(
                            "the message {:?} has an empty hint and draws none; leave it out",
                            config.text
                        ),
                    ));
                }
            }
            // The panel clamps silently; an authored dwell outside the
            // documented range is an authoring slip worth a nudge.
            if let Some(dwell) = config.dwell {
                use nova_hud::prelude::{COMMS_DWELL_MAX_SECS, COMMS_DWELL_MIN_SECS};
                if !(COMMS_DWELL_MIN_SECS..=COMMS_DWELL_MAX_SECS).contains(&dwell) {
                    issues.push(LintIssue::warn(
                        scenario,
                        format!(
                            "NarrativeCue dwell {dwell}s is outside the [3, 30]s range \
                             and will be clamped by the comms panel"
                        ),
                    ));
                }
            }
        }
        EventActionConfig::NextScenario(config) => {
            // Pacing-field sanity: non-finite or huge delays are
            // runtime-capped, a delay on a LINGERING request is a silently dead
            // field.
            if let Some(delay) = config.delay {
                if config.linger {
                    issues.push(LintIssue::warn(
                        scenario,
                        "NextScenario delay with linger: true is dead (the overlay's \
                         release is the timing) - drop the field or use linger: false"
                            .to_string(),
                    ));
                } else if !delay.is_finite()
                    || delay <= 0.0
                    || delay > NEXT_SCENARIO_DELAY_WARN_SECS
                {
                    issues.push(LintIssue::warn(
                        scenario,
                        format!(
                            "NextScenario delay {delay}s is outside (0, \
                             {NEXT_SCENARIO_DELAY_WARN_SECS}]s (runtime caps at \
                             {NEXT_SCENARIO_DELAY_MAX_SECS}s)"
                        ),
                    ));
                }
            }
            if !catalog.scenarios.contains(&config.scenario_id) {
                issues.push(LintIssue::error(
                    scenario,
                    format!(
                        "NextScenario targets unknown scenario '{}'",
                        config.scenario_id
                    ),
                ));
            }
        }
        EventActionConfig::MoveShipTo(config) => {
            check_orderable_ship(&config.ship, "MoveShipTo", scenario, declared, issues);
            check_order_key(&config.order, "MoveShipTo", scenario, issues);
            check_arrival_standoff(
                config.arrival_standoff,
                &format!("MoveShipTo '{}'", config.order),
                scenario,
                issues,
            );
        }
        EventActionConfig::ForceAlign(config) => {
            check_orderable_ship(&config.ship, "ForceAlign", scenario, declared, issues);
            check_order_key(&config.order, "ForceAlign", scenario, issues);
            // A negative or non-finite tolerance can never be met, so the
            // order never completes and every beat chained off it stalls
            // until its deadline. Zero is legal but asks for a perfect aim.
            if !config.tolerance_degrees.is_finite() || config.tolerance_degrees < 0.0 {
                issues.push(LintIssue::error(
                    scenario,
                    format!(
                        "ForceAlign '{}' tolerance_degrees must be a non-negative finite \
                         number, got {}; the order could never complete",
                        config.order, config.tolerance_degrees
                    ),
                ));
            }
        }
        EventActionConfig::StopShip(config) => {
            check_orderable_ship(&config.ship, "StopShip", scenario, declared, issues);
            check_order_key(&config.order, "StopShip", scenario, issues);
        }
        EventActionConfig::PatrolShip(config) => {
            check_orderable_ship(&config.ship, "PatrolShip", scenario, declared, issues);
            check_order_key(&config.order, "PatrolShip", scenario, issues);
            // No waypoints is no loop, so the order is refused at runtime and
            // every beat chained off its completion stalls. Catchable here.
            if config.waypoints.is_empty() {
                issues.push(LintIssue::error(
                    scenario,
                    format!(
                        "PatrolShip '{}' has no waypoints; there is no loop to fly and \
                         nothing could wait for it",
                        config.order
                    ),
                ));
            }
        }
        EventActionConfig::OrbitShip(config) => {
            check_orderable_ship(&config.ship, "OrbitShip", scenario, declared, issues);
            check_order_key(&config.order, "OrbitShip", scenario, issues);
        }
        EventActionConfig::ClearShipOrder(config) => {
            check_orderable_ship(&config.ship, "ClearShipOrder", scenario, declared, issues);
        }
        EventActionConfig::GrantCredits(config) => {
            check_purse_holder(&config.ship, "GrantCredits", scenario, declared, issues);
            if config.amount == 0 {
                issues.push(LintIssue::error(
                    scenario,
                    format!(
                        "GrantCredits on '{}' moves 0 credits; a positive amount grants and a \
                         negative one charges",
                        config.ship
                    ),
                ));
            }
        }
        EventActionConfig::SpawnCanister(config) => {
            match catalog.items.get(&config.item) {
                None => issues.push(LintIssue::error(
                    scenario,
                    format!(
                        "SpawnCanister names the item '{}', which no loaded bundle defines",
                        config.item
                    ),
                )),
                Some(design) => {
                    let mass_g = design.stack_mass_g(config.count);
                    if config.count == 0 || mass_g > u64::from(CARGO_CANISTER_MAX_MASS_G) {
                        issues.push(LintIssue::error(
                            scenario,
                            format!(
                                "SpawnCanister puts {} of '{}' ({mass_g} g) in one canister; it \
                                 must hold 1 or more and at most {CARGO_CANISTER_MAX_MASS_G} g",
                                config.count, config.item
                            ),
                        ));
                    }
                }
            }
            if !config.position.0.is_finite() {
                issues.push(LintIssue::error(
                    scenario,
                    "SpawnCanister has a position that is not a number".to_string(),
                ));
            }
        }
        EventActionConfig::SetStationPriceMultiplier(config) => {
            if let Err(fault) = StationPriceMultiplier::try_from(config.multiplier) {
                issues.push(LintIssue::error(
                    scenario,
                    format!("SetStationPriceMultiplier: {fault}"),
                ));
            }
            if satisfiable(&config.station) && !declared.station_ids.contains(&config.station) {
                issues.push(LintIssue::error(
                    scenario,
                    format!(
                        "SetStationPriceMultiplier requires a named living station, but '{}' is not one",
                        config.station
                    ),
                ));
            }
        }
        EventActionConfig::GrantResearch(config) => {
            let tree = catalog.stations.research();
            let fault = if !tree.contains(&config.node) {
                Some("which no loaded bundle defines")
            } else if tree.starting_nodes().any(|root| root.id == config.node) {
                Some("which every run starts with")
            } else {
                None
            };
            if let Some(fault) = fault {
                issues.push(LintIssue::error(
                    scenario,
                    format!(
                        "GrantResearch names the research node '{}', {fault}",
                        config.node
                    ),
                ));
            }
        }
        EventActionConfig::GiveItems(config) => {
            check_purse_holder(&config.ship, "GiveItems", scenario, declared, issues);
            check_item_stack(
                "GiveItems",
                &config.ship,
                &config.item,
                config.count,
                scenario,
                catalog.items,
                issues,
            );
        }
        EventActionConfig::TakeItems(config) => {
            check_purse_holder(&config.ship, "TakeItems", scenario, declared, issues);
            check_item_stack(
                "TakeItems",
                &config.ship,
                &config.item,
                config.count,
                scenario,
                catalog.items,
                issues,
            );
        }
        EventActionConfig::PostJob(config) => {
            check_generated_body_reference(
                "PostJob",
                "station",
                &config.station,
                "posts no job board",
                scenario,
                satisfiable,
                issues,
            );
            if catalog.items.get(&config.item).is_none() {
                issues.push(LintIssue::error(
                    scenario,
                    format!(
                        "PostJob on '{}' asks for the item '{}', which no loaded bundle defines",
                        config.station, config.item
                    ),
                ));
            }
            if config.count == 0 {
                issues.push(LintIssue::error(
                    scenario,
                    format!(
                        "PostJob on '{}' asks for 0 of '{}'; the count must be 1 or more",
                        config.station, config.item
                    ),
                ));
            }
            if !is_job_post_key(&config.key) {
                issues.push(LintIssue::error(
                    scenario,
                    format!(
                        "PostJob on '{}' posts under the key '{}'; a key is a lowercase letter \
                         followed by lowercase letters, digits and '_'",
                        config.station, config.key
                    ),
                ));
            }
            if config.reward_cr == 0 {
                issues.push(LintIssue::error(
                    scenario,
                    format!(
                        "PostJob on '{}' pays 0 cr for '{}'; the reward must be 1 cr or more",
                        config.station, config.key
                    ),
                ));
            }
        }
        EventActionConfig::SetRelation(config) => {
            check_generated_body_reference(
                "SetRelation",
                "body",
                &config.body,
                "belongs to no civilization",
                scenario,
                satisfiable,
                issues,
            );
        }
        EventActionConfig::SetAILeash(config) => {
            check_ai_ship(&config.ship, "SetAILeash", scenario, declared, issues);
            if let Some(leash) = &config.leash {
                if !leash.radius.0.is_finite() || leash.radius.0 <= 0.0 {
                    issues.push(LintIssue::error(
                        scenario,
                        format!(
                            "SetAILeash on '{}' needs a positive finite radius in meters, got {}",
                            config.ship, leash.radius.0
                        ),
                    ));
                }
            }
        }
        EventActionConfig::SetAIEngageRange(config) => {
            check_ai_ship(&config.ship, "SetAIEngageRange", scenario, declared, issues);
            check_ai_range(
                config.range,
                "SetAIEngageRange",
                &config.ship,
                scenario,
                issues,
            );
        }
        EventActionConfig::SetAIPointDefenseRange(config) => {
            check_ai_ship(
                &config.ship,
                "SetAIPointDefenseRange",
                scenario,
                declared,
                issues,
            );
            check_ai_range(
                config.range,
                "SetAIPointDefenseRange",
                &config.ship,
                scenario,
                issues,
            );
        }
        EventActionConfig::ForceRailgunFire(config) => {
            check_scripted_ship(&config.ship, "ForceRailgunFire", scenario, declared, issues);
            check_ship_section(
                &config.ship,
                &config.section,
                SectionClass::Railgun,
                "ForceRailgunFire",
                scenario,
                catalog.sections,
                catalog.ships,
                declared,
                issues,
            );
        }
        EventActionConfig::ForceTorpedoFire(config) => {
            check_scripted_ship(&config.ship, "ForceTorpedoFire", scenario, declared, issues);
            check_ship_section(
                &config.ship,
                &config.section,
                SectionClass::Torpedo,
                "ForceTorpedoFire",
                scenario,
                catalog.sections,
                catalog.ships,
                declared,
                issues,
            );
        }
        EventActionConfig::HudReadout(config) => {
            // An empty slot or variable is an authoring typo the sync would
            // silently accept (an empty-slot readout can never be cleared).
            if config.slot.trim().is_empty() {
                issues.push(LintIssue::error(
                    scenario,
                    "HudReadout has an empty slot (it needs a stable id to update or clear)"
                        .to_string(),
                ));
            }
            if config.variable.trim().is_empty() {
                issues.push(LintIssue::error(
                    scenario,
                    "HudReadout has an empty variable (nothing to display)".to_string(),
                ));
            }
            // The bound variable is READ like an expression variable: track it
            // so the "never set" pass warns on a readout of a variable no
            // VariableSet ever writes (the engine clock is exempted there).
            used_vars.insert(config.variable.clone());
        }
        // An action with nothing to check beyond the ids it names, which
        // `check_object_names` has already resolved.
        _ => {}
    }
}

fn direct_number_literal(expression: &VariableExpressionNode) -> Option<f64> {
    let VariableExpressionNode::Term(VariableTermNode::Factor(VariableFactorNode::Literal(
        VariableLiteral::Number(value),
    ))) = expression
    else {
        return None;
    };
    Some(*value)
}

fn check_target(
    target: &str,
    what: &str,
    scenario: &str,
    satisfiable: &dyn Fn(&str) -> bool,
    issues: &mut Vec<LintIssue>,
) {
    if !satisfiable(target) {
        issues.push(LintIssue::error(
            scenario,
            format!("{what} targets id '{target}', which nothing in this scenario spawns"),
        ));
    }
}

/// Every scenario object one action REFERENCES, resolved against what the
/// scenario spawns.
///
/// Read off the [`Names::Object`] attribute the field carries, not off an arm
/// per action. The arm list was a second copy of the same vocabulary and it had
/// already fallen behind it: `SetInfiniteAmmo` and `RefillAmmo` each name a
/// ship, neither was ever mentioned here, and a dangling id in one linted
/// green and then did nothing at runtime but log a warning nobody reads. There
/// is no list to fall off now - an action that authors a reference is checked
/// because the field says it is one.
///
/// The finding names the FIELD (`` SetCameraAnchor `look_at` ``) because an
/// action can hold several references and they fail differently: a bad
/// `look_at` silently falls back to the anchor and frames the wrong thing,
/// while a bad `anchor` poses nothing at all.
///
/// The two actions the editor draws itself - `Sequence` and `Cinematic` - have
/// no reflected payload (`inspect: Opaque`). Both name a beat CHAIN and never
/// an object, and the actions nested in their steps are visited in their own
/// right by [`EventActionConfig::walk`].
///
/// A [`Names::NewObject`] field is checked too, but for a different fault: it
/// MINTS an id rather than resolving one, so what can be wrong with it here is
/// the character `/`, reserved for the ids a sever mints (D-T7 second
/// amendment), [`PLAYER_ALIAS`] or [`LOCK_ALIAS`], reserved for the terminal,
/// or a spelling that parses as a [`GeneratedBodyId`], reserved for the ids
/// the world generator mints. A duplicate `NewObject` id is caught
/// separately by the per-handler and cross-handler spawn-id passes above.
///
/// A GENERATED id is refused in a reference too, and ahead of the resolve: a
/// body like `sector_0_0_0_background_rock_3` exists only at runtime, on a
/// seed, so no scenario spawns it and no author may name it. The exception is
/// [`stands_in_a_fixed_cell`], and only on an action that also reaches a
/// generated body by its id. Everywhere else a handler reaches
/// one through the firing event instead - `$id` or `$other_id` on the actions
/// [`reads_payload_binding`] lists, the only fields that read a payload
/// binding. A `$` spelling anywhere else is refused by name, so it cannot lint
/// green and then resolve as a literal nobody spawned.
fn check_object_names(
    action: &EventActionConfig,
    scenario: &str,
    satisfiable: &dyn Fn(&str) -> bool,
    issues: &mut Vec<LintIssue>,
) {
    let Some(payload) = action.payload() else {
        return;
    };
    let tag = action.tag().name();
    let reads_payload = reads_payload_binding(action);
    walk_names(payload, &mut |named| match named.names {
        Names::Object if payload_binding(named.text).is_some() => {
            if !reads_payload {
                issues.push(LintIssue::error(
                    scenario,
                    format!(
                        "{tag} `{}` is '{}', a payload binding only ObjectiveMarkerAttach, \
                         ObjectiveMarkerDetach, SetRelation, PostJob, PlaySound and GrantCredits \
                         read",
                        named.field, named.text
                    ),
                ));
            }
        }
        Names::Object if named.text.starts_with('$') => {
            issues.push(LintIssue::error(
                scenario,
                format!(
                    "{tag} `{}` is '{}'; a payload binding is '{PAYLOAD_SUBJECT_REFERENCE}' or \
                     '{PAYLOAD_OTHER_REFERENCE}'",
                    named.field, named.text
                ),
            ));
        }
        Names::Object
            if named.text.parse::<GeneratedBodyId>().is_ok()
                && !(reads_payload && satisfiable(named.text)) =>
        {
            issues.push(LintIssue::error(
                scenario,
                format!(
                    "{tag} `{}` names the generated body '{}', which exists only at runtime; \
                     bind it from the event with '{PAYLOAD_SUBJECT_REFERENCE}' or \
                     '{PAYLOAD_OTHER_REFERENCE}'",
                    named.field, named.text
                ),
            ));
        }
        Names::Object => {
            check_target(
                named.text,
                &format!("{tag} `{}`", named.field),
                scenario,
                satisfiable,
                issues,
            );
        }
        Names::NewObject if named.text.contains('/') => {
            issues.push(LintIssue::error(
                scenario,
                format!(
                    "object '{}' field '{}': '/' is reserved for minted ids",
                    named.text, named.field
                ),
            ));
        }
        Names::NewObject if [PLAYER_ALIAS, LOCK_ALIAS].contains(&named.text) => {
            issues.push(LintIssue::error(
                scenario,
                format!(
                    "object '{}' field '{}': '{0}' is reserved for the terminal",
                    named.text, named.field
                ),
            ));
        }
        Names::NewObject if named.text.parse::<GeneratedBodyId>().is_ok() => {
            issues.push(LintIssue::error(
                scenario,
                format!(
                    "object '{}' field '{}' spells a generated body id, which only the world \
                     generator mints",
                    named.text, named.field
                ),
            ));
        }
        _ => {}
    });
}

/// Whether `reference` is the id of a generated body in a world that is the
/// same on every run: a fixed seed, and an extent that lists the body's cell.
/// Such an id can be written down. That the body still stands there after a
/// change to the generator is the author's to check; this reads the id only.
fn stands_in_a_fixed_cell(reference: &str, world: &ScenarioWorldType) -> bool {
    reference
        .parse::<GeneratedBodyId>()
        .is_ok_and(|body| is_of_a_fixed_cell(&body, world))
}

/// [`stands_in_a_fixed_cell`], for an id that is already read.
fn is_of_a_fixed_cell(body: &GeneratedBodyId, world: &ScenarioWorldType) -> bool {
    let ScenarioWorldType::Generated(world) = world else {
        return false;
    };
    let WorldExtentType::Sectors(cells) = &world.extent else {
        return false;
    };
    world.seed.is_some() && cells.contains(&body.origin)
}

/// A player ship's `docked_at` must name a station of a cell that is the same
/// on every run. The berth waits for its station without a word, so a wrong id
/// would start the player undocked and say nothing. The generator ends the stem
/// of every station, and of no other body, in `_station`.
fn check_docked_start(
    scenario: &str,
    world: &ScenarioWorldType,
    ship: &str,
    controller: &SpaceshipController,
    issues: &mut Vec<LintIssue>,
) {
    let SpaceshipController::Player(player) = controller else {
        return;
    };
    let Some(station) = &player.docked_at else {
        return;
    };
    let fault = if !station.stem.ends_with("_station") {
        "is not a station"
    } else if !is_of_a_fixed_cell(station, world) {
        "is in no cell this scenario lists for a generated world with a fixed seed"
    } else {
        return;
    };
    issues.push(LintIssue::error(
        scenario,
        format!("player ship '{ship}' `docked_at` names '{station}', which {fault}"),
    ));
}

/// Whether `action` reads a `$id` / `$other_id` object reference from the
/// firing event's payload. The one list: an action that binds joins it here
/// and resolves the reference with `bind_object_reference`.
fn reads_payload_binding(action: &EventActionConfig) -> bool {
    matches!(
        action,
        EventActionConfig::ObjectiveMarkerAttach(_)
            | EventActionConfig::ObjectiveMarkerDetach(_)
            | EventActionConfig::SetRelation(_)
            | EventActionConfig::PostJob(_)
            | EventActionConfig::PlaySound(_)
            | EventActionConfig::GrantCredits(_)
    )
}

/// A reference that only a generated body can satisfy must be a payload
/// binding. A literal that resolves names a body this scenario spawns, and
/// an authored body is never what the action needs (`lacks` says what it
/// lacks), so the action would be refused on every run. A literal nothing
/// spawns, a misspelled binding and a generated id are named by
/// [`check_object_names`].
fn check_generated_body_reference(
    tag: &str,
    field: &str,
    reference: &str,
    lacks: &str,
    scenario: &str,
    satisfiable: &dyn Fn(&str) -> bool,
    issues: &mut Vec<LintIssue>,
) {
    if reference.starts_with('$')
        || reference.parse::<GeneratedBodyId>().is_ok()
        || !satisfiable(reference)
    {
        return;
    }
    issues.push(LintIssue::error(
        scenario,
        format!(
            "{tag} `{field}` is '{reference}', a body this scenario spawns; an authored body \
             {lacks} - bind a generated body from the event with \
             '{PAYLOAD_SUBJECT_REFERENCE}' or '{PAYLOAD_OTHER_REFERENCE}'"
        ),
    ));
}

/// A scripted action's actor: nothing else may be driving it.
///
/// The id itself is resolved by [`check_object_names`], which reads the same
/// `#[reflect(@Names::Object)]` the field carries; what is left here is the
/// half no attribute can say. The controller is catchable at AUTHOR time and
/// so is checked rather than left to a runtime error: the id is already proven
/// to be spawned by this scenario, which means its `SpaceshipController` is
/// sitting in the same file. A ship this scenario does not spawn by name (a
/// scattered one) gets the id check only - there is nothing static to read.
fn check_scripted_ship(
    ship: &str,
    what: &str,
    scenario: &str,
    declared: &Declared,
    issues: &mut Vec<LintIssue>,
) {
    let Some(spawned) = declared.spawned_ships.get(ship) else {
        return;
    };
    let driver = match &spawned.controller {
        SpaceshipController::None => return,
        SpaceshipController::Player(_) => "player-driven",
        SpaceshipController::AI(_) => "AI-driven",
    };
    issues.push(LintIssue::error(
        scenario,
        format!(
            "{what} targets ship '{ship}', which is {driver}; a scripted action only \
             drives a `SpaceshipController::None` ship. `non_combatant` does NOT \
             help here - it holds an AI ship's fire, and the ship is still AI-driven"
        ),
    ));
}

/// A helm order's actor: the player must not be flying it.
///
/// Only the player is refused. An order works the same on a
/// `SpaceshipController::None` actor and on an AI ship - that is the whole
/// point of the shared mission layer - so the AI case that used to be an error
/// here is now ordinary authoring. The player case stays catchable at AUTHOR
/// time because the id is already proven to be spawned by this scenario, which
/// means its `SpaceshipController` is sitting in the same file. A scenario that
/// suspends player control somewhere may order the player's ship: the order
/// runs while the control is suspended, and the game refuses it otherwise.
fn check_orderable_ship(
    ship: &str,
    what: &str,
    scenario: &str,
    declared: &Declared,
    issues: &mut Vec<LintIssue>,
) {
    let Some(spawned) = declared.spawned_ships.get(ship) else {
        return;
    };
    if !matches!(spawned.controller, SpaceshipController::Player(_))
        || declared.suspends_player_control
    {
        return;
    }
    issues.push(LintIssue::error(
        scenario,
        format!(
            "{what} targets ship '{ship}', which is player-driven; a helm order cannot \
             share a helm with live input (run SuspendPlayerControl first, or give the \
             ship `SpaceshipController::None` if the scenario is meant to fly it)"
        ),
    ));
}

/// An AI constraint's actor: the ship must actually have judgement to
/// constrain.
///
/// The mirror of [`check_orderable_ship`]. A leash on a `None`-controller
/// actor installs a component nothing reads, which is silent at runtime and
/// exactly the kind of thing an author reads back as "the leash is broken".
fn check_ai_ship(
    ship: &str,
    what: &str,
    scenario: &str,
    declared: &Declared,
    issues: &mut Vec<LintIssue>,
) {
    let Some(spawned) = declared.spawned_ships.get(ship) else {
        return;
    };
    let driver = match &spawned.controller {
        SpaceshipController::AI(_) => return,
        SpaceshipController::None => "driven by nothing",
        SpaceshipController::Player(_) => "player-driven",
    };
    issues.push(LintIssue::error(
        scenario,
        format!(
            "{what} targets ship '{ship}', which is {driver}; an AI constraint only means \
             something on a ship that flies itself"
        ),
    ));
}

/// Whether this scenario gives `id` BY NAME to a body that is neither a ship
/// nor a station, and so has no purse and no hold. A scattered id
/// (`<prefix><n>`) and an id nothing spawns answer false: nothing static says
/// what the first is, and the reference check names the second.
fn names_no_purse_holder(id: &str, declared: &Declared) -> bool {
    declared.spawn_ids.iter().any(|spawned| spawned == id) && !declared.ship_ids.contains(id)
}

/// The target of a purse or hold action must be a ship or a station.
fn check_purse_holder(
    ship: &str,
    what: &str,
    scenario: &str,
    declared: &Declared,
    issues: &mut Vec<LintIssue>,
) {
    if ship.parse::<GeneratedBodyId>().is_ok() {
        // The purse actions look up authored ships only.
        issues.push(LintIssue::error(
            scenario,
            format!(
                "{what} targets '{ship}', a generated body, which it cannot reach by id; name a \
                 ship or a station this scenario spawns"
            ),
        ));
        return;
    }
    if names_no_purse_holder(ship, declared) {
        issues.push(LintIssue::error(
            scenario,
            format!(
                "{what} targets '{ship}', which this scenario spawns as neither a ship nor a \
                 station; only those hold credits and items"
            ),
        ));
    }
}

/// A hold action moves a real count of an item the catalog knows. The hold
/// writers panic on either fault, so both stop at lint and at the load gate.
fn check_item_stack(
    what: &str,
    ship: &str,
    item: &ItemDesignId,
    count: u32,
    scenario: &str,
    items: &GameItems,
    issues: &mut Vec<LintIssue>,
) {
    if items.get(item).is_none() {
        issues.push(LintIssue::error(
            scenario,
            format!("{what} on '{ship}' names the item '{item}', which no loaded bundle defines"),
        ));
    }
    if count == 0 {
        issues.push(LintIssue::error(
            scenario,
            format!("{what} on '{ship}' moves 0 of '{item}'; the count must be 1 or more"),
        ));
    }
}

/// An AI range override must be a real distance: a negative or non-finite one
/// would either never trigger or trigger always, both silently.
fn check_ai_range(
    range: Option<nova_events::prelude::Meters>,
    what: &str,
    ship: &str,
    scenario: &str,
    issues: &mut Vec<LintIssue>,
) {
    let Some(range) = range else {
        return;
    };
    if !range.0.is_finite() || range.0 < 0.0 {
        issues.push(LintIssue::error(
            scenario,
            format!(
                "{what} on '{ship}' needs a non-negative finite range in meters, got {}",
                range.0
            ),
        ));
    }
}

/// A helm order's key must be a real key: it is what a `ShipOrder` filter
/// matches on, and an empty one cannot be told apart from an unset field.
fn check_order_key(order: &str, what: &str, scenario: &str, issues: &mut Vec<LintIssue>) {
    if order.trim().is_empty() {
        issues.push(LintIssue::error(
            scenario,
            format!("{what} has an empty order key (nothing could wait for its completion)"),
        ));
    }
}

/// An authored arrival standoff must be a distance the autopilot can fly to.
///
/// Zero is legal - it means the hull's own face on the mark - so only negative
/// and non-finite values are rejected. Unsafe-but-flyable values are the
/// creator's to choose: a margin is a parking rule, never an obstacle
/// guarantee, and clamping one would quietly move a mark the author staged.
fn check_arrival_standoff(
    standoff: Option<nova_events::prelude::Meters>,
    what: &str,
    scenario: &str,
    issues: &mut Vec<LintIssue>,
) {
    let Some(standoff) = standoff else {
        return;
    };
    if !standoff.0.is_finite() || standoff.0 < 0.0 {
        issues.push(LintIssue::error(
            scenario,
            format!(
                "{what} arrival_standoff must be a non-negative finite number of meters, \
                 got {}",
                standoff.0
            ),
        ));
    }
}

/// The same check on the spawn side: an AI ship authors the identical field,
/// and it went unlinted while the order path was covered.
fn check_spawned_arrival_standoff(
    config: &ScenarioObjectConfig,
    scenario: &str,
    issues: &mut Vec<LintIssue>,
) {
    let ScenarioObjectKind::Spaceship(ship) = &config.kind else {
        return;
    };
    let SpaceshipController::AI(ai) = &ship.controller else {
        return;
    };
    check_arrival_standoff(
        ai.arrival_standoff,
        &format!("ship '{}'", config.base.id),
        scenario,
        issues,
    );
}

/// Validate the authored AI clocks and patrol stops before spawning the ship.
fn check_spawned_ai_directives(
    config: &ScenarioObjectConfig,
    scenario: &str,
    issues: &mut Vec<LintIssue>,
) {
    let ScenarioObjectKind::Spaceship(ship) = &config.kind else {
        return;
    };
    let SpaceshipController::AI(ai) = &ship.controller else {
        return;
    };
    if let Some(fault) = patrol_stops_fault(ai).or_else(|| detection_fault(ai)) {
        issues.push(LintIssue::error(
            scenario,
            format!("ship '{}' {fault}", config.base.id),
        ));
    }
}

/// Every authored figure on a planet has to be one the generator can use, and
/// it needs a name.
///
/// The name is what the target inset and the Map print for the world, so a
/// blank one would show the player nothing. A planet with no `name` field does
/// not parse at all. [`PlanetConfig::validate`] owns the figure rules; this
/// names the file and says how to fix the first field it refuses.
fn check_planet(config: &ScenarioObjectConfig, scenario: &str, issues: &mut Vec<LintIssue>) {
    let ScenarioObjectKind::Planet(planet) = &config.kind else {
        return;
    };
    if config.base.name.trim().is_empty() {
        issues.push(LintIssue::error(
            scenario,
            format!(
                "planet '{}' has a blank name; author the name the HUD and the Map show for it",
                config.base.id
            ),
        ));
    }
    let Err(PlanetConfigFault { field, value }) = planet.validate() else {
        return;
    };
    let id = &config.base.id;
    let message = match field {
        "radius" => {
            format!("planet '{id}' needs a positive finite mean radius in meters, got {value}")
        }
        "relief" => format!(
            "planet '{id}' authors a relief of {value}; relief is a height above the mean \
             surface, so it must be positive and smaller than the radius"
        ),
        "sea_level" => format!(
            "planet '{id}' authors a sea level of {value}; it is a fraction of the height \
             range, so it runs 0 to 1"
        ),
        "mass" => format!(
            "planet '{id}' authors a mass of {value}; a gravity well needs a positive finite \
             one"
        ),
        "lock_signature" => format!(
            "planet '{id}' authors a lock signature of {value}; drop the override to read at \
             the mean radius instead"
        ),
        "ring" => format!(
            "planet '{id}' authors a ring of {value}; it has to start outside the planet and end \
             past where it starts"
        ),
        _ => format!("planet '{id}' authors {field} {value}, which no planet can be built from"),
    };
    issues.push(LintIssue::error(scenario, message));
}

/// A decorative ice field's volume, piece count, shard size range, and camera
/// fade distances must all be valid before spawn.
fn check_ice_field(config: &ScenarioObjectConfig, scenario: &str, issues: &mut Vec<LintIssue>) {
    let ScenarioObjectKind::IceField(ice_field) = &config.kind else {
        return;
    };
    if let Err(err) = ice_field.validate() {
        issues.push(LintIssue::error(
            scenario,
            format!("ice field '{}': {err}", config.base.id),
        ));
    }
}

/// A cloud needs a size and a colour that it can be drawn with.
fn check_cloud(config: &ScenarioObjectConfig, scenario: &str, issues: &mut Vec<LintIssue>) {
    let ScenarioObjectKind::Cloud(cloud) = &config.kind else {
        return;
    };
    if let Err(err) = cloud.validate() {
        issues.push(LintIssue::error(
            scenario,
            format!("cloud '{}': {err}", config.base.id),
        ));
    }
}

/// An asteroid's lock-signature override has to be a radar size the
/// targeting can compare against.
///
/// [`AsteroidConfig::validate_lock_signature`] owns the rule; this names the
/// file and says how to fix it.
fn check_asteroid_lock_signature(
    config: &ScenarioObjectConfig,
    scenario: &str,
    issues: &mut Vec<LintIssue>,
) {
    let ScenarioObjectKind::Asteroid(asteroid) = &config.kind else {
        return;
    };
    if let Err(value) = asteroid.validate_lock_signature() {
        issues.push(LintIssue::error(
            scenario,
            format!(
                "asteroid '{}' authors a lock signature of {value}; drop the override to read \
                 at the true size instead",
                config.base.id
            ),
        ));
    }
}

/// A section-addressed weapon action must name a section the ship carries, of
/// the class the action fires.
///
/// The class check is the point. Naming a hull block where a railgun was meant
/// is an ordinary authoring slip, and at runtime it either fires nothing or -
/// worse, before this - fired some other mount. Both are the kind of failure a
/// set piece hides until someone watches it play.
#[expect(
    clippy::too_many_arguments,
    reason = "one section reference, checked against every catalog that can resolve it"
)]
fn check_ship_section(
    ship: &str,
    section: &str,
    wanted: SectionClass,
    what: &str,
    scenario: &str,
    sections: &KnownSections,
    ships: &KnownShipDesigns,
    declared: &Declared,
    issues: &mut Vec<LintIssue>,
) {
    if section.trim().is_empty() {
        issues.push(LintIssue::error(
            scenario,
            format!("{what} on ship '{ship}' has an empty section id"),
        ));
        return;
    }
    // A ship this scenario does not spawn by name, or a catalog design the
    // caller cannot see, leaves nothing to resolve the section against.
    let Some(spawned) = declared.spawned_ships.get(ship) else {
        return;
    };
    let design = match &spawned.design {
        ShipDesignSource::Inline(design) => design,
        ShipDesignSource::Prototype { id, .. } => match ships.get(id) {
            Some(design) => design,
            None => return,
        },
    };
    let Some(placed) = design.sections.iter().find(|placed| placed.id == section) else {
        issues.push(LintIssue::error(
            scenario,
            format!("{what} names section '{section}', which ship '{ship}' does not carry"),
        ));
        return;
    };
    // An unresolvable prototype is already an error where the design is linted;
    // saying so twice from here would only add noise.
    let class = match &placed.source {
        SectionSource::Inline(config) => config.kind.class(),
        SectionSource::Prototype { id: proto, .. } => match sections.get(proto) {
            Some(known) => known.kind.class(),
            None => return,
        },
    };
    if class != wanted {
        issues.push(LintIssue::error(
            scenario,
            format!(
                "{what} names section '{section}' of ship '{ship}', which is a \
                 {class:?} and not a {wanted:?}"
            ),
        ));
    }
}

/// Every mining section on a player ship needs its own `input_mapping` key:
/// nothing else deploys an emitter, so a missing or empty entry is a section
/// the player can never use, and a source two mining sections share deploys
/// both on one press. The spawn refuses the same ship.
fn check_player_mining_bindings(
    scenario: &str,
    catalog: &Catalog,
    ship: &str,
    design: &ShipDesignSource,
    controller: &SpaceshipController,
    issues: &mut Vec<LintIssue>,
) {
    let SpaceshipController::Player(player) = controller else {
        return;
    };
    // An unresolvable design is already an error where the design is linted;
    // saying so twice from here would only add noise.
    let design = match design {
        ShipDesignSource::Inline(design) => design,
        ShipDesignSource::Prototype { id, .. } => match catalog.ships.get(id) {
            Some(design) => design,
            None => return,
        },
    };
    let mut held: Vec<(&str, InputSource)> = Vec::new();
    for placed in &design.sections {
        let class = match &placed.source {
            SectionSource::Inline(config) => config.kind.class(),
            SectionSource::Prototype { id: proto, .. } => match catalog.sections.get(proto) {
                Some(known) => known.kind.class(),
                None => continue,
            },
        };
        if class != SectionClass::Mining {
            continue;
        }
        let bindings = player
            .input_mapping
            .get(&placed.id)
            .map_or(&[][..], Vec::as_slice);
        if bindings.is_empty() {
            issues.push(LintIssue::error(
                scenario,
                format!(
                    "player ship '{ship}' mining section '{}' has no input_mapping entry",
                    placed.id
                ),
            ));
        }
        for &source in bindings {
            if let Some((other, _)) = held.iter().find(|(_, taken)| *taken == source) {
                issues.push(LintIssue::error(
                    scenario,
                    format!(
                        "player ship '{ship}' mining sections '{other}' and '{}' share {}",
                        placed.id,
                        source.label()
                    ),
                ));
            }
            held.push((placed.id.as_str(), source));
        }
    }
}

fn check_filter(
    filter: &EventFilterConfig,
    scenario: &str,
    satisfiable: &dyn Fn(&str) -> bool,
    declared: &Declared,
    used_vars: &mut HashSet<String>,
    issues: &mut Vec<LintIssue>,
) {
    match filter {
        EventFilterConfig::Entity(config) => {
            for reference in [&config.id, &config.other_id].into_iter().flatten() {
                if reference.parse::<GeneratedBodyId>().is_ok() && !satisfiable(reference) {
                    issues.push(LintIssue::error(
                        scenario,
                        format!(
                            "entity filter names the generated body '{reference}', which \
                             exists only at runtime; filter on `other_type_name` instead"
                        ),
                    ));
                } else if !satisfiable(reference) {
                    issues.push(LintIssue::error(
                        scenario,
                        format!(
                            "entity filter references id '{reference}', which nothing in \
                             this scenario spawns"
                        ),
                    ));
                }
            }
        }
        EventFilterConfig::Expression(config) => {
            collect_condition_vars(&config.0, used_vars);
        }
        EventFilterConfig::Timer(config) => {
            if config.key.trim().is_empty() {
                issues.push(LintIssue::error(
                    scenario,
                    "Timer filter has an empty key".to_string(),
                ));
            } else if !declared.timer_keys.contains(&config.key) {
                issues.push(LintIssue::error(
                    scenario,
                    format!(
                        "Timer filter references timer '{}', which no TimerStart creates",
                        config.key
                    ),
                ));
            }
        }
        EventFilterConfig::ShipOrder(config) => {
            // An unset field matches any completion, which is a legitimate
            // authoring choice - so only a SET key is checked, and only for
            // being a key at all and for naming an order some helm action
            // installs. A filter waiting on an order nothing ever issues can
            // never open, which for a sequence gate is a soft-lock.
            if let Some(order) = &config.order {
                if order.trim().is_empty() {
                    issues.push(LintIssue::error(
                        scenario,
                        "ShipOrder filter has an empty order key".to_string(),
                    ));
                } else if !declared.order_keys.contains(order) {
                    issues.push(LintIssue::error(
                        scenario,
                        format!(
                            "ShipOrder filter waits for order '{order}', which no helm \
                             action in this scenario issues"
                        ),
                    ));
                }
            }
            if let Some(ship) = &config.ship {
                check_target(ship, "ShipOrder filter", scenario, satisfiable, issues);
            }
        }
        EventFilterConfig::Cinematic(config) => {
            // A cinematic filter that names no scene is the one shape that
            // cannot work: both events carry a key, so an empty one matches
            // nothing and the restore handler never runs.
            if config.key.trim().is_empty() {
                issues.push(LintIssue::error(
                    scenario,
                    "Cinematic filter has an empty key".to_string(),
                ));
            } else if !declared.cinematic_keys.contains(&config.key) {
                issues.push(LintIssue::error(
                    scenario,
                    format!(
                        "Cinematic filter waits for scene '{}', which no \
                         Cinematic action in this scenario plays",
                        config.key
                    ),
                ));
            }
        }
        EventFilterConfig::Conditional(config) => match config {
            ConditionalFilterConfig::Not(inner) => {
                check_filter(inner, scenario, satisfiable, declared, used_vars, issues);
            }
            ConditionalFilterConfig::Or(left, right)
            | ConditionalFilterConfig::And(left, right) => {
                check_filter(left, scenario, satisfiable, declared, used_vars, issues);
                check_filter(right, scenario, satisfiable, declared, used_vars, issues);
            }
        },
    }
}

/// One piece of scenario vocabulary that only a generated world can serve.
#[derive(Clone, Copy, PartialEq, Eq)]
enum GeneratedWorldOnlyType {
    /// An event, as a handler's `name` or a step's `until` gate.
    Event(EventConfig),
    /// A scenario query, as a watch or an inline expression factor.
    Query(ScenarioProperty),
    /// An action, in a handler or a step, however deeply nested.
    Action(ActionTag),
}

impl GeneratedWorldOnlyType {
    /// The name an author wrote: an event's or an action's RON tag, a
    /// query's text form.
    fn name(self) -> String {
        match self {
            GeneratedWorldOnlyType::Event(event) => event.name().to_string(),
            GeneratedWorldOnlyType::Query(property) => {
                QueryConfig::Scenario(ScenarioQuery { property }).to_string()
            }
            GeneratedWorldOnlyType::Action(action) => action.name().to_string(),
        }
    }
}

/// Why no job event fires on a `Void` world.
const NO_JOB_BOARD: &str =
    "only a generated world's stations post job boards, so the event can never fire";

/// Why no role goal event fires on a `Void` world.
const NO_ROLE_GOAL: &str =
    "only a generated world starts a role with a goal, so the event can never fire";

/// Why no relation event fires on a `Void` world.
const NO_CIVILIZATION: &str =
    "only a generated world has civilizations, so no relation can move and the event can never fire";

/// Why no sector event fires on a `Void` world.
const NO_SECTOR: &str = "only a generated world has sectors to cross, so the event can never fire";

/// Why the sector query has no value on a `Void` world.
const NO_CURRENT_SECTOR: &str =
    "only a generated world has sectors, so the query never has a value and every read fails";

/// Why `PostJob` is refused on every run on a `Void` world.
const NO_JOB_BOARD_TO_POST_ON: &str =
    "only a generated world's stations post job boards, so the action is refused on every run";

/// Why no ownership event fires in a `Void` world.
const NO_OWNERSHIP: &str =
    "only a generated world runs refurbishment, research, station books and a fleet, so the event never fires";

/// Why `SetRelation` is refused on every run on a `Void` world.
const NO_CIVILIZATION_TO_SET: &str =
    "only a generated world has civilizations, so the action is refused on every run";

/// Everything a `Void` scenario may not name, each with why it can never
/// happen there. The one list [`check_generated_world_only`] reads: an
/// event or a scenario query joins as a row, and an action as a
/// [`GeneratedWorldOnlyType`] variant, its rows and its uses in
/// [`generated_world_only_uses`].
const GENERATED_WORLD_ONLY: &[(GeneratedWorldOnlyType, &str)] = &[
    (
        GeneratedWorldOnlyType::Event(EventConfig::OnJobAccepted),
        NO_JOB_BOARD,
    ),
    (
        GeneratedWorldOnlyType::Event(EventConfig::OnJobDone),
        NO_JOB_BOARD,
    ),
    (
        GeneratedWorldOnlyType::Event(EventConfig::OnJobHandedIn),
        NO_JOB_BOARD,
    ),
    (
        GeneratedWorldOnlyType::Event(EventConfig::OnJobDropped),
        NO_JOB_BOARD,
    ),
    (
        GeneratedWorldOnlyType::Event(EventConfig::OnGoalStepDone),
        NO_ROLE_GOAL,
    ),
    (
        GeneratedWorldOnlyType::Event(EventConfig::OnGoalStepHandedIn),
        NO_ROLE_GOAL,
    ),
    (
        GeneratedWorldOnlyType::Event(EventConfig::OnRelationChanged),
        NO_CIVILIZATION,
    ),
    (
        GeneratedWorldOnlyType::Event(EventConfig::OnSectorEntered),
        NO_SECTOR,
    ),
    (
        GeneratedWorldOnlyType::Event(EventConfig::OnRefurbished),
        NO_OWNERSHIP,
    ),
    (
        GeneratedWorldOnlyType::Event(EventConfig::OnResearched),
        NO_OWNERSHIP,
    ),
    (
        GeneratedWorldOnlyType::Event(EventConfig::OnStationOrder),
        NO_OWNERSHIP,
    ),
    (
        GeneratedWorldOnlyType::Event(EventConfig::OnFleetOrder),
        NO_OWNERSHIP,
    ),
    (
        GeneratedWorldOnlyType::Query(ScenarioProperty::Sector),
        NO_CURRENT_SECTOR,
    ),
    (
        GeneratedWorldOnlyType::Action(ActionTag::SetRelation),
        NO_CIVILIZATION_TO_SET,
    ),
    (
        GeneratedWorldOnlyType::Action(ActionTag::PostJob),
        NO_JOB_BOARD_TO_POST_ON,
    ),
];

/// Every use a scenario makes of vocabulary [`GENERATED_WORLD_ONLY`] could
/// list: each handler's event and each step gate's, each action, however
/// deeply nested, and each scenario query a watch or an expression reads.
fn generated_world_only_uses(scenario: &ScenarioConfig) -> Vec<GeneratedWorldOnlyType> {
    let mut uses = Vec::new();
    let watched = scenario.watches.iter().map(|watch| &watch.query);
    for query in watched.chain(scenario.inline_queries()) {
        if let QueryConfig::Scenario(query) = query {
            uses.push(GeneratedWorldOnlyType::Query(query.property));
        }
    }
    for event in &scenario.events {
        uses.push(GeneratedWorldOnlyType::Event(event.name));
        for action in &event.actions {
            action.walk(&mut |action| {
                uses.push(GeneratedWorldOnlyType::Action(action.tag()));
                let Some((_, steps)) = action.step_chain() else {
                    return;
                };
                for gate in steps.iter().filter_map(|step| step.until.as_ref()) {
                    uses.push(GeneratedWorldOnlyType::Event(gate.name));
                }
            });
        }
    }
    uses
}

/// Refuse a `Void` scenario that names vocabulary only a generated world
/// serves. An Error, not a warning: the handler could never run, and a beat
/// that waits on it would wait for good. One issue per name, however many
/// times the scenario uses it.
fn check_generated_world_only(scenario: &ScenarioConfig, id: &str, issues: &mut Vec<LintIssue>) {
    if scenario.world.is_generated() {
        return;
    }
    let uses = generated_world_only_uses(scenario);
    for (vocabulary, reason) in GENERATED_WORLD_ONLY {
        if uses.contains(vocabulary) {
            issues.push(LintIssue::error(
                id,
                format!(
                    "`{}` on a `Void` world: {reason} - give the scenario `world: \
                     Generated(..)` or remove it",
                    vocabulary.name()
                ),
            ));
        }
    }
}

/// What `event.<field>` can read where an expression stands.
#[derive(Clone, Copy)]
enum PayloadScopeType {
    /// The payload of this event. A handler's filters and its own actions
    /// read the handler's event; a step's `until` filters read the gate's.
    Event(EventConfig),
    /// The actions of a `Sequence` or `Cinematic` step.
    /// `advance_scenario_sequences` runs them with an empty payload, on a
    /// later frame than the event that started the chain.
    Step,
}

/// Hold every `event.<field>` under one handler against the payload that
/// reaches it. An unknown field and a read with no payload are both errors:
/// at runtime either one fails the expression, which a filter answers by
/// never passing and an action by not running.
fn check_payload_reads(event: &ScenarioEventConfig, scenario: &str, issues: &mut Vec<LintIssue>) {
    let scope = PayloadScopeType::Event(event.name);
    for filter in &event.filters {
        check_filter_payload_reads(filter, scope, scenario, issues);
    }
    for action in &event.actions {
        check_action_payload_reads(action, scope, scenario, issues);
    }
}

fn check_action_payload_reads(
    action: &EventActionConfig,
    scope: PayloadScopeType,
    scenario: &str,
    issues: &mut Vec<LintIssue>,
) {
    let mut fields = Vec::new();
    match action {
        EventActionConfig::VariableSet(config) => {
            collect_expression_event_fields(&config.expression, &mut fields);
        }
        EventActionConfig::TimerStart(config) => {
            collect_expression_event_fields(&config.seconds, &mut fields);
        }
        _ => {}
    }
    check_payload_fields(&fields, action.tag().label(), scope, scenario, issues);
    match action {
        EventActionConfig::SetRelation(config) => {
            check_binding_payload("SetRelation", "body", &config.body, scope, scenario, issues);
        }
        EventActionConfig::PostJob(config) => {
            let station = &config.station;
            check_binding_payload("PostJob", "station", station, scope, scenario, issues);
        }
        EventActionConfig::PlaySound(PlaySoundActionConfig {
            at: SoundAtConfig::Body(body),
            ..
        }) => {
            check_binding_payload("PlaySound", "at", body, scope, scenario, issues);
        }
        EventActionConfig::GrantCredits(config) => {
            check_grant_binding(&config.ship, scope, scenario, issues);
        }
        _ => {}
    }

    if let EventActionConfig::PickOne(pick) = action {
        for choice in &pick.choices {
            check_action_payload_reads(choice, scope, scenario, issues);
        }
    }
    let Some((_, steps)) = action.step_chain() else {
        return;
    };
    for step in steps {
        if let Some(gate) = &step.until {
            for filter in &gate.filters {
                check_filter_payload_reads(
                    filter,
                    PayloadScopeType::Event(gate.name),
                    scenario,
                    issues,
                );
            }
        }
        for action in &step.actions {
            check_action_payload_reads(action, PayloadScopeType::Step, scenario, issues);
        }
    }
}

/// A `GrantCredits` binding pays the hull an event's raiser bound, never an
/// id read from the payload, and only the hand-in bridge binds one: to
/// `other_id`, the hull that handed the job in. Any other binding would be
/// refused on every run.
fn check_grant_binding(
    ship: &str,
    scope: PayloadScopeType,
    scenario: &str,
    issues: &mut Vec<LintIssue>,
) {
    if payload_binding(ship).is_none() {
        return;
    }
    let bound = ship == PAYLOAD_OTHER_REFERENCE
        && matches!(scope, PayloadScopeType::Event(EventConfig::OnJobHandedIn));
    if !bound {
        issues.push(LintIssue::error(
            scenario,
            format!(
                "GrantCredits `ship` is '{ship}'; a grant binds only \
                 '{PAYLOAD_OTHER_REFERENCE}' in an OnJobHandedIn handler, the hull that handed the \
                 job in"
            ),
        ));
    }
}

/// Hold a `$id` / `$other_id` reference against the payload that reaches the
/// action. A binding the payload lacks names nothing: at runtime the action
/// is refused on every run.
fn check_binding_payload(
    tag: &str,
    field: &str,
    reference: &str,
    scope: PayloadScopeType,
    scenario: &str,
    issues: &mut Vec<LintIssue>,
) {
    let Some(bound) = payload_binding(reference) else {
        return;
    };
    match scope {
        PayloadScopeType::Step => issues.push(LintIssue::error(
            scenario,
            format!(
                "{tag} `{field}` is '{reference}' inside a Sequence or Cinematic step; a \
                 step's actions run with no event payload, so the binding names nothing - \
                 run the action from the handler"
            ),
        )),
        PayloadScopeType::Event(event) => {
            if event
                .payload_fields()
                .iter()
                .any(|carried| carried == bound)
            {
                return;
            }
            issues.push(LintIssue::error(
                scenario,
                format!(
                    "{tag} `{field}` is '{reference}' under {}, whose payload has no \
                     '{bound}'",
                    event.name()
                ),
            ));
        }
    }
}

fn check_filter_payload_reads(
    filter: &EventFilterConfig,
    scope: PayloadScopeType,
    scenario: &str,
    issues: &mut Vec<LintIssue>,
) {
    match filter {
        EventFilterConfig::Expression(config) => {
            let mut fields = Vec::new();
            collect_condition_event_fields(&config.0, &mut fields);
            check_payload_fields(&fields, "Expression filter", scope, scenario, issues);
        }
        EventFilterConfig::Conditional(ConditionalFilterConfig::Not(inner)) => {
            check_filter_payload_reads(inner, scope, scenario, issues);
        }
        EventFilterConfig::Conditional(
            ConditionalFilterConfig::Or(left, right) | ConditionalFilterConfig::And(left, right),
        ) => {
            check_filter_payload_reads(left, scope, scenario, issues);
            check_filter_payload_reads(right, scope, scenario, issues);
        }
        EventFilterConfig::Entity(_)
        | EventFilterConfig::Timer(_)
        | EventFilterConfig::ShipOrder(_)
        | EventFilterConfig::Cinematic(_) => {}
    }
}

fn check_payload_fields(
    fields: &[&str],
    what: &str,
    scope: PayloadScopeType,
    scenario: &str,
    issues: &mut Vec<LintIssue>,
) {
    for field in fields {
        match scope {
            PayloadScopeType::Step => issues.push(LintIssue::error(
                scenario,
                format!(
                    "`event.{field}` in a {what} inside a Sequence or Cinematic step; a \
                     step's actions run with no event payload - copy the field into a \
                     variable with a VariableSet in the handler and read the variable"
                ),
            )),
            PayloadScopeType::Event(event) => {
                let carried = event.payload_fields();
                if carried.iter().any(|carried| carried == field) {
                    continue;
                }
                let carries = if carried.is_empty() {
                    "it carries no fields".to_string()
                } else {
                    format!("it carries {}", carried.join(", "))
                };
                issues.push(LintIssue::error(
                    scenario,
                    format!(
                        "`event.{field}` in a {what} under {}: the event has no text, \
                         number or boolean field '{field}' ({carries})",
                        event.name()
                    ),
                ));
            }
        }
    }
}

/// One query a watch or an expression reads. A scenario query names nothing;
/// [`check_generated_world_only`] holds the one that needs a generated world.
///
/// An entity query's id must be spawned by this scenario. `credits` and
/// `items` read a purse and a hold, which only a ship and a station have: an
/// id this scenario gives BY NAME to an asteroid or an area is refused. A
/// scattered id (`<prefix><n>`) gets the id check only - nothing static says
/// what the scatter spawned. An `items` read names an item some loaded
/// bundle defines.
fn check_query(
    query: &QueryConfig,
    scenario: &str,
    satisfiable: &dyn Fn(&str) -> bool,
    declared: &Declared,
    catalog: &Catalog,
    issues: &mut Vec<LintIssue>,
) {
    let QueryConfig::Entity(entity) = query else {
        return;
    };
    let id = &entity.filter.id;
    if let EntityProperty::Items(item) = &entity.property {
        if catalog.items.get(item).is_none() {
            issues.push(LintIssue::error(
                scenario,
                format!("`{query}` names the item '{item}', which no loaded bundle defines"),
            ));
        }
    }
    if id.trim().is_empty() {
        return;
    }
    if !satisfiable(id) {
        issues.push(LintIssue::error(
            scenario,
            format!("entity query targets '{id}', but no scenario action can spawn that id"),
        ));
        return;
    }
    let reads_a_ship = match entity.property {
        EntityProperty::Speed | EntityProperty::Spin => false,
        EntityProperty::Credits
        | EntityProperty::Items(_)
        | EntityProperty::Bank
        | EntityProperty::Hull
        | EntityProperty::IncomingTorpedoes
        | EntityProperty::Detection => true,
    };
    if reads_a_ship && names_no_purse_holder(id, declared) {
        issues.push(LintIssue::error(
            scenario,
            format!(
                "`{query}` reads '{id}', which this scenario spawns as neither a ship nor a \
                 station; only those hold credits and items, have a bank and a hull, or \
                 count incoming torpedoes"
            ),
        ));
    }
}

fn collect_condition_vars(node: &VariableConditionNode, vars: &mut HashSet<String>) {
    match node {
        VariableConditionNode::LessThan(left, right)
        | VariableConditionNode::GreaterThan(left, right)
        | VariableConditionNode::Equal(left, right) => {
            collect_expression_vars(left, vars);
            collect_expression_vars(right, vars);
        }
    }
}

fn collect_expression_vars(node: &VariableExpressionNode, vars: &mut HashSet<String>) {
    match node {
        VariableExpressionNode::Add(term, rest) | VariableExpressionNode::Subtract(term, rest) => {
            collect_term_vars(term, vars);
            collect_expression_vars(rest, vars);
        }
        VariableExpressionNode::Term(term) => collect_term_vars(term, vars),
    }
}

fn collect_term_vars(node: &VariableTermNode, vars: &mut HashSet<String>) {
    match node {
        VariableTermNode::Multiply(factor, rest) | VariableTermNode::Divide(factor, rest) => {
            collect_factor_vars(factor, vars);
            collect_term_vars(rest, vars);
        }
        VariableTermNode::Factor(factor) => collect_factor_vars(factor, vars),
    }
}

fn collect_factor_vars(node: &VariableFactorNode, vars: &mut HashSet<String>) {
    match node {
        VariableFactorNode::Parens(inner) => collect_expression_vars(inner, vars),
        VariableFactorNode::Name(name) => {
            vars.insert(name.clone());
        }
        VariableFactorNode::Query(_)
        | VariableFactorNode::Literal(_)
        | VariableFactorNode::Event(_) => {}
    }
}

/// A condition of the shape `<clock> < <not a literal>` (either way round).
///
/// Only the bare `Term(Factor(..))` spelling counts on the clock side, because
/// that is the only shape that reads as a stopwatch; `elapsed * 2 > x` is
/// arithmetic and is somebody else's problem.
fn compares_the_clock_to_a_non_literal(
    filter: &EventFilterConfig,
    clock_watches: &HashSet<&str>,
) -> bool {
    let EventFilterConfig::Expression(config) = filter else {
        return false;
    };
    let (left, right) = match &config.0 {
        VariableConditionNode::LessThan(left, right)
        | VariableConditionNode::GreaterThan(left, right) => (left.as_ref(), right.as_ref()),
        VariableConditionNode::Equal(_, _) => return false,
    };
    let clock_side = |node: &VariableExpressionNode| match node {
        VariableExpressionNode::Term(VariableTermNode::Factor(VariableFactorNode::Name(name))) => {
            clock_watches.contains(name.as_str())
        }
        VariableExpressionNode::Term(VariableTermNode::Factor(VariableFactorNode::Query(
            QueryConfig::Scenario(query),
        ))) => query.property == ScenarioProperty::Elapsed,
        _ => false,
    };
    let literal_side = |node: &VariableExpressionNode| {
        matches!(
            node,
            VariableExpressionNode::Term(VariableTermNode::Factor(VariableFactorNode::Literal(
                VariableLiteral::Number(_)
            )))
        )
    };
    (clock_side(left) && !literal_side(right)) || (clock_side(right) && !literal_side(left))
}

/// How many player-controlled ships the handlers on `trigger` spawn, however
/// deeply nested. A `SpawnStartRole` is always one.
fn player_spawns(scenario: &ScenarioConfig, trigger: EventConfig) -> usize {
    let mut players = 0;
    for action in scenario
        .events
        .iter()
        .filter(|event| event.name == trigger)
        .flat_map(|event| &event.actions)
    {
        action.walk(&mut |action| match action {
            EventActionConfig::SpawnScenarioObject(config) => {
                if let ScenarioObjectKind::Spaceship(ship) = &config.kind {
                    if matches!(ship.controller, SpaceshipController::Player(_)) {
                        players += 1;
                    }
                }
            }
            EventActionConfig::SpawnStartRole(_) => players += 1,
            _ => {}
        });
    }
    players
}

#[cfg(test)]
mod tests {
    use bevy::prelude::*;
    use nova_events::prelude::*;
    use nova_sound::prelude::SoundCategoryType;

    use super::*;
    use crate::lint::{fixtures::*, LintSeverity};

    /// A generated body's id is minted at runtime, so an author cannot name
    /// one: as a marker target, as a spawn id, or in an entity filter. The
    /// marker actions reach one through a payload binding, which no other
    /// reference field may spell.
    #[test]
    fn a_generated_body_id_is_refused_everywhere_an_author_could_write_it() {
        let generated = "sector_n2_0_0_background_rock_3";
        let s = scenario(
            vec![
                EventActionConfig::ObjectiveMarkerAttach(ObjectiveMarkerAttachActionConfig::new(
                    generated, "ROCK",
                )),
                spawn_object(generated),
                EventActionConfig::DespawnScenarioObject(DespawnScenarioObjectActionConfig::new(
                    "$other_id",
                )),
                EventActionConfig::ObjectiveMarkerDetach(ObjectiveMarkerDetachActionConfig::new(
                    "$target",
                )),
            ],
            vec![EventFilterConfig::Entity(EntityFilterConfig {
                id: None,
                type_name: None,
                other_id: Some(generated.to_string()),
                other_type_name: None,
            })],
        );
        let issues = lint_scenario(
            &s,
            &sections(&[]),
            &ships(&[]),
            &stations(&[]),
            &known(&[]),
            &nova_gameplay::test_support::test_items(),
            &GameStyles::default(),
            &asteroids(),
        );
        let messages: Vec<&str> = errors(&issues)
            .iter()
            .map(|issue| issue.message.as_str())
            .collect();
        for expected in [
            "ObjectiveMarkerAttach `target_id` names the generated body \
             'sector_n2_0_0_background_rock_3', which exists only at runtime",
            "object 'sector_n2_0_0_background_rock_3' field 'id' spells a generated body id",
            "DespawnScenarioObject `id` is '$other_id', a payload binding only \
             ObjectiveMarkerAttach, ObjectiveMarkerDetach, SetRelation, PostJob, PlaySound and \
             GrantCredits read",
            "ObjectiveMarkerDetach `target_id` is '$target'; a payload binding is '$id' or \
             '$other_id'",
            "entity filter names the generated body 'sector_n2_0_0_background_rock_3'",
        ] {
            assert!(
                messages.iter().any(|message| message.contains(expected)),
                "expected an error containing {expected:?}, got {messages:#?}"
            );
        }
        assert!(
            !messages
                .iter()
                .any(|message| message.contains("which nothing in this scenario")),
            "a generated id or a binding is refused by name, not as a typo: {messages:#?}"
        );
    }

    /// On a fixed seed the generator places the same bodies on every run, so a
    /// scenario may name one of a cell it lists. A random seed, a cell outside
    /// the extent, and an action that finds only authored bodies still refuse.
    #[test]
    fn a_generated_body_of_a_fixed_cell_may_be_named() {
        let station = "sector_0_0_0_cluster_0_0_0_station_0";
        let refused = |seed: Option<u32>, cell: SectorCoord, actions: Vec<EventActionConfig>| {
            let mut s = scenario(
                actions,
                vec![EventFilterConfig::Entity(EntityFilterConfig {
                    id: Some(station.to_string()),
                    type_name: None,
                    other_id: None,
                    other_type_name: None,
                })],
            );
            s.world = ScenarioWorldType::Generated(GeneratedWorldConfig {
                loot_table: None,
                seed,
                bounds: None,
                extent: WorldExtentType::Sectors(vec![cell]),
                interface: InterfaceFeatureType::ALL.to_vec(),
            });
            lint_scenario(
                &s,
                &sections(&[]),
                &ships(&[]),
                &stations(&[]),
                &known(&[]),
                &nova_gameplay::test_support::test_items(),
                &GameStyles::default(),
                &asteroids(),
            )
            .iter()
            .filter(|issue| issue.message.contains("names the generated body"))
            .count()
        };
        let marker = || {
            vec![EventActionConfig::ObjectiveMarkerAttach(
                ObjectiveMarkerAttachActionConfig::new(station, "STATION"),
            )]
        };
        let home = SectorCoord::new(0, 0, 0);
        assert_eq!(refused(Some(7), home, marker()), 0);
        assert_eq!(refused(None, home, marker()), 2);
        assert_eq!(refused(Some(7), SectorCoord::new(1, 0, 0), marker()), 2);
        let despawn = vec![EventActionConfig::DespawnScenarioObject(
            DespawnScenarioObjectActionConfig::new(station),
        )];
        assert_eq!(refused(Some(7), home, despawn), 1);
    }

    /// A docked start names a station of a listed cell on a fixed seed. Another
    /// cell, a random seed, an authored world and another kind of body refuse.
    #[test]
    fn a_docked_start_names_a_station_of_a_fixed_cell() {
        let home = SectorCoord::new(0, 6, -6);
        let errors_of = |station: GeneratedBodyId, world: ScenarioWorldType| {
            let mut s = scenario(
                vec![EventActionConfig::SpawnScenarioObject(
                    ScenarioObjectConfig {
                        base: BaseScenarioObjectConfig {
                            id: "tug".to_string(),
                            name: "tug".to_string(),
                            position: Meters3::ZERO,
                            rotation: Quat::IDENTITY,
                        },
                        kind: ScenarioObjectKind::Spaceship(SpaceshipConfig {
                            controller: SpaceshipController::Player(PlayerControllerConfig {
                                docked_at: Some(station),
                                ..default()
                            }),
                            ..default()
                        }),
                    },
                )],
                vec![],
            );
            s.world = world;
            let issues = lint_scenario(
                &s,
                &sections(&[]),
                &ships(&[]),
                &stations(&[]),
                &known(&[]),
                &nova_gameplay::test_support::test_items(),
                &GameStyles::default(),
                &asteroids(),
            );
            errors(&issues)
                .iter()
                .filter(|issue| issue.message.contains("`docked_at`"))
                .map(|issue| issue.message.clone())
                .collect::<Vec<_>>()
        };
        let generated = |seed: Option<u32>| {
            ScenarioWorldType::Generated(GeneratedWorldConfig {
                loot_table: None,
                seed,
                bounds: None,
                extent: WorldExtentType::Sectors(vec![home]),
                interface: InterfaceFeatureType::ALL.to_vec(),
            })
        };
        let station = |cell| GeneratedBodyId::new(cell, "cluster_0_4_n4_station", 0);
        assert_eq!(errors_of(station(home), generated(Some(34))), [""; 0]);

        let no_cell = |cell: &str| {
            [format!(
                "player ship 'tug' `docked_at` names '{cell}_cluster_0_4_n4_station_0', which is \
                 in no cell this scenario lists for a generated world with a fixed seed"
            )]
        };
        assert_eq!(
            errors_of(station(SectorCoord::new(0, 0, 0)), generated(Some(34))),
            no_cell("sector_0_0_0")
        );
        assert_eq!(
            errors_of(station(home), generated(None)),
            no_cell("sector_0_6_n6")
        );
        assert_eq!(
            errors_of(station(home), scenario(vec![], vec![]).world),
            no_cell("sector_0_6_n6")
        );
        assert_eq!(
            errors_of(
                GeneratedBodyId::new(home, "background_rock", 3),
                generated(Some(34))
            ),
            [
                "player ship 'tug' `docked_at` names 'sector_0_6_n6_background_rock_3', which is \
              not a station"
            ]
        );
    }

    /// The two marker actions may bind their target from the event payload:
    /// `$id` and `$other_id` lint green there with nothing spawned.
    #[test]
    fn marker_actions_accept_a_payload_binding() {
        let s = scenario(
            vec![
                EventActionConfig::ObjectiveMarkerAttach(ObjectiveMarkerAttachActionConfig::new(
                    "$other_id",
                    "CONTACT",
                )),
                EventActionConfig::ObjectiveMarkerDetach(ObjectiveMarkerDetachActionConfig::new(
                    "$id",
                )),
            ],
            vec![],
        );
        let issues = lint_scenario(
            &s,
            &sections(&[]),
            &ships(&[]),
            &stations(&[]),
            &known(&[]),
            &nova_gameplay::test_support::test_items(),
            &GameStyles::default(),
            &asteroids(),
        );
        assert!(
            errors(&issues).is_empty(),
            "a bound marker target is not a dangling reference: {issues:#?}"
        );
    }

    #[test]
    fn timer_keys_and_literal_durations_are_linted() {
        let s = scenario(
            vec![
                EventActionConfig::TimerStart(TimerStartActionConfig {
                    key: String::new(),
                    seconds: VariableExpressionNode::new_term(VariableTermNode::new_factor(
                        VariableFactorNode::new_literal(VariableLiteral::Number(0.0)),
                    )),
                }),
                EventActionConfig::TimerCancel(TimerCancelActionConfig { key: String::new() }),
            ],
            vec![EventFilterConfig::Timer(TimerFilterConfig {
                key: String::new(),
            })],
        );
        let issues = lint_scenario(
            &s,
            &sections(&[]),
            &ships(&[]),
            &stations(&[]),
            &known(&[]),
            &nova_gameplay::test_support::test_items(),
            &GameStyles::default(),
            &asteroids(),
        );
        assert_eq!(
            issues
                .iter()
                .filter(|issue| issue.severity == LintSeverity::Error)
                .count(),
            4,
            "empty start/cancel/filter keys and zero duration each error: {issues:?}"
        );
    }

    #[test]
    fn a_screen_effect_outside_its_bounds_refuses_the_scenario() {
        let refused = |pulses: u32| {
            let s = scenario(
                vec![EventActionConfig::ScreenEffect(ScreenEffectActionConfig {
                    effect: ScreenEffectType::Alert,
                    color: Color::srgb(1.0, 0.1, 0.08),
                    intensity: 0.8,
                    seconds: 4.0,
                    pulses,
                    sound: None,
                })],
                Vec::new(),
            );
            lint_scenario(
                &s,
                &sections(&[]),
                &ships(&[]),
                &stations(&[]),
                &known(&[]),
                &nova_gameplay::test_support::test_items(),
                &GameStyles::default(),
                &asteroids(),
            )
            .iter()
            .any(|issue| {
                issue.severity == LintSeverity::Error && issue.message.contains("ScreenEffect")
            })
        };
        assert!(!refused(4));
        assert!(refused(40), "a strobe");
    }

    fn pick_issues(actions: Vec<EventActionConfig>) -> Vec<LintIssue> {
        lint_scenario(
            &scenario(actions, Vec::new()),
            &sections(&[]),
            &ships(&[]),
            &stations(&[]),
            &known(&[]),
            &nova_gameplay::test_support::test_items(),
            &GameStyles::default(),
            &asteroids(),
        )
    }

    #[test]
    fn a_ribbon_action_accepts_hide_and_refuses_unknown_or_repeated_keys() {
        let errors = |keys: &[&str]| {
            pick_issues(vec![EventActionConfig::SetRibbonKeys(
                SetRibbonKeysActionConfig {
                    keys: keys.iter().map(|key| (*key).to_string()).collect(),
                },
            )])
            .into_iter()
            .filter(|issue| {
                issue.severity == LintSeverity::Error && issue.message.contains("SetRibbonKeys")
            })
            .count()
        };
        assert_eq!(errors(&[]), 0);
        assert_eq!(errors(&["RCS", "DOCK"]), 0);
        assert_eq!(errors(&["WARP"]), 1);
        assert_eq!(errors(&["DOCK", "DOCK"]), 1);
    }

    #[test]
    fn a_pick_is_refused_empty_and_for_a_fault_in_any_choice() {
        let pick = |choices| EventActionConfig::PickOne(PickOneActionConfig { choices });
        let refused = |choices, needle: &str| {
            pick_issues(vec![pick(choices)]).iter().any(|issue| {
                issue.severity == LintSeverity::Error && issue.message.contains(needle)
            })
        };
        let empty_sequence = || {
            EventActionConfig::Sequence(SequenceActionConfig {
                key: "run".to_string(),
                steps: Vec::new(),
            })
        };
        assert!(refused(Vec::new(), "PickOne has no choices"));
        assert!(refused(vec![pick(Vec::new())], "PickOne has no choices"));
        assert!(refused(vec![empty_sequence()], "'run' has no steps"));
    }

    /// Two choices never run together, so they may say a line each and spawn
    /// one id each. An action beside the pick runs with every choice.
    #[test]
    fn the_choices_of_a_pick_are_judged_one_at_a_time() {
        let line = |text: &str| {
            EventActionConfig::NarrativeCue(NarrativeCueActionConfig {
                objective: None,
                speaker: "WICK".to_string(),
                text: text.to_string(),
                hint: None,
                dwell: None,
                icon: None,
            })
        };
        let area = || {
            EventActionConfig::CreateScenarioArea(ScenarioAreaConfig {
                id: "zone".to_string(),
                name: "zone".to_string(),
                position: Meters3::ZERO,
                rotation: Quat::IDENTITY,
                radius: Meters(100.0),
            })
        };
        let pick = |choices| EventActionConfig::PickOne(PickOneActionConfig { choices });
        let says = |actions, needle: &str| {
            pick_issues(actions)
                .iter()
                .any(|issue| issue.message.contains(needle))
        };

        let lines = || pick(vec![line("a"), line("b"), line("c")]);
        assert!(!says(vec![lines()], "NarrativeCues in one handler"));
        assert!(says(
            vec![line("first"), lines()],
            "2 NarrativeCues in one handler"
        ));

        let areas = || pick(vec![area(), area()]);
        assert!(!says(vec![areas()], "duplicate spawned object id"));
        assert!(says(vec![area(), areas()], "duplicate spawned object id"));
    }

    /// A title card expires on its own age and nothing takes it down, so the
    /// hold is the whole card. `0.0` posts one that is gone the frame it
    /// arrives; `NaN` compares false against every age, so the card outlives
    /// the scene, the scenario and the menu behind it.
    #[test]
    fn a_title_card_must_hold_for_a_positive_finite_time() {
        let card = |seconds: f32| CinematicTitleActionConfig {
            corner: ScreenCornerConfig::TopLeft,
            location: "Meridian".to_string(),
            date: "2481.114".to_string(),
            note: String::new(),
            seconds,
        };
        for seconds in [0.0, -2.0, f32::NAN, f32::INFINITY] {
            let s = scenario(
                vec![EventActionConfig::CinematicTitle(card(seconds))],
                Vec::new(),
            );
            let issues = lint_scenario(
                &s,
                &sections(&[]),
                &ships(&[]),
                &stations(&[]),
                &known(&[]),
                &nova_gameplay::test_support::test_items(),
                &GameStyles::default(),
                &asteroids(),
            );
            assert!(
                issues.iter().any(|issue| {
                    issue.severity == LintSeverity::Error
                        && issue.message.contains("CinematicTitle 'Meridian'")
                }),
                "a {seconds} hold must refuse the scenario: {issues:?}"
            );
        }

        let s = scenario(
            vec![EventActionConfig::CinematicTitle(card(8.0))],
            Vec::new(),
        );
        let issues = lint_scenario(
            &s,
            &sections(&[]),
            &ships(&[]),
            &stations(&[]),
            &known(&[]),
            &nova_gameplay::test_support::test_items(),
            &GameStyles::default(),
            &asteroids(),
        );
        assert!(
            !issues
                .iter()
                .any(|issue| issue.message.contains("CinematicTitle")),
            "an ordinary hold is clean: {issues:?}"
        );
    }

    #[test]
    fn timer_references_must_match_a_started_key() {
        let s = scenario(
            vec![
                EventActionConfig::TimerStart(TimerStartActionConfig {
                    key: "orbit_hold".to_string(),
                    seconds: VariableExpressionNode::new_term(VariableTermNode::new_factor(
                        VariableFactorNode::new_literal(VariableLiteral::Number(8.0)),
                    )),
                }),
                EventActionConfig::TimerCancel(TimerCancelActionConfig {
                    key: "oribt_hold".to_string(),
                }),
            ],
            vec![EventFilterConfig::Timer(TimerFilterConfig {
                key: "oribt_hold".to_string(),
            })],
        );
        let issues = lint_scenario(
            &s,
            &sections(&[]),
            &ships(&[]),
            &stations(&[]),
            &known(&[]),
            &nova_gameplay::test_support::test_items(),
            &GameStyles::default(),
            &asteroids(),
        );
        assert!(
            issues.iter().any(|issue| {
                issue.severity == LintSeverity::Error
                    && issue.message.contains("Timer filter")
                    && issue.message.contains("oribt_hold")
            }),
            "a timer-filter typo is an impossible event and must error: {issues:?}"
        );
        assert!(
            issues.iter().any(|issue| {
                issue.severity == LintSeverity::Warn
                    && issue.message.contains("TimerCancel")
                    && issue.message.contains("oribt_hold")
            }),
            "cancelling a timer never started in the scenario must warn: {issues:?}"
        );
    }

    /// A campaign whose every member resolves lints clean - the baseline the
    /// dangling case diverges from.
    #[test]
    fn campaign_with_known_members_lints_clean() {
        let c = campaign(
            "nova_protocol",
            &["shakedown_run", "broadside", "final_tally"],
        );
        let members = [
            chapter("shakedown_run"),
            chapter("broadside"),
            chapter("final_tally"),
        ];
        let issues = lint_campaign(&c, &registry(&members));
        assert!(
            issues.is_empty(),
            "a campaign naming only real scenarios is clean, got {issues:?}"
        );
    }

    /// A campaign member that no bundle provides is a DANGLING reference: an
    /// Error, so the gate refuses a header row that would launch nothing. Would
    /// pass trivially if lint_campaign did not check membership.
    #[test]
    fn campaign_flags_dangling_member() {
        let c = campaign("nova_protocol", &["shakedown_run", "ghost_chapter"]);
        let members = [chapter("shakedown_run")];
        let issues = lint_campaign(&c, &registry(&members));
        let errors: Vec<_> = issues
            .iter()
            .filter(|i| i.severity == LintSeverity::Error)
            .collect();
        assert_eq!(errors.len(), 1, "exactly the one missing member errors");
        assert!(
            errors[0].message.contains("ghost_chapter"),
            "the finding names the dangling member: {}",
            errors[0].message
        );
    }

    /// A campaign member that names a MENU BACKDROP is an Error. A backdrop is
    /// scenery: it poses its own camera, hands the player no ship, and the
    /// picker renders no row for it - so a header listing one would offer a
    /// chapter nobody can start. Membership never overrides the exclusion.
    #[test]
    fn campaign_flags_a_member_that_is_a_menu_backdrop() {
        let c = campaign("nova_protocol", &["shakedown_run", "menu_weave"]);
        let members = [
            chapter("shakedown_run"),
            with_role("menu_weave", ScenarioRole::Backdrop),
        ];
        let issues = lint_campaign(&c, &registry(&members));
        let errors: Vec<_> = issues
            .iter()
            .filter(|i| i.severity == LintSeverity::Error)
            .collect();
        assert_eq!(errors.len(), 1, "exactly the backdrop member errors");
        assert!(
            errors[0].message.contains("menu_weave") && errors[0].message.contains("menu backdrop"),
            "the finding names the member and why: {}",
            errors[0].message
        );
    }

    /// The same exclusion for a lesson's practice range: it belongs to that
    /// lesson's Practice action, so a campaign listing one would offer a
    /// chapter the picker renders no row for.
    #[test]
    fn campaign_flags_a_member_that_is_a_lesson_range() {
        let c = campaign("nova_protocol", &["shakedown_run", "drill_stop"]);
        let members = [
            chapter("shakedown_run"),
            with_role("drill_stop", ScenarioRole::Lesson),
        ];
        let issues = lint_campaign(&c, &registry(&members));
        let errors: Vec<_> = issues
            .iter()
            .filter(|i| i.severity == LintSeverity::Error)
            .collect();
        assert_eq!(errors.len(), 1, "exactly the lesson-range member errors");
        assert!(
            errors[0].message.contains("drill_stop")
                && errors[0].message.contains("lesson practice range"),
            "the finding names the member and why: {}",
            errors[0].message
        );
    }

    /// A generated world with no fixed seed takes its seed from New Game. A
    /// campaign cannot supply one, so listing it is an Error; a fixed-seed
    /// generated chapter is a picker row and a legal member.
    #[test]
    fn campaign_flags_a_member_that_needs_the_new_game_session() {
        let c = campaign("nova_protocol", &["open_world", "bounded_run"]);
        let members = [
            with_world("open_world", generated(None)),
            with_world("bounded_run", generated(Some(42))),
        ];
        let issues = lint_campaign(&c, &registry(&members));
        let errors: Vec<_> = issues
            .iter()
            .filter(|i| i.severity == LintSeverity::Error)
            .collect();
        assert_eq!(errors.len(), 1, "exactly the session-seeded member errors");
        assert!(
            errors[0].message.contains("open_world") && errors[0].message.contains("New Game"),
            "the finding names the member and why: {}",
            errors[0].message
        );
    }

    /// A member listed twice is a Warn (authoring slip), not an Error - the
    /// campaign still lists.
    #[test]
    fn campaign_warns_on_duplicate_member() {
        let c = campaign("nova_protocol", &["shakedown_run", "shakedown_run"]);
        let members = [chapter("shakedown_run")];
        let issues = lint_campaign(&c, &registry(&members));
        assert!(
            issues
                .iter()
                .any(|i| i.severity == LintSeverity::Warn && i.message.contains("more than once")),
            "a duplicate member warns, got {issues:?}"
        );
        assert!(
            !issues.iter().any(|i| i.severity == LintSeverity::Error),
            "a duplicate of a KNOWN member is not an error, got {issues:?}"
        );
    }
    /// A well-formed scenario yields ZERO issues (the clean baseline every
    /// would-it-fail case below diverges from).
    #[test]
    fn clean_scenario_lints_clean() {
        let s = scenario(
            vec![
                spawn_ship("player", "known_proto"),
                spawn_object("gate_1"),
                EventActionConfig::VariableSet(VariableSetActionConfig {
                    key: "act".to_string(),
                    expression: VariableExpressionNode::new_term(VariableTermNode::new_factor(
                        VariableFactorNode::new_literal(VariableLiteral::Number(1.0)),
                    )),
                }),
                EventActionConfig::NextScenario(NextScenarioActionConfig {
                    scenario_id: "next_chapter".to_string(),
                    linger: true,
                    delay: None,
                }),
            ],
            vec![
                EventFilterConfig::Entity(EntityFilterConfig {
                    id: Some("gate_1".to_string()),
                    other_id: Some("player".to_string()),
                    ..Default::default()
                }),
                EventFilterConfig::Expression(ExpressionFilterConfig(
                    VariableConditionNode::new_equals(
                        VariableExpressionNode::new_term(VariableTermNode::new_factor(
                            VariableFactorNode::new_name("act"),
                        )),
                        VariableExpressionNode::new_term(VariableTermNode::new_factor(
                            VariableFactorNode::new_literal(VariableLiteral::Number(1.0)),
                        )),
                    ),
                )),
            ],
        );
        let issues = lint_scenario(
            &s,
            &sections(&["known_proto"]),
            &ships(&[]),
            &stations(&[]),
            &known(&["test_scenario", "next_chapter"]),
            &nova_gameplay::test_support::test_items(),
            &GameStyles::default(),
            &asteroids(),
        );
        assert!(issues.is_empty(), "clean scenario flagged: {issues:?}");
    }

    #[test]
    fn dangling_next_scenario_is_an_error() {
        let s = scenario(
            vec![EventActionConfig::NextScenario(NextScenarioActionConfig {
                scenario_id: "gone".to_string(),
                linger: true,
                delay: None,
            })],
            vec![],
        );
        let issues = lint_scenario(
            &s,
            &sections(&[]),
            &ships(&[]),
            &stations(&[]),
            &known(&["test_scenario"]),
            &nova_gameplay::test_support::test_items(),
            &GameStyles::default(),
            &asteroids(),
        );
        let errs = errors(&issues);
        assert_eq!(errs.len(), 1, "{issues:?}");
        assert!(errs[0].message.contains("gone"));
    }

    /// The proof that the attribute, not an arm, is the table. Neither ammo
    /// action is named anywhere under `lint/`, and both name a ship: while the
    /// lint kept its own list they fell through its catch-all, so a typo'd id
    /// linted green, the editor sandbox dropped the handler, and the game
    /// logged `no scoped ship with id '...'` and did nothing. Three answers to
    /// one dangling id.
    #[test]
    fn an_ammo_action_naming_a_ship_nothing_spawns_is_an_error() {
        let s = scenario(
            vec![
                EventActionConfig::SetInfiniteAmmo(SetInfiniteAmmoActionConfig {
                    id: "ghost".to_string(),
                    enabled: true,
                }),
                EventActionConfig::RefillAmmo(RefillAmmoActionConfig {
                    id: "ghost".to_string(),
                    section: None,
                }),
            ],
            vec![],
        );
        let issues = lint_scenario(
            &s,
            &sections(&[]),
            &ships(&[]),
            &stations(&[]),
            &known(&["test_scenario"]),
            &nova_gameplay::test_support::test_items(),
            &GameStyles::default(),
            &asteroids(),
        );
        let errs = errors(&issues);
        assert_eq!(errs.len(), 2, "{issues:?}");
        assert!(errs[0].message.contains("SetInfiniteAmmo"));
        assert!(errs[1].message.contains("RefillAmmo"));
        assert!(errs.iter().all(|e| e.message.contains("ghost")));
    }

    /// A shot names TWO scoped ids and they fail differently: a bad `anchor`
    /// poses nothing, while a bad `look_at` silently falls back to the anchor
    /// and frames the wrong thing. The second is authored on an enum VARIANT,
    /// the shape a walk over struct fields alone would step past, so the
    /// finding has to name the field the author wrote and not just the action.
    #[test]
    fn a_camera_shot_reports_its_anchor_and_its_look_at_by_field() {
        let s = scenario(
            vec![EventActionConfig::SetCameraAnchor(
                SetCameraAnchorActionConfig {
                    anchor: "ghost_anchor".to_string(),
                    offset: Meters3::new(0.0, 40.0, 120.0),
                    frame: CameraOffsetFrame::Local,
                    look_at: CameraLookAtConfig::Object("ghost_mark".to_string()),
                    blend: None,
                },
            )],
            vec![],
        );
        let issues = lint_scenario(
            &s,
            &sections(&[]),
            &ships(&[]),
            &stations(&[]),
            &known(&["test_scenario"]),
            &nova_gameplay::test_support::test_items(),
            &GameStyles::default(),
            &asteroids(),
        );
        let errs = errors(&issues);
        assert_eq!(errs.len(), 2, "{issues:?}");
        assert!(errs[0].message.contains("`anchor`"));
        assert!(errs[0].message.contains("ghost_anchor"));
        assert!(errs[1].message.contains("`look_at`"));
        assert!(errs[1].message.contains("ghost_mark"));
    }

    /// SetAllegiance references a ship by id like DespawnScenarioObject does,
    /// so a typo'd id must lint as a dangling target, not silently no-op at
    /// runtime.
    #[test]
    fn dangling_set_allegiance_target_is_an_error() {
        use nova_gameplay::prelude::Allegiance;

        let s = scenario(
            vec![EventActionConfig::SetAllegiance(
                SetAllegianceActionConfig {
                    id: "ghost".to_string(),
                    allegiance: Allegiance::Enemy,
                },
            )],
            vec![],
        );
        let issues = lint_scenario(
            &s,
            &sections(&[]),
            &ships(&[]),
            &stations(&[]),
            &known(&["test_scenario"]),
            &nova_gameplay::test_support::test_items(),
            &GameStyles::default(),
            &asteroids(),
        );
        let errs = errors(&issues);
        assert_eq!(errs.len(), 1, "{issues:?}");
        assert!(errs[0].message.contains("ghost"));
        assert!(errs[0].message.contains("SetAllegiance"));
    }

    /// The `bounds` block spawns its area at load: an `OnExit` on `bounds`
    /// resolves with no `CreateScenarioArea` (clean), no `OnExit` on it is a
    /// sensor with no outcome (Warn), a handler spawning `bounds` doubles the
    /// id (Error), and a void has no `bounds` to read (Error).
    #[test]
    fn a_bounds_block_owns_the_bounds_area_id() {
        let bounded = ScenarioWorldType::Generated(GeneratedWorldConfig {
            loot_table: None,
            seed: Some(1),
            bounds: Some(ScenarioBoundsConfig {
                position: Meters3::ZERO,
                radius: Meters(1_000.0),
            }),
            extent: WorldExtentType::Unbounded,
            interface: InterfaceFeatureType::ALL.to_vec(),
        });
        let player = || {
            spawn_armed_ship(
                "player",
                SpaceshipController::Player(PlayerControllerConfig::default()),
            )
        };
        let exit = ScenarioEventConfig {
            label: None,
            position: None,
            name: EventConfig::OnExit,
            once: Some("once_1".into()),
            filters: vec![EventFilterConfig::Entity(EntityFilterConfig {
                id: Some(BOUNDS_AREA_ID.to_string()),
                other_id: Some("player".to_string()),
                ..default()
            })],
            actions: vec![EventActionConfig::DebugMessage(DebugMessageActionConfig {
                message: "out".to_string(),
            })],
        };
        let lint = |scenario: &ScenarioConfig| {
            lint_scenario(
                scenario,
                &sections(&["hull"]),
                &ships(&[]),
                &stations(&[]),
                &known(&["test_scenario"]),
                &nova_gameplay::test_support::test_items(),
                &GameStyles::default(),
                &asteroids(),
            )
        };

        let mut read = scenario(vec![player()], vec![]);
        read.world = bounded.clone();
        read.events.push(exit.clone());
        let issues = lint(&read);
        assert!(issues.is_empty(), "{issues:?}");

        let mut unread = scenario(vec![player()], vec![]);
        unread.world = bounded.clone();
        let issues = lint(&unread);
        assert!(errors(&issues).is_empty(), "{issues:?}");
        assert!(
            issues
                .iter()
                .any(|issue| issue.severity == LintSeverity::Warn
                    && issue
                        .message
                        .contains("no OnExit handler filters on area 'bounds'")),
            "{issues:?}"
        );

        let mut doubled = scenario(
            vec![
                player(),
                EventActionConfig::CreateScenarioArea(ScenarioAreaConfig {
                    id: BOUNDS_AREA_ID.to_string(),
                    name: "Again".to_string(),
                    position: Meters3::ZERO,
                    rotation: Quat::IDENTITY,
                    radius: Meters(10.0),
                }),
            ],
            vec![],
        );
        doubled.world = bounded;
        doubled.events.push(exit.clone());
        let issues = lint(&doubled);
        let errs = errors(&issues);
        assert_eq!(errs.len(), 1, "{issues:?}");
        assert!(
            errs[0].message.contains("already spawns at load"),
            "{errs:?}"
        );

        let mut void = scenario(vec![player()], vec![]);
        void.events.push(exit);
        let issues = lint(&void);
        assert!(
            errors(&issues)
                .iter()
                .any(|issue| issue.message.contains("references id 'bounds'")),
            "{issues:?}"
        );
    }

    /// The findings `lint_scenario` gives a one-player scenario on a
    /// generated world of `seed` and `extent`, with a 1 km `bounds` its
    /// `OnExit` reads when `bounded`.
    fn extent_findings(
        seed: Option<u32>,
        extent: WorldExtentType,
        bounded: bool,
    ) -> Vec<(LintSeverity, String)> {
        let player = spawn_armed_ship(
            "player",
            SpaceshipController::Player(PlayerControllerConfig::default()),
        );
        let mut config = scenario(vec![player], vec![]);
        config.world = ScenarioWorldType::Generated(GeneratedWorldConfig {
            loot_table: None,
            seed,
            bounds: bounded.then_some(ScenarioBoundsConfig {
                position: Meters3::ZERO,
                radius: Meters(1_000.0),
            }),
            extent,
            interface: InterfaceFeatureType::ALL.to_vec(),
        });
        if bounded {
            config.events.push(ScenarioEventConfig {
                label: None,
                position: None,
                name: EventConfig::OnExit,
                once: Some("once_2".into()),
                filters: vec![EventFilterConfig::Entity(EntityFilterConfig {
                    id: Some(BOUNDS_AREA_ID.to_string()),
                    other_id: Some("player".to_string()),
                    ..default()
                })],
                actions: vec![EventActionConfig::DebugMessage(DebugMessageActionConfig {
                    message: "out".to_string(),
                })],
            });
        }
        lint_scenario(
            &config,
            &sections(&["hull"]),
            &ships(&[]),
            &stations(&[]),
            &known(&["test_scenario"]),
            &nova_gameplay::test_support::test_items(),
            &GameStyles::default(),
            &asteroids(),
        )
        .into_iter()
        .map(|issue| (issue.severity, issue.message))
        .collect()
    }

    /// One listed cell with a fixed seed and bounds is clean, and so is the
    /// unbounded world.
    #[test]
    fn a_one_sector_world_with_a_fixed_seed_and_bounds_is_clean() {
        let one = WorldExtentType::Sectors(vec![SectorCoord::ORIGIN]);
        assert_eq!(extent_findings(Some(1), one, true), []);
        assert_eq!(
            extent_findings(Some(1), WorldExtentType::Unbounded, false),
            []
        );
    }

    #[test]
    fn an_extent_that_lists_no_cell_is_an_error() {
        assert_eq!(
            extent_findings(Some(1), WorldExtentType::Sectors(vec![]), true),
            [(
                LintSeverity::Error,
                "`extent: Sectors([])` lists no cell; list at least one, or author `Unbounded`"
                    .to_string()
            )]
        );
    }

    #[test]
    fn an_extent_that_lists_a_cell_twice_is_an_error() {
        let twice = WorldExtentType::Sectors(vec![
            SectorCoord::ORIGIN,
            SectorCoord::new(1, 0, 0),
            SectorCoord::ORIGIN,
        ]);
        assert_eq!(
            extent_findings(Some(1), twice, true),
            [(
                LintSeverity::Error,
                "`extent` lists the cell (0, 0, 0) twice".to_string()
            )]
        );
    }

    /// Cells that meet at an edge or a corner share no face, so the cell
    /// between them would be a hole of empty space inside the world.
    #[test]
    fn extent_cells_not_joined_face_to_face_are_an_error() {
        let corner = WorldExtentType::Sectors(vec![
            SectorCoord::ORIGIN,
            SectorCoord::new(1, 0, 0),
            SectorCoord::new(2, 1, 0),
        ]);
        assert_eq!(
            extent_findings(Some(1), corner, true),
            [(
                LintSeverity::Error,
                "`extent` cell (2, 1, 0) is not joined face to face to the first cell; a gap \
                 streams empty inside the world"
                    .to_string()
            )]
        );
        let row = WorldExtentType::Sectors(vec![
            SectorCoord::new(1, 0, 0),
            SectorCoord::new(-1, 0, 0),
            SectorCoord::ORIGIN,
        ]);
        assert_eq!(extent_findings(Some(1), row, true), []);
    }

    /// Only the open world saves, and it is unbounded: a bounded world on
    /// the session's seed would be a second New Game.
    #[test]
    fn a_bounded_world_with_no_fixed_seed_is_an_error() {
        let one = WorldExtentType::Sectors(vec![SectorCoord::ORIGIN]);
        assert!(extent_findings(None, one, true).contains(&(
            LintSeverity::Error,
            "`world: Generated((seed: None))` with `extent: Sectors(..)`; only the open \
                 world saves, and it is `Unbounded` - give a bounded world a fixed seed"
                .to_string()
        )),);
    }

    #[test]
    fn a_bounded_world_with_no_bounds_is_a_warning() {
        let one = WorldExtentType::Sectors(vec![SectorCoord::ORIGIN]);
        assert_eq!(
            extent_findings(Some(1), one, false),
            [(
                LintSeverity::Warn,
                "`extent: Sectors(..)` with no `bounds`; the player can fly on past the \
                 extent into empty space and nothing happens"
                    .to_string()
            )]
        );
    }

    /// A generated world streams around the one player ship its `OnStart`
    /// spawns: none would play as a void, two would refuse to arm. An Error
    /// either way; a void owes no player.
    #[test]
    fn a_generated_world_must_spawn_exactly_one_player_at_start() {
        let player = || {
            spawn_armed_ship(
                "player",
                SpaceshipController::Player(PlayerControllerConfig::default()),
            )
        };
        let lint = |scenario: &ScenarioConfig| {
            lint_scenario(
                scenario,
                &sections(&["hull"]),
                &ships(&[]),
                &stations(&[]),
                &known(&["test_scenario"]),
                &nova_gameplay::test_support::test_items(),
                &GameStyles::default(),
                &asteroids(),
            )
        };

        let mut none = scenario(vec![spawn_ship("escort", "hull")], vec![]);
        none.world = generated(Some(1));
        let issues = lint(&none);
        let errs = errors(&issues);
        assert_eq!(errs.len(), 1, "{issues:?}");
        assert!(errs[0].message.contains("spawns 0 player ships in OnStart"));

        let mut two = scenario(vec![player(), player()], vec![]);
        two.world = generated(None);
        two.events.push(on_resume(vec![player()]));
        let issues = lint(&two);
        assert!(
            errors(&issues)
                .iter()
                .any(|issue| issue.message.contains("spawns 2 player ships in OnStart")),
            "{issues:?}"
        );

        let mut one = scenario(vec![player()], vec![]);
        one.world = generated(None);
        one.events.push(on_resume(vec![player()]));
        let issues = lint(&one);
        assert!(errors(&issues).is_empty(), "{issues:?}");

        let void = scenario(vec![spawn_ship("escort", "hull")], vec![]);
        let issues = lint(&void);
        assert!(errors(&issues).is_empty(), "{issues:?}");
    }

    /// The typed seed reaches a chapter through New Game and Load only: a
    /// backdrop the menu draws or a range the handbook starts never has a
    /// session, so `seed: None` on either is an Error. A fixed seed is fine.
    #[test]
    fn a_session_seeded_world_on_a_backdrop_or_lesson_is_an_error() {
        let player = || {
            spawn_armed_ship(
                "player",
                SpaceshipController::Player(PlayerControllerConfig::default()),
            )
        };
        let lint = |scenario: &ScenarioConfig| {
            lint_scenario(
                scenario,
                &sections(&["hull"]),
                &ships(&[]),
                &stations(&[]),
                &known(&["test_scenario"]),
                &nova_gameplay::test_support::test_items(),
                &GameStyles::default(),
                &asteroids(),
            )
        };
        let session_seeded = |role: ScenarioRole| {
            let mut config = scenario(vec![player()], vec![]);
            config.role = role;
            config.world = generated(None);
            config.events.push(on_resume(vec![player()]));
            config
        };

        for role in [ScenarioRole::Backdrop, ScenarioRole::Lesson] {
            let issues = lint(&session_seeded(role));
            assert!(
                errors(&issues)
                    .iter()
                    .any(|issue| issue.message.contains("only a chapter started by New Game")),
                "{role:?}: {issues:?}"
            );
        }

        let mut fixed = session_seeded(ScenarioRole::Lesson);
        fixed.world = generated(Some(3));
        let issues = lint(&fixed);
        assert!(
            !errors(&issues)
                .iter()
                .any(|issue| issue.message.contains("only a chapter started by New Game")),
            "{issues:?}"
        );

        let issues = lint(&session_seeded(ScenarioRole::Chapter));
        assert!(errors(&issues).is_empty(), "{issues:?}");
    }

    /// An `OnResume` handler running `actions`, as the open world authors
    /// one.
    fn on_resume(actions: Vec<EventActionConfig>) -> ScenarioEventConfig {
        ScenarioEventConfig {
            label: None,
            position: None,
            name: EventConfig::OnResume,
            once: Some("once_3".into()),
            filters: vec![],
            actions,
        }
    }

    /// The world that saves is the one that resumes: a session-seeded world
    /// without an `OnResume` handler is an Error, as is one whose `OnResume`
    /// spawns other than one player or is not `once`. A world that never
    /// saves gets a Warning for an `OnResume` that never fires.
    #[test]
    fn a_session_seeded_world_must_resume_around_one_player() {
        let player = || {
            spawn_armed_ship(
                "player",
                SpaceshipController::Player(PlayerControllerConfig::default()),
            )
        };
        let lint = |scenario: &ScenarioConfig| {
            lint_scenario(
                scenario,
                &sections(&["hull"]),
                &ships(&[]),
                &stations(&[]),
                &known(&["test_scenario"]),
                &nova_gameplay::test_support::test_items(),
                &GameStyles::default(),
                &asteroids(),
            )
        };

        let mut no_resume = scenario(vec![player()], vec![]);
        no_resume.world = generated(None);
        let issues = lint(&no_resume);
        assert!(
            errors(&issues)
                .iter()
                .any(|issue| issue.message.contains("author an OnResume handler")),
            "{issues:?}"
        );

        let mut no_player = scenario(vec![player()], vec![]);
        no_player.world = generated(None);
        no_player.events.push(on_resume(vec![]));
        let issues = lint(&no_player);
        assert!(
            errors(&issues)
                .iter()
                .any(|issue| issue.message.contains("spawns 0 player ships in OnResume")),
            "{issues:?}"
        );

        let mut fixed = scenario(vec![player()], vec![]);
        fixed.world = generated(Some(3));
        fixed.events.push(on_resume(vec![player()]));
        let issues = lint(&fixed);
        assert!(errors(&issues).is_empty(), "{issues:?}");
        assert!(
            issues
                .iter()
                .any(|issue| issue.severity == LintSeverity::Warn
                    && issue
                        .message
                        .contains("OnResume on a scenario that cannot be saved")),
            "{issues:?}"
        );

        let void = scenario(vec![player()], vec![]);
        let issues = lint(&void);
        assert!(
            !issues
                .iter()
                .any(|issue| issue.message.contains("OnResume")),
            "a void without OnResume says nothing about it: {issues:?}"
        );

        let mut session = scenario(vec![player()], vec![]);
        session.world = generated(None);
        session.events.push(on_resume(vec![player()]));
        let issues = lint(&session);
        assert!(
            issues.is_empty(),
            "one player in OnStart and the same in OnResume is the saving shape, not a \
             duplicate spawner: {issues:?}"
        );

        let mut lingering = scenario(vec![player()], vec![]);
        lingering.world = generated(None);
        lingering.events.push(ScenarioEventConfig {
            once: None,
            ..on_resume(vec![player()])
        });
        let issues = lint(&lingering);
        assert!(
            errors(&issues)
                .iter()
                .any(|issue| issue.message.contains("must be `once`")),
            "an OnResume handler that outlives its Load is an Error: {issues:?}"
        );
    }

    /// A save records a spent `once` handler by its id, so two handlers of a
    /// scenario cannot share one, and the id is a local name.
    #[test]
    fn a_once_handler_id_shared_or_not_a_local_name_is_an_error() {
        let lint = |scenario: &ScenarioConfig| {
            lint_scenario(
                scenario,
                &sections(&["hull"]),
                &ships(&[]),
                &stations(&[]),
                &known(&["test_scenario"]),
                &nova_gameplay::test_support::test_items(),
                &GameStyles::default(),
                &asteroids(),
            )
        };
        let once = |id: &str| ScenarioEventConfig {
            once: Some(id.into()),
            ..scenario(vec![], vec![]).events[0].clone()
        };
        for (ids, expected) in [
            (["wake", "wake"], "two handlers share the `once` id 'wake'"),
            (["wake", "base/wake"], "the `once` id 'base/wake'"),
            (["wake", "1st"], "the `once` id '1st'"),
        ] {
            let mut doubled = scenario(vec![], vec![]);
            doubled.events = ids.iter().map(|id| once(id)).collect();
            let issues = lint(&doubled);
            assert!(
                errors(&issues)
                    .iter()
                    .any(|issue| issue.message.contains(expected)),
                "{ids:?}: {issues:?}"
            );
        }
        let mut distinct = scenario(vec![], vec![]);
        distinct.events = ["wake", "debrief"].iter().map(|id| once(id)).collect();
        assert!(
            !lint(&distinct)
                .iter()
                .any(|issue| issue.message.contains("`once` id")),
            "distinct local ids pass"
        );
    }

    /// The backdrop camera contract: a menu backdrop must pose its own
    /// camera (SetCamera) - the menu never derives a pose. An ERROR so the
    /// draw filters the broken backdrop out of the rotation.
    #[test]
    fn a_backdrop_without_a_camera_pose_is_an_error() {
        let done = || EventActionConfig::BackdropDone(BackdropDoneActionConfig);
        let mut poseless = scenario(vec![done()], vec![]);
        poseless.role = ScenarioRole::Backdrop;
        poseless.world = ScenarioWorldType::void(&[]);
        let issues = lint_scenario(
            &poseless,
            &sections(&[]),
            &ships(&[]),
            &stations(&[]),
            &known(&["test_scenario"]),
            &nova_gameplay::test_support::test_items(),
            &GameStyles::default(),
            &asteroids(),
        );
        let errs = errors(&issues);
        assert_eq!(errs.len(), 1, "{issues:?}");
        assert!(errs[0].message.contains("SetCamera"));

        let mut posed = scenario(
            vec![
                EventActionConfig::SetCamera(SetCameraActionConfig {
                    blend: None,
                    position: Meters3::new(0.0, 900.0, 3_000.0),
                    look_at: Meters3::ZERO,
                }),
                done(),
            ],
            vec![],
        );
        posed.role = ScenarioRole::Backdrop;
        posed.world = ScenarioWorldType::void(&[]);
        let issues = lint_scenario(
            &posed,
            &sections(&[]),
            &ships(&[]),
            &stations(&[]),
            &known(&["test_scenario"]),
            &nova_gameplay::test_support::test_items(),
            &GameStyles::default(),
            &asteroids(),
        );
        assert!(errors(&issues).is_empty(), "{issues:?}");

        // Non-backdrop scenarios owe no camera.
        let plain = scenario(vec![], vec![]);
        let issues = lint_scenario(
            &plain,
            &sections(&[]),
            &ships(&[]),
            &stations(&[]),
            &known(&["test_scenario"]),
            &nova_gameplay::test_support::test_items(),
            &GameStyles::default(),
            &asteroids(),
        );
        assert!(errors(&issues).is_empty(), "{issues:?}");
    }

    /// The rotation contract: a backdrop reports its finished act with
    /// BackdropDone and names no successor, and BackdropDone belongs to
    /// backdrops alone. Each breach is an ERROR, which keeps a broken
    /// backdrop out of the menu draw and a broken chapter from starting.
    #[test]
    fn a_backdrop_must_report_done_and_name_no_successor() {
        let lint = |scenario: &ScenarioConfig| {
            let issues = lint_scenario(
                scenario,
                &sections(&[]),
                &ships(&[]),
                &stations(&[]),
                &known(&["test_scenario"]),
                &nova_gameplay::test_support::test_items(),
                &GameStyles::default(),
                &asteroids(),
            );
            errors(&issues)
                .iter()
                .map(|issue| issue.message.clone())
                .collect::<Vec<_>>()
        };
        let pose = || {
            EventActionConfig::SetCamera(SetCameraActionConfig {
                blend: None,
                position: Meters3::new(0.0, 900.0, 3_000.0),
                look_at: Meters3::ZERO,
            })
        };
        let done = || EventActionConfig::BackdropDone(BackdropDoneActionConfig);
        let backdrop = |actions| {
            let mut backdrop = scenario(actions, vec![]);
            backdrop.role = ScenarioRole::Backdrop;
            backdrop.world = ScenarioWorldType::void(&[]);
            backdrop
        };

        let silent = lint(&backdrop(vec![pose()]));
        assert_eq!(silent.len(), 1, "{silent:?}");
        assert!(silent[0].contains("no BackdropDone"), "{silent:?}");

        // A done report nested in a beat chain counts: lint walks every arm.
        let nested = lint(&backdrop(vec![
            pose(),
            sequence(
                "act",
                vec![SequenceStepConfig {
                    actions: vec![done()],
                    ..Default::default()
                }],
            ),
        ]));
        assert!(nested.is_empty(), "{nested:?}");

        let successor = lint(&backdrop(vec![
            pose(),
            done(),
            EventActionConfig::NextScenario(NextScenarioActionConfig {
                scenario_id: "test_scenario".to_string(),
                linger: false,
                delay: Some(1.0),
            }),
        ]));
        assert_eq!(successor.len(), 1, "{successor:?}");
        assert!(successor[0].contains("NextScenario"), "{successor:?}");

        let chapter = lint(&scenario(vec![done()], vec![]));
        assert_eq!(chapter.len(), 1, "{chapter:?}");
        assert!(chapter[0].contains("BackdropDone outside"), "{chapter:?}");
    }

    /// A helm order on a PLAYER's ship is an authoring error - the controller
    /// is sitting in the same file the action is, and the input layer would
    /// win the fight silently. An AI ship is not: taking an AI hull's helm for
    /// a mission is the point of the shared order family.
    #[test]
    fn a_helm_order_refuses_the_players_ship_unless_control_is_suspended() {
        let refusals = |controller, suspend: bool| {
            let mut actions = vec![spawn_armed_ship("warship", controller)];
            if suspend {
                actions.push(EventActionConfig::SuspendPlayerControl(
                    SuspendPlayerControlActionConfig,
                ));
            }
            actions.push(EventActionConfig::StopShip(StopShipActionConfig {
                order: "halt".to_string(),
                ship: "warship".to_string(),
            }));
            let s = scenario(actions, vec![]);
            let issues = lint_scenario(
                &s,
                &sections(&[]),
                &ships(&[]),
                &stations(&[]),
                &known(&["test_scenario"]),
                &nova_gameplay::test_support::test_items(),
                &GameStyles::default(),
                &asteroids(),
            );
            errors(&issues)
                .into_iter()
                .filter(|issue| issue.message.contains("StopShip"))
                .map(|issue| issue.message.clone())
                .collect::<Vec<_>>()
        };

        let player = || SpaceshipController::Player(PlayerControllerConfig::default());
        let refused = refusals(player(), false);
        assert_eq!(refused.len(), 1, "{refused:?}");
        assert!(refused[0].contains("warship"));
        assert!(
            refusals(player(), true).is_empty(),
            "a cutscene may fly the player's ship"
        );

        assert!(
            refusals(
                SpaceshipController::AI(AIControllerConfig::default()),
                false
            )
            .is_empty(),
            "an AI ship takes a mission"
        );
    }

    /// Stock must fit the resolved design's hold: the armed ship's one hull
    /// section takes 100 kg, so 10 plates or 500 PDC rounds fit and one more
    /// fails lint, to the gram.
    #[test]
    fn inventory_stock_heavier_than_the_hold_fails_lint() {
        use nova_gameplay::{prelude::ItemDesignId, test_support::test_items};
        let overstock = |item: &str, count| {
            let mut spawn = spawn_armed_ship(
                "warship",
                SpaceshipController::AI(AIControllerConfig::default()),
            );
            let EventActionConfig::SpawnScenarioObject(ScenarioObjectConfig {
                kind: ScenarioObjectKind::Spaceship(ship),
                ..
            }) = &mut spawn
            else {
                unreachable!("spawn_armed_ship spawns a spaceship");
            };
            ship.inventory = nova_gameplay::prelude::ShipInventoryStock::new([(
                ItemDesignId::from(item),
                count,
            )]);
            let s = scenario(vec![spawn], vec![]);
            let issues = lint_scenario(
                &s,
                &sections(&[]),
                &ships(&[]),
                &stations(&[]),
                &known(&["test_scenario"]),
                &test_items(),
                &GameStyles::default(),
                &asteroids(),
            );
            errors(&issues)
                .into_iter()
                .filter(|issue| issue.message.contains("inventory stock"))
                .map(|issue| issue.message.clone())
                .collect::<Vec<_>>()
        };

        assert!(
            overstock("base/HullPlate", 10).is_empty(),
            "100 kg fits a 100 kg hold"
        );
        assert_eq!(
            overstock("base/HullPlate", 11),
            ["ship 'warship': inventory stock of 110 kg exceeds its 100 kg cargo capacity"]
        );
        assert!(overstock("base/PdcRound", 500).is_empty());
        assert_eq!(
            overstock("base/PdcRound", 501),
            ["ship 'warship': inventory stock of 100.2 kg exceeds its 100 kg cargo capacity"]
        );
    }

    /// Stock that names an item the catalog lacks fails lint with the item,
    /// once, and the unknown stock is not weighed against the hold.
    #[test]
    fn a_ship_stocking_an_item_the_catalog_lacks_fails_lint() {
        use nova_gameplay::{
            prelude::{ItemDesignId, ShipInventoryStock},
            test_support::test_items,
        };
        let mut spawn = spawn_armed_ship(
            "warship",
            SpaceshipController::AI(AIControllerConfig::default()),
        );
        let EventActionConfig::SpawnScenarioObject(ScenarioObjectConfig {
            kind: ScenarioObjectKind::Spaceship(ship),
            ..
        }) = &mut spawn
        else {
            unreachable!("spawn_armed_ship spawns a spaceship");
        };
        ship.inventory = ShipInventoryStock::new([
            (ItemDesignId::from("base/HullPlate"), 1),
            (ItemDesignId::from("lost_core"), 50),
        ]);
        let s = scenario(vec![spawn], vec![]);
        let issues = lint_scenario(
            &s,
            &sections(&[]),
            &ships(&[]),
            &stations(&[]),
            &known(&["test_scenario"]),
            &test_items(),
            &GameStyles::default(),
            &asteroids(),
        );
        let messages: Vec<&str> = errors(&issues)
            .into_iter()
            .map(|issue| issue.message.as_str())
            .collect();
        assert_eq!(messages, ["ship 'warship': unknown item 'lost_core'"]);
    }

    /// A forced SHOT is stricter than a helm order and keeps refusing an AI
    /// ship: the shot leaves down whatever line the hull holds, and an AI hull
    /// rewrites its own aim every frame.
    #[test]
    fn a_forced_shot_still_refuses_a_driven_ship() {
        for controller in [
            SpaceshipController::Player(PlayerControllerConfig::default()),
            SpaceshipController::AI(AIControllerConfig::default()),
        ] {
            let s = scenario(
                vec![
                    spawn_armed_ship("warship", controller),
                    EventActionConfig::ForceRailgunFire(ForceRailgunFireActionConfig {
                        ship: "warship".to_string(),
                        section: "spinal".to_string(),
                    }),
                ],
                vec![],
            );
            let issues = lint_scenario(
                &s,
                &sections(&[]),
                &ships(&[]),
                &stations(&[]),
                &known(&["test_scenario"]),
                &nova_gameplay::test_support::test_items(),
                &GameStyles::default(),
                &asteroids(),
            );
            let refusals: Vec<_> = errors(&issues)
                .into_iter()
                .filter(|issue| {
                    issue.message.contains("is player-driven")
                        || issue.message.contains("is AI-driven")
                })
                .collect();
            assert_eq!(refusals.len(), 1, "{issues:?}");
            assert!(refusals[0].message.contains("warship"));
        }
    }

    /// An AI constraint is the mirror: it only means something on a ship that
    /// flies itself, so a `None`-controller actor is refused.
    #[test]
    fn an_ai_constraint_refuses_a_ship_with_no_judgement() {
        let s = scenario(
            vec![
                spawn_armed_ship("hulk", SpaceshipController::None),
                EventActionConfig::SetAIEngageRange(SetAIEngageRangeActionConfig {
                    ship: "hulk".to_string(),
                    range: Some(Meters(1_200.0)),
                }),
            ],
            vec![],
        );
        let issues = lint_scenario(
            &s,
            &sections(&[]),
            &ships(&[]),
            &stations(&[]),
            &known(&["test_scenario"]),
            &nova_gameplay::test_support::test_items(),
            &GameStyles::default(),
            &asteroids(),
        );
        let refusals: Vec<_> = errors(&issues)
            .into_iter()
            .filter(|issue| issue.message.contains("SetAIEngageRange"))
            .collect();
        assert_eq!(refusals.len(), 1, "{issues:?}");
    }

    /// A patrol with no waypoints has no loop to fly, so nothing could ever
    /// wait for its completion. Caught at author time rather than as a
    /// runtime refusal nobody sees.
    #[test]
    fn an_empty_patrol_route_is_an_error() {
        let s = scenario(
            vec![
                spawn_armed_ship(
                    "picket",
                    SpaceshipController::AI(AIControllerConfig::default()),
                ),
                EventActionConfig::PatrolShip(PatrolShipActionConfig {
                    order: "sweep".to_string(),
                    ship: "picket".to_string(),
                    waypoints: Vec::new(),
                }),
            ],
            vec![],
        );
        let issues = lint_scenario(
            &s,
            &sections(&[]),
            &ships(&[]),
            &stations(&[]),
            &known(&["test_scenario"]),
            &nova_gameplay::test_support::test_items(),
            &GameStyles::default(),
            &asteroids(),
        );
        assert!(
            errors(&issues)
                .iter()
                .any(|issue| issue.message.contains("PatrolShip")
                    && issue.message.contains("waypoints")),
            "{issues:?}"
        );
    }

    /// The same action on a `None`-controller ship is clean - that is the ship
    /// the scripted vocabulary is for.
    #[test]
    fn a_scripted_action_on_a_none_controller_ship_is_clean() {
        let s = scenario(
            vec![
                spawn_armed_ship("warship", SpaceshipController::None),
                EventActionConfig::MoveShipTo(MoveShipToActionConfig {
                    order: "approach".to_string(),
                    ship: "warship".to_string(),
                    position: Meters3::new(0.0, 0.0, -1_200.0),
                    arrival_standoff: Some(Meters(60.0)),
                }),
                EventActionConfig::ForceRailgunFire(ForceRailgunFireActionConfig {
                    ship: "warship".to_string(),
                    section: "spinal".to_string(),
                }),
                EventActionConfig::ForceTorpedoFire(ForceTorpedoFireActionConfig {
                    ship: "warship".to_string(),
                    section: "bay".to_string(),
                    target: "warship".to_string(),
                }),
            ],
            vec![],
        );
        let issues = lint_scenario(
            &s,
            &sections(&[]),
            &ships(&[]),
            &stations(&[]),
            &known(&["test_scenario"]),
            &nova_gameplay::test_support::test_items(),
            &GameStyles::default(),
            &asteroids(),
        );
        assert!(errors(&issues).is_empty(), "{issues:?}");
    }

    /// Both authored margins are the same field with the same rule, so both
    /// are linted the same way: negative and non-finite are errors, zero is
    /// legal. The AI one used to be silently unchecked - and its guard used to
    /// throw a zero away instead.
    #[test]
    fn a_negative_arrival_standoff_is_an_error_on_either_authored_path() {
        let s = scenario(
            vec![
                spawn_armed_ship(
                    "picket",
                    SpaceshipController::AI(AIControllerConfig {
                        arrival_standoff: Some(Meters(-10.0)),
                        ..default()
                    }),
                ),
                spawn_armed_ship("warship", SpaceshipController::None),
                EventActionConfig::MoveShipTo(MoveShipToActionConfig {
                    order: "approach".to_string(),
                    ship: "warship".to_string(),
                    position: Meters3::new(0.0, 0.0, -1_200.0),
                    arrival_standoff: Some(Meters(f32::NAN)),
                }),
            ],
            vec![],
        );
        let issues = lint_scenario(
            &s,
            &sections(&[]),
            &ships(&[]),
            &stations(&[]),
            &known(&["test_scenario"]),
            &nova_gameplay::test_support::test_items(),
            &GameStyles::default(),
            &asteroids(),
        );
        let errs = errors(&issues);
        assert!(
            errs.iter()
                .any(|issue| issue.message.contains("ship 'picket' arrival_standoff")),
            "the AI spawn field is linted: {issues:?}"
        );
        assert!(
            errs.iter().any(|issue| issue
                .message
                .contains("MoveShipTo 'approach' arrival_standoff")),
            "and the order field still is: {issues:?}"
        );
    }

    /// An AI ship's authored orbit well is a reference like any action's: an
    /// id nothing spawns is an error. The nearest-well target and no orbit at
    /// all name nothing, so neither is.
    #[test]
    fn an_ai_orbit_naming_an_unknown_well_is_an_error() {
        let orbiter = |id: &str, orbit| {
            spawn_armed_ship(
                id,
                SpaceshipController::AI(AIControllerConfig { orbit, ..default() }),
            )
        };
        let s = scenario(
            vec![
                spawn_object("planetoid"),
                orbiter(
                    "known",
                    Some(nova_ship::prelude::WellTargetType::Authored(
                        "planetoid".to_string(),
                    )),
                ),
                orbiter(
                    "lost",
                    Some(nova_ship::prelude::WellTargetType::Authored(
                        "ghost".to_string(),
                    )),
                ),
                orbiter(
                    "nearest",
                    Some(nova_ship::prelude::WellTargetType::NearestToShip),
                ),
                orbiter("idle", None),
            ],
            vec![],
        );
        let issues = lint_scenario(
            &s,
            &sections(&[]),
            &ships(&[]),
            &stations(&[]),
            &known(&["test_scenario"]),
            &nova_gameplay::test_support::test_items(),
            &GameStyles::default(),
            &asteroids(),
        );
        let errs = errors(&issues);
        assert_eq!(errs.len(), 1, "{issues:?}");
        assert!(
            errs[0].message.contains("`orbit`") && errs[0].message.contains("ghost"),
            "{issues:?}"
        );
    }

    /// Nothing on a planet is allowed to be nonsense-but-tolerated.
    ///
    /// The generator divides the authored relief by the radius and measures
    /// the whole body off the result, so a zero radius does not draw a small
    /// world - it produces a body radius of NaN and takes the gravity well,
    /// the sphere of influence and every orbit inside it with it. The lint is
    /// the first place that can name the file, so it is where this fails.
    #[test]
    fn a_planet_authored_with_impossible_figures_is_an_error() {
        let planet = |id: &str, config: PlanetConfig| {
            EventActionConfig::SpawnScenarioObject(ScenarioObjectConfig {
                base: BaseScenarioObjectConfig {
                    id: id.to_string(),
                    name: id.to_string(),
                    position: Meters3::ZERO,
                    rotation: Quat::IDENTITY,
                },
                kind: ScenarioObjectKind::Planet(config),
            })
        };
        let sound = || PlanetConfig::new(PlanetType::DustWorld, Meters(900.0), 7, 1_000.0);

        let s = scenario(
            vec![
                planet(
                    "no_size",
                    PlanetConfig::new(PlanetType::DustWorld, Meters::ZERO, 7, 1_000.0),
                ),
                planet(
                    "relief_past_the_radius",
                    PlanetConfig {
                        relief: Some(Meters(2_000.0)),
                        ..sound()
                    },
                ),
                planet(
                    "sea_above_the_peaks",
                    PlanetConfig {
                        sea_level: Some(1.4),
                        ..sound()
                    },
                ),
                planet(
                    "weightless_well",
                    PlanetConfig {
                        mass: 0.0,
                        ..sound()
                    },
                ),
                planet(
                    "ring_in_the_ground",
                    PlanetConfig {
                        ring: Some(PlanetRing {
                            inner_radius: Meters(900.0),
                            outer_radius: Meters(1_700.0),
                        }),
                        ..sound()
                    },
                ),
                planet(
                    "ring_inside_out",
                    PlanetConfig {
                        ring: Some(PlanetRing {
                            inner_radius: Meters(1_700.0),
                            outer_radius: Meters(1_200.0),
                        }),
                        ..sound()
                    },
                ),
                planet("sound", sound()),
            ],
            vec![],
        );
        let issues = lint_scenario(
            &s,
            &sections(&[]),
            &ships(&[]),
            &stations(&[]),
            &known(&["test_scenario"]),
            &nova_gameplay::test_support::test_items(),
            &GameStyles::default(),
            &asteroids(),
        );
        let errs = errors(&issues);
        for id in [
            "no_size",
            "relief_past_the_radius",
            "sea_above_the_peaks",
            "weightless_well",
            "ring_in_the_ground",
            "ring_inside_out",
        ] {
            assert!(
                errs.iter()
                    .any(|issue| issue.message.contains(&format!("planet '{id}'"))),
                "'{id}' must be an error: {issues:?}"
            );
        }
        assert!(
            !errs
                .iter()
                .any(|issue| issue.message.contains("planet 'sound'")),
            "a well-authored planet stays clean: {issues:?}"
        );
    }

    /// A planet's name is what the HUD and the Map print for it. A planet that
    /// authors no `name` does not parse, and a blank one is a lint error.
    #[test]
    fn a_scenario_planet_without_a_name_fails_lint() {
        let unnamed = r#"(
            base: (
                id: "unnamed_world",
                position: (0.0, 0.0, 0.0),
                rotation: (0.0, 0.0, 0.0, 1.0),
            ),
            kind: Planet((
                planet_type: DustWorld,
                radius: 900.0,
                seed: 7,
                mass: 1000.0,
            )),
        )"#;
        let refusal = ron::from_str::<ScenarioObjectConfig>(unnamed)
            .expect_err("a planet with no name must not parse")
            .to_string();
        assert!(
            refusal.contains("`name`"),
            "the refusal names the field: {refusal}"
        );

        let planet = |id: &str, name: &str| {
            EventActionConfig::SpawnScenarioObject(ScenarioObjectConfig {
                base: BaseScenarioObjectConfig {
                    id: id.to_string(),
                    name: name.to_string(),
                    position: Meters3::ZERO,
                    rotation: Quat::IDENTITY,
                },
                kind: ScenarioObjectKind::Planet(PlanetConfig::new(
                    PlanetType::DustWorld,
                    Meters(900.0),
                    7,
                    1_000.0,
                )),
            })
        };
        let s = scenario(
            vec![planet("blank", "  "), planet("named", "Halmar I")],
            vec![],
        );
        let issues = lint_scenario(
            &s,
            &sections(&[]),
            &ships(&[]),
            &stations(&[]),
            &known(&["test_scenario"]),
            &nova_gameplay::test_support::test_items(),
            &GameStyles::default(),
            &asteroids(),
        );
        let errs = errors(&issues);
        assert_eq!(errs.len(), 1, "{issues:?}");
        assert!(
            errs[0].message.contains("planet 'blank' has a blank name"),
            "{issues:?}"
        );
    }

    /// A station's post is derived from its authored motion at spawn and a
    /// motion with no post panics there, so the lint refuses it first: in a
    /// well only the generator's circular velocity passes, out of every well
    /// only rest. The sound pair pass.
    #[test]
    fn a_station_whose_motion_defines_no_post_is_an_error() {
        let object = |id: &str, position: Meters3, kind: ScenarioObjectKind| {
            EventActionConfig::SpawnScenarioObject(ScenarioObjectConfig {
                base: BaseScenarioObjectConfig {
                    id: id.to_string(),
                    name: id.to_string(),
                    position,
                    rotation: Quat::IDENTITY,
                },
                kind,
            })
        };
        let station = |velocity: MetersPerSecond3| {
            ScenarioObjectKind::Station(StationConfig {
                market: None,
                design: StationDesignSource::Prototype("depot".into()),
                look: ShipLook::default(),
                advancement: 0.0,
                inventory: default(),
                credits: 0,
                allegiance: nova_gameplay::prelude::Allegiance::Neutral,
                derelict: false,
                initial_velocity: velocity,
            })
        };
        // The system_station_orbit range's planet: a 21 u body whose well
        // reaches 126 u, with the station on the 45 u orbit.
        let planet = PlanetConfig::new(PlanetType::BarrenRock, Meters(200.0), 7, 4_000.0);
        let planet_at = Meters3::new(0.0, 0.0, 0.0);
        let in_well = Meters3::new(450.0, 0.0, 0.0);
        let circular =
            station_orbit_velocity(planet.mass, planet_at.to_engine(), in_well.to_engine())
                .expect("off the centre an orbit exists");
        let far = Meters3::new(0.0, 0.0, 400_000.0);

        let s = scenario(
            vec![
                object("world", planet_at, ScenarioObjectKind::Planet(planet)),
                object("orbiting", in_well, station(circular)),
                object("falling", in_well, station(MetersPerSecond3::ZERO)),
                object(
                    "elliptic",
                    in_well,
                    station(MetersPerSecond3::from_engine(circular.to_engine() * 1.2)),
                ),
                object("resting", far, station(MetersPerSecond3::ZERO)),
                object(
                    "drifting",
                    far,
                    station(MetersPerSecond3::new(1.0, 0.0, 0.0)),
                ),
            ],
            vec![],
        );
        let issues = lint_scenario(
            &s,
            &sections(&["hull"]),
            &ships(&[]),
            &stations(&["depot"]),
            &known(&["test_scenario"]),
            &nova_gameplay::test_support::test_items(),
            &GameStyles::default(),
            &asteroids(),
        );
        let errs = errors(&issues);
        for id in ["falling", "elliptic", "drifting"] {
            assert!(
                errs.iter()
                    .any(|issue| issue.message.contains(&format!("station '{id}'"))),
                "'{id}' must be an error: {issues:?}"
            );
        }
        for id in ["orbiting", "resting"] {
            assert!(
                !errs
                    .iter()
                    .any(|issue| issue.message.contains(&format!("station '{id}'"))),
                "'{id}' has a post: {issues:?}"
            );
        }
    }

    /// Zero is a legal margin - the hull's own face on the mark - so it must
    /// not be linted as if it were missing or wrong.
    #[test]
    fn a_zero_arrival_standoff_is_clean_on_either_authored_path() {
        let s = scenario(
            vec![
                spawn_armed_ship(
                    "picket",
                    SpaceshipController::AI(AIControllerConfig {
                        arrival_standoff: Some(Meters::ZERO),
                        ..default()
                    }),
                ),
                spawn_armed_ship("warship", SpaceshipController::None),
                EventActionConfig::MoveShipTo(MoveShipToActionConfig {
                    order: "approach".to_string(),
                    ship: "warship".to_string(),
                    position: Meters3::new(0.0, 0.0, -1_200.0),
                    arrival_standoff: Some(Meters::ZERO),
                }),
            ],
            vec![],
        );
        let issues = lint_scenario(
            &s,
            &sections(&[]),
            &ships(&[]),
            &stations(&[]),
            &known(&["test_scenario"]),
            &nova_gameplay::test_support::test_items(),
            &GameStyles::default(),
            &asteroids(),
        );
        assert!(errors(&issues).is_empty(), "{issues:?}");
    }

    /// A section id the hull does not carry, and a section of the WRONG class,
    /// are both errors: at runtime the first fires nothing and the second
    /// would have fired some other mount.
    #[test]
    fn a_missing_or_wrong_class_section_is_an_error() {
        let s = scenario(
            vec![
                spawn_armed_ship("warship", SpaceshipController::None),
                EventActionConfig::ForceRailgunFire(ForceRailgunFireActionConfig {
                    ship: "warship".to_string(),
                    section: "dorsal".to_string(),
                }),
                EventActionConfig::ForceRailgunFire(ForceRailgunFireActionConfig {
                    ship: "warship".to_string(),
                    section: "nose".to_string(),
                }),
                EventActionConfig::ForceTorpedoFire(ForceTorpedoFireActionConfig {
                    ship: "warship".to_string(),
                    section: "spinal".to_string(),
                    target: "warship".to_string(),
                }),
            ],
            vec![],
        );
        let issues = lint_scenario(
            &s,
            &sections(&[]),
            &ships(&[]),
            &stations(&[]),
            &known(&["test_scenario"]),
            &nova_gameplay::test_support::test_items(),
            &GameStyles::default(),
            &asteroids(),
        );
        let errs = errors(&issues);
        assert_eq!(errs.len(), 3, "{issues:?}");
        assert!(
            errs[0].message.contains("does not carry"),
            "{:?}",
            errs[0].message
        );
        assert!(
            errs[1].message.contains("Hull") && errs[1].message.contains("Railgun"),
            "{:?}",
            errs[1].message
        );
        assert!(
            errs[2].message.contains("Railgun") && errs[2].message.contains("Torpedo"),
            "{:?}",
            errs[2].message
        );
    }

    /// The `input_mapping` errors the lint raises for a player ship carrying a
    /// mining section per `emitters` id, bound as `mapping` says. A scatter
    /// template spawns through the same path, so it must raise the same ones.
    fn player_miner_mapping_errors(mapping: &[(&str, KeyCode)], emitters: &[&str]) -> Vec<String> {
        use nova_gameplay::prelude::AssetRef;

        let emitter = |id: &str, cell: f32| SpaceshipSectionConfig {
            id: id.to_string(),
            position: Vec3::new(0.0, 0.0, cell),
            rotation: Quat::IDENTITY,
            source: SectionSource::Inline(nova_ship::prelude::SectionConfig {
                base: nova_ship::prelude::BaseSectionConfig {
                    id: id.to_string(),
                    link_points: nova_ship::prelude::unit_cube_link_points(),

                    health: 1.0,
                    ..default()
                },
                kind: nova_ship::prelude::SectionKind::Mining(
                    nova_ship::prelude::MiningSectionConfig {
                        render_mesh: AssetRef::default(),
                        render_mesh_transform: None,
                        pulse_sound: AssetRef::default(),
                        refusal_sound: AssetRef::default(),
                        door_open_sound: AssetRef::default(),
                        door_close_sound: AssetRef::default(),
                        reach: Meters(100.0),
                        pulse_interval_seconds: 1.0,
                        carve_radius_cells: 1.5,
                    },
                ),
            }),
        };
        let miner = ScenarioObjectConfig {
            base: BaseScenarioObjectConfig {
                id: "miner".to_string(),
                name: "miner".to_string(),
                position: Meters3::ZERO,
                rotation: Quat::IDENTITY,
            },
            kind: ScenarioObjectKind::Spaceship(SpaceshipConfig {
                controller: SpaceshipController::Player(PlayerControllerConfig {
                    input_mapping: mapping
                        .iter()
                        .map(|(id, key)| (id.to_string(), vec![InputSource::Keyboard(*key)]))
                        .collect(),
                    docked_at: None,
                }),
                design: ShipDesignSource::Inline(ShipDesign {
                    sections: emitters
                        .iter()
                        .enumerate()
                        .map(|(cell, id)| emitter(id, cell as f32))
                        .collect(),
                    ..default()
                }),
                ..default()
            }),
        };
        let errors_of = |action| {
            let s = scenario(vec![action], vec![]);
            let issues = lint_scenario(
                &s,
                &sections(&[]),
                &ships(&[]),
                &stations(&[]),
                &known(&["test_scenario"]),
                &nova_gameplay::test_support::test_items(),
                &GameStyles::default(),
                &asteroids(),
            );
            errors(&issues)
                .into_iter()
                .map(|issue| issue.message.clone())
                .filter(|message| message.contains("player ship 'miner' mining section"))
                .collect::<Vec<_>>()
        };
        let spawned = errors_of(EventActionConfig::SpawnScenarioObject(miner.clone()));
        let scattered = errors_of(EventActionConfig::ScatterObjects(ScatterObjectsConfig {
            id_prefix: "miner".to_string(),
            count: 2,
            seed: 1,
            region: ScatterRegion::Box {
                min: Meters3::new(-100.0, -100.0, -100.0),
                max: Meters3::new(100.0, 100.0, 100.0),
            },
            template: miner,
            asteroid_radius: None,
            asteroid_designs: vec![],
            min_separation: None,
        }));
        assert_eq!(
            scattered, spawned,
            "a scattered player miner is linted like a spawned one"
        );
        spawned
    }

    /// The `section_damage` errors of a four-section line, helm first, spawned
    /// with this damage.
    fn section_damage_errors(damage: &[(&str, SectionDamageType)], crewed: bool) -> Vec<String> {
        let section = |id: &str, cell: f32, kind| SpaceshipSectionConfig {
            id: id.to_string(),
            position: Vec3::new(0.0, 0.0, cell),
            rotation: Quat::IDENTITY,
            source: SectionSource::Inline(nova_ship::prelude::SectionConfig {
                base: nova_ship::prelude::BaseSectionConfig {
                    id: id.to_string(),
                    link_points: nova_ship::prelude::unit_cube_link_points(),
                    health: 100.0,
                    ..default()
                },
                kind,
            }),
        };
        let hull = || nova_ship::prelude::SectionKind::Hull(default());
        let object = ScenarioObjectConfig {
            base: BaseScenarioObjectConfig {
                id: "hauler".to_string(),
                name: "hauler".to_string(),
                position: Meters3::ZERO,
                rotation: Quat::IDENTITY,
            },
            kind: ScenarioObjectKind::Spaceship(SpaceshipConfig {
                controller: if crewed {
                    SpaceshipController::AI(AIControllerConfig::default())
                } else {
                    SpaceshipController::None
                },
                design: ShipDesignSource::Inline(ShipDesign {
                    sections: vec![
                        section(
                            "helm",
                            0.0,
                            nova_ship::prelude::SectionKind::Controller(default()),
                        ),
                        section("bow", 1.0, hull()),
                        section("mid", 2.0, hull()),
                        section("aft", 3.0, hull()),
                    ],
                    ..default()
                }),
                section_damage: damage
                    .iter()
                    .map(|(id, damage)| (id.to_string(), *damage))
                    .collect(),
                ..default()
            }),
        };
        let s = scenario(vec![EventActionConfig::SpawnScenarioObject(object)], vec![]);
        let issues = lint_scenario(
            &s,
            &sections(&[]),
            &ships(&[]),
            &stations(&[]),
            &known(&["test_scenario"]),
            &nova_gameplay::test_support::test_items(),
            &GameStyles::default(),
            &asteroids(),
        );
        errors(&issues)
            .into_iter()
            .filter_map(|issue| {
                issue
                    .message
                    .strip_prefix("ship 'hauler' section_damage ")
                    .map(str::to_string)
            })
            .collect()
    }

    #[test]
    fn a_ship_cannot_spawn_with_damage_it_would_not_survive() {
        use SectionDamageType::{Damaged, Destroyed};
        let none: [String; 0] = [];
        assert_eq!(
            section_damage_errors(
                &[("aft", Destroyed), ("mid", Damaged { health: 0.4 })],
                true
            ),
            none
        );
        assert_eq!(
            section_damage_errors(&[("tail", Destroyed)], true),
            ["names section 'tail', which its design lacks"]
        );
        for health in [0.0, 1.0, -0.5, f32::NAN] {
            let faults = section_damage_errors(&[("aft", Damaged { health })], true);
            assert!(
                faults
                    .iter()
                    .any(|fault| fault.contains("more than 0 and less than 1")),
                "{health}: {faults:?}"
            );
        }
        assert_eq!(
            section_damage_errors(&[("helm", Destroyed)], true),
            ["destroys every flight computer of a ship with a controller"]
        );
        assert_eq!(
            section_damage_errors(&[("helm", Destroyed)], false),
            none,
            "a wreck needs no flight computer"
        );
        assert_eq!(
            section_damage_errors(&[("mid", Destroyed)], true),
            ["leaves the ship in more than one piece"]
        );
        let faults = section_damage_errors(
            &[
                ("aft", Destroyed),
                ("mid", Destroyed),
                ("bow", Destroyed),
                ("helm", Damaged { health: 0.2 }),
            ],
            true,
        );
        assert_eq!(faults.len(), 1, "{faults:?}");
        assert!(faults[0].contains("falls apart"), "{faults:?}");
    }

    /// A prop is an object: a lone hull cell is clean, and a flight computer, a
    /// controller and an allegiance are each refused.
    #[test]
    fn a_prop_holds_only_hull_sections_and_has_no_pilot_and_no_side() {
        let faults = |kind, controller, allegiance| {
            let object = ScenarioObjectConfig {
                base: BaseScenarioObjectConfig {
                    id: "buoy".to_string(),
                    name: "buoy".to_string(),
                    position: Meters3::ZERO,
                    rotation: Quat::IDENTITY,
                },
                kind: ScenarioObjectKind::Spaceship(SpaceshipConfig {
                    controller,
                    allegiance,
                    design: ShipDesignSource::Inline(ShipDesign {
                        prop: true,
                        sections: vec![SpaceshipSectionConfig {
                            id: "post".to_string(),
                            position: Vec3::ZERO,
                            rotation: Quat::IDENTITY,
                            source: SectionSource::Inline(nova_ship::prelude::SectionConfig {
                                base: nova_ship::prelude::BaseSectionConfig {
                                    id: "post".to_string(),
                                    link_points: nova_ship::prelude::unit_cube_link_points(),
                                    health: 100.0,
                                    ..default()
                                },
                                kind,
                            }),
                        }],
                        ..default()
                    }),
                    ..default()
                }),
            };
            let s = scenario(vec![EventActionConfig::SpawnScenarioObject(object)], vec![]);
            let issues = lint_scenario(
                &s,
                &sections(&[]),
                &ships(&[]),
                &stations(&[]),
                &known(&["test_scenario"]),
                &nova_gameplay::test_support::test_items(),
                &GameStyles::default(),
                &asteroids(),
            );
            errors(&issues)
                .into_iter()
                .map(|issue| issue.message.clone())
                .filter(|message| message.contains("prop"))
                .collect::<Vec<_>>()
        };
        let hull = || nova_ship::prelude::SectionKind::Hull(default());
        let adrift = SpaceshipController::None;

        assert!(faults(hull(), adrift.clone(), None).is_empty());
        for (fault, says) in [
            (
                faults(
                    nova_ship::prelude::SectionKind::Controller(default()),
                    adrift.clone(),
                    None,
                ),
                "is not a hull section",
            ),
            (
                faults(
                    hull(),
                    SpaceshipController::AI(AIControllerConfig::default()),
                    None,
                ),
                "with a controller",
            ),
            (
                faults(
                    hull(),
                    adrift,
                    Some(nova_gameplay::prelude::Allegiance::Neutral),
                ),
                "with an allegiance",
            ),
        ] {
            assert!(
                fault.iter().any(|fault| fault.contains(says)),
                "{says}: {fault:?}"
            );
        }
    }

    /// Each player mining section needs its own key: the bound emitter is
    /// clean and the unbound one is refused by name.
    #[test]
    fn a_player_mining_section_without_an_input_mapping_entry_is_an_error() {
        assert_eq!(
            player_miner_mapping_errors(&[("bow_beam", KeyCode::KeyV)], &["bow_beam", "keel_beam"]),
            vec!["player ship 'miner' mining section 'keel_beam' has no input_mapping entry"]
        );
    }

    /// One press must not deploy two emitters: a key two player mining
    /// sections share is refused, and distinct keys are clean.
    #[test]
    fn two_player_mining_sections_sharing_a_key_are_an_error() {
        let emitters = ["bow_beam", "keel_beam"];
        assert_eq!(
            player_miner_mapping_errors(
                &[("bow_beam", KeyCode::KeyV), ("keel_beam", KeyCode::KeyV)],
                &emitters
            ),
            vec!["player ship 'miner' mining sections 'bow_beam' and 'keel_beam' share V"]
        );
        assert_eq!(
            player_miner_mapping_errors(
                &[("bow_beam", KeyCode::KeyV), ("keel_beam", KeyCode::KeyB)],
                &emitters
            ),
            Vec::<String>::new()
        );
    }

    /// An order key is what a waiting beat matches on, so an empty one is an
    /// error at both ends - the action that could never be waited for, and the
    /// filter that could never match.
    #[test]
    fn an_empty_order_key_is_an_error_at_both_ends() {
        let s = scenario(
            vec![
                spawn_armed_ship("warship", SpaceshipController::None),
                EventActionConfig::ForceAlign(ForceAlignActionConfig {
                    order: String::new(),
                    ship: "warship".to_string(),
                    look_at: Meters3::ZERO,
                    tolerance_degrees: 2.0,
                }),
            ],
            vec![EventFilterConfig::ShipOrder(ShipOrderFilterConfig {
                order: Some(String::new()),
                ..default()
            })],
        );
        let issues = lint_scenario(
            &s,
            &sections(&[]),
            &ships(&[]),
            &stations(&[]),
            &known(&["test_scenario"]),
            &nova_gameplay::test_support::test_items(),
            &GameStyles::default(),
            &asteroids(),
        );
        let errs = errors(&issues);
        assert_eq!(errs.len(), 2, "{issues:?}");
        assert!(errs.iter().any(|e| e.message.contains("ForceAlign")));
        assert!(errs.iter().any(|e| e.message.contains("ShipOrder filter")));
    }

    /// A filter waiting on a key nothing ever issues is a handler that can
    /// never run, which is worth an error rather than a silent dead beat. A
    /// key some helm action DOES issue is clean, and so is a filter that
    /// constrains nothing.
    #[test]
    fn a_ship_order_filter_must_name_a_key_some_action_issues() {
        let issue_order = || {
            EventActionConfig::StopShip(StopShipActionConfig {
                order: "halt".to_string(),
                ship: "warship".to_string(),
            })
        };
        let waits_for = |key: Option<&str>| {
            scenario(
                vec![
                    spawn_armed_ship("warship", SpaceshipController::None),
                    issue_order(),
                ],
                vec![EventFilterConfig::ShipOrder(ShipOrderFilterConfig {
                    order: key.map(str::to_string),
                    ..default()
                })],
            )
        };

        let issues = lint_scenario(
            &waits_for(Some("halt")),
            &sections(&[]),
            &ships(&[]),
            &stations(&[]),
            &known(&["test_scenario"]),
            &nova_gameplay::test_support::test_items(),
            &GameStyles::default(),
            &asteroids(),
        );
        assert!(errors(&issues).is_empty(), "{issues:?}");

        let issues = lint_scenario(
            &waits_for(None),
            &sections(&[]),
            &ships(&[]),
            &stations(&[]),
            &known(&["test_scenario"]),
            &nova_gameplay::test_support::test_items(),
            &GameStyles::default(),
            &asteroids(),
        );
        assert!(
            issues.is_empty(),
            "an unconstrained filter is a choice, not a finding: {issues:?}"
        );

        let issues = lint_scenario(
            &waits_for(Some("never_issued")),
            &sections(&[]),
            &ships(&[]),
            &stations(&[]),
            &known(&["test_scenario"]),
            &nova_gameplay::test_support::test_items(),
            &GameStyles::default(),
            &asteroids(),
        );
        let errs = errors(&issues);
        assert_eq!(errs.len(), 1, "{issues:?}");
        assert!(errs[0].message.contains("never_issued"));
    }

    /// ForceTorpedoFire references TWO ships by id (launcher and target);
    /// both must lint as dangling targets on a typo, not no-op at runtime.
    #[test]
    fn dangling_force_torpedo_fire_ids_are_errors() {
        let s = scenario(
            vec![EventActionConfig::ForceTorpedoFire(
                ForceTorpedoFireActionConfig {
                    ship: "ghost_battery".to_string(),
                    section: "bay_port".to_string(),
                    target: "ghost_prey".to_string(),
                },
            )],
            vec![],
        );
        let issues = lint_scenario(
            &s,
            &sections(&[]),
            &ships(&[]),
            &stations(&[]),
            &known(&["test_scenario"]),
            &nova_gameplay::test_support::test_items(),
            &GameStyles::default(),
            &asteroids(),
        );
        let errs = errors(&issues);
        assert_eq!(errs.len(), 2, "{issues:?}");
        assert!(errs[0].message.contains("ghost_battery"));
        assert!(errs[1].message.contains("ghost_prey"));
        assert!(errs[0].message.contains("ForceTorpedoFire"));
    }

    #[test]
    fn duplicate_spawn_ids_in_one_handler_are_an_error() {
        let s = scenario(vec![spawn_object("twin"), spawn_object("twin")], vec![]);
        let issues = lint_scenario(
            &s,
            &sections(&[]),
            &ships(&[]),
            &stations(&[]),
            &known(&["test_scenario"]),
            &nova_gameplay::test_support::test_items(),
            &GameStyles::default(),
            &asteroids(),
        );
        let errs = errors(&issues);
        assert_eq!(errs.len(), 1, "{issues:?}");
        assert!(errs[0].message.contains("twin"));
    }

    /// The choice-fork pattern: two handlers each spawning the same boss id
    /// (only one can fire) is a WARN, not a gate failure.
    #[test]
    fn duplicate_spawn_ids_across_handlers_are_a_warn() {
        let mut s = scenario(vec![spawn_object("boss")], vec![]);
        s.events.push(ScenarioEventConfig {
            label: None,
            position: None,
            name: EventConfig::OnDestroyed,
            once: None,
            filters: vec![],
            actions: vec![spawn_object("boss")],
        });
        let issues = lint_scenario(
            &s,
            &sections(&[]),
            &ships(&[]),
            &stations(&[]),
            &known(&["test_scenario"]),
            &nova_gameplay::test_support::test_items(),
            &GameStyles::default(),
            &asteroids(),
        );
        assert!(errors(&issues).is_empty(), "warn-only: {issues:?}");
        assert_eq!(issues.len(), 1, "{issues:?}");
        assert!(issues[0].message.contains("mutually exclusive"));
    }

    /// A rock says what it is made of, and the id has to be real. There is no
    /// default kind and no fallback, so an unknown one spawns nothing - which
    /// is exactly the failure a static check should beat the load to.
    #[test]
    fn an_unknown_asteroid_kind_is_a_lint_error() {
        let rock = |kind: &str| {
            EventActionConfig::SpawnScenarioObject(ScenarioObjectConfig {
                base: BaseScenarioObjectConfig {
                    id: "lone_rock".to_string(),
                    name: "Lone Rock".to_string(),
                    position: Meters3::ZERO,
                    rotation: Quat::IDENTITY,
                },
                kind: ScenarioObjectKind::Asteroid(AsteroidConfig {
                    design: AsteroidDesignId(format!("base/{}", kind)),
                    kind: kind.into(),
                    destroy_sound: None,
                    radius: Meters(20.0),
                    texture: nova_gameplay::prelude::AssetRef::default(),
                    initial_velocity: MetersPerSecond3::ZERO,
                    seed: None,
                    lock_signature: None,
                }),
            })
        };

        let bad = scenario(vec![rock("granite")], vec![]);
        let issues = lint_scenario(
            &bad,
            &sections(&[]),
            &ships(&[]),
            &stations(&[]),
            &known(&["test_scenario"]),
            &nova_gameplay::test_support::test_items(),
            &GameStyles::default(),
            &asteroids(),
        );
        assert!(
            errors(&issues)
                .iter()
                .any(|i| i.message.contains("'granite' is not a kind")),
            "an unshipped kind is an error: {issues:?}"
        );

        let good = scenario(vec![rock(KIND_ICE)], vec![]);
        let issues = lint_scenario(
            &good,
            &sections(&[]),
            &ships(&[]),
            &stations(&[]),
            &known(&["test_scenario"]),
            &nova_gameplay::test_support::test_items(),
            &GameStyles::default(),
            &asteroids(),
        );
        assert!(
            errors(&issues).is_empty(),
            "a shipped kind is fine: {issues:?}"
        );
    }

    /// Ships and asteroids need finite initial motion on both authored paths:
    /// a direct spawn and a Scatter template. Zero remains a legal stationary
    /// start for either kind.
    #[test]
    fn ship_and_asteroid_initial_velocity_must_be_finite_on_spawn_and_scatter() {
        fn template(kind: ScenarioObjectKind) -> ScenarioObjectConfig {
            ScenarioObjectConfig {
                base: BaseScenarioObjectConfig {
                    id: "object".to_string(),
                    name: "Object".to_string(),
                    position: Meters3::ZERO,
                    rotation: Quat::IDENTITY,
                },
                kind,
            }
        }
        fn ship(velocity: MetersPerSecond3) -> ScenarioObjectConfig {
            template(ScenarioObjectKind::Spaceship(SpaceshipConfig {
                controller: SpaceshipController::None,
                initial_velocity: velocity,
                ..default()
            }))
        }
        fn asteroid(velocity: MetersPerSecond3) -> ScenarioObjectConfig {
            template(ScenarioObjectKind::Asteroid(AsteroidConfig {
                design: "base/rock".into(),
                kind: KIND_ROCK.into(),
                destroy_sound: None,
                radius: Meters(20.0),
                initial_velocity: velocity,
                texture: nova_gameplay::prelude::AssetRef::default(),
                lock_signature: None,
                seed: None,
            }))
        }
        fn spawn(template: ScenarioObjectConfig) -> EventActionConfig {
            EventActionConfig::SpawnScenarioObject(template)
        }
        fn scatter(template: ScenarioObjectConfig) -> EventActionConfig {
            let asteroid_designs = if matches!(&template.kind, ScenarioObjectKind::Asteroid(_)) {
                vec![("base/rock".into(), KIND_ROCK.into(), 1)]
            } else {
                vec![]
            };
            EventActionConfig::ScatterObjects(ScatterObjectsConfig {
                id_prefix: "object_".to_string(),
                count: 1,
                seed: 1,
                region: ScatterRegion::Box {
                    min: Meters3::new(-100.0, -100.0, -100.0),
                    max: Meters3::new(100.0, 100.0, 100.0),
                },
                template,
                asteroid_radius: None,
                asteroid_designs,
                min_separation: None,
            })
        }
        let lint_of = |action| {
            let s = scenario(vec![action], vec![]);
            lint_scenario(
                &s,
                &sections(&[]),
                &ships(&[]),
                &stations(&[]),
                &known(&["test_scenario"]),
                &nova_gameplay::test_support::test_items(),
                &GameStyles::default(),
                &asteroids(),
            )
        };
        let kinds: [(&str, fn(MetersPerSecond3) -> ScenarioObjectConfig); 2] =
            [("ship", ship), ("asteroid", asteroid)];
        let paths: [(&str, fn(ScenarioObjectConfig) -> EventActionConfig); 2] =
            [("spawn", spawn), ("scatter", scatter)];

        for (kind, build) in kinds {
            for (path, action) in paths {
                for bad in [
                    MetersPerSecond3::new(f32::NAN, 0.0, 0.0),
                    MetersPerSecond3::new(0.0, f32::INFINITY, 0.0),
                ] {
                    let issues = lint_of(action(build(bad)));
                    assert!(
                        errors(&issues)
                            .iter()
                            .any(|issue| issue.message.contains("initial_velocity")),
                        "a {kind} {path} with initial_velocity {bad:?} is an error: {issues:?}"
                    );
                }
                let issues = lint_of(action(build(MetersPerSecond3::ZERO)));
                assert!(
                    !issues
                        .iter()
                        .any(|issue| issue.message.contains("initial_velocity")),
                    "a {kind} {path} with zero initial_velocity is a legal stationary start: \
                     {issues:?}"
                );
            }
        }
    }

    /// An asteroid's lock-signature override reaches `LockSignature`
    /// unchecked at spawn, so a NaN or non-positive one is an error on both
    /// authored paths: a direct spawn and a Scatter template. A positive
    /// override and no override stay legal.
    #[test]
    fn an_asteroid_lock_signature_must_be_finite_and_positive_on_spawn_and_scatter() {
        fn asteroid(lock_signature: Option<Meters>) -> ScenarioObjectConfig {
            ScenarioObjectConfig {
                base: BaseScenarioObjectConfig {
                    id: "rock".to_string(),
                    name: "Rock".to_string(),
                    position: Meters3::ZERO,
                    rotation: Quat::IDENTITY,
                },
                kind: ScenarioObjectKind::Asteroid(AsteroidConfig {
                    design: "base/rock".into(),
                    kind: KIND_ROCK.into(),
                    destroy_sound: None,
                    radius: Meters(20.0),
                    initial_velocity: MetersPerSecond3::ZERO,
                    texture: nova_gameplay::prelude::AssetRef::default(),
                    lock_signature,
                    seed: None,
                }),
            }
        }
        fn spawn(template: ScenarioObjectConfig) -> EventActionConfig {
            EventActionConfig::SpawnScenarioObject(template)
        }
        fn scatter(template: ScenarioObjectConfig) -> EventActionConfig {
            EventActionConfig::ScatterObjects(ScatterObjectsConfig {
                id_prefix: "rock_".to_string(),
                count: 1,
                seed: 1,
                region: ScatterRegion::Box {
                    min: Meters3::new(-100.0, -100.0, -100.0),
                    max: Meters3::new(100.0, 100.0, 100.0),
                },
                template,
                asteroid_radius: None,
                asteroid_designs: vec![("base/rock".into(), KIND_ROCK.into(), 1)],
                min_separation: None,
            })
        }
        let lint_of = |action| {
            let s = scenario(vec![action], vec![]);
            lint_scenario(
                &s,
                &sections(&[]),
                &ships(&[]),
                &stations(&[]),
                &known(&["test_scenario"]),
                &nova_gameplay::test_support::test_items(),
                &GameStyles::default(),
                &asteroids(),
            )
        };
        let paths: [(&str, fn(ScenarioObjectConfig) -> EventActionConfig); 2] =
            [("spawn", spawn), ("scatter", scatter)];

        for (path, action) in paths {
            for bad in [f32::NAN, f32::INFINITY, 0.0, -30.0] {
                let issues = lint_of(action(asteroid(Some(Meters(bad)))));
                assert!(
                    errors(&issues)
                        .iter()
                        .any(|issue| issue.message.contains("lock signature")),
                    "an asteroid {path} with lock_signature {bad} m is an error: {issues:?}"
                );
            }
            for good in [None, Some(Meters(30.0))] {
                let issues = lint_of(action(asteroid(good)));
                assert!(
                    errors(&issues).is_empty(),
                    "an asteroid {path} with lock_signature {good:?} is legal: {issues:?}"
                );
            }
        }
    }

    /// A scattered field says what it is made of too, in a mix that has weight
    /// and names kinds that exist. All three failures are the same content bug
    /// wearing different hats: a field nobody decided the composition of.
    #[test]
    fn a_scattered_field_must_author_a_real_kind_mix() {
        let field = |mix: Vec<(AsteroidKindId, u32)>| {
            EventActionConfig::ScatterObjects(ScatterObjectsConfig {
                id_prefix: "rock_".to_string(),
                count: 8,
                seed: 1,
                region: ScatterRegion::Box {
                    min: Meters3::new(-100.0, -100.0, -100.0),
                    max: Meters3::new(100.0, 100.0, 100.0),
                },
                template: ScenarioObjectConfig {
                    base: BaseScenarioObjectConfig {
                        id: "rock_".to_string(),
                        name: "Rock".to_string(),
                        position: Meters3::ZERO,
                        rotation: Quat::IDENTITY,
                    },
                    kind: ScenarioObjectKind::Asteroid(AsteroidConfig {
                        design: "base/rock".into(),
                        kind: KIND_ROCK.into(),
                        destroy_sound: None,
                        radius: Meters(20.0),
                        texture: nova_gameplay::prelude::AssetRef::default(),
                        initial_velocity: MetersPerSecond3::ZERO,
                        seed: None,
                        lock_signature: None,
                    }),
                },
                asteroid_radius: None,
                asteroid_designs: mix
                    .into_iter()
                    .map(|(kind, weight): (AsteroidKindId, u32)| {
                        (AsteroidDesignId(format!("base/{kind}")), kind, weight)
                    })
                    .collect(),
                min_separation: None,
            })
        };
        let lint_of = |action| {
            let s = scenario(vec![action], vec![]);
            lint_scenario(
                &s,
                &sections(&[]),
                &ships(&[]),
                &stations(&[]),
                &known(&["test_scenario"]),
                &nova_gameplay::test_support::test_items(),
                &GameStyles::default(),
                &asteroids(),
            )
        };

        let issues = lint_of(field(vec![]));
        assert!(
            errors(&issues)
                .iter()
                .any(|i| i.message.contains("no `asteroid_designs` mix")),
            "a field with no mix is an error: {issues:?}"
        );

        let issues = lint_of(field(vec![("granite".into(), 3)]));
        assert!(
            errors(&issues)
                .iter()
                .any(|i| i.message.contains("'granite' is not a kind")),
            "an unshipped kind in the mix is an error: {issues:?}"
        );

        let issues = lint_of(field(vec![(KIND_ROCK.into(), 3), (KIND_METAL.into(), 0)]));
        assert!(
            errors(&issues)
                .iter()
                .any(|i| i.message.contains("is weighted 0")),
            "a kind that can never be drawn is an error: {issues:?}"
        );

        let issues = lint_of(field(vec![(KIND_ROCK.into(), 6), (KIND_METAL.into(), 1)]));
        assert!(errors(&issues).is_empty(), "a real mix is fine: {issues:?}");
    }

    /// F12: `count` is an unvalidated authored u32 driving a spawn loop. The
    /// runtime clamps it, but the author should never get that far - a field
    /// the engine will not honor is a content error.
    #[test]
    fn an_absurd_scatter_count_is_a_lint_error() {
        let s = scenario(
            vec![EventActionConfig::ScatterObjects(ScatterObjectsConfig {
                id_prefix: "rock_".to_string(),
                count: 50_000_000,
                seed: 1,
                region: ScatterRegion::Ring {
                    center: Meters3::ZERO,
                    inner: Meters(100.0),
                    outer: Meters(200.0),
                    y_min: Meters(-10.0),
                    y_max: Meters(10.0),
                },
                template: match spawn_object("rock_") {
                    EventActionConfig::SpawnScenarioObject(config) => config,
                    _ => unreachable!(),
                },
                asteroid_radius: None,
                asteroid_designs: vec![],
                min_separation: None,
            })],
            vec![],
        );
        let issues = lint_scenario(
            &s,
            &sections(&[]),
            &ships(&[]),
            &stations(&[]),
            &known(&["test_scenario"]),
            &nova_gameplay::test_support::test_items(),
            &GameStyles::default(),
            &asteroids(),
        );
        assert!(
            errors(&issues)
                .iter()
                .any(|i| i.message.contains("exceeds the")),
            "an over-cap scatter count is an error: {issues:?}"
        );
    }

    #[test]
    fn unspawnable_filter_id_is_an_error_but_scatter_prefix_satisfies() {
        let s = scenario(
            vec![EventActionConfig::ScatterObjects(ScatterObjectsConfig {
                id_prefix: "rock_".to_string(),
                count: 3,
                seed: 1,
                region: ScatterRegion::Ring {
                    center: Meters3::ZERO,
                    inner: Meters(100.0),
                    outer: Meters(200.0),
                    y_min: Meters(-10.0),
                    y_max: Meters(10.0),
                },
                template: match spawn_object("rock_") {
                    EventActionConfig::SpawnScenarioObject(config) => config,
                    _ => unreachable!(),
                },
                asteroid_radius: None,
                asteroid_designs: vec![],
                min_separation: None,
            })],
            vec![
                EventFilterConfig::Entity(EntityFilterConfig {
                    id: Some("rock_2".to_string()),
                    ..Default::default()
                }),
                EventFilterConfig::Entity(EntityFilterConfig {
                    id: Some("ghost".to_string()),
                    ..Default::default()
                }),
            ],
        );
        let issues = lint_scenario(
            &s,
            &sections(&[]),
            &ships(&[]),
            &stations(&[]),
            &known(&["test_scenario"]),
            &nova_gameplay::test_support::test_items(),
            &GameStyles::default(),
            &asteroids(),
        );
        let errs = errors(&issues);
        assert_eq!(errs.len(), 1, "only the ghost flags: {issues:?}");
        assert!(errs[0].message.contains("ghost"));
    }

    /// An UNFILLED `id_prefix` answers for nothing. Every string starts with
    /// the empty prefix, so one blank field used to satisfy every reference in
    /// the scenario: the whole reference pass went quiet and the scenario
    /// linted green with a dangling id still in it. The editor's stock Scatter
    /// is born blank, so this is the shape an author reaches first.
    #[test]
    fn an_empty_scatter_prefix_does_not_satisfy_a_dangling_reference() {
        let s = scenario(
            vec![EventActionConfig::ScatterObjects(ScatterObjectsConfig {
                id_prefix: String::new(),
                count: 3,
                seed: 1,
                region: ScatterRegion::Ring {
                    center: Meters3::ZERO,
                    inner: Meters(100.0),
                    outer: Meters(200.0),
                    y_min: Meters(-10.0),
                    y_max: Meters(10.0),
                },
                template: match spawn_object("rock_") {
                    EventActionConfig::SpawnScenarioObject(config) => config,
                    _ => unreachable!(),
                },
                asteroid_radius: None,
                asteroid_designs: vec![],
                min_separation: None,
            })],
            vec![EventFilterConfig::Entity(EntityFilterConfig {
                id: Some("ghost".to_string()),
                ..Default::default()
            })],
        );
        let issues = lint_scenario(
            &s,
            &sections(&[]),
            &ships(&[]),
            &stations(&[]),
            &known(&["test_scenario"]),
            &nova_gameplay::test_support::test_items(),
            &GameStyles::default(),
            &asteroids(),
        );
        assert!(
            errors(&issues).iter().any(|i| i.message.contains("ghost")),
            "a blank prefix satisfies nothing, so the dangling id still errors: {issues:?}"
        );
    }

    #[test]
    fn an_unset_variable_warns_and_an_unmatched_complete_errors() {
        let s = scenario(
            vec![EventActionConfig::ObjectiveComplete(
                ObjectiveCompleteActionConfig {
                    id: "never_posted".to_string(),
                },
            )],
            vec![EventFilterConfig::Expression(ExpressionFilterConfig(
                VariableConditionNode::new_equals(
                    VariableExpressionNode::new_term(VariableTermNode::new_factor(
                        VariableFactorNode::new_name("never_set"),
                    )),
                    VariableExpressionNode::new_term(VariableTermNode::new_factor(
                        VariableFactorNode::new_literal(VariableLiteral::Number(1.0)),
                    )),
                ),
            ))],
        );
        let issues = lint_scenario(
            &s,
            &sections(&[]),
            &ships(&[]),
            &stations(&[]),
            &known(&["test_scenario"]),
            &nova_gameplay::test_support::test_items(),
            &GameStyles::default(),
            &asteroids(),
        );
        assert_eq!(issues.len(), 2, "{issues:?}");
        assert!(issues
            .iter()
            .any(|i| i.severity == LintSeverity::Warn && i.message.contains("never_set")));
        assert!(errors(&issues)
            .iter()
            .any(|i| i.message.contains("never_posted")));
    }

    /// Outcome + non-lingering NextScenario in one handler warns: undelayed it
    /// replaces the overlay, and delayed it does so later. The lingering
    /// pair stays clean.
    #[test]
    fn outcome_with_hard_switch_in_one_handler_warns() {
        let outcome = || {
            EventActionConfig::Outcome(OutcomeActionConfig {
                outcome: ScenarioOutcomeKind::Victory,
                message: None,
                auto_advance_secs: None,
            })
        };
        let next = |linger: bool, delay: Option<f32>| {
            EventActionConfig::NextScenario(NextScenarioActionConfig {
                scenario_id: "test_scenario".to_string(),
                linger,
                delay,
            })
        };

        let s = scenario(vec![outcome(), next(false, None)], vec![]);
        let issues = lint_scenario(
            &s,
            &sections(&[]),
            &ships(&[]),
            &stations(&[]),
            &known(&["test_scenario"]),
            &nova_gameplay::test_support::test_items(),
            &GameStyles::default(),
            &asteroids(),
        );
        assert_eq!(issues.len(), 1, "{issues:?}");
        assert!(issues[0].message.contains("non-lingering"));

        let s = scenario(vec![outcome(), next(false, Some(4.0))], vec![]);
        let issues = lint_scenario(
            &s,
            &sections(&[]),
            &ships(&[]),
            &stations(&[]),
            &known(&["test_scenario"]),
            &nova_gameplay::test_support::test_items(),
            &GameStyles::default(),
            &asteroids(),
        );
        assert_eq!(issues.len(), 1, "delayed is the same trap: {issues:?}");

        let s = scenario(vec![outcome(), next(true, None)], vec![]);
        let issues = lint_scenario(
            &s,
            &sections(&[]),
            &ships(&[]),
            &stations(&[]),
            &known(&["test_scenario"]),
            &nova_gameplay::test_support::test_items(),
            &GameStyles::default(),
            &asteroids(),
        );
        assert!(
            issues.is_empty(),
            "the lingering pair is the good shape: {issues:?}"
        );
    }

    /// The beat-sheet arms: double lines warn, story-beside-defeat warns, one
    /// line per handler and story-beside-victory are clean.
    #[test]
    fn beat_sheet_arms_warn() {
        let line = |text: &str| {
            EventActionConfig::NarrativeCue(NarrativeCueActionConfig {
                objective: None,
                speaker: "Alpha".to_string(),
                text: text.to_string(),
                hint: None,
                dwell: None,
                icon: None,
            })
        };
        let outcome = |outcome: ScenarioOutcomeKind| {
            EventActionConfig::Outcome(OutcomeActionConfig {
                outcome,
                message: Some("done".to_string()),
                auto_advance_secs: None,
            })
        };

        let s = scenario(vec![line("one"), line("two")], vec![]);
        let issues = lint_scenario(
            &s,
            &sections(&[]),
            &ships(&[]),
            &stations(&[]),
            &known(&["test_scenario"]),
            &nova_gameplay::test_support::test_items(),
            &GameStyles::default(),
            &asteroids(),
        );
        assert_eq!(issues.len(), 1, "{issues:?}");
        assert!(issues[0].message.contains("one line per beat"));

        let s = scenario(
            vec![line("dead"), outcome(ScenarioOutcomeKind::Defeat)],
            vec![],
        );
        let issues = lint_scenario(
            &s,
            &sections(&[]),
            &ships(&[]),
            &stations(&[]),
            &known(&["test_scenario"]),
            &nova_gameplay::test_support::test_items(),
            &GameStyles::default(),
            &asteroids(),
        );
        assert_eq!(issues.len(), 1, "{issues:?}");
        assert!(issues[0].message.contains("never read"));

        // A victory waits for the talk, so the line beside it is read.
        let closing = vec![line("home"), outcome(ScenarioOutcomeKind::Victory)];
        for clean in [vec![line("solo")], closing] {
            let issues = lint_scenario(
                &scenario(clean, vec![]),
                &sections(&[]),
                &ships(&[]),
                &stations(&[]),
                &known(&["test_scenario"]),
                &nova_gameplay::test_support::test_items(),
                &GameStyles::default(),
                &asteroids(),
            );
            assert!(issues.is_empty(), "{issues:?}");
        }
    }

    /// Pacing-field ranges: absurd/non-finite delays warn, a delay on a
    /// lingering request is dead and warns, sane values stay clean.
    #[test]
    fn pacing_field_ranges_warn() {
        let next = |linger: bool, delay: Option<f32>| {
            EventActionConfig::NextScenario(NextScenarioActionConfig {
                scenario_id: "test_scenario".to_string(),
                linger,
                delay,
            })
        };
        let outcome_adv = |secs: Option<f64>| {
            EventActionConfig::Outcome(OutcomeActionConfig {
                outcome: ScenarioOutcomeKind::Victory,
                message: None,
                auto_advance_secs: secs,
            })
        };

        // Range/dead-field warns, isolated from the same-handler swallow
        // trap (which is its own test): switches only.
        let s = scenario(vec![next(false, Some(1e30)), next(true, Some(4.0))], vec![]);
        let issues = lint_scenario(
            &s,
            &sections(&[]),
            &ships(&[]),
            &stations(&[]),
            &known(&["test_scenario"]),
            &nova_gameplay::test_support::test_items(),
            &GameStyles::default(),
            &asteroids(),
        );
        assert!(errors(&issues).is_empty(), "warn-only: {issues:?}");
        assert_eq!(issues.len(), 2, "{issues:?}");
        assert!(issues.iter().any(|i| i.message.contains("outside (0, 60]")));
        assert!(issues.iter().any(|i| i.message.contains("dead")));

        // The outcome range warn, without a hard switch in the handler.
        let s = scenario(vec![outcome_adv(Some(f64::INFINITY))], vec![]);
        let issues = lint_scenario(
            &s,
            &sections(&[]),
            &ships(&[]),
            &stations(&[]),
            &known(&["test_scenario"]),
            &nova_gameplay::test_support::test_items(),
            &GameStyles::default(),
            &asteroids(),
        );
        assert_eq!(issues.len(), 1, "{issues:?}");
        assert!(issues[0].message.contains("auto_advance_secs"));

        // Zero is OUTSIDE the (0, MAX] the messages advertise: it builds a
        // Timer that finishes on tick one, so the banner never shows. Both
        // fields, since both read as "omit the field instead".
        let s = scenario(vec![outcome_adv(Some(0.0))], vec![]);
        let issues = lint_scenario(
            &s,
            &sections(&[]),
            &ships(&[]),
            &stations(&[]),
            &known(&["test_scenario"]),
            &nova_gameplay::test_support::test_items(),
            &GameStyles::default(),
            &asteroids(),
        );
        assert_eq!(issues.len(), 1, "{issues:?}");
        assert!(issues[0].message.contains("auto_advance_secs"));
        let s = scenario(vec![next(false, Some(0.0))], vec![]);
        let issues = lint_scenario(
            &s,
            &sections(&[]),
            &ships(&[]),
            &stations(&[]),
            &known(&["test_scenario"]),
            &nova_gameplay::test_support::test_items(),
            &GameStyles::default(),
            &asteroids(),
        );
        assert_eq!(issues.len(), 1, "{issues:?}");
        assert!(issues[0].message.contains("outside (0, 60]"));

        // Sane values, trap-free shapes: clean.
        let s = scenario(vec![next(false, Some(4.0))], vec![]);
        assert!(lint_scenario(
            &s,
            &sections(&[]),
            &ships(&[]),
            &stations(&[]),
            &known(&["test_scenario"]),
            &nova_gameplay::test_support::test_items(),
            &GameStyles::default(),
            &asteroids(),
        )
        .is_empty());
        let s = scenario(vec![outcome_adv(Some(6.0))], vec![]);
        assert!(lint_scenario(
            &s,
            &sections(&[]),
            &ships(&[]),
            &stations(&[]),
            &known(&["test_scenario"]),
            &nova_gameplay::test_support::test_items(),
            &GameStyles::default(),
            &asteroids(),
        )
        .is_empty());
    }

    #[test]
    fn a_hint_takes_key_tokens_and_no_objective() {
        let found = |hint: &str| -> Vec<String> {
            let line = EventActionConfig::NarrativeCue(NarrativeCueActionConfig {
                objective: None,
                speaker: "Alpha".to_string(),
                text: "test".to_string(),
                hint: Some(hint.to_string()),
                dwell: None,
                icon: None,
            });
            lint_scenario(
                &scenario(vec![line], vec![]),
                &sections(&[]),
                &ships(&[]),
                &stations(&[]),
                &known(&["test_scenario"]),
                &nova_gameplay::test_support::test_items(),
                &GameStyles::default(),
                &asteroids(),
            )
            .into_iter()
            .map(|issue| issue.message)
            .filter(|message| message.contains("hint"))
            .collect()
        };
        assert!(found("Hold {key:main_drive} to thrust.").is_empty());
        for (hint, fault) in [
            ("Hold {key:warp}.", "no action of the game"),
            ("{goal}Go.{/goal}", "holds an objective"),
            (" ", "empty hint"),
        ] {
            let issues = found(hint);
            assert!(
                issues.len() == 1 && issues[0].contains(fault),
                "{hint}: {issues:?}"
            );
        }
    }

    /// NarrativeCue dwell range: out-of-range warns, in-range and omitted stay
    /// clean.
    #[test]
    fn story_dwell_out_of_range_warns() {
        let line = |dwell| {
            EventActionConfig::NarrativeCue(NarrativeCueActionConfig {
                objective: None,
                speaker: "Alpha".to_string(),
                text: "test".to_string(),
                hint: None,
                dwell,
                icon: None,
            })
        };
        // One line per handler so the beat-sheet arm stays out of frame.
        let mut s = scenario(vec![line(Some(120.0))], vec![]);
        for l in [line(Some(12.0)), line(None)] {
            s.events.push(ScenarioEventConfig {
                label: None,
                position: None,
                name: EventConfig::OnStart,
                once: None,
                filters: vec![],
                actions: vec![l],
            });
        }
        let issues = lint_scenario(
            &s,
            &sections(&[]),
            &ships(&[]),
            &stations(&[]),
            &known(&["test_scenario"]),
            &nova_gameplay::test_support::test_items(),
            &GameStyles::default(),
            &asteroids(),
        );
        assert!(errors(&issues).is_empty(), "warn-only: {issues:?}");
        assert_eq!(issues.len(), 1, "{issues:?}");
        assert!(issues[0].message.contains("120"));
    }

    /// A declared elapsed watch is readable without a mutable seed, and writing
    /// its owned name is an error.
    #[test]
    fn scenario_clock_reads_are_clean_and_writes_are_errors() {
        const SCENARIO_ELAPSED_VAR: &str = "scenario_elapsed";

        // A time-gated handler the way an author writes one: no warning.
        let mut read_only = scenario(
            vec![],
            vec![EventFilterConfig::Expression(ExpressionFilterConfig(
                VariableConditionNode::new_greater_than(
                    VariableExpressionNode::new_term(VariableTermNode::new_factor(
                        VariableFactorNode::new_name(SCENARIO_ELAPSED_VAR),
                    )),
                    VariableExpressionNode::new_term(VariableTermNode::new_factor(
                        VariableFactorNode::new_literal(VariableLiteral::Number(30.0)),
                    )),
                ),
            ))],
        );
        read_only.watches.push(WatchConfig {
            variable: SCENARIO_ELAPSED_VAR.to_string(),
            query: QueryConfig::Scenario(ScenarioQuery {
                property: ScenarioProperty::Elapsed,
            }),
        });
        let issues = lint_scenario(
            &read_only,
            &sections(&[]),
            &ships(&[]),
            &stations(&[]),
            &known(&["test_scenario"]),
            &nova_gameplay::test_support::test_items(),
            &GameStyles::default(),
            &asteroids(),
        );
        assert!(
            issues.is_empty(),
            "gating on the engine clock is the intended pattern: {issues:?}"
        );

        // An authored write to the clock: an error, not a warning.
        let mut stomp = scenario(
            vec![EventActionConfig::VariableSet(VariableSetActionConfig {
                key: SCENARIO_ELAPSED_VAR.to_string(),
                expression: VariableExpressionNode::new_term(VariableTermNode::new_factor(
                    VariableFactorNode::new_literal(VariableLiteral::Number(0.0)),
                )),
            })],
            vec![],
        );
        stomp.watches = read_only.watches.clone();
        let issues = lint_scenario(
            &stomp,
            &sections(&[]),
            &ships(&[]),
            &stations(&[]),
            &known(&["test_scenario"]),
            &nova_gameplay::test_support::test_items(),
            &GameStyles::default(),
            &asteroids(),
        );
        assert_eq!(
            errors(&issues).len(),
            1,
            "writing the watched clock is an error: {issues:?}"
        );
        assert!(issues[0].message.contains(SCENARIO_ELAPSED_VAR));
    }

    /// A declared entity-speed watch follows the same ownership contract as
    /// elapsed: reads are clean and mutable writes are errors.
    #[test]
    fn player_speed_reads_are_clean_and_writes_are_errors() {
        const PLAYER_SPEED_VAR: &str = "player_speed";

        // A speed-gated handler the way an author writes one: no warning.
        let mut read_only = scenario(
            vec![spawn_ship("player_spaceship", "hull")],
            vec![EventFilterConfig::Expression(ExpressionFilterConfig(
                VariableConditionNode::new_greater_than(
                    VariableExpressionNode::new_term(VariableTermNode::new_factor(
                        VariableFactorNode::new_name(PLAYER_SPEED_VAR),
                    )),
                    VariableExpressionNode::new_term(VariableTermNode::new_factor(
                        VariableFactorNode::new_literal(VariableLiteral::Number(8.0)),
                    )),
                ),
            ))],
        );
        read_only.watches.push(WatchConfig {
            variable: PLAYER_SPEED_VAR.to_string(),
            query: QueryConfig::Entity(EntityQuery {
                filter: EntityQueryFilter {
                    id: "player_spaceship".to_string(),
                },
                property: EntityProperty::Speed,
            }),
        });
        let issues = lint_scenario(
            &read_only,
            &sections(&["hull"]),
            &ships(&[]),
            &stations(&[]),
            &known(&["test_scenario"]),
            &nova_gameplay::test_support::test_items(),
            &GameStyles::default(),
            &asteroids(),
        );
        assert!(
            issues.is_empty(),
            "gating on a watched speed is the intended pattern: {issues:?}"
        );

        // An authored write to the readout: an error, not a warning.
        let mut stomp = scenario(
            vec![
                spawn_ship("player_spaceship", "hull"),
                EventActionConfig::VariableSet(VariableSetActionConfig {
                    key: PLAYER_SPEED_VAR.to_string(),
                    expression: VariableExpressionNode::new_term(VariableTermNode::new_factor(
                        VariableFactorNode::new_literal(VariableLiteral::Number(0.0)),
                    )),
                }),
            ],
            vec![],
        );
        stomp.watches = read_only.watches.clone();
        let issues = lint_scenario(
            &stomp,
            &sections(&["hull"]),
            &ships(&[]),
            &stations(&[]),
            &known(&["test_scenario"]),
            &nova_gameplay::test_support::test_items(),
            &GameStyles::default(),
            &asteroids(),
        );
        assert_eq!(
            errors(&issues).len(),
            1,
            "writing a watched speed is an error: {issues:?}"
        );
        assert!(issues[0].message.contains(PLAYER_SPEED_VAR));
    }

    /// One `OnDefeated` handler holding `filters` and `actions`.
    fn on_defeated(
        filters: Vec<EventFilterConfig>,
        actions: Vec<EventActionConfig>,
    ) -> ScenarioConfig {
        let mut s = scenario(actions, filters);
        s.events[0].name = EventConfig::OnDefeated;
        s
    }

    fn payload_read_errors(s: &ScenarioConfig) -> Vec<String> {
        let issues = lint_scenario(
            s,
            &sections(&[]),
            &ships(&[]),
            &stations(&[]),
            &known(&[]),
            &nova_gameplay::test_support::test_items(),
            &GameStyles::default(),
            &asteroids(),
        );
        errors(&issues)
            .iter()
            .filter(|issue| issue.message.contains("`event."))
            .map(|issue| issue.message.clone())
            .collect()
    }

    fn condition(text: &str) -> EventFilterConfig {
        EventFilterConfig::Expression(ExpressionFilterConfig(text.parse().expect(text)))
    }

    fn set(key: &str, text: &str) -> EventActionConfig {
        EventActionConfig::VariableSet(VariableSetActionConfig {
            key: key.to_string(),
            expression: text.parse().expect(text),
        })
    }

    /// A field the handler's event does not carry can never be read, so the
    /// filter would never pass. The message names the fields the event has.
    #[test]
    fn an_event_field_the_handlers_event_does_not_carry_is_an_error() {
        let clean = on_defeated(
            vec![condition("event.type_name == \"spaceship\"")],
            vec![set("last", "event.id")],
        );
        assert!(
            payload_read_errors(&clean).is_empty(),
            "{:?}",
            payload_read_errors(&clean)
        );

        let unknown = on_defeated(vec![condition("event.reward_cr > 5")], vec![]);
        let found = payload_read_errors(&unknown);
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(found[0].contains("under OnDefeated"), "{found:?}");
        assert!(found[0].contains("it carries id, type_name"), "{found:?}");

        let in_an_action = on_defeated(vec![], vec![set("last", "event.item")]);
        assert_eq!(payload_read_errors(&in_an_action).len(), 1);
    }

    /// A step's gate filter reads the GATE's event, and the step's actions
    /// read none: the driver runs them with an empty payload.
    #[test]
    fn an_event_field_in_a_step_reads_the_gate_and_never_the_steps_actions() {
        let gated = |filter: &str, actions: Vec<EventActionConfig>| {
            on_defeated(
                vec![],
                vec![sequence(
                    "run",
                    vec![SequenceStepConfig {
                        until: Some(SequenceGateConfig {
                            name: EventConfig::OnTimerEnd,
                            filters: vec![condition(filter)],
                        }),
                        deadline: Some(5.0),
                        actions,
                        ..default()
                    }],
                )],
            )
        };

        assert!(payload_read_errors(&gated("event.key == \"go\"", vec![])).is_empty());

        // `id` is the handler's field, not the gate's.
        let wrong_event = payload_read_errors(&gated("event.id == \"go\"", vec![]));
        assert_eq!(wrong_event.len(), 1, "{wrong_event:?}");
        assert!(
            wrong_event[0].contains("under OnTimerEnd"),
            "{wrong_event:?}"
        );

        let in_a_step = payload_read_errors(&gated(
            "event.key == \"go\"",
            vec![set("last", "event.key")],
        ));
        assert_eq!(in_a_step.len(), 1, "{in_a_step:?}");
        assert!(in_a_step[0].contains("no event payload"), "{in_a_step:?}");
    }

    fn void_world_errors(s: &ScenarioConfig) -> Vec<String> {
        let issues = lint_scenario(
            s,
            &sections(&[]),
            &ships(&[]),
            &stations(&[]),
            &known(&[]),
            &nova_gameplay::test_support::test_items(),
            &GameStyles::default(),
            &asteroids(),
        );
        errors(&issues)
            .iter()
            .filter(|issue| issue.message.contains("on a `Void` world"))
            .map(|issue| issue.message.clone())
            .collect()
    }

    /// A void has no station that posts a board, no role goal, no
    /// civilization and no sector, so a handler or a step gate on a job,
    /// goal, relation or sector event
    /// could never run. The same scenario on a generated world may name
    /// them.
    #[test]
    fn a_generated_world_event_on_a_void_world_is_an_error_that_names_the_event_and_the_reason() {
        for (event, reason) in [
            (EventConfig::OnJobAccepted, "post job boards"),
            (EventConfig::OnJobDone, "post job boards"),
            (EventConfig::OnJobHandedIn, "post job boards"),
            (EventConfig::OnJobDropped, "post job boards"),
            (EventConfig::OnGoalStepDone, "starts a role with a goal"),
            (EventConfig::OnGoalStepHandedIn, "starts a role with a goal"),
            (EventConfig::OnRelationChanged, "has civilizations"),
            (EventConfig::OnSectorEntered, "has sectors to cross"),
        ] {
            let mut handler = scenario(vec![], vec![]);
            handler.events[0].name = event;
            let found = void_world_errors(&handler);
            assert_eq!(found.len(), 1, "{found:?}");
            assert!(
                found[0].starts_with(&format!("`{}` on a `Void` world", event.name())),
                "{found:?}"
            );
            assert!(found[0].contains(reason), "{found:?}");

            handler.world = generated(Some(1));
            assert!(void_world_errors(&handler).is_empty());
        }

        let gated = on_defeated(
            vec![],
            vec![sequence(
                "run",
                vec![SequenceStepConfig {
                    until: Some(SequenceGateConfig {
                        name: EventConfig::OnJobDone,
                        filters: vec![],
                    }),
                    deadline: Some(5.0),
                    ..default()
                }],
            )],
        );
        let found = void_world_errors(&gated);
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(found[0].starts_with("`OnJobDone` on a `Void` world"));

        assert!(void_world_errors(&on_defeated(vec![], vec![])).is_empty());
    }

    /// A void has no sector, so `scenario.sector` never has a value there
    /// and every read of it fails: as a watch, in a filter, or under a `Not`.
    #[test]
    fn the_sector_query_on_a_void_world_is_an_error_however_it_is_read() {
        let mut watched = on_defeated(vec![], vec![]);
        watched.watches.push(WatchConfig {
            variable: "here".to_string(),
            query: QueryConfig::Scenario(ScenarioQuery {
                property: ScenarioProperty::Sector,
            }),
        });
        let read = condition("scenario.sector == \"sector_0_0_0\"");
        let inline = on_defeated(vec![read.clone()], vec![]);
        let negated = on_defeated(
            vec![EventFilterConfig::Conditional(
                ConditionalFilterConfig::not(read),
            )],
            vec![],
        );

        for mut scenario in [watched, inline, negated] {
            let found = void_world_errors(&scenario);
            assert_eq!(found.len(), 1, "{found:?}");
            assert!(
                found[0].starts_with("`scenario.sector` on a `Void` world"),
                "{found:?}"
            );
            assert!(found[0].contains("never has a value"), "{found:?}");

            scenario.world = generated(Some(1));
            assert!(void_world_errors(&scenario).is_empty());
        }

        let clock = on_defeated(vec![condition("scenario.elapsed > 5")], vec![]);
        assert!(void_world_errors(&clock).is_empty());
    }

    /// `credits` and `items` read a purse and a hold. The id must be one the
    /// scenario spawns, and not one it gives by name to a body that is
    /// neither a ship nor a station; the item must be one a loaded bundle
    /// defines.
    #[test]
    fn a_purse_or_hold_query_reads_a_spawned_ship_and_a_known_item() {
        use nova_gameplay::test_support::test_items;

        let query_errors = |filter: &str| {
            let s = scenario(
                vec![
                    spawn_ship("freighter", "hull"),
                    EventActionConfig::SpawnScenarioObject(ScenarioObjectConfig {
                        base: BaseScenarioObjectConfig {
                            id: "post".to_string(),
                            name: "Post".to_string(),
                            position: Meters3::new(0.0, 0.0, 5_000.0),
                            rotation: Quat::IDENTITY,
                        },
                        kind: ScenarioObjectKind::Station(StationConfig {
                            market: None,
                            design: StationDesignSource::Prototype("depot".into()),
                            look: ShipLook::default(),
                            advancement: 0.0,
                            inventory: default(),
                            credits: 0,
                            allegiance: nova_gameplay::prelude::Allegiance::Neutral,
                            derelict: false,
                            initial_velocity: MetersPerSecond3::ZERO,
                        }),
                    }),
                    EventActionConfig::CreateScenarioArea(ScenarioAreaConfig {
                        id: "dock".to_string(),
                        name: "Dock".to_string(),
                        position: Meters3::ZERO,
                        rotation: Quat::IDENTITY,
                        radius: Meters(10.0),
                    }),
                ],
                vec![condition(filter)],
            );
            let issues = lint_scenario(
                &s,
                &sections(&["hull"]),
                &ships(&[]),
                &stations(&["depot"]),
                &known(&["test_scenario"]),
                &test_items(),
                &GameStyles::default(),
                &asteroids(),
            );
            errors(&issues)
                .iter()
                .map(|issue| issue.message.clone())
                .collect::<Vec<_>>()
        };

        for clean in [
            "entity(\"freighter\").credits > 5",
            "entity(\"freighter\").items(\"base/IronOre\") > 0",
            "entity(\"post\").credits > 5",
            "entity(\"post\").items(\"base/IronOre\") > 0",
            "entity(\"dock\").speed > 0",
        ] {
            assert!(query_errors(clean).is_empty(), "{:?}", query_errors(clean));
        }

        for (filter, reason) in [
            ("entity(\"ghost\").credits > 5", "targets 'ghost'"),
            (
                "entity(\"freighter\").items(\"lost_core\") > 0",
                "names the item 'lost_core', which no loaded bundle defines",
            ),
            (
                "entity(\"dock\").credits > 5",
                "reads 'dock', which this scenario spawns as neither a ship nor a station",
            ),
            (
                "entity(\"dock\").items(\"base/IronOre\") > 0",
                "reads 'dock', which this scenario spawns as neither a ship nor a station",
            ),
        ] {
            let found = query_errors(filter);
            assert_eq!(found.len(), 1, "{filter}: {found:?}");
            assert!(found[0].contains(reason), "{filter}: {found:?}");
        }
    }

    fn grant(ship: &str, amount: i32) -> EventActionConfig {
        EventActionConfig::GrantCredits(GrantCreditsActionConfig {
            ship: ship.to_string(),
            amount,
        })
    }

    fn give(ship: &str, item: &str, count: u32) -> EventActionConfig {
        EventActionConfig::GiveItems(GiveItemsActionConfig {
            ship: ship.to_string(),
            item: ItemDesignId::from(item),
            count,
        })
    }

    fn take(ship: &str, item: &str, count: u32) -> EventActionConfig {
        EventActionConfig::TakeItems(TakeItemsActionConfig {
            ship: ship.to_string(),
            item: ItemDesignId::from(item),
            count,
        })
    }

    /// `GiveItems` and `TakeItems` move a real count of a known item on a
    /// ship or a station. The hold panics on a zero count and on an unknown
    /// item, so neither may reach a run.
    #[test]
    fn a_hold_action_names_a_purse_holder_a_known_item_and_a_real_count() {
        let found = purse_action_errors(vec![
            give("freighter", "base/IronOre", 4),
            take("freighter", "base/IronOre", 4),
        ]);
        assert!(found.is_empty(), "{found:?}");

        for (action, reason) in [
            (give("freighter", "base/IronOre", 0), "GiveItems on 'freighter' moves 0 of 'base/IronOre'"),
            (take("freighter", "base/IronOre", 0), "TakeItems on 'freighter' moves 0 of 'base/IronOre'"),
            (
                give("freighter", "Unobtainium", 1),
                "GiveItems on 'freighter' names the item 'Unobtainium'",
            ),
            (
                take("freighter", "Unobtainium", 1),
                "TakeItems on 'freighter' names the item 'Unobtainium'",
            ),
            (
                give("dock", "base/IronOre", 1),
                "GiveItems targets 'dock', which this scenario spawns as neither a ship nor a station",
            ),
            (
                take("dock", "base/IronOre", 1),
                "TakeItems targets 'dock', which this scenario spawns as neither a ship nor a station",
            ),
            (give("ghost", "base/IronOre", 1), "targets id 'ghost'"),
            (take("ghost", "base/IronOre", 1), "targets id 'ghost'"),
        ] {
            let found = purse_action_errors(vec![action]);
            assert_eq!(found.len(), 1, "{reason}: {found:?}");
            assert!(found[0].contains(reason), "{reason}: {found:?}");
        }
    }

    /// A canister panics on an unknown item, on no items and on more than it
    /// can hold, so none may reach a run.
    #[test]
    fn a_spawned_canister_holds_a_known_item_and_a_count_that_fits() {
        let canister = |item: &str, count| {
            EventActionConfig::SpawnCanister(SpawnCanisterActionConfig {
                item: ItemDesignId::from(item),
                count,
                position: Meters3::ZERO,
            })
        };
        let found = purse_action_errors(vec![canister("base/IronOre", 4)]);
        assert!(found.is_empty(), "{found:?}");
        for (action, reason) in [
            (canister("Unobtainium", 1), "names the item 'Unobtainium'"),
            (canister("base/IronOre", 0), "puts 0 of 'base/IronOre'"),
            (canister("base/IronOre", 1_000_000), "in one canister"),
        ] {
            let found = purse_action_errors(vec![action]);
            assert_eq!(found.len(), 1, "{reason}: {found:?}");
            assert!(found[0].contains(reason), "{reason}: {found:?}");
        }
    }

    #[test]
    fn station_price_multiplier_lint_rejects_bad_rates_and_targets() {
        let check = |station: &str, multiplier| {
            purse_action_errors(vec![EventActionConfig::SetStationPriceMultiplier(
                SetStationPriceMultiplierActionConfig {
                    station: station.to_string(),
                    multiplier,
                },
            )])
        };
        for multiplier in [-0.5, f32::NAN, f32::INFINITY] {
            let found = check("freighter", multiplier);
            assert!(
                found
                    .iter()
                    .any(|message| message.contains("finite and at least 0")),
                "{found:?}"
            );
        }
        assert!(check("freighter", 0.0)
            .iter()
            .any(|message| message.contains("living station")));
        assert!(check("missing", 0.0)
            .iter()
            .any(|message| message.contains("missing")));
    }

    /// The unlock needs a node of the tree, and the root is always held.
    #[test]
    fn a_research_grant_names_a_known_node_other_than_the_root() {
        let tree = nova_gameplay::test_support::test_spine_tree();
        for (node, reason) in [
            ("base/t2", None),
            ("base/missing", Some("which no loaded bundle defines")),
            ("base/t1_core", Some("which every run starts with")),
        ] {
            let grant =
                EventActionConfig::GrantResearch(GrantResearchActionConfig { node: node.into() });
            let issues = lint_scenario(
                &scenario(vec![grant], vec![]),
                &sections(&["hull"]),
                &ships(&[]),
                &KnownStationDesigns::from_configs(&[], &tree),
                &known(&["test_scenario"]),
                &nova_gameplay::test_support::test_items(),
                &GameStyles::default(),
                &asteroids(),
            );
            let found = errors(&issues);
            assert_eq!(found.len(), usize::from(reason.is_some()), "{found:?}");
            if let Some(reason) = reason {
                assert!(found[0].message.contains(reason), "{found:?}");
            }
        }
    }

    fn area(id: &str) -> EventActionConfig {
        EventActionConfig::CreateScenarioArea(ScenarioAreaConfig {
            id: id.to_string(),
            name: id.to_string(),
            position: Meters3::ZERO,
            rotation: Quat::IDENTITY,
            radius: Meters(10.0),
        })
    }

    /// The error messages of `actions` run at start beside a freighter and
    /// an area `dock`.
    fn purse_action_errors(actions: Vec<EventActionConfig>) -> Vec<String> {
        let mut spawned = vec![spawn_ship("freighter", "hull"), area("dock")];
        spawned.extend(actions);
        let issues = lint_scenario(
            &scenario(spawned, vec![]),
            &sections(&["hull"]),
            &ships(&[]),
            &stations(&[]),
            &known(&["test_scenario"]),
            &nova_gameplay::test_support::test_items(),
            &GameStyles::default(),
            &asteroids(),
        );
        errors(&issues)
            .iter()
            .map(|issue| issue.message.clone())
            .collect()
    }

    /// The purse actions look up authored ships, so a generated id would be
    /// refused on every run.
    #[test]
    fn a_purse_action_never_names_a_generated_body() {
        let station = "sector_0_0_0_cluster_0_0_0_station_0";
        for action in [
            grant(station, 50),
            give(station, "base/IronOre", 1),
            take(station, "base/IronOre", 1),
        ] {
            let found = purse_action_errors(vec![action]);
            assert!(
                found
                    .iter()
                    .any(|error| error.contains("cannot reach by id")),
                "{found:?}"
            );
        }
    }

    /// `GrantCredits` moves a real amount on a ship or a station.
    #[test]
    fn a_credit_grant_names_a_purse_holder_and_a_real_amount() {
        let found = purse_action_errors(vec![grant("freighter", 50), grant("freighter", -50)]);
        assert!(found.is_empty(), "{found:?}");

        for (action, reason) in [
            (grant("freighter", 0), "moves 0 credits"),
            (
                grant("dock", 50),
                "targets 'dock', which this scenario spawns as neither a ship nor a station",
            ),
            (grant("ghost", 50), "targets id 'ghost'"),
        ] {
            let found = purse_action_errors(vec![action]);
            assert_eq!(found.len(), 1, "{reason}: {found:?}");
            assert!(found[0].contains(reason), "{reason}: {found:?}");
        }
    }

    fn set_relation(body: &str) -> EventActionConfig {
        EventActionConfig::SetRelation(SetRelationActionConfig {
            body: body.to_string(),
            relation: nova_gameplay::prelude::RelationType::Enemy,
        })
    }

    /// The error messages of `actions` run by an `event` handler on a
    /// generated world, beside a start handler that spawns a freighter.
    fn generated_world_errors(event: EventConfig, actions: Vec<EventActionConfig>) -> Vec<String> {
        let start_role = || EventActionConfig::SpawnStartRole(StartRoleSpawnConfig);
        let mut s = scenario(vec![start_role(), spawn_ship("freighter", "hull")], vec![]);
        s.world = generated(None);
        s.events.push(on_resume(vec![start_role()]));
        let mut handler = s.events[0].clone();
        handler.name = event;
        handler.actions = actions;
        s.events.push(handler);
        let issues = lint_scenario(
            &s,
            &sections(&["hull"]),
            &ships(&[]),
            &stations(&[]),
            &known(&["test_scenario"]),
            &nova_gameplay::test_support::test_items(),
            &GameStyles::default(),
            &asteroids(),
        );
        errors(&issues)
            .iter()
            .map(|issue| issue.message.clone())
            .collect()
    }

    /// `SetRelation` names a body of a civilization, which only the generator
    /// spawns: the reference is a binding the handler's event carries. A
    /// spawned body, a binding the payload lacks and a step with no payload
    /// are each refused on every run, so each is an error.
    #[test]
    fn set_relation_binds_a_body_the_handler_s_event_carries() {
        for binding in ["$id", "$other_id"] {
            let found = generated_world_errors(EventConfig::OnDocked, vec![set_relation(binding)]);
            assert!(found.is_empty(), "{binding}: {found:?}");
        }

        for (event, action, reason) in [
            (
                EventConfig::OnDocked,
                set_relation("freighter"),
                "SetRelation `body` is 'freighter', a body this scenario spawns; an authored body \
                 belongs to no civilization",
            ),
            (
                EventConfig::OnDocked,
                set_relation("ghost"),
                "targets id 'ghost'",
            ),
            (
                EventConfig::OnTimerEnd,
                set_relation("$id"),
                "SetRelation `body` is '$id' under OnTimerEnd, whose payload has no 'id'",
            ),
            (
                EventConfig::OnDocked,
                sequence(
                    "later",
                    vec![SequenceStepConfig {
                        actions: vec![set_relation("$id")],
                        deadline: Some(1.0),
                        ..default()
                    }],
                ),
                "SetRelation `body` is '$id' inside a Sequence or Cinematic step",
            ),
        ] {
            let found = generated_world_errors(event, vec![action]);
            assert_eq!(found.len(), 1, "{reason}: {found:?}");
            assert!(found[0].contains(reason), "{reason}: {found:?}");
        }
    }

    /// A void has no civilization, so `SetRelation` there is refused on every
    /// run, in a handler or a step.
    #[test]
    fn set_relation_on_a_void_world_is_an_error() {
        let mut docked = scenario(vec![set_relation("$id")], vec![]);
        docked.events[0].name = EventConfig::OnDocked;
        let found = void_world_errors(&docked);
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(
            found[0].starts_with("`SetRelation` on a `Void` world: only a generated world has"),
            "{found:?}"
        );

        docked.world = generated(Some(1));
        assert!(void_world_errors(&docked).is_empty());
    }

    fn post_job(
        station: &str,
        key: &str,
        item: &str,
        count: u32,
        reward_cr: u32,
    ) -> EventActionConfig {
        EventActionConfig::PostJob(PostJobActionConfig {
            station: station.to_string(),
            key: key.to_string(),
            item: ItemDesignId::from(item),
            count,
            reward_cr,
        })
    }

    /// `PostJob` names a station that posts a board, which only the
    /// generator spawns, and a job a board can carry: a key that never reads
    /// as a slot or a visit id, a real count of a known item and a reward.
    /// `Job::validate` refuses the rest at the post, so each stops at lint.
    #[test]
    fn post_job_binds_a_station_and_posts_a_job_a_board_can_carry() {
        let item = "base/IronOre";
        for binding in ["$id", "$other_id"] {
            let found = generated_world_errors(
                EventConfig::OnDocked,
                vec![post_job(binding, "ore_run_2", item, 4, 90)],
            );
            assert!(found.is_empty(), "{binding}: {found:?}");
        }

        for (event, action, reason) in [
            (
                EventConfig::OnDocked,
                post_job("freighter", "walk", item, 4, 90),
                "PostJob `station` is 'freighter', a body this scenario spawns; an authored \
                 body posts no job board",
            ),
            (
                EventConfig::OnTimerEnd,
                post_job("$id", "walk", item, 4, 90),
                "PostJob `station` is '$id' under OnTimerEnd, whose payload has no 'id'",
            ),
            (
                EventConfig::OnDocked,
                post_job("$id", "Walk", item, 4, 90),
                "PostJob on '$id' posts under the key 'Walk'",
            ),
            (
                EventConfig::OnDocked,
                post_job("$id", "2.1", item, 4, 90),
                "PostJob on '$id' posts under the key '2.1'",
            ),
            (
                EventConfig::OnDocked,
                post_job("$id", "", item, 4, 90),
                "PostJob on '$id' posts under the key ''",
            ),
            (
                EventConfig::OnDocked,
                post_job("$id", "walk", item, 0, 90),
                "asks for 0 of",
            ),
            (
                EventConfig::OnDocked,
                post_job("$id", "walk", item, 4, 0),
                "PostJob on '$id' pays 0 cr for 'walk'",
            ),
            (
                EventConfig::OnDocked,
                post_job("$id", "walk", "Unobtainium", 4, 90),
                "asks for the item 'Unobtainium', which no loaded bundle defines",
            ),
        ] {
            let found = generated_world_errors(event, vec![action]);
            assert_eq!(found.len(), 1, "{reason}: {found:?}");
            assert!(found[0].contains(reason), "{reason}: {found:?}");
        }
    }

    /// A void has no station that posts a board, so `PostJob` there is
    /// refused on every run.
    #[test]
    fn post_job_on_a_void_world_is_an_error() {
        let mut docked = scenario(vec![post_job("$id", "walk", "base/IronOre", 4, 90)], vec![]);
        docked.events[0].name = EventConfig::OnDocked;
        let found = void_world_errors(&docked);
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(
            found[0].starts_with("`PostJob` on a `Void` world: only a generated world's stations"),
            "{found:?}"
        );
    }

    fn number(n: f64) -> VariableExpressionNode {
        VariableExpressionNode::new_term(VariableTermNode::new_factor(
            VariableFactorNode::new_literal(VariableLiteral::Number(n)),
        ))
    }

    fn name(n: &str) -> VariableExpressionNode {
        VariableExpressionNode::new_term(VariableTermNode::new_factor(
            VariableFactorNode::new_name(n),
        ))
    }

    fn story(text: &str) -> EventActionConfig {
        EventActionConfig::NarrativeCue(NarrativeCueActionConfig {
            objective: None,
            speaker: "Control".to_string(),
            text: text.to_string(),
            hint: None,
            dwell: None,
            icon: None,
        })
    }

    fn sequence(key: &str, steps: Vec<SequenceStepConfig>) -> EventActionConfig {
        EventActionConfig::Sequence(SequenceActionConfig {
            key: key.to_string(),
            steps,
        })
    }

    fn enter_gate(id: &str) -> SequenceGateConfig {
        SequenceGateConfig {
            name: EventConfig::OnEnter,
            filters: vec![EventFilterConfig::Entity(EntityFilterConfig {
                id: Some(id.to_string()),
                ..default()
            })],
        }
    }

    /// A gate is a runtime question, so whether it can EVER open is not
    /// decidable here. The deadline is what turns an unanswerable gate into a
    /// loud stop instead of a silent soft-lock, so authoring one without it is
    /// an error.
    #[test]
    fn a_gated_step_without_a_deadline_errors() {
        let s = scenario(
            vec![
                spawn_object("beacon_1"),
                sequence(
                    "run",
                    vec![SequenceStepConfig {
                        until: Some(enter_gate("beacon_1")),
                        ..default()
                    }],
                ),
            ],
            vec![],
        );
        let issues = lint_scenario(
            &s,
            &sections(&[]),
            &ships(&[]),
            &stations(&[]),
            &known(&[]),
            &nova_gameplay::test_support::test_items(),
            &GameStyles::default(),
            &asteroids(),
        );
        assert!(
            errors(&issues)
                .iter()
                .any(|i| i.message.contains("no deadline")),
            "a gate with no deadline must error: {issues:?}"
        );
    }

    /// The engine holds ONE cursor per key, so the second start is refused at
    /// runtime - a beat chain that silently never plays. Catch it on the gate.
    #[test]
    fn a_duplicate_sequence_key_errors() {
        let s = scenario(
            vec![
                sequence("run", vec![SequenceStepConfig::default()]),
                sequence("run", vec![SequenceStepConfig::default()]),
            ],
            vec![],
        );
        let issues = lint_scenario(
            &s,
            &sections(&[]),
            &ships(&[]),
            &stations(&[]),
            &known(&[]),
            &nova_gameplay::test_support::test_items(),
            &GameStyles::default(),
            &asteroids(),
        );
        assert!(
            errors(&issues)
                .iter()
                .any(|i| i.message.contains("duplicate Sequence key")),
            "two sequences on one key must error: {issues:?}"
        );
    }

    /// The shared outro pattern: every win variant starts the SAME chain, and
    /// only one of them can ever fire. Nothing static can tell that apart from
    /// a real collision, so the gate stays quiet and the runtime holds that
    /// half - otherwise the mainline's own shape warns five times a run.
    #[test]
    fn a_sequence_key_started_by_two_handlers_is_not_flagged() {
        let mut s = scenario(
            vec![sequence("outro", vec![SequenceStepConfig::default()])],
            vec![],
        );
        s.events.push(ScenarioEventConfig {
            label: None,
            position: None,
            name: EventConfig::OnDestroyed,
            once: Some("once_4".into()),
            filters: vec![],
            actions: vec![sequence("outro", vec![SequenceStepConfig::default()])],
        });
        let issues = lint_scenario(
            &s,
            &sections(&[]),
            &ships(&[]),
            &stations(&[]),
            &known(&[]),
            &nova_gameplay::test_support::test_items(),
            &GameStyles::default(),
            &asteroids(),
        );
        assert!(
            !issues
                .iter()
                .any(|i| i.message.contains("Sequence key 'outro'")),
            "mutually exclusive starts must not be flagged at all: {issues:?}"
        );
    }

    /// The walkers recurse. A spawn that only a STEP performs still declares
    /// its id, so a filter and a gate that name it are satisfiable - without
    /// the recursion both would read as dangling references.
    #[test]
    fn a_spawn_inside_a_step_declares_its_id_to_the_whole_scenario() {
        let s = scenario(
            vec![sequence(
                "run",
                vec![
                    SequenceStepConfig {
                        actions: vec![spawn_object("beacon_1")],
                        ..default()
                    },
                    SequenceStepConfig {
                        until: Some(enter_gate("beacon_1")),
                        deadline: Some(120.0),
                        ..default()
                    },
                ],
            )],
            vec![EventFilterConfig::Entity(EntityFilterConfig {
                id: Some("beacon_1".to_string()),
                ..default()
            })],
        );
        let issues = lint_scenario(
            &s,
            &sections(&[]),
            &ships(&[]),
            &stations(&[]),
            &known(&[]),
            &nova_gameplay::test_support::test_items(),
            &GameStyles::default(),
            &asteroids(),
        );
        assert!(
            errors(&issues).is_empty(),
            "a step's spawn declares its id like a handler's would: {issues:?}"
        );
    }

    /// A sequence step is a BEAT, so the one-line-per-beat convention counts
    /// per step. Three single-line steps are the convention being followed;
    /// two lines inside one step are the burst it exists to stop.
    #[test]
    fn story_lines_are_counted_per_step_not_per_handler() {
        let paced = scenario(
            vec![sequence(
                "run",
                (0..3)
                    .map(|i| SequenceStepConfig {
                        after: Some(4.0),
                        actions: vec![story(&format!("line {i}"))],
                        ..default()
                    })
                    .collect(),
            )],
            vec![],
        );
        let issues = lint_scenario(
            &paced,
            &sections(&[]),
            &ships(&[]),
            &stations(&[]),
            &known(&[]),
            &nova_gameplay::test_support::test_items(),
            &GameStyles::default(),
            &asteroids(),
        );
        assert!(
            !issues.iter().any(|i| i.message.contains("NarrativeCues")),
            "clock-spaced steps are one line per beat: {issues:?}"
        );

        let burst = scenario(
            vec![sequence(
                "run",
                vec![SequenceStepConfig {
                    actions: vec![story("one"), story("two")],
                    ..default()
                }],
            )],
            vec![],
        );
        let issues = lint_scenario(
            &burst,
            &sections(&[]),
            &ships(&[]),
            &stations(&[]),
            &known(&[]),
            &nova_gameplay::test_support::test_items(),
            &GameStyles::default(),
            &asteroids(),
        );
        assert!(
            issues.iter().any(|i| i.message.contains("NarrativeCues")),
            "two lines inside ONE step are still a burst: {issues:?}"
        );
    }

    /// The regression rule: once `after` exists, an `OnUpdate` handler filtered
    /// on nothing but the clock is a hand-rolled delay walked every frame.
    #[test]
    fn an_onupdate_filtered_only_on_the_clock_warns() {
        let mut s = scenario(vec![], vec![]);
        s.watches = vec![WatchConfig {
            variable: "elapsed".to_string(),
            query: QueryConfig::Scenario(ScenarioQuery {
                property: ScenarioProperty::Elapsed,
            }),
        }];
        s.events = vec![ScenarioEventConfig {
            label: None,
            position: None,
            name: EventConfig::OnUpdate,
            once: Some("once_5".into()),
            filters: vec![EventFilterConfig::Expression(ExpressionFilterConfig(
                VariableConditionNode::GreaterThan(
                    Box::new(name("elapsed")),
                    Box::new(number(12.0)),
                ),
            ))],
            actions: vec![story("late")],
        }];
        let issues = lint_scenario(
            &s,
            &sections(&[]),
            &ships(&[]),
            &stations(&[]),
            &known(&[]),
            &nova_gameplay::test_support::test_items(),
            &GameStyles::default(),
            &asteroids(),
        );
        assert!(
            issues
                .iter()
                .any(|i| i.message.contains("hand-rolled delay")),
            "pure clock polling must be flagged: {issues:?}"
        );
    }

    /// The stopwatch half: the clock against a VARIABLE deadline is a keyed
    /// timer written by hand, and the pure-clock rule cannot see it because
    /// the handler reads real state too.
    #[test]
    fn an_onupdate_comparing_the_clock_to_a_variable_warns() {
        let mut s = scenario(vec![], vec![]);
        s.watches = vec![WatchConfig {
            variable: "elapsed".to_string(),
            query: QueryConfig::Scenario(ScenarioQuery {
                property: ScenarioProperty::Elapsed,
            }),
        }];
        s.events = vec![ScenarioEventConfig {
            label: None,
            position: None,
            name: EventConfig::OnUpdate,
            once: Some("once_6".into()),
            filters: vec![
                EventFilterConfig::Expression(ExpressionFilterConfig(
                    VariableConditionNode::Equal(Box::new(name("armed")), Box::new(number(1.0))),
                )),
                EventFilterConfig::Expression(ExpressionFilterConfig(
                    VariableConditionNode::GreaterThan(
                        Box::new(name("elapsed")),
                        Box::new(name("deadline")),
                    ),
                )),
            ],
            actions: vec![story("too late")],
        }];
        let issues = lint_scenario(
            &s,
            &sections(&[]),
            &ships(&[]),
            &stations(&[]),
            &known(&[]),
            &nova_gameplay::test_support::test_items(),
            &GameStyles::default(),
            &asteroids(),
        );
        assert!(
            issues
                .iter()
                .any(|i| i.message.contains("hand-rolled stopwatch")),
            "a stamped deadline must be flagged: {issues:?}"
        );
    }

    /// A literal threshold is an ordinary clock gate and stays quiet - it is
    /// schedulable, and it is what a paced beat looks like.
    #[test]
    fn an_onupdate_comparing_the_clock_to_a_literal_stays_quiet() {
        let mut s = scenario(vec![], vec![]);
        s.watches = vec![WatchConfig {
            variable: "elapsed".to_string(),
            query: QueryConfig::Scenario(ScenarioQuery {
                property: ScenarioProperty::Elapsed,
            }),
        }];
        s.events = vec![ScenarioEventConfig {
            label: None,
            position: None,
            name: EventConfig::OnUpdate,
            once: Some("once_7".into()),
            filters: vec![
                EventFilterConfig::Expression(ExpressionFilterConfig(
                    VariableConditionNode::Equal(Box::new(name("armed")), Box::new(number(1.0))),
                )),
                EventFilterConfig::Expression(ExpressionFilterConfig(
                    VariableConditionNode::GreaterThan(
                        Box::new(name("elapsed")),
                        Box::new(number(95.0)),
                    ),
                )),
            ],
            actions: vec![story("wave two")],
        }];
        let issues = lint_scenario(
            &s,
            &sections(&[]),
            &ships(&[]),
            &stations(&[]),
            &known(&[]),
            &nova_gameplay::test_support::test_items(),
            &GameStyles::default(),
            &asteroids(),
        );
        assert!(
            !issues
                .iter()
                .any(|i| i.message.contains("hand-rolled stopwatch")),
            "a literal threshold is a legitimate clock gate: {issues:?}"
        );
    }

    /// The same rule must stay quiet on a value-gated milestone - a tally, a
    /// distance - which is what `OnUpdate` is legitimately for.
    #[test]
    fn an_onupdate_gated_on_a_value_stays_quiet() {
        let mut s = scenario(vec![spawn_object("beacon_1")], vec![]);
        s.watches = vec![WatchConfig {
            variable: "crates_left".to_string(),
            query: QueryConfig::Entity(EntityQuery {
                filter: EntityQueryFilter {
                    id: "beacon_1".to_string(),
                },
                property: EntityProperty::Speed,
            }),
        }];
        s.events.push(ScenarioEventConfig {
            label: None,
            position: None,
            name: EventConfig::OnUpdate,
            once: Some("once_8".into()),
            filters: vec![EventFilterConfig::Expression(ExpressionFilterConfig(
                VariableConditionNode::LessThan(
                    Box::new(name("crates_left")),
                    Box::new(number(1.0)),
                ),
            ))],
            actions: vec![story("all aboard")],
        });
        let issues = lint_scenario(
            &s,
            &sections(&[]),
            &ships(&[]),
            &stations(&[]),
            &known(&[]),
            &nova_gameplay::test_support::test_items(),
            &GameStyles::default(),
            &asteroids(),
        );
        assert!(
            !issues
                .iter()
                .any(|i| i.message.contains("hand-rolled delay")),
            "a value-gated milestone is a legitimate OnUpdate: {issues:?}"
        );
    }

    /// A scene is held to the same shape as a sequence, and the finding names
    /// what the author actually wrote. A `Cinematic` reported as a `Sequence`
    /// sends them looking for an action that is not in the file.
    #[test]
    fn a_scene_is_linted_as_a_beat_chain_under_its_own_name() {
        let s = scenario(
            vec![EventActionConfig::Cinematic(CinematicActionConfig {
                key: "strike".to_string(),
                skippable: true,
                steps: vec![SequenceStepConfig {
                    until: Some(SequenceGateConfig {
                        name: EventConfig::OnEnter,
                        filters: vec![],
                    }),
                    deadline: None,
                    actions: vec![],
                    ..Default::default()
                }],
            })],
            vec![],
        );
        let issues = lint_scenario(
            &s,
            &sections(&[]),
            &ships(&[]),
            &stations(&[]),
            &known(&[]),
            &nova_gameplay::test_support::test_items(),
            &GameStyles::default(),
            &asteroids(),
        );
        assert!(
            errors(&issues).iter().any(|issue| {
                issue.message.contains("Cinematic")
                    && issue.message.contains("strike")
                    && issue.message.contains("soft-lock")
            }),
            "a gate with no deadline strands the camera and must error: {issues:?}"
        );
    }

    /// The engine drops a cue whose category cannot play where it is put, so
    /// the lint refuses it: an interface category at a body, a world category
    /// at Ui, and a loop category anywhere.
    #[test]
    fn a_sound_cue_whose_category_cannot_play_where_it_is_put_errors() {
        let play = |category: SoundCategoryType, at: SoundAtConfig| {
            let s = scenario(
                vec![EventActionConfig::PlaySound(PlaySoundActionConfig {
                    sound: nova_gameplay::prelude::AssetRef::from(
                        "self://sounds/alarm.wav".to_string(),
                    ),
                    category,
                    at,
                })],
                vec![],
            );
            let issues = lint_scenario(
                &s,
                &sections(&[]),
                &ships(&[]),
                &stations(&[]),
                &known(&[]),
                &nova_gameplay::test_support::test_items(),
                &GameStyles::default(),
                &asteroids(),
            );
            errors(&issues)
                .iter()
                .filter(|issue| issue.message.contains("PlaySound category"))
                .count()
        };
        let body = || SoundAtConfig::Body("$id".to_string());
        assert_eq!(play(SoundCategoryType::Alarm, SoundAtConfig::Ui), 0);
        assert_eq!(play(SoundCategoryType::Explosion, body()), 0);
        assert_eq!(
            play(SoundCategoryType::Alarm, body()),
            1,
            "an interface sound is never placed in the world"
        );
        assert_eq!(
            play(SoundCategoryType::Explosion, SoundAtConfig::Ui),
            1,
            "a world sound is never heard flat"
        );
        assert_eq!(
            play(SoundCategoryType::Drive, body()),
            1,
            "a loop is not a one-shot"
        );
    }

    /// A scenario song must be an `.ogg` file with a real fade, and a menu
    /// backdrop plays none: the menu theme plays behind the menu.
    #[test]
    fn a_music_beat_that_is_not_ogg_or_has_no_real_fade_errors() {
        let music = |path: &str, fade_in: f32, role: ScenarioRole| {
            let mut s = scenario(
                vec![
                    EventActionConfig::PlayMusic(PlayMusicActionConfig {
                        sound: nova_gameplay::prelude::AssetRef::from(path.to_string()),
                        fade_in,
                        then: MusicThenType::Resume,
                        in_combat: MusicInCombatType::Yield,
                    }),
                    EventActionConfig::StopMusic(StopMusicActionConfig { fade_out: 2.0 }),
                ],
                vec![],
            );
            s.role = role;
            let issues = lint_scenario(
                &s,
                &sections(&[]),
                &ships(&[]),
                &stations(&[]),
                &known(&[]),
                &nova_gameplay::test_support::test_items(),
                &GameStyles::default(),
                &asteroids(),
            );
            errors(&issues)
                .iter()
                .map(|issue| issue.message.clone())
                .filter(|message| message.contains("Music"))
                .collect::<Vec<_>>()
        };
        let chapter = ScenarioRole::Chapter;
        assert!(music("self://music/boss.ogg", 2.0, chapter).is_empty());

        let wav = music("self://music/boss.wav", 2.0, chapter);
        assert_eq!(wav.len(), 1, "{wav:?}");
        assert!(
            wav[0].contains("ffmpeg -i boss.wav -c:a libvorbis -q:a 4 boss.ogg"),
            "{wav:?}"
        );
        assert_eq!(music("self://music/boss.ogg", -1.0, chapter).len(), 1);
        assert_eq!(music("self://music/boss.ogg", f32::NAN, chapter).len(), 1);
        let backdrop = music("self://music/boss.ogg", 2.0, ScenarioRole::Backdrop);
        assert!(
            backdrop
                .iter()
                .any(|message| message.contains("menu theme")),
            "{backdrop:?}"
        );
    }

    /// An empty scene is two errors, not a scene that ends on the frame it
    /// takes the camera.
    #[test]
    fn a_scene_with_no_key_and_no_beats_errors_twice() {
        let s = scenario(
            vec![EventActionConfig::Cinematic(CinematicActionConfig {
                key: String::new(),
                skippable: false,
                steps: vec![],
            })],
            vec![],
        );
        let issues = lint_scenario(
            &s,
            &sections(&[]),
            &ships(&[]),
            &stations(&[]),
            &known(&[]),
            &nova_gameplay::test_support::test_items(),
            &GameStyles::default(),
            &asteroids(),
        );
        assert_eq!(
            errors(&issues)
                .iter()
                .filter(|issue| issue.message.contains("Cinematic"))
                .count(),
            2,
            "the empty key and the empty chain each error: {issues:?}"
        );
    }

    /// The restore handler is the whole contract: it is where the camera and
    /// the controls come back. A key typo would leave it dead, so a filter
    /// naming a scene nothing plays is an error, not a warning.
    #[test]
    fn a_scene_filter_must_name_a_scene_the_scenario_plays() {
        let filter = |key: &str| {
            vec![EventFilterConfig::Cinematic(CinematicFilterConfig {
                key: key.to_string(),
            })]
        };
        let plays = |key: &str| {
            vec![EventActionConfig::Cinematic(CinematicActionConfig {
                key: key.to_string(),
                skippable: true,
                steps: vec![SequenceStepConfig {
                    after: Some(1.0),
                    ..Default::default()
                }],
            })]
        };

        let typo = scenario(plays("strike"), filter("strke"));
        let issues = lint_scenario(
            &typo,
            &sections(&[]),
            &ships(&[]),
            &stations(&[]),
            &known(&[]),
            &nova_gameplay::test_support::test_items(),
            &GameStyles::default(),
            &asteroids(),
        );
        assert!(
            errors(&issues)
                .iter()
                .any(|issue| issue.message.contains("Cinematic filter")
                    && issue.message.contains("strke")),
            "a scene-key typo is an impossible event and must error: {issues:?}"
        );

        let matched = scenario(plays("strike"), filter("strike"));
        let issues = lint_scenario(
            &matched,
            &sections(&[]),
            &ships(&[]),
            &stations(&[]),
            &known(&[]),
            &nova_gameplay::test_support::test_items(),
            &GameStyles::default(),
            &asteroids(),
        );
        assert!(
            !errors(&issues)
                .iter()
                .any(|issue| issue.message.contains("Cinematic filter")),
            "a filter naming a scene the scenario plays is clean: {issues:?}"
        );
    }

    /// The game takes the skip away from a scene that changes the world and has
    /// no skip handler, so the lint says so: a warning, and one that names the
    /// actions. A handler for the scene, or for every scene, ends it; a handler
    /// for another scene does not.
    #[test]
    fn a_skippable_scene_that_changes_the_world_warns_without_a_skip_handler() {
        let line = || {
            EventActionConfig::NarrativeCue(NarrativeCueActionConfig {
                objective: None,
                speaker: "Chief".to_string(),
                text: "Watch the tail.".to_string(),
                icon: None,
                hint: None,
                dwell: None,
            })
        };
        let on_scene = |key: &str| {
            vec![EventFilterConfig::Cinematic(CinematicFilterConfig {
                key: key.to_string(),
            })]
        };
        let warned = |skippable: bool, actions, handler: Option<Vec<EventFilterConfig>>| {
            let scene = |key: &str, skippable, actions| {
                EventActionConfig::Cinematic(CinematicActionConfig {
                    key: key.to_string(),
                    skippable,
                    steps: vec![SequenceStepConfig {
                        after: Some(1.0),
                        actions,
                        ..Default::default()
                    }],
                })
            };
            let mut s = scenario(
                vec![
                    scene("strike", skippable, actions),
                    scene("other", true, vec![line()]),
                ],
                vec![],
            );
            if let Some(filters) = handler {
                s.events.push(ScenarioEventConfig {
                    label: None,
                    position: None,
                    name: EventConfig::OnCinematicSkipped,
                    once: None,
                    filters,
                    actions: vec![],
                });
            }
            let issues = lint_scenario(
                &s,
                &sections(&[]),
                &ships(&[]),
                &stations(&[]),
                &known(&[]),
                &nova_gameplay::test_support::test_items(),
                &GameStyles::default(),
                &asteroids(),
            );
            let found: Vec<_> = issues
                .iter()
                .filter(|issue| issue.message.contains("OnCinematicSkipped"))
                .collect();
            assert!(found.iter().all(|issue| {
                issue.severity == LintSeverity::Warn
                    && issue.message.contains("strike")
                    && issue.message.contains("Spawn")
            }));
            found.len()
        };
        let spawn = || vec![line(), spawn_object("warship")];

        assert_eq!(warned(true, vec![line()], None), 0, "nothing to lose");
        assert_eq!(warned(true, spawn(), None), 1);
        assert_eq!(warned(false, spawn(), None), 0, "authored unskippable");
        assert_eq!(warned(true, spawn(), Some(on_scene("strike"))), 0);
        assert_eq!(warned(true, spawn(), Some(vec![])), 0, "every scene");
        assert_eq!(warned(true, spawn(), Some(on_scene("other"))), 1);
    }

    /// Ending a scene nobody plays is the `TimerCancel` slip in another
    /// vocabulary: harmless at runtime, and always either a typo or a leftover.
    #[test]
    fn cancelling_a_scene_the_scenario_never_plays_warns() {
        let s = scenario(
            vec![
                EventActionConfig::Cinematic(CinematicActionConfig {
                    key: "strike".to_string(),
                    skippable: true,
                    steps: vec![SequenceStepConfig {
                        after: Some(1.0),
                        ..Default::default()
                    }],
                }),
                EventActionConfig::CancelCinematic(CancelCinematicActionConfig {
                    key: "strke".to_string(),
                }),
            ],
            vec![],
        );
        let issues = lint_scenario(
            &s,
            &sections(&[]),
            &ships(&[]),
            &stations(&[]),
            &known(&[]),
            &nova_gameplay::test_support::test_items(),
            &GameStyles::default(),
            &asteroids(),
        );
        assert!(
            issues.iter().any(|issue| {
                issue.severity == LintSeverity::Warn
                    && issue.message.contains("CancelCinematic")
                    && issue.message.contains("strke")
            }),
            "an unmatched CancelCinematic key must warn: {issues:?}"
        );
    }

    /// The terminal's keywords may name no object. The same words without the
    /// `@` are ordinary ids.
    #[test]
    fn a_terminal_keyword_as_an_object_id_is_an_error() {
        for (id, refused) in [
            ("@player", true),
            ("@lock", true),
            ("player", false),
            ("lock", false),
        ] {
            let s = scenario(vec![spawn_object(id)], vec![]);
            let issues = lint_scenario(
                &s,
                &sections(&[]),
                &ships(&[]),
                &stations(&[]),
                &known(&[]),
                &nova_gameplay::test_support::test_items(),
                &GameStyles::default(),
                &asteroids(),
            );
            let reserved = errors(&issues)
                .iter()
                .any(|issue| issue.message.contains("reserved for the terminal"));
            assert_eq!(reserved, refused, "{id}: {issues:?}");
        }
    }

    /// `/` is reserved for the ids a wreck sever mints (D-T7 second
    /// amendment); an authored object id or ship section id must not use it.
    #[test]
    fn a_slash_in_an_object_or_section_id_is_an_error() {
        let s = scenario(vec![spawn_object("bad/beacon")], vec![]);
        let issues = lint_scenario(
            &s,
            &sections(&[]),
            &ships(&[]),
            &stations(&[]),
            &known(&[]),
            &nova_gameplay::test_support::test_items(),
            &GameStyles::default(),
            &asteroids(),
        );
        assert!(
            errors(&issues).iter().any(|issue| {
                issue.message.contains("bad/beacon") && issue.message.contains("reserved")
            }),
            "a `/` in an object id must error: {issues:?}"
        );

        let ship = ScenarioObjectConfig {
            base: BaseScenarioObjectConfig {
                id: "ship".to_string(),
                name: "ship".to_string(),
                position: Meters3::ZERO,
                rotation: Quat::IDENTITY,
            },
            kind: ScenarioObjectKind::Spaceship(SpaceshipConfig {
                controller: SpaceshipController::AI(AIControllerConfig::default()),
                design: ShipDesignSource::Inline(ShipDesign {
                    sections: vec![SpaceshipSectionConfig {
                        id: "bad/section".to_string(),
                        position: Vec3::ZERO,
                        rotation: Quat::IDENTITY,
                        source: SectionSource::prototype("hull"),
                    }],
                    ..default()
                }),
                ..default()
            }),
        };
        let s = scenario(vec![EventActionConfig::SpawnScenarioObject(ship)], vec![]);
        let issues = lint_scenario(
            &s,
            &sections(&["hull"]),
            &ships(&[]),
            &stations(&[]),
            &known(&[]),
            &nova_gameplay::test_support::test_items(),
            &GameStyles::default(),
            &asteroids(),
        );
        assert!(
            errors(&issues).iter().any(|issue| {
                issue.message.contains("bad/section") && issue.message.contains("reserved")
            }),
            "a `/` in a section id must error: {issues:?}"
        );
    }

    /// A design that names one section id twice is refused whether it is
    /// authored in the catalog (`lint_ship_design_config`) or inline on a
    /// scenario's own spawn (`lint_scenario`).
    #[test]
    fn a_repeated_section_id_is_an_error() {
        let design = ShipDesign {
            sections: vec![
                SpaceshipSectionConfig {
                    id: "dup".to_string(),
                    position: Vec3::ZERO,
                    rotation: Quat::IDENTITY,
                    source: SectionSource::prototype("hull"),
                },
                SpaceshipSectionConfig {
                    id: "dup".to_string(),
                    position: Vec3::new(0.0, 0.0, 1.0),
                    rotation: Quat::IDENTITY,
                    source: SectionSource::prototype("hull"),
                },
            ],
            ..default()
        };

        let prototype = ShipDesignPrototype {
            id: "corvette".into(),
            name: "corvette".to_string(),
            design: design.clone(),
        };
        let catalog_issues = lint_ship_design_config(
            &prototype,
            &sections(&["hull"]),
            &nova_gameplay::test_support::test_items(),
            "corvette",
        );
        assert!(
            catalog_issues
                .iter()
                .any(|issue| issue.message.contains("dup") && issue.message.contains("twice")),
            "a catalog design with a repeated section id must error: {catalog_issues:?}"
        );

        let ship = ScenarioObjectConfig {
            base: BaseScenarioObjectConfig {
                id: "ship".to_string(),
                name: "ship".to_string(),
                position: Meters3::ZERO,
                rotation: Quat::IDENTITY,
            },
            kind: ScenarioObjectKind::Spaceship(SpaceshipConfig {
                controller: SpaceshipController::AI(AIControllerConfig::default()),
                design: ShipDesignSource::Inline(design),
                ..default()
            }),
        };
        let s = scenario(vec![EventActionConfig::SpawnScenarioObject(ship)], vec![]);
        let issues = lint_scenario(
            &s,
            &sections(&["hull"]),
            &ships(&[]),
            &stations(&[]),
            &known(&[]),
            &nova_gameplay::test_support::test_items(),
            &GameStyles::default(),
            &asteroids(),
        );
        assert!(
            errors(&issues)
                .iter()
                .any(|issue| issue.message.contains("dup") && issue.message.contains("twice")),
            "an inline design with a repeated section id must error: {issues:?}"
        );
    }

    /// A decorative ice field with invalid piece count, volume, or fade range
    /// fails loudly at `content lint` before reaching runtime spawn.
    #[test]
    fn an_invalid_ice_field_is_a_lint_error() {
        let mut cfg = IceFieldConfig::starter(7);
        cfg.fade_start = Meters(1_800.0);
        cfg.fade_end = Meters(900.0);
        let obj = ScenarioObjectConfig {
            base: BaseScenarioObjectConfig {
                id: "broken_ice".to_string(),
                name: "broken_ice".to_string(),
                position: Meters3::ZERO,
                rotation: Quat::IDENTITY,
            },
            kind: ScenarioObjectKind::IceField(cfg),
        };
        let s = scenario(vec![EventActionConfig::SpawnScenarioObject(obj)], vec![]);
        let issues = lint_scenario(
            &s,
            &sections(&[]),
            &ships(&[]),
            &stations(&[]),
            &known(&[]),
            &nova_gameplay::test_support::test_items(),
            &GameStyles::default(),
            &asteroids(),
        );
        assert!(
            errors(&issues)
                .iter()
                .any(|issue| issue.message.contains("broken_ice")),
            "invalid ice field must be flagged as a lint error: {issues:?}"
        );
    }

    #[test]
    fn a_cloud_with_no_size_is_a_lint_error_and_a_sound_one_is_not() {
        let broken = |radius| {
            let object = ScenarioObjectConfig {
                base: BaseScenarioObjectConfig {
                    id: "the_cloud".to_string(),
                    name: "the_cloud".to_string(),
                    position: Meters3::ZERO,
                    rotation: Quat::IDENTITY,
                },
                kind: ScenarioObjectKind::Cloud(CloudConfig {
                    radius: Meters(radius),
                    cloud_type: CloudType::Gas,
                    seed: 3,
                    color: CloudColorType::Nearby,
                }),
            };
            let issues = lint_scenario(
                &scenario(vec![EventActionConfig::SpawnScenarioObject(object)], vec![]),
                &sections(&[]),
                &ships(&[]),
                &stations(&[]),
                &known(&[]),
                &nova_gameplay::test_support::test_items(),
                &GameStyles::default(),
                &asteroids(),
            );
            errors(&issues)
                .iter()
                .any(|issue| issue.message.contains("the_cloud"))
        };
        assert!(broken(0.0), "a cloud of no size must be a lint error");
        assert!(!broken(400.0), "a cloud of 400 m has no fault");
    }
}

#[cfg(test)]
mod playlist_policy_lint_tests {
    use super::*;
    use crate::lint::fixtures::{chapter, with_role};

    #[test]
    fn scenario_playlist_lint_allows_silence_and_reports_bad_references() {
        let catalog = GameMusicTracks::default();
        let playlist = |tracks| ScenarioMusicPolicy::Playlist {
            tracks,
            order: MusicPlaylistOrderType::Ordered,
            in_combat: MusicInCombatType::Yield,
        };
        let mut scenario = chapter("test/music");
        assert!(lint_scenario_music(&scenario, &catalog).is_empty());
        scenario.music = Some(playlist(vec![]));
        assert!(lint_scenario_music(&scenario, &catalog).is_empty());

        scenario.music = Some(playlist(vec!["test/missing".into(), "test/missing".into()]));
        let issues = lint_scenario_music(&scenario, &catalog);
        assert_eq!(issues.len(), 2);
        assert!(issues[0].message.contains("unknown track 'test/missing'"));
        assert!(issues[1].message.contains("repeats track 'test/missing'"));

        let mut backdrop = with_role("test/backdrop", ScenarioRole::Backdrop);
        backdrop.music = Some(playlist(vec![]));
        let issues = lint_scenario_music(&backdrop, &catalog);
        assert_eq!(issues.len(), 1);
        assert!(issues[0]
            .message
            .contains("menu backdrop cannot declare music"));
    }
}
