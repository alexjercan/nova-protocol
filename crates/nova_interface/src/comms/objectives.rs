//! The Comms pane's objectives: the open ones, then the completed ones with
//! the newest on top. A run with neither, as an open world mostly is, shows
//! no panel and leaves its width to the messages.

use bevy::{picking::hover::Hovered, prelude::*};
use nova_gameplay::prelude::{GameObjectives, Objective};
use nova_ui::{
    prelude::*,
    screen::{scroll_bar, scroll_row, ScrollViewport},
    widget::{metrics, UiText},
};

use super::{TALK_ROOM_PX, WORDS_PX};

/// The panel's width, in logical px.
const PANEL_W: f32 = 360.0;

/// The most of the pane the panel takes, in percent, so that a small window
/// keeps room for the messages.
const PANEL_MAX_SHARE: f32 = 40.0;

/// The side of a row's diamond, the mark an objective has in flight.
const DIAMOND_PX: f32 = 9.0;

/// The panel, out of the layout while there is nothing to list.
#[derive(Component)]
pub(crate) struct ObjectivesPanel;

/// The node the rows stand in.
#[derive(Component)]
pub(crate) struct ObjectiveRows;

/// What the panel last built, and in which body.
#[derive(Resource, Default)]
pub(crate) struct ObjectivesRuntime {
    body: Option<Entity>,
    /// The open objectives' texts, as drawn.
    pub(super) open: Vec<String>,
    /// The completed objectives' texts, as drawn.
    pub(super) completed: Vec<String>,
}

/// Build the empty panel.
pub(super) fn objectives_panel(split: &mut ChildSpawnerCommands) {
    split
        .spawn((
            ObjectivesPanel,
            Name::new(super::COMMS_OBJECTIVES),
            Node {
                width: px(PANEL_W),
                max_width: percent(PANEL_MAX_SHARE),
                min_height: px(0),
                flex_shrink: 0.0,
                ..default()
            },
        ))
        .with_children(|share| {
            share
                .spawn(page_panel(Val::Auto, Overflow::clip()))
                .with_children(|panel| {
                    panel.spawn(scroll_row()).with_children(|row| {
                        row.spawn((
                            ScrollViewport,
                            Node {
                                flex_direction: FlexDirection::Column,
                                flex_grow: 1.0,
                                flex_basis: px(0),
                                min_width: px(0),
                                min_height: px(0),
                                overflow: Overflow::scroll_y(),
                                ..default()
                            },
                            ScrollPosition::default(),
                            Hovered::default(),
                        ))
                        .with_child((
                            ObjectiveRows,
                            Node {
                                flex_direction: FlexDirection::Column,
                                flex_shrink: 0.0,
                                row_gap: px(metrics::GAP_L),
                                padding: UiRect::bottom(px(TALK_ROOM_PX)),
                                ..default()
                            },
                        ));
                        row.spawn(scroll_bar());
                    });
                });
        });
}

/// Draw the two lists in a new body and when either changes.
pub(crate) fn update_objectives_view(
    mut commands: Commands,
    objectives: Option<Res<GameObjectives>>,
    mut runtime: ResMut<ObjectivesRuntime>,
    q_rows: Query<Entity, With<ObjectiveRows>>,
    mut q_panel: Query<&mut Node, With<ObjectivesPanel>>,
) {
    let (Ok(rows), Ok(mut panel)) = (q_rows.single(), q_panel.single_mut()) else {
        if runtime.body.is_some() {
            *runtime = ObjectivesRuntime::default();
        }
        return;
    };
    let texts = |list: &[Objective]| -> Vec<String> {
        list.iter().map(|one| one.message.clone()).collect()
    };
    let (open, completed) = objectives.map_or_else(default, |objectives| {
        (texts(&objectives.objectives), texts(&objectives.completed))
    });
    if runtime.body == Some(rows) && runtime.open == open && runtime.completed == completed {
        return;
    }

    panel.display = if open.is_empty() && completed.is_empty() {
        Display::None
    } else {
        Display::Flex
    };
    commands.entity(rows).despawn_children();
    commands.entity(rows).with_children(|rows| {
        spawn_block_header(rows, "Objectives", "", |_| {});
        if open.is_empty() {
            rows.spawn((text("None open.", TextRole::Label), Pickable::IGNORE));
        }
        for message in &open {
            spawn_row(rows, message, false);
        }
        if !completed.is_empty() {
            spawn_block_header(rows, "Completed", "", |_| {});
        }
        for message in completed.iter().rev() {
            spawn_row(rows, message, true);
        }
    });
    *runtime = ObjectivesRuntime {
        body: Some(rows),
        open,
        completed,
    };
}

/// One objective: its diamond, hollow while it is open and filled once it is
/// completed, and its text.
fn spawn_row(rows: &mut ChildSpawnerCommands, message: &str, completed: bool) {
    let (mark, ink, fill) = if completed {
        (UiColorType::TextSecondary, UiColorType::TextSecondary, 1.0)
    } else {
        (UiColorType::Accent, UiColorType::TextHover, 0.0)
    };
    rows.spawn((
        Node {
            flex_direction: FlexDirection::Row,
            align_items: AlignItems::FlexStart,
            column_gap: px(metrics::GAP_L),
            flex_shrink: 0.0,
            ..default()
        },
        Pickable::IGNORE,
    ))
    .with_children(|row| {
        row.spawn((
            Node {
                width: px(DIAMOND_PX),
                height: px(DIAMOND_PX),
                flex_shrink: 0.0,
                // On the middle of the text's first line.
                margin: UiRect::new(px(3), px(0), px(WORDS_PX * 0.6 - DIAMOND_PX / 2.0), px(0)),
                border: UiRect::all(px(1.5)),
                ..default()
            },
            UiTransform::from_rotation(Rot2::degrees(45.0)),
            BackgroundColor(Color::NONE),
            BorderColor::all(Color::NONE),
            ThemedFill::alpha(mark, fill),
            ThemedBorder::new(mark),
            Pickable::IGNORE,
        ));
        row.spawn((
            UiText,
            Text::new(message),
            TextFont::from_font_size(WORDS_PX),
            TextColor(Color::NONE),
            ThemedText::new(ink),
            Node {
                flex_grow: 1.0,
                flex_basis: px(0),
                min_width: px(0),
                ..default()
            },
            Pickable::IGNORE,
        ));
    });
}
