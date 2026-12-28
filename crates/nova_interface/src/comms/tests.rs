//! Tests for the Comms pane: what it draws of the feed and the objectives, and
//! where the list stands as lines arrive.

use nova_gameplay::prelude::{GameObjectives, Objective};
use nova_ui::screen::clamp_viewports;

use super::*;
use crate::{
    pane::InterfacePaneType,
    pointer_rig::{pane_pointer_rig, settle, PanePointerRig},
};

fn line(speaker: &str, text: &str) -> StoryLine {
    StoryLine {
        speaker: speaker.to_string(),
        text: text.to_string(),
        dwell: None,
        icon: None,
    }
}

/// The pane's body and its view system over the pointer rig, with `lines`
/// in the feed.
fn comms_rig(lines: Vec<StoryLine>) -> PanePointerRig {
    use bevy::{ecs::system::RunSystemOnce, state::app::StatesPlugin};
    use nova_gameplay::PauseStates;

    let mut rig = pane_pointer_rig();
    let app = &mut rig.app;
    app.add_plugins(StatesPlugin);
    app.insert_state(PauseStates::Interface);
    app.insert_resource(InterfacePaneType::Comms);
    nova_gameplay::test_support::show_every_interface_feature(app);
    app.insert_resource(StoryFeed(lines));
    app.init_resource::<CommsRuntime>();
    app.init_resource::<GameObjectives>();
    app.init_resource::<ObjectivesRuntime>();
    app.add_systems(Update, (update_comms_view, update_objectives_view));
    app.add_systems(
        PostUpdate,
        clamp_viewports.after(bevy::ui::UiSystems::Layout),
    );
    app.world_mut()
        .run_system_once(|mut commands: Commands| {
            commands
                .spawn(Node {
                    width: px(900),
                    height: px(400),
                    ..default()
                })
                .with_children(comms_body);
        })
        .expect("the body spawns");
    settle(&mut rig.app);
    rig
}

fn say(app: &mut App, said: StoryLine) {
    app.world_mut().resource_mut::<StoryFeed>().0.push(said);
    settle(app);
}

/// Every text under the list, top to bottom.
fn drawn(app: &mut App) -> Vec<String> {
    let log = log(app.world_mut());
    texts_under(app, log)
}

/// Every text under `root`, top to bottom.
fn texts_under(app: &mut App, root: Entity) -> Vec<String> {
    fn walk(world: &World, at: Entity, out: &mut Vec<String>) {
        // A message is laid out in runs under its text, by a system of the HUD.
        if let Some(message) = world.get::<MessageText>(at) {
            out.push(message.text.clone());
        } else if let Some(text) = world.get::<Text>(at) {
            out.push(text.0.clone());
        }
        for child in world.get::<Children>(at).into_iter().flatten() {
            walk(world, *child, out);
        }
    }
    let mut out = Vec::new();
    walk(app.world(), root, &mut out);
    out
}

fn log(world: &mut World) -> Entity {
    world
        .query_filtered::<Entity, With<CommsLog>>()
        .single(world)
        .expect("the pane has one list")
}

/// The list's offset and how far it can go.
fn offset(app: &mut App) -> (f32, f32) {
    let world = app.world_mut();
    let log = log(world);
    (
        world.get::<ScrollPosition>(log).expect("it scrolls").0.y,
        max_scroll_y(world.get::<ComputedNode>(log)),
    )
}

#[test]
fn a_second_line_from_one_speaker_leaves_out_the_name() {
    let mut rig = comms_rig(vec![
        line("Rina", "One."),
        line("Rina", "Two."),
        line("Tomas", "Three."),
    ]);
    assert_eq!(
        drawn(&mut rig.app),
        ["R", "RINA", "One.", "Two.", "T", "TOMAS", "Three."]
    );
    say(&mut rig.app, line("Tomas", "Four."));
    assert_eq!(drawn(&mut rig.app).last().unwrap(), "Four.");
    assert_eq!(
        drawn(&mut rig.app).len(),
        8,
        "one text for a line that goes on"
    );
}

#[test]
fn the_empty_note_goes_when_the_first_line_comes() {
    let mut rig = comms_rig(Vec::new());
    assert_eq!(drawn(&mut rig.app), ["No messages yet."]);
    say(&mut rig.app, line("Rina", "One."));
    assert_eq!(drawn(&mut rig.app), ["R", "RINA", "One."]);
}

#[test]
fn a_feed_of_another_run_replaces_the_lines() {
    let mut rig = comms_rig(vec![line("Rina", "One."), line("Rina", "Two.")]);
    rig.app.world_mut().resource_mut::<StoryFeed>().0 =
        vec![line("Tomas", "Three."), line("Tomas", "Four.")];
    settle(&mut rig.app);
    assert_eq!(drawn(&mut rig.app), ["T", "TOMAS", "Three.", "Four."]);
}

/// The list opens at the newest line, follows new ones there, and leaves a
/// player who scrolled up where they are.
#[test]
fn the_list_follows_the_newest_line_until_the_player_scrolls_up() {
    let many = (0..40)
        .map(|at| line(&format!("S{at}"), "Some words."))
        .collect();
    let mut rig = comms_rig(many);
    let (at, end) = offset(&mut rig.app);
    assert!(end > 0.0, "forty lines are taller than the pane");
    assert_eq!(at, end, "it opens at the end");

    say(&mut rig.app, line("Rina", "New."));
    let (at, longer) = offset(&mut rig.app);
    assert!(longer > end);
    assert_eq!(at, longer, "it follows");

    let world = rig.app.world_mut();
    let list = log(world);
    world.get_mut::<ScrollPosition>(list).unwrap().0.y = 100.0;
    settle(&mut rig.app);
    say(&mut rig.app, line("Rina", "Newer."));
    assert_eq!(offset(&mut rig.app).0, 100.0, "it stays put");
}

#[test]
fn a_long_log_draws_its_newest_lines_and_counts_the_rest() {
    let many = (0..DRAWN_MAX + 5)
        .map(|at| line("Rina", &format!("Line {at}.")))
        .collect();
    let mut rig = comms_rig(many);
    let texts = drawn(&mut rig.app);
    assert_eq!(texts[..4], ["5 older messages", "R", "RINA", "Line 5."]);
    assert_eq!(texts.last().unwrap(), &format!("Line {}.", DRAWN_MAX + 4));
}

#[test]
fn the_objectives_stand_open_first_and_then_completed_newest_first() {
    let mut rig = comms_rig(Vec::new());
    let app = &mut rig.app;
    let world = app.world_mut();
    let panel = world
        .query_filtered::<Entity, With<objectives::ObjectivesPanel>>()
        .single(world)
        .expect("the pane has one objectives panel");
    let display = |app: &App| app.world().get::<Node>(panel).unwrap().display;
    assert_eq!(display(app), Display::None, "nothing to list");

    let named = |names: &[&str]| names.iter().map(|one| Objective::new(one, one)).collect();
    app.insert_resource(GameObjectives {
        objectives: named(&["Dock."]),
        completed: named(&["Lock.", "Match."]),
    });
    settle(app);
    assert_eq!(display(app), Display::Flex);
    assert_eq!(
        texts_under(app, panel),
        [
            "OBJECTIVES",
            "1",
            "Dock.",
            "COMPLETED",
            "2",
            "Match.",
            "Lock."
        ]
    );
}
