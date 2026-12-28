//! The scenario and campaign pickers: which entries are listed and in what
//! order, selection and details, and that the list scrolls on the wheel and
//! clamps at both ends.

use bevy::{prelude::*, ui_widgets::Activate};
use nova_gameplay::prelude::*;
use nova_scenario::prelude::*;
use nova_ui::{
    screen::{scroll_viewports, ScrollViewport},
    widget::Selected,
};
#[cfg(not(target_arch = "wasm32"))]
use nova_world_base::prelude::WorldSaveSession;

use super::support::{
    app, entity_by_name, label_of, observe_load_scenario, LoadedScenario, TEST_BACKDROP_ID,
    TEST_START_ID,
};
use crate::scenarios::{
    CampaignHeader, NewGameScenario, ScenarioRow, ScenariosList, SelectedScenarioId,
    CAMPAIGN_MEMBER_INDENT_PX,
};

/// DoD 1: the scenarios list is a shared `ScrollViewport`, so it moves its
/// `ScrollPosition` on the wheel and CLAMPS the stored offset at both ends
/// against content height - not just the top (lesson
/// bevy-ui-scroll-input-clamps-stored-offset).
#[test]
fn scenarios_list_scrolls_on_wheel_and_clamps() {
    use bevy::{
        ecs::system::RunSystemOnce,
        input::{
            mouse::{MouseScrollUnit, MouseWheel},
            touch::TouchPhase,
        },
    };

    // content 180 in a 100-tall box -> max scroll offset 80.
    let scroll_after = |start_y: f32, wheel_y: f32| -> f32 {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins);
        app.world_mut().init_resource::<Messages<MouseWheel>>();
        app.world_mut().spawn((
            ScenariosList,
            ScrollViewport,
            ScrollPosition(Vec2::new(0.0, start_y)),
            ComputedNode {
                size: Vec2::new(200.0, 100.0),
                content_size: Vec2::new(200.0, 180.0),
                ..default()
            },
        ));
        app.world_mut().write_message(MouseWheel {
            unit: MouseScrollUnit::Line,
            x: 0.0,
            y: wheel_y,
            window: Entity::PLACEHOLDER,
            phase: TouchPhase::Moved,
        });
        app.world_mut()
            .run_system_once(scroll_viewports)
            .expect("scroll system runs");
        app.world_mut()
            .query::<&ScrollPosition>()
            .single(app.world())
            .expect("one scroll position")
            .0
            .y
    };

    // A downward wheel (negative dy) scrolls down; a big one clamps at max.
    assert!(
        scroll_after(0.0, -1.0) > 0.0,
        "wheel moves the scenarios list"
    );
    assert_eq!(
        scroll_after(0.0, -100.0),
        80.0,
        "clamps at the bottom (content - box)"
    );
    // An upward wheel from a mid offset clamps at the top.
    assert_eq!(scroll_after(40.0, 100.0), 0.0, "clamps at the top");
}

// --- Scenarios picker ------------------------------------------------------

fn picker_scenario(id: &str, name: &str) -> (String, ScenarioConfig) {
    (
        id.to_string(),
        ScenarioConfig {
            description: format!("{name} blurb"),
            ..ScenarioConfig::new(
                id,
                name,
                AssetRef::from("dep://base/textures/cubemap.png".to_string()),
                ScenarioWorldType::void(&InterfaceFeatureType::VOID_WORLD),
            )
        },
    )
}

/// A scenario the picker leaves out: menu scenery.
fn picker_backdrop(id: &str, name: &str) -> (String, ScenarioConfig) {
    let (key, mut config) = picker_scenario(id, name);
    config.role = ScenarioRole::Backdrop;
    config.world = ScenarioWorldType::void(&[]);
    (key, config)
}

/// The other one: a handbook practice range, reachable only from a lesson.
fn picker_range(id: &str, name: &str) -> (String, ScenarioConfig) {
    let (key, mut config) = picker_scenario(id, name);
    config.role = ScenarioRole::Lesson;
    (key, config)
}

/// A registry with a listed story entry, a listed mod scenario, the menu
/// backdrop (so `load_menu_ambience` on menu entry still finds its scenario)
/// and a handbook practice range. The picker must show the two chapters and
/// drop both of the other roles.
fn picker_scenarios() -> GameScenarios {
    GameScenarios(bevy::platform::collections::HashMap::from([
        picker_scenario(TEST_START_ID, "Shakedown Run"),
        picker_scenario("practice_run", "Practice Run"),
        picker_backdrop(TEST_BACKDROP_ID, "Menu Ambience"),
        picker_range("drill_stop", "STOP Range"),
    ]))
}

/// Enter the menu with the picker registry; one update runs OnEnter
/// (setup_menu_ui) and the refresh chain, populating the scenario list and
/// default-selecting the first row.
fn scenarios_app() -> App {
    let mut app = app();
    app.insert_resource(picker_scenarios());
    app.world_mut()
        .resource_mut::<NextState<GameStates>>()
        .set(GameStates::MainMenu);
    app.update();
    app
}

fn scenario_row(app: &mut App, id: &str) -> Option<Entity> {
    let mut q = app.world_mut().query::<(Entity, &ScenarioRow)>();
    q.iter(app.world())
        .find(|(_, r)| r.id == id)
        .map(|(e, _)| e)
}

fn scenario_row_ids(app: &mut App) -> Vec<String> {
    let mut q = app.world_mut().query::<&ScenarioRow>();
    let mut ids: Vec<String> = q.iter(app.world()).map(|r| r.id.clone()).collect();
    ids.sort();
    ids
}

/// The rendered row title texts in DISPLAY order: the `ScenariosList`
/// children, in child order, filtered to rows, each read via its "Scenario
/// Name" Text child. This reads what the picker actually spawned (order +
/// label), not the pure sort - the render-output-eyeball guard at the ECS
/// level.
fn scenario_row_labels_in_order(app: &mut App) -> Vec<String> {
    let list = {
        let mut q = app
            .world_mut()
            .query_filtered::<Entity, With<ScenariosList>>();
        q.iter(app.world()).next().expect("scenarios list exists")
    };
    let rows: Vec<Entity> = {
        let children = app
            .world()
            .get::<Children>(list)
            .expect("list has children");
        children
            .iter()
            .filter(|&c| app.world().get::<ScenarioRow>(c).is_some())
            .collect()
    };
    rows.into_iter().map(|row| label_of(app, row)).collect()
}

fn selected_scenario(app: &App) -> Option<String> {
    app.world().resource::<SelectedScenarioId>().0.clone()
}

/// The details pane's name text, read from the stable-named entity (not just
/// `all_texts`, which would also match the row that shares the name).
fn scenario_details_name(app: &mut App) -> Option<String> {
    let ent = entity_by_name(app, "Scenario Details Name")?;
    app.world().get::<Text>(ent).map(|t| t.0.clone())
}

/// The picker lists CHAPTERS and nothing else: the story entry and the mod
/// scenario show; the menu backdrop and the handbook's practice range do not.
/// Fails if either exclusion is dropped.
#[test]
fn scenarios_panel_lists_chapters_and_leaves_out_the_other_roles() {
    let mut app = scenarios_app();
    let ids = scenario_row_ids(&mut app);
    assert!(
        ids.contains(&TEST_START_ID.to_string()),
        "the story entry is listed: {ids:?}"
    );
    assert!(
        ids.contains(&"practice_run".to_string()),
        "the mod scenario is listed: {ids:?}"
    );
    assert!(
        !ids.contains(&TEST_BACKDROP_ID.to_string()),
        "the menu backdrop is NOT listed: {ids:?}"
    );
    assert!(
        !ids.contains(&"drill_stop".to_string()),
        "the practice range is NOT listed: it is reached from its lesson, not          from the picker: {ids:?}"
    );
}

// --- Collapsible campaign headers ------------------------------------------

/// A registry with a two-chapter "Nova Protocol" campaign plus one
/// uncampaigned standalone. The picker must render the campaign as a
/// collapsible header over its ordered members, with the standalone flat
/// below.
fn campaigns_app() -> App {
    let mut app = app();
    app.insert_resource(GameScenarios(bevy::platform::collections::HashMap::from([
        picker_scenario("chap1", "Chapter One"),
        picker_scenario("chap2", "Chapter Two"),
        picker_scenario("standalone", "Standalone"),
    ])));
    app.insert_resource(GameCampaigns(bevy::platform::collections::HashMap::from([
        (
            "nova_protocol".to_string(),
            CampaignConfig {
                id: "nova_protocol".to_string(),
                name: "Nova Protocol".to_string(),
                scenarios: vec!["chap1".to_string(), "chap2".to_string()],
            },
        ),
    ])));
    app.world_mut()
        .resource_mut::<NextState<GameStates>>()
        .set(GameStates::MainMenu);
    app.update();
    app
}

/// The `ScenariosList` children in display order, each tagged `header:<label>`
/// or `row:<label>` - the render-output-eyeball at the ECS level, reading what
/// the picker actually spawned (headers AND rows, in child order).
fn list_display_in_order(app: &mut App) -> Vec<String> {
    let list = {
        let mut q = app
            .world_mut()
            .query_filtered::<Entity, With<ScenariosList>>();
        q.iter(app.world()).next().expect("scenarios list exists")
    };
    let children: Vec<Entity> = app
        .world()
        .get::<Children>(list)
        .map(|c| c.iter().collect())
        .unwrap_or_default();
    children
        .into_iter()
        .filter_map(|c| {
            if app.world().get::<CampaignHeader>(c).is_some() {
                Some(format!("header:{}", label_of(app, c)))
            } else if app.world().get::<ScenarioRow>(c).is_some() {
                Some(format!("row:{}", label_of(app, c)))
            } else {
                None
            }
        })
        .collect()
}

fn campaign_header(app: &mut App, id: &str) -> Option<Entity> {
    let mut q = app.world_mut().query::<(Entity, &CampaignHeader)>();
    q.iter(app.world())
        .find(|(_, h)| h.id == id)
        .map(|(e, _)| e)
}

/// The picker renders a campaign as an expanded header over its members in
/// declared order, then the uncampaigned standalone flat below - the
/// collapsible-grouping contract.
#[test]
fn picker_renders_collapsible_campaign_header_over_ordered_members() {
    let mut app = campaigns_app();
    assert_eq!(
        list_display_in_order(&mut app),
        vec![
            "header:[-] Nova Protocol".to_string(),
            "row:Chapter One".to_string(),
            "row:Chapter Two".to_string(),
            "row:Standalone".to_string(),
        ],
        "expanded header, then members in campaign order, then the \
         uncampaigned standalone"
    );
}

/// Clicking a campaign header collapses it (members vanish, marker flips to
/// `[+]`); clicking again expands it (members return, marker `[-]`). Drives
/// the real toggle observer + refresh through the spawn path.
#[test]
fn toggling_a_campaign_header_collapses_and_expands_its_members() {
    let mut app = campaigns_app();
    let header = campaign_header(&mut app, "nova_protocol").expect("campaign header");

    app.world_mut().trigger(Activate { entity: header });
    app.update();
    assert_eq!(
        list_display_in_order(&mut app),
        vec![
            "header:[+] Nova Protocol".to_string(),
            "row:Standalone".to_string(),
        ],
        "collapsed: members hidden, marker [+], standalone still shown"
    );

    let header = campaign_header(&mut app, "nova_protocol").expect("header persists");
    app.world_mut().trigger(Activate { entity: header });
    app.update();
    assert_eq!(
        list_display_in_order(&mut app),
        vec![
            "header:[-] Nova Protocol".to_string(),
            "row:Chapter One".to_string(),
            "row:Chapter Two".to_string(),
            "row:Standalone".to_string(),
        ],
        "re-expanded: members return in order, marker [-]"
    );
}

/// DoD 2: a campaign MEMBER row is indented under its header and an uncampaigned row is
/// not, so the grouping reads at a glance (owner feedback 2026-07-29). Reads the
/// spawned `Node`, not a colour: the indent is the row's left margin.
#[test]
fn campaign_member_rows_are_indented_under_their_header() {
    let mut app = campaigns_app();

    let row_node = |app: &mut App, id: &str| -> Node {
        let row = scenario_row(app, id).expect("row exists");
        app.world().get::<Node>(row).expect("row Node").clone()
    };

    for member in ["chap1", "chap2"] {
        let node = row_node(&mut app, member);
        assert_eq!(
            node.margin.left,
            px(CAMPAIGN_MEMBER_INDENT_PX),
            "{member} is inset under its header"
        );
        // INSET, not shifted: a `list_row`'s `percent(100)` plus an outside
        // margin would make the row wider than the pane and overhang the
        // details divider (it did, visibly).
        assert_eq!(
            node.width,
            Val::Auto,
            "{member} sizes to the pane MINUS its indent, not 100% + indent"
        );
    }

    let standalone = row_node(&mut app, "standalone");
    assert_eq!(
        standalone.margin.left,
        px(0.0),
        "an uncampaigned scenario stays flush with the headers"
    );
    assert_eq!(
        standalone.width,
        percent(100),
        "an un-indented row keeps the shared list_row width"
    );
}

/// DoD 1: the two-pane screens' LIST pane cannot give up width to its sibling, so the
/// split is a property of the screen and not of the selection.
///
/// The symptom this pins was measured in the real app, where text actually measures:
/// `cargo run --example menu_scenarios --features debug` walked the shipped scenarios
/// and logged a list pane swinging 141..331 px (a 190 px spread) purely from which row
/// was selected. A headless rig measures every text node as zero-width and cannot
/// reproduce that, so THIS test pins the layout property that fixed it and the example
/// rig stays the evidence.
#[test]
fn two_pane_list_panes_cannot_shrink() {
    let mut app = campaigns_app();

    let node_named = |app: &mut App, name: &str| -> Node {
        let mut q = app.world_mut().query::<(&Name, &Node)>();
        q.iter(app.world())
            .find(|(n, _)| n.as_str() == name)
            .map(|(_, node)| node.clone())
            .unwrap_or_else(|| panic!("{name} exists"))
    };

    // The pin has TWO sides, and either one alone still overflows the panel:
    // the list pane must not shrink, AND the details pane must absorb the
    // slack it refuses (grow) and be allowed to fall below its content width
    // (`min_width: 0`, so long text wraps instead of pushing the row wider).
    for (list, details) in [
        ("Scenarios List", "Scenario Details Panel"),
        ("Mods Left Pane", "Mod Details Panel"),
    ] {
        let node = node_named(&mut app, list);
        assert_eq!(
            node.flex_shrink, 0.0,
            "{list} must not shrink for its sibling details pane"
        );
        assert_eq!(
            node.flex_grow, 0.0,
            "{list} must not grow into slack either"
        );
        assert_eq!(node.width, percent(40), "{list} keeps its fixed share");

        let node = node_named(&mut app, details);
        assert_eq!(node.flex_grow, 1.0, "{details} absorbs the slack");
        assert_eq!(
            node.min_width,
            px(0),
            "{details} may shrink below its content and wrap"
        );
    }
}

/// A mid-campaign chapter is directly selectable and launchable for replay:
/// selecting chapter two feeds the details pane and its Play button loads
/// chapter two itself - not the earlier chapter, not the canned start.
#[test]
fn a_campaign_member_is_selectable_and_launchable() {
    let mut app = campaigns_app();
    observe_load_scenario(&mut app);

    let member_row = scenario_row(&mut app, "chap2").expect("member row exists");
    app.world_mut().trigger(Activate { entity: member_row });
    app.update();

    assert_eq!(
        selected_scenario(&app).as_deref(),
        Some("chap2"),
        "the member is selected"
    );
    assert_eq!(
        scenario_details_name(&mut app).as_deref(),
        Some("Chapter Two"),
        "the details pane renders the member"
    );

    let play = entity_by_name(&mut app, "Scenario Play Button").expect("play button");
    app.world_mut().trigger(Activate { entity: play });
    app.update();
    assert_eq!(
        app.world().resource::<LoadedScenario>().0.as_deref(),
        Some("chap2"),
        "playing the member loads it directly - a mid-campaign replay"
    );
}

/// Membership cannot expose a backdrop. The content lint refuses a campaign
/// that names one (`nova_scenario::lint`), and the picker refuses it a second
/// time: a header over a backdrop renders no row for it, so a mod that ships
/// past the lint still cannot put scenery in the player's list.
#[test]
fn a_campaign_naming_a_backdrop_still_renders_no_row_for_it() {
    let mut app = app();
    app.insert_resource(GameScenarios(bevy::platform::collections::HashMap::from([
        picker_scenario("chap1", "Chapter One"),
        picker_backdrop(TEST_BACKDROP_ID, "Menu Ambience"),
    ])));
    app.insert_resource(GameCampaigns(bevy::platform::collections::HashMap::from([
        (
            "nova_protocol".to_string(),
            CampaignConfig {
                id: "nova_protocol".to_string(),
                name: "Nova Protocol".to_string(),
                scenarios: vec!["chap1".to_string(), TEST_BACKDROP_ID.to_string()],
            },
        ),
    ])));
    app.world_mut()
        .resource_mut::<NextState<GameStates>>()
        .set(GameStates::MainMenu);
    app.update();

    assert_eq!(
        list_display_in_order(&mut app),
        vec![
            "header:[-] Nova Protocol".to_string(),
            "row:Chapter One".to_string(),
        ],
        "the header lists its launchable chapter and nothing else"
    );
    assert!(
        !scenario_row_ids(&mut app).contains(&TEST_BACKDROP_ID.to_string()),
        "and the backdrop is not selectable through its campaign either"
    );
}

/// The list default-selects the first row (sorted by name), and the details
/// pane renders that scenario's name.
#[test]
fn scenarios_panel_default_selects_first_and_renders_details() {
    let mut app = scenarios_app();
    // Sorted by name: "Practice Run" < "Shakedown Run".
    assert_eq!(selected_scenario(&app).as_deref(), Some("practice_run"));
    assert_eq!(
        scenario_details_name(&mut app).as_deref(),
        Some("Practice Run"),
        "the details pane renders the default selection"
    );
}

/// Clicking a row selects that scenario: `SelectedScenarioId` moves, the
/// highlight moves, and the details pane rebuilds with its name.
#[test]
fn clicking_a_scenario_row_selects_it_and_renders_its_details() {
    let mut app = scenarios_app();
    let story_row = scenario_row(&mut app, TEST_START_ID).expect("story row");

    app.world_mut().trigger(Activate { entity: story_row });
    app.update();

    assert_eq!(selected_scenario(&app).as_deref(), Some(TEST_START_ID));
    let story_row = scenario_row(&mut app, TEST_START_ID).unwrap();
    let practice_row = scenario_row(&mut app, "practice_run").unwrap();
    assert!(
        app.world().entity(story_row).contains::<Selected>(),
        "the clicked row is highlighted"
    );
    assert!(
        !app.world().entity(practice_row).contains::<Selected>(),
        "the previous selection is cleared"
    );
    assert_eq!(
        scenario_details_name(&mut app).as_deref(),
        Some("Shakedown Run"),
        "the details pane renders the clicked scenario"
    );
}

/// The details pane's Play button hands off exactly like New Game AND
/// (delivery guard) loads the CHOSEN scenario, not the canned start: playing
/// practice_run must fire `LoadScenario` for practice_run, not shakedown_run.
#[test]
fn play_button_hands_off_and_loads_the_chosen_scenario() {
    let mut app = scenarios_app();
    observe_load_scenario(&mut app);

    // practice_run is the default selection; its Play button carries its id.
    let play = entity_by_name(&mut app, "Scenario Play Button").expect("play button");
    app.world_mut().trigger(Activate { entity: play });
    app.update();

    assert_eq!(
        app.world().resource::<NewGameScenario>().0.as_deref(),
        Some("practice_run"),
        "Play records the scenario override"
    );
    assert_eq!(*app.world().resource::<GameMode>(), GameMode::NewGame);
    assert_eq!(
        *app.world().resource::<State<GameStates>>().get(),
        GameStates::Playing
    );
    assert_eq!(
        app.world().resource::<LoadedScenario>().0.as_deref(),
        Some("practice_run"),
        "the chosen scenario is loaded, not the canned New Game start"
    );
}

/// A fixed-seed generated chapter is a picker row that plays session-only:
/// Play loads it with no `OpenWorldSession` and, on desktop, no
/// `WorldSaveSession`, so nothing of it is saved and the leave flow's
/// Load last save is never offered for it.
#[test]
fn playing_a_fixed_seed_chapter_from_the_picker_keeps_no_save_session() {
    let (key, mut bounded) = picker_scenario("bounded_belt", "Bounded Belt");
    bounded.world = ScenarioWorldType::Generated(GeneratedWorldConfig {
        seed: Some(42),
        bounds: None,
        extent: WorldExtentType::Unbounded,
        interface: InterfaceFeatureType::ALL.to_vec(),
    });
    let mut app = app();
    app.insert_resource(GameScenarios(bevy::platform::collections::HashMap::from([
        (key, bounded),
        picker_scenario(TEST_START_ID, "Shakedown Run"),
        picker_backdrop(TEST_BACKDROP_ID, "Menu Ambience"),
    ])));
    app.world_mut()
        .resource_mut::<NextState<GameStates>>()
        .set(GameStates::MainMenu);
    app.update();
    observe_load_scenario(&mut app);

    // "Bounded Belt" sorts first, so it is the default selection and its
    // Play button is the one on the details pane.
    assert!(scenario_row(&mut app, "bounded_belt").is_some());
    assert_eq!(selected_scenario(&app).as_deref(), Some("bounded_belt"));
    let play = entity_by_name(&mut app, "Scenario Play Button").expect("play button");
    app.world_mut().trigger(Activate { entity: play });
    app.update();

    assert_eq!(
        *app.world().resource::<State<GameStates>>().get(),
        GameStates::Playing
    );
    assert_eq!(
        app.world().resource::<LoadedScenario>().0.as_deref(),
        Some("bounded_belt")
    );
    assert!(
        app.world().get_resource::<OpenWorldSession>().is_none(),
        "a fixed seed takes no session"
    );
    #[cfg(not(target_arch = "wasm32"))]
    assert!(
        app.world().get_resource::<WorldSaveSession>().is_none(),
        "a picker launch saves nothing"
    );
}

/// The flat baseline (the interim campaign grouping is superseded by the collapsible-
/// header UI): the picker lists every scenario that is not a backdrop, sorted by
/// display name, and a backdrop does not render. Reads the ACTUAL spawned row Text in
/// child order through the real spawn path, so it would catch a spawn path that ignored
/// the sort or the backdrop filter.
#[test]
fn picker_rows_render_flat_name_sorted() {
    let mut app = app();
    app.insert_resource(GameScenarios(bevy::platform::collections::HashMap::from([
        picker_scenario("shakedown", "Shakedown Run"),
        picker_scenario("broadside", "Broadside"),
        picker_scenario("drift_yard", "Drift Yard"),
        picker_backdrop(TEST_BACKDROP_ID, "Menu Ambience"),
    ])));
    app.world_mut()
        .resource_mut::<NextState<GameStates>>()
        .set(GameStates::MainMenu);
    app.update();

    assert_eq!(
        scenario_row_labels_in_order(&mut app),
        vec![
            "Broadside".to_string(),
            "Drift Yard".to_string(),
            "Shakedown Run".to_string(),
        ],
        "rows render sorted by display name; the backdrop does not render"
    );
}

/// The picker fills on the way into the menu, after a boot that ran frames
/// first.
///
/// The shipped boot order, which every other fixture here skips: the content
/// merge publishes `GameScenarios` while the app is still Loading, so its
/// change tick is already old by the time the picker's refresher is first asked
/// whether it has work. The menu build used to reset `SelectedScenarioId` to
/// arm the refresh, and dropping the selection from the gate opened the
/// Scenarios tab with nothing in it - while every other test here still passed,
/// because they all insert the registry on the frame before they enter.
#[test]
fn the_picker_fills_after_a_boot_that_ran_frames_before_the_menu() {
    let mut app = app();
    app.insert_resource(picker_scenarios());
    for _ in 0..3 {
        app.update();
    }
    app.world_mut()
        .resource_mut::<NextState<GameStates>>()
        .set(GameStates::MainMenu);
    app.update();
    app.update();

    assert!(
        !scenario_row_ids(&mut app).is_empty(),
        "the Scenarios tab opened with an empty list after a normal boot"
    );
    assert!(
        app.world().resource::<SelectedScenarioId>().0.is_some(),
        "nothing was selected, so the details pane has nothing to draw"
    );
}
