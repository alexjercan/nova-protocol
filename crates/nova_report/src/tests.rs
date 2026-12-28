use bevy::state::app::StatesPlugin;
use nova_gameplay::prelude::ClockFreeze;

use super::*;

/// The tool over a running game, with no renderer and no Office.
fn rig() -> (App, tempfile::TempDir) {
    let folder = tempfile::tempdir().unwrap();
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, StatesPlugin));
    app.insert_state(GameStates::Playing);
    app.init_resource::<ButtonInput<KeyCode>>();
    app.init_resource::<ClockFreeze>();
    app.init_resource::<DebugHud>();
    app.insert_resource(Outbox::start(
        folder.path().join("reports"),
        folder.path().join("office"),
    ));
    app.insert_resource(ReportTool::new("/work/nova".into()));
    app.add_systems(PreUpdate, read_keys);
    app.add_systems(Update, hear_outbox);
    app.add_systems(
        Last,
        send_draft.run_if(|tool: Res<ReportTool>| matches!(tool.phase, Phase::Sending(_))),
    );
    app.update();
    (app, folder)
}

fn press(app: &mut App, key: KeyCode) {
    let mut keys = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
    keys.reset_all();
    keys.press(key);
    app.update();
}

/// The renderer's answer to the screenshot that F10 asked for.
fn give_picture(app: &mut App) {
    let entity = app
        .world_mut()
        .query_filtered::<Entity, With<Screenshot>>()
        .single(app.world())
        .unwrap();
    let image = Image::new_fill(
        bevy::render::render_resource::Extent3d {
            width: 2,
            height: 2,
            depth_or_array_layers: 1,
        },
        bevy::render::render_resource::TextureDimension::D2,
        &[255, 0, 0, 255],
        bevy::render::render_resource::TextureFormat::Rgba8UnormSrgb,
        default(),
    );
    app.world_mut()
        .trigger(ScreenshotCaptured { entity, image });
}

fn is_frozen(app: &App) -> bool {
    app.world()
        .resource::<ClockFreeze>()
        .is_held_by(FreezeOwner::Report)
}

#[test]
fn the_world_stands_still_while_the_box_is_open() {
    let (mut app, _folder) = rig();
    press(&mut app, REPORT_KEYCODE);
    assert!(is_frozen(&app));
    assert!(app.world().resource::<DebugHud>().is_held());
    give_picture(&mut app);
    assert!(app.world().resource::<ReportTool>().is_writing());

    // The game under the box hears no key, and Escape only closes the box.
    press(&mut app, KeyCode::Escape);
    let keys = app.world().resource::<ButtonInput<KeyCode>>();
    assert!(!keys.just_pressed(KeyCode::Escape));
    assert!(!app.world().resource::<ReportTool>().is_open());
    assert!(!is_frozen(&app));
    assert!(!app.world().resource::<DebugHud>().is_held());
}

#[test]
fn a_report_names_the_project_the_scene_and_the_text() {
    let (mut app, folder) = rig();
    press(&mut app, REPORT_KEYCODE);
    give_picture(&mut app);
    let mut tool = app.world_mut().resource_mut::<ReportTool>();
    let Phase::Writing(mut draft) = std::mem::take(&mut tool.phase) else {
        panic!("the box is open");
    };
    draft.text = " The door is red\n\nThe right panel is open.\n".to_owned();
    // A mark that the user did not finish goes along.
    let mut mark = Mark::start(MarkType::Box, egui::pos2(0.0, 0.0));
    mark.drag(egui::pos2(1.0, 1.0));
    draft.open_mark = Some(mark);
    tool.phase = Phase::Sending(draft);
    app.update();
    assert!(!app.world().resource::<ReportTool>().is_open());
    // The end of the game waits until the report is on disk.
    app.world_mut().remove_resource::<Outbox>();

    let reports = folder::StoredReport::waiting(&folder.path().join("reports"));
    let [report] = &reports[..] else {
        panic!("one report: {reports:?}");
    };
    assert_eq!(report.message["path"], "/work/nova");
    assert_eq!(report.message["type"], "ticket.create");
    assert_eq!(report.message["source"], "Game");
    assert_eq!(report.message["title"], "The door is red");
    assert_eq!(
        report.message["body"],
        "The door is red\n\nThe right panel is open.\n\n![marked.png](attachment:marked.png)\n\n![screenshot.png](attachment:screenshot.png)"
    );
    assert_eq!(
        report.message["fields"],
        json!([
            ["Game", format!("Nova Protocol {}", nova_info::APP_VERSION)],
            ["Scene", "Editor"]
        ])
    );
    assert_eq!(report.nonce().len(), 36);
    let files = ["marked.png", "screenshot.png", "log.txt", "world.json.gz"];
    assert_eq!(report.files().collect::<Vec<_>>(), files);
}

#[test]
fn the_title_sanitizes_controls_and_cuts_at_a_utf8_boundary() {
    let text = format!("  Door\t\u{85}{}界\nDetails  ", "x".repeat(249));
    let message = report_message(std::path::Path::new("/work/nova"), &text, "Editor".into());
    assert_eq!(message["title"], format!("Door  {}", "x".repeat(249)));
    assert_eq!(message["body"], text.trim());
}
