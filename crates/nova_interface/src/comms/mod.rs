//! The TAB interface's Comms pane: the run's objectives, open and completed,
//! and every line said to the player in it, oldest first.
//!
//! The rows are the HUD's [`StoryFeed`], which the scenario keeps from its
//! load to its unload and a world save keeps with it. The pane adds nothing
//! to the feed and marks nothing in it.
//!
//! A line shows the speaker's face, name and words. A second line in a row
//! from one speaker leaves out the face and the name. The list opens at the
//! newest line and stays there as lines arrive, unless the player scrolled
//! up.
//!
//! # Module layout
//!
//! | Module | Concern |
//! | --- | --- |
//! | `objectives` | The panel of open and completed objectives. |
//! | `observe` | The pane's block of the channel player view, read off what the pane built. |

mod objectives;
mod observe;
#[cfg(test)]
mod tests;

use bevy::{picking::hover::Hovered, prelude::*};
use nova_hud::prelude::{MessageText, StoryFeed, StoryLine};
use nova_ui::{
    prelude::*,
    screen::{max_scroll_y, scroll_bar, scroll_row, ScrollViewport},
    theme::BORDER_W,
    widget::{metrics, UiText},
};

use self::objectives::{objectives_panel, update_objectives_view, ObjectivesRuntime};
pub(crate) use self::observe::observe_comms;

/// Glob-import surface: `use nova_interface::comms::prelude::*`.
pub mod prelude {
    pub use super::{COMMS_LOG, COMMS_OBJECTIVES, COMMS_PANE};
}

/// The name of the Comms pane's body.
pub const COMMS_PANE: &str = "CommsPane";

/// The name of the objectives panel, left of the messages.
pub const COMMS_OBJECTIVES: &str = "CommsObjectives";

/// The name of the scrolling list of lines.
pub const COMMS_LOG: &str = "CommsLog";

/// The side of a speaker's face, in logical px.
const FACE_PX: f32 = 72.0;

/// The size of a line's words. Above the panel text roles: this is prose to
/// read, not a figure to glance at.
const WORDS_PX: f32 = 18.0;

/// The size of a speaker's name.
const NAME_PX: f32 = 14.0;

/// The widest a line runs, so the eye finds the next row on a wide window.
const LINE_MAX_W: f32 = 960.0;

/// The empty room under the last row of both lists. The dialogue box stands
/// over the foot of the pane, so without it a message up would cover the end of
/// the list with no way to scroll it clear.
const TALK_ROOM_PX: f32 = 140.0;

/// The most lines drawn when the pane opens; a longer log says how many
/// older lines it leaves out. An open world has no end to its log, and every
/// line is a text layout.
const DRAWN_MAX: usize = 200;

/// Past the end of any list. Layout draws the end for it and
/// `clamp_viewports` stores the real offset.
const TO_THE_END: f32 = 1.0e6;

/// The head over the messages.
#[derive(Component)]
pub(crate) struct CommsHead;

/// The scrolling container the lines stand in.
#[derive(Component)]
pub(crate) struct CommsLog;

/// The node the lines are children of, inside [`CommsLog`].
#[derive(Component)]
pub(crate) struct CommsRows;

/// What the pane last built, and in which body.
#[derive(Resource, Default)]
pub(crate) struct CommsRuntime {
    body: Option<Entity>,
    drawn: Vec<StoryLine>,
}

/// Build the Comms pane body: the objectives and the messages, side by side.
pub(crate) fn comms_body(body: &mut ChildSpawnerCommands) {
    body.spawn((Name::new(COMMS_PANE), page_split()))
        .with_children(|split| {
            objectives_panel(split);
            messages_panel(split);
        });
}

/// The head and the list of lines.
fn messages_panel(split: &mut ChildSpawnerCommands) {
    split
        .spawn(page_panel(Val::Auto, Overflow::clip()))
        .with_children(|panel| {
            panel.spawn((
                CommsHead,
                Node {
                    flex_direction: FlexDirection::Column,
                    flex_shrink: 0.0,
                    ..default()
                },
            ));
            panel.spawn(scroll_row()).with_children(|row| {
                row.spawn((
                    CommsLog,
                    Name::new(COMMS_LOG),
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
                    ScrollPosition(Vec2::new(0.0, TO_THE_END)),
                    Hovered::default(),
                ))
                .with_child((
                    CommsRows,
                    Node {
                        flex_direction: FlexDirection::Column,
                        flex_shrink: 0.0,
                        padding: UiRect::bottom(px(TALK_ROOM_PX)),
                        ..default()
                    },
                ));
                row.spawn(scroll_bar());
            });
        });
}

/// Draw the feed: every line in a new body, and only the new lines after
/// that. A feed that no longer starts with the drawn lines is another
/// scenario's or a loaded one, and is drawn from the start.
pub(crate) fn update_comms_view(
    mut commands: Commands,
    feed: Option<Res<StoryFeed>>,
    asset_server: Option<Res<AssetServer>>,
    mut runtime: ResMut<CommsRuntime>,
    q_head: Query<Entity, With<CommsHead>>,
    q_rows: Query<Entity, With<CommsRows>>,
    mut q_log: Query<(&mut ScrollPosition, &ComputedNode), With<CommsLog>>,
) {
    let (Ok(head), Ok(rows), Ok((mut scroll, node))) =
        (q_head.single(), q_rows.single(), q_log.single_mut())
    else {
        if runtime.body.is_some() {
            *runtime = CommsRuntime::default();
        }
        return;
    };
    let lines: &[StoryLine] = feed.as_deref().map_or(&[], |feed| &feed.0);
    let fresh = runtime.body != Some(rows) || !lines.starts_with(&runtime.drawn);
    if !fresh && lines.len() == runtime.drawn.len() {
        return;
    }

    commands.entity(head).despawn_children();
    commands.entity(head).with_children(|head| {
        spawn_block_header(head, "Messages", count_text(lines.len()), |_| {});
    });

    let from = if fresh {
        lines.len().saturating_sub(DRAWN_MAX)
    } else {
        runtime.drawn.len()
    };
    // The first row drawn: it shows its speaker whoever spoke before it.
    let first = if fresh { from } else { 0 };
    if fresh || runtime.drawn.is_empty() {
        commands.entity(rows).despawn_children();
    }
    let at_the_end = scroll.0.y >= max_scroll_y(Some(node)) - 1.0;
    if fresh || at_the_end {
        scroll.0.y = TO_THE_END;
    }
    commands.entity(rows).with_children(|log| {
        if lines.is_empty() {
            log.spawn((text("No messages yet.", TextRole::Label), Pickable::IGNORE));
        }
        if fresh && from > 0 {
            log.spawn((
                text(format!("{from} older messages"), TextRole::Label),
                Pickable::IGNORE,
            ));
        }
        for at in from..lines.len() {
            let goes_on = at > first && same_speaker(&lines[at - 1], &lines[at]);
            spawn_line(log, &lines[at], goes_on, asset_server.as_deref());
        }
    });
    runtime.body = Some(rows);
    runtime.drawn = lines.to_vec();
}

/// The head's count: `1 message`, `12 messages`; none for an empty log.
fn count_text(lines: usize) -> String {
    match lines {
        0 => String::new(),
        1 => "1 message".to_string(),
        many => format!("{many} messages"),
    }
}

/// Whether one speaker says both lines.
fn same_speaker(before: &StoryLine, line: &StoryLine) -> bool {
    before.speaker == line.speaker && before.icon == line.icon
}

/// One line: the face, then the name over the words. A line that `goes_on`
/// from the one above keeps the words in the same column and leaves the face
/// and the name out.
fn spawn_line(
    log: &mut ChildSpawnerCommands,
    line: &StoryLine,
    goes_on: bool,
    asset_server: Option<&AssetServer>,
) {
    let above = if goes_on {
        metrics::GAP_S
    } else {
        metrics::GAP_XL
    };
    log.spawn((
        Node {
            max_width: px(LINE_MAX_W),
            flex_direction: FlexDirection::Row,
            flex_shrink: 0.0,
            column_gap: px(metrics::GAP_L),
            padding: UiRect::top(px(above)),
            ..default()
        },
        Pickable::IGNORE,
    ))
    .with_children(|row| {
        if goes_on {
            row.spawn((
                Node {
                    width: px(FACE_PX),
                    flex_shrink: 0.0,
                    ..default()
                },
                Pickable::IGNORE,
            ));
        } else {
            spawn_face(row, line, asset_server);
        }
        row.spawn((
            Node {
                flex_direction: FlexDirection::Column,
                flex_grow: 1.0,
                flex_basis: px(0),
                min_width: px(0),
                row_gap: px(metrics::GAP_S),
                ..default()
            },
            Pickable::IGNORE,
        ))
        .with_children(|words| {
            if !goes_on {
                words.spawn((
                    UiText,
                    Text::new(line.speaker.to_uppercase()),
                    TextFont::from_font_size(NAME_PX),
                    TextColor(Color::NONE),
                    ThemedText::new(UiColorType::Accent),
                    Pickable::IGNORE,
                ));
            }
            words.spawn((
                MessageText::new(line.text.clone(), WORDS_PX, UiColorType::TextHover),
                Pickable::IGNORE,
            ));
        });
    });
}

/// The speaker's face in the theme's picture well; the name's first letter for
/// a speaker with no picture.
fn spawn_face(
    row: &mut ChildSpawnerCommands,
    line: &StoryLine,
    asset_server: Option<&AssetServer>,
) {
    row.spawn((
        Node {
            width: px(FACE_PX),
            height: px(FACE_PX),
            flex_shrink: 0.0,
            align_items: AlignItems::Center,
            justify_content: JustifyContent::Center,
            border: UiRect::all(px(BORDER_W)),
            overflow: Overflow::clip(),
            ..default()
        },
        BackgroundColor(Color::NONE),
        BorderColor::all(Color::NONE),
        ThemedSurface(UiSurfaceType::Preview),
        Pickable::IGNORE,
    ))
    .with_children(|well| match (&line.icon, asset_server) {
        (Some(icon), Some(server)) => {
            well.spawn((
                ImageNode::new(icon.resolve(server)),
                Node {
                    width: percent(100),
                    height: percent(100),
                    ..default()
                },
                Pickable::IGNORE,
            ));
        }
        _ => {
            let letter: String = line.speaker.chars().take(1).collect();
            well.spawn((
                UiText,
                Text::new(letter.to_uppercase()),
                TextFont::from_font_size(FACE_PX / 2.0),
                TextColor(Color::NONE),
                ThemedText::new(UiColorType::Accent),
                Pickable::IGNORE,
            ));
        }
    });
}

/// Draws the Comms pane's objectives and lines.
pub(crate) struct CommsPanePlugin;

impl Plugin for CommsPanePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<CommsRuntime>();
        app.init_resource::<ObjectivesRuntime>();
        app.add_systems(
            Update,
            (update_comms_view, update_objectives_view).in_set(CommsPaneSystems),
        );
    }
}

/// System set for the Comms pane's per-frame work.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct CommsPaneSystems;
