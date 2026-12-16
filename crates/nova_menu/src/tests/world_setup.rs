//! The New Game modal: what a seed and a world name are, and what Next,
//! Create, Cancel and Randomize each do to the menu, the session, the worlds
//! folder and the state.

use bevy::{a11y::AccessibilityNode, prelude::*, ui::InteractionDisabled, ui_widgets::Activate};
use nova_gameplay::prelude::*;
use nova_interface::prelude::InterfaceIcons;
use nova_scenario::prelude::{GameStartRoles, OpenWorldSession, RockDesigns};
use nova_ui::widget::{Selected, TextFieldError, TextFieldValue};
use nova_world_base::{
    prelude::{create_world, start_session, starting_station, NovaLayeredWorld, WorldSaveSession},
    test_support::{fixture_cargo_slots, fixture_loaded, fixture_styles},
};

use super::support::{
    app, dummy_scenarios, observe_load_scenario, LoadedScenario, TEST_ROLE_IDS, TEST_START_ID,
};
use crate::{
    preview::{MenuChartPreview, MenuHullPreview},
    scenarios::NewGameScenario,
    world_setup::{
        parse_world_seed, run_new_world, NewWorldRefusalType, SeedDraw, SeedStart,
        SelectedStartRole, StartRoleButton, WorldSeedField, WorldSetupOverlay, WorldsRoot,
    },
};

/// A menu app entered the real way, so the menu panel is built and the
/// menu-gated systems run.
fn menu() -> App {
    let mut app = app();
    app.insert_resource(dummy_scenarios());
    app.world_mut()
        .resource_mut::<NextState<GameStates>>()
        .set(GameStates::MainMenu);
    app.update();
    // After entry, so the menu's own backdrop load is not counted as a start.
    observe_load_scenario(&mut app);
    app
}

fn named(app: &mut App, name: &str) -> Entity {
    let mut names = app.world_mut().query::<(Entity, &Name)>();
    names
        .iter(app.world())
        .find(|(_, found)| found.as_str() == name)
        .map(|(entity, _)| entity)
        .unwrap_or_else(|| panic!("no entity named '{name}'"))
}

fn press(app: &mut App, name: &str) {
    let entity = named(app, name);
    app.world_mut().trigger(Activate { entity });
    app.update();
}

fn overlays(app: &mut App) -> usize {
    app.world_mut()
        .query_filtered::<(), With<WorldSetupOverlay>>()
        .iter(app.world())
        .count()
}

fn seed_text(app: &mut App) -> String {
    app.world_mut()
        .query_filtered::<&TextFieldValue, With<WorldSeedField>>()
        .single(app.world())
        .expect("the modal holds one seed field")
        .0
        .clone()
}

fn type_into(app: &mut App, field: &str, text: &str) {
    let field = named(app, field);
    app.world_mut()
        .entity_mut(field)
        .insert(TextFieldValue(text.to_string()));
    app.update();
}

fn type_seed(app: &mut App, text: &str) {
    type_into(app, "World Seed Field", text);
}

/// What the seed field holds: the typed seed, what the preview last drew,
/// and whether a draw is running.
fn seed_state(app: &mut App) -> (Option<u32>, Option<SeedStart>, bool) {
    let (typed, drawn, drawing) = app
        .world_mut()
        .query_filtered::<(&TextFieldValue, Option<&SeedStart>, Has<SeedDraw>), With<WorldSeedField>>()
        .single(app.world())
        .expect("the modal holds one seed field");
    (parse_world_seed(&typed.0), drawn.cloned(), drawing)
}

/// The most frames [`settle_draw`] runs. A bound on a hung draw, not a
/// timing claim: each frame also yields the thread for a millisecond.
const DRAW_FRAMES: u32 = 20_000;

/// Run frames until the typed seed's chart lands: the draw runs on the
/// worker pool, so it lands a few frames after the seed is typed.
fn settle_draw(app: &mut App) {
    for _ in 0..DRAW_FRAMES {
        let (typed, drawn, drawing) = seed_state(app);
        if !drawing && drawn.is_some_and(|drawn| Some(drawn.seed) == typed) {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(1));
        app.update();
    }
    panic!("the typed seed's chart never landed");
}

fn type_name(app: &mut App, text: &str) {
    type_into(app, "World Name Field", text);
}

/// Point the menu's worlds folder at a scratch one.
fn worlds_at(app: &mut App) -> tempfile::TempDir {
    let root = tempfile::tempdir().unwrap();
    app.insert_resource(WorldsRoot(Some(root.path().to_path_buf())));
    root
}

fn state(app: &App) -> GameStates {
    app.world().resource::<State<GameStates>>().get().clone()
}

#[test]
fn a_world_seed_is_decimal_digits_inside_u32() {
    assert_eq!(parse_world_seed("0"), Some(0));
    assert_eq!(parse_world_seed("4294967295"), Some(u32::MAX));
    assert_eq!(parse_world_seed(" 42 "), Some(42));
    for refused in ["", "   ", "4294967296", "-1", "+1", "12a", "1_000", "0x10"] {
        assert_eq!(parse_world_seed(refused), None, "'{refused}' is not a seed");
    }
}

/// New Game does not leave the menu: it opens the modal on a seed drawn
/// fresh each time it opens.
#[test]
fn new_game_opens_the_modal_with_a_fresh_seed_each_time() {
    let mut app = menu();

    press(&mut app, "New Game Button");
    assert_eq!(overlays(&mut app), 1);
    assert_ne!(
        state(&app),
        GameStates::Playing,
        "opening the modal starts nothing"
    );
    let first = seed_text(&mut app);
    assert!(
        parse_world_seed(&first).is_some(),
        "'{first}' is not a seed"
    );

    press(&mut app, "Cancel New Game Button");
    press(&mut app, "New Game Button");
    let second = seed_text(&mut app);
    assert_ne!(first, second, "a reopened modal drew no new seed");
}

#[test]
fn randomize_writes_a_new_seed_into_the_field() {
    let mut app = menu();
    press(&mut app, "New Game Button");
    let before = seed_text(&mut app);

    press(&mut app, "Randomize Seed Button");

    let after = seed_text(&mut app);
    assert_ne!(before, after);
    assert!(
        parse_world_seed(&after).is_some(),
        "'{after}' is not a seed"
    );
}

#[test]
fn a_bad_seed_is_refused_inline_and_greys_next_until_it_is_fixed() {
    let mut app = menu();
    press(&mut app, "New Game Button");
    let field = named(&mut app, "World Seed Field");
    let next = named(&mut app, "World Next Button");

    type_seed(&mut app, "4294967296");
    assert!(app.world().entity(field).contains::<TextFieldError>());
    assert!(app.world().entity(next).contains::<InteractionDisabled>());

    type_seed(&mut app, "7");
    assert!(!app.world().entity(field).contains::<TextFieldError>());
    settle_draw(&mut app);
    assert!(!app.world().entity(next).contains::<InteractionDisabled>());
}

/// A seed that parses but has no start is refused the same way, off what the
/// preview found for it: no line under the chart says why, the field and Next
/// carry it. A result for another seed than the typed one refuses nothing.
#[test]
fn a_seed_with_no_start_is_refused_inline_and_greys_next() {
    let mut app = menu();
    press(&mut app, "New Game Button");
    let field = named(&mut app, "World Seed Field");
    let next = named(&mut app, "World Next Button");
    type_seed(&mut app, "7");
    settle_draw(&mut app);
    assert!(!app.world().entity(next).contains::<InteractionDisabled>());

    app.world_mut().entity_mut(field).insert(SeedStart {
        seed: 8,
        start: None,
    });
    app.update();
    assert!(
        !app.world().entity(field).contains::<TextFieldError>(),
        "a stale result for another seed refuses nothing"
    );
    settle_draw(&mut app);
    assert!(!app.world().entity(next).contains::<InteractionDisabled>());

    app.world_mut().entity_mut(field).insert(SeedStart {
        seed: 7,
        start: None,
    });
    app.update();
    assert!(app.world().entity(field).contains::<TextFieldError>());
    assert!(app.world().entity(next).contains::<InteractionDisabled>());
}

/// The chart is drawn off the main thread: while the typed seed is drawn,
/// the field is not refused and Next stands greyed, and Next opens once the
/// chart lands.
#[test]
fn next_waits_greyed_while_the_typed_seed_is_drawn() {
    let mut app = menu();
    press(&mut app, "New Game Button");
    settle_draw(&mut app);
    let field = named(&mut app, "World Seed Field");
    let next = named(&mut app, "World Next Button");

    type_seed(&mut app, "7");
    let (_, _, drawing) = seed_state(&mut app);
    assert!(drawing, "a new seed starts a draw");
    assert!(!app.world().entity(field).contains::<TextFieldError>());
    assert!(app.world().entity(next).contains::<InteractionDisabled>());
    press(&mut app, "World Next Button");
    let role_step = named(&mut app, "Role Step");
    assert_eq!(
        app.world().get::<Node>(role_step).unwrap().display,
        Display::None,
        "a press on Next while the seed is drawn stays on the world step"
    );

    settle_draw(&mut app);
    assert!(!app.world().entity(next).contains::<InteractionDisabled>());
}

/// A newer seed supersedes the draw of an older one: only the latest typed
/// seed's chart and start land, and the older result never shows after it.
#[test]
fn a_newer_seed_drops_the_draw_of_an_older_one() {
    let mut app = menu();
    press(&mut app, "New Game Button");
    settle_draw(&mut app);

    type_seed(&mut app, "7");
    type_seed(&mut app, "42");
    settle_draw(&mut app);
    let (_, drawn, _) = seed_state(&mut app);
    assert_eq!(drawn.as_ref().map(|drawn| drawn.seed), Some(42));
    let preview = named(&mut app, "Seed Preview");
    let chart = app
        .world()
        .get::<MenuChartPreview>(preview)
        .expect("the preview drew")
        .clone();

    for _ in 0..20 {
        std::thread::sleep(std::time::Duration::from_millis(1));
        app.update();
    }
    let (_, later, drawing) = seed_state(&mut app);
    assert!(!drawing);
    assert_eq!(later, drawn, "no older draw lands after the newer one");
    assert_eq!(app.world().get::<MenuChartPreview>(preview), Some(&chart));
}

/// Create is the one way into the open world: the typed name becomes the
/// world's folder and its saving session, the typed seed and the selected
/// start role the session, the picker's override is cleared, and the
/// declared start loads.
#[test]
fn create_starts_the_declared_new_game_on_the_typed_seed_as_the_selected_role() {
    let mut app = menu();
    let root = worlds_at(&mut app);
    app.insert_resource(NewGameScenario(Some("practice_run".to_string())));
    press(&mut app, "New Game Button");
    type_name(&mut app, "Long Haul");
    type_seed(&mut app, "12345");
    settle_draw(&mut app);
    press(&mut app, "World Next Button");
    press(
        &mut app,
        &format!("Start Role Button: {}", TEST_ROLE_IDS[1]),
    );

    press(&mut app, "Create World Button");

    let session = app.world().resource::<WorldSaveSession>();
    assert_eq!(session.name(), "Long Haul");
    assert_eq!(session.folder().path, root.path().join("long-haul"));
    assert!(root.path().join("long-haul/world.lock").exists());

    let world = fixture_cargo_slots().install(
        NovaLayeredWorld::from_loaded(
            &fixture_loaded(),
            &fixture_styles(),
            app.world().resource::<GameItems>(),
            app.world().resource::<GameRecipes>(),
            app.world().resource::<GameResearchTree>(),
            app.world().resource::<GameCargoTables>(),
            app.world().resource::<RockDesigns>(),
            nova_scenario::prelude::WorldExtentType::Unbounded,
        )
        .expect("the fixture content arms"),
    );
    let expected = OpenWorldSession {
        seed: 12_345,
        role: TEST_ROLE_IDS[1].into(),
        start: starting_station(12_345, &world)
            .expect("the fixture seed has a living ally station near the origin"),
    };
    assert_eq!(
        app.world().get_resource::<OpenWorldSession>(),
        Some(&expected),
        "Create inserts the seed, the role and the seed's starting station"
    );
    assert_eq!(app.world().resource::<NewGameScenario>().0, None);
    assert_eq!(*app.world().resource::<GameMode>(), GameMode::NewGame);
    assert_eq!(state(&app), GameStates::Playing);
    assert_eq!(
        app.world().resource::<LoadedScenario>().0.as_deref(),
        Some(TEST_START_ID)
    );
    assert_eq!(overlays(&mut app), 0);
}

/// A player who types no name still gets a world: the field opens on a
/// default name, and Create saves the world under it.
#[test]
fn create_on_the_untouched_name_saves_the_world_as_new_world() {
    let mut app = menu();
    let root = worlds_at(&mut app);
    press(&mut app, "New Game Button");
    settle_draw(&mut app);
    press(&mut app, "World Next Button");

    press(&mut app, "Create World Button");

    let session = app.world().resource::<WorldSaveSession>();
    assert_eq!(session.name(), "New World");
    assert_eq!(session.folder().path, root.path().join("new-world"));
    assert_eq!(state(&app), GameStates::Playing);
}

#[test]
fn cancel_closes_only_the_modal() {
    let mut app = menu();
    let before = state(&app);
    press(&mut app, "New Game Button");

    press(&mut app, "Cancel New Game Button");

    assert_eq!(overlays(&mut app), 0);
    assert_eq!(state(&app), before);
    assert!(app.world().get_resource::<OpenWorldSession>().is_none());
    assert_eq!(app.world().resource::<LoadedScenario>().0, None);
}

/// The modal head names the step: `1/2 WORLD` until Next lands, then `2/2 ROLE`.
#[test]
fn the_new_game_head_names_the_step_it_is_on() {
    let mut app = menu();
    worlds_at(&mut app);
    press(&mut app, "New Game Button");
    settle_draw(&mut app);
    let texts = super::support::all_text(&mut app);
    assert!(texts.iter().any(|t| t == "1/2 WORLD"), "{texts:?}");
    assert!(!texts.iter().any(|t| t == "2/2 ROLE"), "{texts:?}");

    press(&mut app, "World Next Button");
    app.update();
    let texts = super::support::all_text(&mut app);
    assert!(texts.iter().any(|t| t == "2/2 ROLE"), "{texts:?}");
    assert!(!texts.iter().any(|t| t == "1/2 WORLD"), "{texts:?}");
}

/// A name whose folder exists is refused under the field, back on the world
/// step: nothing starts, and the existing world's folder is left as it was.
#[test]
fn create_refuses_a_taken_world_name_inline_and_starts_nothing() {
    let mut app = menu();
    let root = worlds_at(&mut app);
    drop(create_world(root.path(), "Taken").unwrap());
    press(&mut app, "New Game Button");
    type_name(&mut app, "taken");
    type_seed(&mut app, "7");
    settle_draw(&mut app);
    press(&mut app, "World Next Button");

    press(&mut app, "Create World Button");

    for (step, display) in [("World Step", Display::Flex), ("Role Step", Display::None)] {
        let step = named(&mut app, step);
        assert_eq!(app.world().get::<Node>(step).unwrap().display, display);
    }
    let field = named(&mut app, "World Name Field");
    let refusal = app
        .world()
        .get::<TextFieldError>(field)
        .expect("the name field is marked invalid");
    assert!(refusal.0.contains("exists"), "{}", refusal.0);
    assert_ne!(state(&app), GameStates::Playing);
    assert!(app.world().get_resource::<WorldSaveSession>().is_none());
    assert!(app.world().get_resource::<OpenWorldSession>().is_none());
    assert_eq!(overlays(&mut app), 1, "the modal stays open");
    let files: Vec<_> = std::fs::read_dir(root.path().join("taken"))
        .unwrap()
        .map(|entry| entry.unwrap().file_name())
        .collect();
    assert_eq!(files, ["world.lock"]);
}

/// The value texts of the named detail rows, in UI child order.
fn row_values(app: &mut App, name: &str) -> Vec<String> {
    let rows = named(app, "Start Role Details Rows");
    let world = app.world();
    world
        .get::<Children>(rows)
        .expect("the details contain rows")
        .iter()
        .filter(|row| {
            world
                .get::<Name>(*row)
                .is_some_and(|found| found.as_str() == name)
        })
        .map(|row| {
            world
                .get::<Children>(row)
                .expect("a detail row has children")
                .iter()
                .rev()
                .find_map(|child| world.get::<Text>(child).map(|text| text.0.clone()))
                .expect("a detail row holds a value text")
        })
        .collect()
}

/// Step 1 draws the typed seed's chart: the cells round its starting
/// station with the station marked and the start inside its cell. Step 2
/// draws each role row with its role's icon, lists every goal without reward amounts,
/// and shows no hull view when the catalog lacks the hull.
#[test]
fn new_game_previews_the_seed_s_start_and_lists_the_role_s_objectives() {
    let mut app = menu();
    press(&mut app, "New Game Button");
    type_seed(&mut app, "42");
    settle_draw(&mut app);
    app.update();

    let preview = named(&mut app, "Seed Preview");
    let chart = app
        .world()
        .get::<MenuChartPreview>(preview)
        .expect("the seed preview carries the seed's chart");
    let stations = chart
        .0
        .marks
        .iter()
        .filter(|mark| {
            matches!(
                mark.kind,
                nova_hud::prelude::ChartSceneMarkType::Station { .. }
            )
        })
        .count();
    assert!(stations >= 1, "seed 42 has a station in reach");
    assert!(!chart.0.cells.is_empty());
    assert!(chart.0.you.is_some(), "the start sits inside its cell");
    let seed_field = named(&mut app, "World Seed Field");
    let drawn = app
        .world()
        .get::<SeedStart>(seed_field)
        .expect("the field knows what the preview drew");
    assert_eq!(drawn.seed, 42);
    assert!(
        drawn.start.is_some(),
        "the field knows the seed has a start"
    );

    press(&mut app, "World Next Button");
    let roles = app.world().resource::<GameStartRoles>().clone();
    let mut drawn = Vec::new();
    for role in roles.iter() {
        let row = named(&mut app, &format!("Start Role Button: {}", role.id));
        let icon = app
            .world()
            .get::<Children>(row)
            .expect("a role row has children")[0];
        let image = app
            .world()
            .get::<ImageNode>(icon)
            .expect("a role row leads with its icon")
            .image
            .clone();
        assert_eq!(
            image,
            app.world().resource::<InterfaceIcons>().role(role.icon),
            "role '{}' draws its own icon",
            role.id
        );
        drawn.push(image);
    }
    assert_ne!(
        drawn[0], drawn[1],
        "two roles with two icons draw two masks"
    );

    press(
        &mut app,
        &format!("Start Role Button: {}", TEST_ROLE_IDS[0]),
    );
    assert_eq!(
        row_values(&mut app, "Start Role Details Objective"),
        vec![
            "1. 6 x Bounties handed in".to_string(),
            "2. 1 x Stations owned".to_string(),
        ]
    );
    let mut hulls = app.world_mut().query::<&MenuHullPreview>();
    assert_eq!(
        hulls.iter(app.world()).count(),
        0,
        "the fixture catalog has no design for the role's hull"
    );
}

/// The owner-approved Difficulty column: each role row draws its rating as
/// filled stars, then outlined slots up to three, and names the count for a
/// screen reader, one star singular.
#[test]
fn each_role_row_rates_its_difficulty_in_stars_and_names_the_count() {
    let mut app = menu();
    press(&mut app, "New Game Button");
    app.update();

    let roles = app.world().resource::<GameStartRoles>().clone();
    let (star, slot) = {
        let icons = app.world().resource::<InterfaceIcons>();
        (icons.rating_star(), icons.rating_slot())
    };
    let mut labels = Vec::new();
    for role in roles.iter() {
        let row = named(&mut app, &format!("Start Role Button: {}", role.id));
        let cell = app
            .world()
            .get::<Children>(row)
            .expect("a role row has children")[2];
        assert_eq!(
            app.world().get::<Name>(cell).map(Name::as_str),
            Some("Start Role Difficulty"),
            "role '{}' ends in its difficulty cell",
            role.id
        );
        let masks: Vec<_> = app
            .world()
            .get::<Children>(cell)
            .expect("a difficulty cell holds its stars")
            .iter()
            .map(|star| app.world().get::<ImageNode>(star).unwrap().image.clone())
            .collect();
        let filled = role.difficulty.stars() as usize;
        assert_eq!(masks.len(), 3, "role '{}' draws three slots", role.id);
        assert!(masks[..filled].iter().all(|mask| *mask == star));
        assert!(masks[filled..].iter().all(|mask| *mask == slot));
        labels.push(
            app.world()
                .get::<AccessibilityNode>(cell)
                .and_then(|node| node.label().map(str::to_string))
                .expect("the difficulty cell is labelled for a screen reader"),
        );
    }
    assert_eq!(
        labels,
        vec![
            "Difficulty: 1 star out of 3".to_string(),
            "Difficulty: 3 stars out of 3".to_string(),
        ]
    );
}

/// Tap `key`: down for one frame, then up.
fn tap(app: &mut App, key: KeyCode) {
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .press(key);
    app.update();
    let mut keys = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
    keys.release(key);
    keys.clear();
    app.update();
}

/// The selected role's id and the ids of the highlighted rows.
fn role_selection(app: &mut App) -> (Option<String>, Vec<String>) {
    let selected = app
        .world_mut()
        .query::<&SelectedStartRole>()
        .single(app.world())
        .expect("the modal holds one role selection")
        .0
        .as_ref()
        .map(ToString::to_string);
    let highlighted = app
        .world_mut()
        .query_filtered::<&StartRoleButton, With<Selected>>()
        .iter(app.world())
        .map(|row| row.0.to_string())
        .collect();
    (selected, highlighted)
}

/// Keyboard role selection: Up and Down step the selection and its
/// highlight through the list on the role step only, stop at either end,
/// and neither they nor Enter or Space start a world.
#[test]
fn arrow_keys_step_the_role_selection_on_the_role_step_and_start_nothing() {
    let mut app = menu();
    let _root = worlds_at(&mut app);
    press(&mut app, "New Game Button");
    let first = (
        Some(TEST_ROLE_IDS[0].to_string()),
        vec![TEST_ROLE_IDS[0].to_string()],
    );
    let second = (
        Some(TEST_ROLE_IDS[1].to_string()),
        vec![TEST_ROLE_IDS[1].to_string()],
    );

    tap(&mut app, KeyCode::ArrowDown);
    assert_eq!(
        role_selection(&mut app),
        first,
        "the world step ignores Down"
    );

    type_seed(&mut app, "12345");
    settle_draw(&mut app);
    press(&mut app, "World Next Button");
    for (key, expected) in [
        (KeyCode::ArrowDown, &second),
        (KeyCode::ArrowDown, &second),
        (KeyCode::ArrowUp, &first),
        (KeyCode::ArrowUp, &first),
        (KeyCode::ArrowDown, &second),
    ] {
        tap(&mut app, key);
        assert_eq!(role_selection(&mut app), *expected, "after {key:?}");
    }

    tap(&mut app, KeyCode::Enter);
    tap(&mut app, KeyCode::Space);
    assert_eq!(role_selection(&mut app), second);
    assert_eq!(overlays(&mut app), 1, "the modal stays open");
    assert_eq!(state(&app), GameStates::MainMenu);
    assert!(app.world().get_resource::<OpenWorldSession>().is_none());
    assert_eq!(app.world().resource::<LoadedScenario>().0, None);
}

/// The world command's New Game is Create without the modal: the same seed
/// and role start the same session and save under the given name. A refused
/// start leaves the folder and the state as they were.
#[test]
fn a_direct_new_world_starts_what_create_starts_and_a_refusal_changes_nothing() {
    let mut app = menu();
    let root = worlds_at(&mut app);
    create_world(root.path(), "Long Haul").expect("the scratch folder takes a world");

    let unknown = run_new_world(app.world_mut(), 12_345, "smuggler", Some("Fresh"));
    assert!(
        matches!(unknown, Err(NewWorldRefusalType::UnknownRole { ref roles }) if roles.len() == TEST_ROLE_IDS.len()),
        "an unknown role names the known ones: {unknown:?}"
    );
    let taken = run_new_world(app.world_mut(), 12_345, TEST_ROLE_IDS[1], Some("Long Haul"));
    assert!(
        matches!(taken, Err(NewWorldRefusalType::Folder(_))),
        "a taken name refuses: {taken:?}"
    );
    app.update();
    assert!(!root.path().join("fresh").exists());
    assert_eq!(app.world().get_resource::<OpenWorldSession>(), None);
    assert_eq!(state(&app), GameStates::MainMenu);

    let done = run_new_world(
        app.world_mut(),
        12_345,
        &TEST_ROLE_IDS[1].to_uppercase(),
        Some("Second Haul"),
    )
    .expect("the fixture seed starts as the role");
    app.update();

    assert_eq!(done.name, "Second Haul");
    let session = app.world().resource::<WorldSaveSession>();
    assert_eq!(session.folder().path, root.path().join("second-haul"));
    let expected = start_session(
        12_345,
        TEST_ROLE_IDS[1].into(),
        &fixture_loaded(),
        &fixture_styles(),
        app.world().resource::<GameItems>(),
        app.world().resource::<GameRecipes>(),
        app.world().resource::<GameResearchTree>(),
        app.world().resource::<GameCargoTables>(),
        app.world().resource::<RockDesigns>(),
    )
    .expect("the fixture seed has a living ally station near the origin");
    assert_eq!(
        app.world().get_resource::<OpenWorldSession>(),
        Some(&expected)
    );
    assert_eq!(*app.world().resource::<GameMode>(), GameMode::NewGame);
    assert_eq!(state(&app), GameStates::Playing);
    assert_eq!(
        app.world().resource::<LoadedScenario>().0.as_deref(),
        Some(TEST_START_ID)
    );

    let again = run_new_world(app.world_mut(), 7, TEST_ROLE_IDS[0], None);
    assert!(
        matches!(again, Err(NewWorldRefusalType::NotOnMenu)),
        "a started run refuses another: {again:?}"
    );
}
