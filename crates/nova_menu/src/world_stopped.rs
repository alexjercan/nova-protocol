//! The World stopped report: the one modal that tells the player which world
//! ended after its Load handed it back, in which sector, and why.
//!
//! Ownership: `nova_world_base` decides that a sector fault ends the world
//! ([`WorldSectorFaulted`]); `load_screen::end_faulted_world` tears the world
//! down and owes this report. This module only draws it and takes the
//! acknowledgement. The report says nothing about the save on disk beyond the
//! fact that earlier saves are kept: the save loaded, so its Load row stays
//! as the listing reads it.

use bevy::{
    prelude::*,
    ui_widgets::{observe, Activate},
};
use nova_gameplay::prelude::GameStates;
use nova_ui::{
    prelude::REPORT_Z,
    theme,
    theme::UiColorType,
    widget::{panel, ThemedRadius, ThemedText},
};
use nova_world_base::prelude::WorldSectorFaulted;

use crate::widgets::{button, dialog_buttons, dialog_list, dialog_node, dialog_span, dialog_text};

/// The World stopped report the menu owes, `None` once acknowledged.
#[derive(Resource, Default, Debug)]
pub(crate) struct WorldStoppedReport(pub(crate) Option<WorldSectorFaulted>);

/// Marker for the report overlay root.
#[derive(Component)]
pub(crate) struct WorldStoppedOverlay;

/// Raise the report while the menu owes one, and take it down when the player
/// acknowledges it. The fault ends the world while it plays, so the report is
/// owed before the menu stands; it is drawn on the first menu frame.
pub(crate) fn sync_world_stopped_overlay(
    mut commands: Commands,
    report: Res<WorldStoppedReport>,
    q_existing: Query<Entity, With<WorldStoppedOverlay>>,
) {
    if !report.is_changed() {
        return;
    }
    for entity in q_existing.iter() {
        commands.entity(entity).despawn();
    }
    let Some(faulted) = &report.0 else {
        return;
    };

    commands
        .spawn((
            WorldStoppedOverlay,
            DespawnOnExit(GameStates::MainMenu),
            Name::new("World Stopped Overlay"),
            // A modal blocker: the menu behind it must not take a click while
            // the player has not read why the world ended.
            Pickable {
                should_block_lower: true,
                is_hoverable: false,
            },
            // ABSOLUTE for the reason the safe-mode report gives: the menu's
            // hidden screens still take layout space.
            Node {
                position_type: PositionType::Absolute,
                top: px(0),
                left: px(0),
                width: percent(100),
                height: percent(100),
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                ..default()
            },
            nova_ui::widget::scrim(),
            GlobalZIndex(REPORT_Z),
        ))
        .with_children(|parent| {
            parent
                .spawn((
                    Name::new("World Stopped Panel"),
                    dialog_node(420.0),
                    ThemedRadius::panel(),
                    panel(),
                ))
                .with_children(|parent| {
                    parent
                        .spawn(dialog_text("World Stopped Text"))
                        .with_children(|parent| {
                            parent.spawn((
                                Name::new("World Stopped Banner"),
                                dialog_span("WORLD STOPPED", 28.0),
                                TextColor(theme::semantic::THREAT),
                            ));
                            parent.spawn((
                                Name::new("World Stopped World"),
                                dialog_span(faulted.name.clone(), 16.0),
                                TextColor(Color::NONE),
                                ThemedText::new(UiColorType::TextBody),
                            ));
                            parent
                                .spawn(dialog_list("World Stopped Rows"))
                                .with_children(|parent| {
                                    for (name, line) in [
                                        (
                                            "World Stopped Sector",
                                            format!(
                                                "Sector {} could not be prepared.",
                                                faulted.coord
                                            ),
                                        ),
                                        ("World Stopped Cause", faulted.cause.clone()),
                                        (
                                            "World Stopped Saves",
                                            "Saves written before this are kept.".to_string(),
                                        ),
                                    ] {
                                        parent.spawn((
                                            Name::new(name),
                                            dialog_span(line, 13.0),
                                            TextColor(Color::NONE),
                                            ThemedText::new(UiColorType::TextMuted),
                                        ));
                                    }
                                });
                        });
                    parent
                        .spawn(dialog_buttons("World Stopped Buttons"))
                        .with_children(|parent| {
                            parent.spawn((
                                Name::new("World Stopped Acknowledge Button"),
                                button("OK"),
                                observe(on_acknowledge_world_stopped),
                            ));
                        });
                });
        });
}

/// Acknowledge the report. It closes the modal and nothing else.
fn on_acknowledge_world_stopped(_activate: On<Activate>, mut report: ResMut<WorldStoppedReport>) {
    report.0 = None;
}
