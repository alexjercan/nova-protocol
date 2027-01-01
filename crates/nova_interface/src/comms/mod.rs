//! The TAB interface's Comms pane: the run's objectives, open and completed,
//! and every line said to the player in it, oldest first.
//!
//! The rows are the HUD's [`StoryFeed`], which the scenario keeps from its
//! load to its unload and a world save keeps with it. The pane adds nothing
//! to the feed and marks nothing in it.
//!
//! Lines in a row from one speaker stand in one block: the face, and beside it
//! the name over all of their words, each line with the time it was said. The list opens at the newest line and
//! stays there as lines arrive, unless the player scrolled up.
//!
//! # Module layout
//!
//! | Module | Concern |
//! | --- | --- |
//! | `objectives` | The panel of open and completed objectives. |
//! | `observe` | The pane's block of the channel player view, read off what the pane built. |

mod objectives;
mod observe;

use bevy::{picking::hover::Hovered, prelude::*, text::LineHeight};
use nova_hud::prelude::{
    hint_mark, hint_row, message_line_height, MessageText, StoryFeed, StoryLine,
};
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
/// The size of the hint under a line.
const HINT_PX: f32 = 15.0;

/// The size of a speaker's name.
const NAME_PX: f32 = 14.0;

/// The size of the time in front of a line.
const TIME_PX: f32 = 14.0;

/// The room a time takes in front of the words. A line with no time leaves it
/// empty, so that all words of a block start in one column.
const TIME_W: f32 = 60.0;

/// The widest a line runs, so the eye finds the next row on a wide window.
const LINE_MAX_W: f32 = 960.0 + TIME_W;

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
    /// The words of the newest block, where the speaker's next line goes.
    words: Option<Entity>,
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
        spawn_block_header(head, "Messages", "", |_| {});
    });

    let from = if fresh {
        lines.len().saturating_sub(DRAWN_MAX)
    } else {
        runtime.drawn.len()
    };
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
    });
    let mut open = if fresh { None } else { runtime.words };
    for at in from..lines.len() {
        let line = &lines[at];
        let words = match open {
            Some(words) if same_speaker(&lines[at - 1], line) => words,
            _ => spawn_block(&mut commands, rows, line, asset_server.as_deref()),
        };
        commands
            .entity(words)
            .with_children(|words| spawn_line(words, line));
        open = Some(words);
    }
    *runtime = CommsRuntime {
        body: Some(rows),
        drawn: lines.to_vec(),
        words: open,
    };
}

/// One line: the time it was said, and its words.
///
/// The time is absolute, in the padding of the line, so only the words decide
/// the line's height.
fn spawn_line(words: &mut ChildSpawnerCommands, line: &StoryLine) {
    words
        .spawn((
            Node {
                flex_direction: FlexDirection::Column,
                flex_shrink: 0.0,
                padding: UiRect::left(px(TIME_W)),
                ..default()
            },
            Pickable::IGNORE,
        ))
        .with_children(|row| {
            if let Some(said_at) = line.said_at {
                row.spawn((
                    Name::new("Comms Line Time"),
                    UiText,
                    Text::new(said_at_text(said_at)),
                    TextFont::from_font_size(TIME_PX),
                    time_line_height(&line.text),
                    TextColor(Color::NONE),
                    ThemedText::new(UiColorType::TextSecondary),
                    Node {
                        position_type: PositionType::Absolute,
                        left: px(0),
                        top: px(0),
                        ..default()
                    },
                    Pickable::IGNORE,
                ));
            }
            row.spawn((
                MessageText::new(line.text.clone(), WORDS_PX, UiColorType::TextHover),
                Pickable::IGNORE,
            ));
            if let Some(hint) = &line.hint {
                row.spawn((
                    Name::new("Comms Line Hint"),
                    hint_row(),
                    children![
                        hint_mark(HINT_PX),
                        (
                            MessageText::new(hint.clone(), HINT_PX, UiColorType::TextSecondary),
                            Pickable::IGNORE,
                        ),
                    ],
                ));
            }
        });
}

/// The line height that makes a time as tall as the first line of `words`.
fn time_line_height(words: &str) -> LineHeight {
    match message_line_height(words) {
        LineHeight::RelativeToFont(lines) => LineHeight::RelativeToFont(lines * WORDS_PX / TIME_PX),
        fixed => fixed,
    }
}

/// Seconds on the scenario clock as `00:16`, or `1:04:12` from an hour on.
fn said_at_text(secs: f64) -> String {
    let secs = secs.max(0.0) as u64;
    let (hours, minutes, secs) = (secs / 3_600, secs / 60 % 60, secs % 60);
    if hours > 0 {
        format!("{hours}:{minutes:02}:{secs:02}")
    } else {
        format!("{minutes:02}:{secs:02}")
    }
}

/// Whether one speaker says both lines.
fn same_speaker(before: &StoryLine, line: &StoryLine) -> bool {
    before.speaker == line.speaker && before.icon == line.icon
}

/// The block of one speaker's lines in a row, under the last one in `rows`:
/// the face, and beside it the name. Returns the column the words go in.
fn spawn_block(
    commands: &mut Commands,
    rows: Entity,
    line: &StoryLine,
    asset_server: Option<&AssetServer>,
) -> Entity {
    let words = commands
        .spawn((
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
        .with_child((
            UiText,
            Text::new(line.speaker.to_uppercase()),
            TextFont::from_font_size(NAME_PX),
            TextColor(Color::NONE),
            ThemedText::new(UiColorType::Accent),
            Pickable::IGNORE,
        ))
        .id();
    commands
        .spawn((
            Node {
                max_width: px(LINE_MAX_W),
                flex_direction: FlexDirection::Row,
                flex_shrink: 0.0,
                column_gap: px(metrics::GAP_L),
                padding: UiRect::top(px(metrics::GAP_XL)),
                ..default()
            },
            Pickable::IGNORE,
            ChildOf(rows),
        ))
        .with_children(|row| spawn_face(row, line, asset_server))
        .add_child(words);
    words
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

#[cfg(test)]
mod tests {
    use super::*;

    fn line(speaker: &str, text: &str) -> StoryLine {
        StoryLine {
            hint: None,
            speaker: speaker.to_string(),
            text: text.to_string(),
            dwell: None,
            icon: None,
            said_at: None,
        }
    }

    #[test]
    fn a_time_reads_as_a_clock_and_gets_hours_after_one() {
        assert_eq!(said_at_text(0.4), "00:00");
        assert_eq!(said_at_text(16.9), "00:16");
        assert_eq!(said_at_text(3_599.9), "59:59");
        assert_eq!(said_at_text(3_852.0), "1:04:12");
    }

    #[test]
    fn a_line_shows_its_time_and_a_line_of_an_older_save_shows_none() {
        let mut app = App::new();
        app.add_systems(Startup, |mut commands: Commands| {
            commands.spawn(Node::default()).with_children(|words| {
                spawn_line(words, &line("Adler", "old"));
                spawn_line(
                    words,
                    &StoryLine {
                        hint: None,
                        said_at: Some(16.0),
                        ..line("Adler", "new")
                    },
                );
            });
        });
        app.update();
        let world = app.world_mut();
        let times: Vec<String> = world
            .query_filtered::<&Text, Without<MessageText>>()
            .iter(world)
            .map(|time| time.0.clone())
            .collect();
        assert_eq!(times, ["00:16"]);
    }

    /// The words of each block, top to bottom.
    fn blocks(app: &mut App) -> Vec<Vec<String>> {
        let world = app.world_mut();
        let rows = world
            .query_filtered::<Entity, With<CommsRows>>()
            .single(world)
            .expect("the pane has one list");
        let under = |entity: Entity| -> Vec<Entity> {
            world
                .get::<Children>(entity)
                .map_or_else(Vec::new, |children| children.to_vec())
        };
        under(rows)
            .into_iter()
            .map(|block| {
                under(block)
                    .into_iter()
                    .flat_map(under)
                    .flat_map(under)
                    .filter_map(|part| world.get::<MessageText>(part))
                    .map(|said| said.text.clone())
                    .collect()
            })
            .collect()
    }

    #[test]
    fn a_speakers_lines_in_a_row_share_one_block() {
        let mut app = App::new();
        app.init_resource::<CommsRuntime>()
            .insert_resource(StoryFeed(vec![
                line("Adler", "one"),
                line("Adler", "two"),
                line("Rina", "three"),
            ]))
            .add_systems(Update, update_comms_view);
        app.world_mut().spawn(CommsHead);
        app.world_mut().spawn(CommsRows);
        app.world_mut()
            .spawn((CommsLog, ScrollPosition::default(), ComputedNode::default()));

        app.update();
        assert_eq!(blocks(&mut app), [vec!["one", "two"], vec!["three"]]);

        // Lines that arrive while the pane is open.
        let mut feed = app.world_mut().resource_mut::<StoryFeed>();
        feed.0.extend([line("Rina", "four"), line("Adler", "five")]);
        app.update();
        assert_eq!(
            blocks(&mut app),
            [vec!["one", "two"], vec!["three", "four"], vec!["five"]]
        );
    }
}
