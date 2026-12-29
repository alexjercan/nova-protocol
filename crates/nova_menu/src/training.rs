//! The Training handbook: a main-menu modal of short, visual lessons, reached
//! from the `Lessons` row of the menu card, and the first-launch prompt in the
//! bottom-left corner.
//!
//! The screen is the menu's own list-beside-details language ([`nova_ui::screen`]),
//! NOT the command CRT: there is no CRT casing, no prompt and no text
//! input anywhere in here. The lesson list is on the left under its category
//! headers; on the right one tip fills the pane - a 16:9 demonstration across
//! the top and a text box holding everything else under it.
//!
//! ONE TIP, ONE SCREEN. There is no page cursor and no Prev/Next: anything that
//! would have been a second page is its own lesson with its own id. That is
//! what lets the list be the table of contents and lets Viewed mean the player
//! saw a whole thing.
//!
//! TWO SURFACES, TWO JOBS. The `Lessons` row in the menu card is the permanent
//! way in and is always there, and the handbook's first row always offers
//! Basic Training: a click selects it like a lesson, and its details pane
//! `Start` button launches it. The bottom-left corner is a NOTICE CENTRE, not a
//! training widget: it holds the one-off OFFER to a player who has just
//! installed the game, and under it a field note - one fact read off the
//! catalog, with the way into the lesson that owns it.
//!
//! The prompt is remembered as a SETTING ([`TrainingPromptSetting`]), not as
//! progress. Starting Basic Training or answering `Not now` writes `Hidden`,
//! and Settings > Interface is where it comes back. The field note is switched
//! the same way ([`FieldNoteSetting`]): `Don't show again` on the card writes
//! `Hidden`, and the same Settings tab brings it back.
//!
//! THE LESSONS ARE CONTENT. `TrainingCatalog` is merged by `register_bundles`
//! from the base bundle's `Lesson` items plus every enabled mod's; this module
//! draws whatever it is handed and names no lesson id anywhere.

use bevy::{
    picking::hover::Hovered,
    prelude::*,
    ui_widgets::{observe, Activate, Button},
};
use nova_gameplay::prelude::*;
use nova_hud::prelude::{spawn_binding_chips, KeyGlyphs, MessageText, NovaHudAssets};
use nova_input::prelude::InputBindings;
use nova_scenario::prelude::{GameScenarios, TrainingStart};
use nova_training::prelude::*;
use nova_ui::{
    screen::{
        details_pane, footer_back_slot, list_detail_screen, list_pane, overlay_root, scroll_bar,
        scroll_column, scroll_row, scroll_viewport,
    },
    theme,
    theme::UiColorType,
    widget::{
        action_row, button_stack, group_stack, list_row,
        metrics::{CONTROL_H, GAP, GAP_L, GAP_S, PANEL_PAD_MENU, TEXT_LABEL},
        panel, panel_head, tag, text, ButtonSpec, PanelHeadType, Selected, TextRole, ThemedBorder,
        ThemedFill, ThemedRadius, ThemedText, UiText,
    },
};

use crate::{
    menu_ui::{MenuCardFrame, MENU_CARD_MARGIN},
    safe_mode::ModReportOverlay,
    scenarios::NewGameScenario,
    settings::{FieldNoteSetting, TrainingPromptSetting},
    widgets::{back_button, close_screen, row_group, MenuScreen},
    world_setup::WorldSetupOverlay,
};

/// Marker for the Training modal root, toggled by the Training button.
#[derive(Component)]
pub(crate) struct TrainingPanel;

/// The scrollable column holding the category headers and lesson rows.
#[derive(Component)]
pub(crate) struct TrainingList;

/// The lesson details side panel: title, pages, bindings and actions.
#[derive(Component)]
pub(crate) struct TrainingDetailsPanel;

/// The one-line progress summary above the two panes.
#[derive(Component)]
pub(crate) struct TrainingProgressLabel;

/// One clickable lesson row.
#[derive(Component)]
pub(crate) struct LessonRow {
    pub(crate) id: LessonId,
}

/// A lesson row's state badge, carrying the state it was drawn for so
/// [`sync_lesson_rows`] can tell a badge that is still right from one that is
/// stale without re-reading its text.
#[derive(Component)]
pub(crate) struct LessonStatusBadge(pub(crate) LessonStatus);

/// The Basic Training row at the head of the lesson list. A click selects
/// it; only the details pane's `Start` button launches the course.
#[derive(Component)]
pub(crate) struct BasicTrainingRow;

/// A launch into a scenario from the handbook: the details-pane Practice
/// button with the practice range it hands off to, and the `Start` button
/// Basic Training's details pane carries.
///
/// The Practice LABEL is the screen's, not the lesson's: every practice button
/// says the same word, so the player learns one control rather than reading a
/// different invitation on every tip.
#[derive(Component)]
pub(crate) struct LessonPractice {
    pub(crate) scenario: String,
}

/// What every Practice button says.
const PRACTICE_LABEL: &str = "Practice";

/// What Basic Training's launch button says. Not `Practice`: the course is the
/// whole first flight, not a range behind one tip.
const START_LABEL: &str = "Start";

/// The list row's title for the course. The details pane uses the tutorial
/// scenario's own name.
const BASIC_TRAINING_TITLE: &str = "Basic Training";

/// The bottom-left notice corner. Hidden while any menu modal is open, so
/// nothing reaches past the modal. What it HOLDS decides its own visibility:
/// the corner is a notice centre, not a single notice.
#[derive(Component)]
pub(crate) struct MenuAside;

/// The first-launch offer to fly Basic Training, one notice in the corner.
/// Hidden for good once the player has answered it.
#[derive(Component)]
pub(crate) struct TrainingPromptCard;

/// The field-note notice: one fact from the handbook, and the way into the
/// lesson it came from.
#[derive(Component)]
pub(crate) struct MenuFieldNoteCard;

/// The note card's `Open lesson` action, and the lesson it opens.
#[derive(Component)]
pub(crate) struct MenuFieldNoteLesson {
    pub(crate) id: LessonId,
}

/// The selected lesson's demonstration, held while it finishes loading.
///
/// The same two-step the scenario picker's thumbnail takes, and for the same
/// reason: an image can only be validated once it is IN memory (is it a plain
/// 2D texture the UI pipeline can bind?), so a still-loading handle is parked
/// here and [`poll_lesson_media`] re-arms the details refresh when it lands.
/// Without it a lesson opened before its art loaded would show the fallback
/// until the player clicked something else.
#[derive(Resource, Default)]
pub(crate) struct PendingLessonMedia(pub(crate) Option<Handle<Image>>);

/// A running sprite-sheet demonstration: which cell to draw next, and when.
///
/// The sheet is cut by the AUTHORED grid, not by anything in the file - an
/// image says nothing about where its cells are - so the frame count lives here and
/// the layout was built from the lesson's own `columns`/`rows`.
#[derive(Component)]
pub(crate) struct LessonLoop {
    frames: u32,
    timer: Timer,
}

/// One entry the handbook list can select.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum TrainingEntryType {
    /// The Basic Training course at the head of the list. Not a catalog
    /// lesson: selecting it marks nothing Viewed.
    BasicTraining,
    /// One catalog lesson.
    Lesson(LessonId),
}

impl TrainingEntryType {
    /// The lesson id, or `None` for Basic Training.
    pub(crate) fn lesson_id(&self) -> Option<&str> {
        match self {
            Self::BasicTraining => None,
            Self::Lesson(id) => Some(id.as_str()),
        }
    }
}

/// The entry the details pane renders. `None` until the list populates -
/// `refresh_training_list` default-selects the first lesson (Basic Training
/// when the catalog is empty) and repairs a stale pick.
#[derive(Resource, Default)]
pub(crate) struct SelectedTrainingEntry(pub(crate) Option<TrainingEntryType>);

/// How wide the notice corner is, in logical pixels.
///
/// Wide enough to read across the room, because this is a first impression a
/// player meets once. At the supported narrow window (640 wide) the
/// `max_width: 40%` beside it wins instead: 40 percent of 640 is 256, and the
/// menu card is 280 wide with a 40-pixel margin, so the two never touch.
const ASIDE_W: f32 = 520.0;

/// The modal's share of the window, matching the Mods and Scenarios screens.
const PANEL_PCT: f32 = 85.0;

/// The least height of the lesson text box, in logical pixels: its padding and
/// border, the title line, three lines of the lesson, the action strip on one
/// line, and the gap on each side of the lesson. In a pane so narrow that the
/// strip wraps (640x600 above 100%), fewer lines show and the lesson scrolls.
const TEXT_BOX_MIN_H: f32 =
    2.0 * (theme::BORDER_W + GAP_L) + 21.0 + GAP + 3.0 * 17.0 + GAP + CONTROL_H;

/// Spawn the Training modal, hidden until the Training button toggles it.
///
/// Both panes spawn EMPTY: writing [`SelectedTrainingEntry`] marks it changed, which
/// re-arms the refreshers to fill them on the first Update after entry - one
/// population path for entry, selection and a live catalog change alike, the
/// same shape the mods and scenarios screens use.
pub(crate) fn spawn_training_panel(commands: &mut Commands) {
    commands
        .spawn((
            DespawnOnExit(GameStates::MainMenu),
            Name::new("Training Panel Root"),
            TrainingPanel,
            MenuScreen,
            overlay_root(),
        ))
        .with_children(|parent| {
            parent
                .spawn((
                    Name::new("Training Panel"),
                    Node {
                        flex_direction: FlexDirection::Column,
                        width: percent(PANEL_PCT),
                        height: percent(PANEL_PCT),
                        padding: UiRect::all(px(PANEL_PAD_MENU)),
                        border: UiRect::all(px(theme::BORDER_W)),
                        ..default()
                    },
                    ThemedRadius::panel(),
                    panel(),
                ))
                .with_children(|parent| {
                    // The head every menu window opens with. The progress
                    // summary rides the head row rather than taking a line of
                    // its own: it is a readout, not a heading, and the head is
                    // competing with the lesson list for the top of a 600px
                    // window.
                    parent
                        .spawn((
                            Name::new("Training Head"),
                            panel_head("Lessons", PanelHeadType::Inset, &[]),
                        ))
                        .with_child((
                            Name::new("Training Progress"),
                            TrainingProgressLabel,
                            UiText,
                            Text::new(String::new()),
                            TextFont {
                                font_size: FontSize::Px(TEXT_LABEL),
                                ..default()
                            },
                            TextLayout::new(Justify::Left, LineBreak::NoWrap),
                            TextColor(Color::NONE),
                            ThemedText::new(UiColorType::TextSecondary),
                            Node {
                                flex_shrink: 0.0,
                                ..default()
                            },
                        ));

                    parent.spawn((
                        Name::new("Training Content"),
                        list_detail_screen(
                            (
                                Name::new("Training Left Pane"),
                                list_pane(),
                                children![(
                                    Name::new("Training List Row"),
                                    scroll_row(),
                                    children![
                                        (
                                            Name::new("Training List"),
                                            TrainingList,
                                            // Basic Training, then one group
                                            // per category: the group gap
                                            // takes the place of the row gap.
                                            Node {
                                                row_gap: group_stack().row_gap,
                                                ..scroll_column()
                                            },
                                            scroll_viewport(),
                                        ),
                                        (Name::new("Training List Scroll Bar"), scroll_bar(),),
                                    ],
                                )],
                            ),
                            (
                                Name::new("Training Details Panel"),
                                TrainingDetailsPanel,
                                details_pane(),
                            ),
                        ),
                    ));

                    parent.spawn((
                        Name::new("Training Footer"),
                        footer_back_slot((
                            Name::new("Training Back Button"),
                            back_button("Back"),
                            observe(on_training_back),
                        )),
                    ));
                });
        });
}

/// Spawn the bottom-left notice corner and the notices in it: the first-launch
/// offer to fly Basic Training, and one field note from the handbook.
///
/// BOTTOM-LEFT because the menu card is bottom-right and the backdrop owns the
/// middle. The corner is built once per menu entry and never reconciled - what
/// it holds does not change while the player looks at it, which is exactly the
/// "do not rotate it while visible" rule the note needs. Answering the prompt
/// writes [`TrainingPromptSetting::Hidden`] and `sync_menu_aside` takes THAT
/// notice down on the next frame; the note stays, because it was never an
/// offer to answer.
///
/// The note is the LAST child, so the corner grows upward from a fixed bottom
/// edge and the note sits in the same place whether the prompt is above it or
/// not.
pub(crate) fn spawn_menu_aside(commands: &mut Commands, note: Option<&FieldNote>) {
    let aside = commands
        .spawn((
            DespawnOnExit(GameStates::MainMenu),
            Name::new("Menu Aside"),
            MenuAside,
            Node {
                position_type: PositionType::Absolute,
                left: px(MENU_CARD_MARGIN),
                bottom: px(MENU_CARD_MARGIN),
                width: px(ASIDE_W),
                // 40 percent, not a rounder number: the menu card is 280px wide at
                // right:40, so at the 640px floor the corner has
                // 640 - 280 - 40 - 40 = 280px before the two cards touch. 40
                // percent (256px there) leaves a gap, and on a desk monitor the
                // fixed width wins long before the percentage does.
                max_width: percent(40),
                ..group_stack()
            },
            children![(
                Name::new("Training Prompt"),
                TrainingPromptCard,
                notice_card(),
                ThemedRadius::panel(),
                panel(),
                children![
                    (
                        Name::new("Training Prompt Header"),
                        text("New pilot", TextRole::Heading)
                    ),
                    (
                        Name::new("Training Prompt Blurb"),
                        UiText,
                        Text::new(
                            "Never flown one of these? Basic Training covers the \
                         controls in a few minutes.",
                        ),
                        TextFont {
                            font_size: FontSize::Px(13.0),
                            ..default()
                        },
                        TextColor(Color::NONE),
                        ThemedText::new(UiColorType::TextBody),
                    ),
                    (
                        Name::new("Training Prompt Actions"),
                        action_row(JustifyContent::FlexStart),
                        children![
                            (
                                Name::new("Training Prompt Start"),
                                nova_ui::widget::button(
                                    ButtonSpec::control("Start Basic Training").primary()
                                ),
                                observe(on_first_pilot_start),
                            ),
                            (
                                Name::new("Training Prompt Lessons"),
                                nova_ui::widget::button(ButtonSpec::control("Open lessons")),
                                observe(on_open_handbook),
                            ),
                            (
                                Name::new("Training Prompt Dismiss"),
                                nova_ui::widget::button(ButtonSpec::control("Not now").ghost()),
                                nova_ui::widget::ButtonCueType::Back,
                                observe(on_first_pilot_dismiss),
                            ),
                        ],
                    ),
                ],
            )],
        ))
        .id();
    if let Some(note) = note {
        spawn_field_note_card(commands, aside, note);
    }
}

/// The box of one notice in the corner: the kit card's padding and row gap,
/// so the head, the words and the action row stand one gap apart.
fn notice_card() -> Node {
    Node {
        flex_direction: FlexDirection::Column,
        padding: UiRect::all(px(GAP_L)),
        row_gap: px(GAP),
        border: UiRect::all(px(theme::BORDER_W)),
        ..default()
    }
}

/// The field-note notice: the same two lines the loading screens draw, plus the
/// way into the lesson that owns the claim.
///
/// The claim itself is NOT written here - it is read off the catalog, so the
/// card and the lesson cannot drift apart. The `Open lesson` action only
/// appears for a note that came from a lesson; a compiled boot note has no page
/// to open. `Don't show again` is on EVERY note, because a player who does not
/// want facts in the corner does not want them either way.
fn spawn_field_note_card(commands: &mut Commands, aside: Entity, note: &FieldNote) {
    commands.entity(aside).with_children(|corner| {
        corner
            .spawn((
                Name::new("Menu Field Note"),
                MenuFieldNoteCard,
                notice_card(),
                ThemedRadius::panel(),
                panel(),
            ))
            .with_children(|card| {
                card.spawn((
                    Name::new("Menu Field Note Header"),
                    text("Field note", TextRole::Heading),
                ));
                // The lines of one note read as one paragraph, so they stand
                // closer than the head and the action row do.
                card.spawn(row_group("Menu Field Note Lines"))
                    .with_children(|lines| {
                        for line in &note.lines {
                            lines.spawn((
                                Name::new("Menu Field Note Line"),
                                UiText,
                                Text::new(line.clone()),
                                TextFont {
                                    font_size: FontSize::Px(13.0),
                                    ..default()
                                },
                                TextColor(Color::NONE),
                                ThemedText::new(UiColorType::TextBody),
                            ));
                        }
                    });
                card.spawn((
                    Name::new("Menu Field Note Actions"),
                    action_row(JustifyContent::FlexStart),
                ))
                .with_children(|actions| {
                    if let Some(lesson) = &note.lesson {
                        actions.spawn((
                            Name::new("Menu Field Note Lesson Button"),
                            MenuFieldNoteLesson { id: lesson.clone() },
                            nova_ui::widget::button(ButtonSpec::control("Open lesson").ghost()),
                            observe(on_open_note_lesson),
                        ));
                    }
                    actions.spawn((
                        Name::new("Menu Field Note Dismiss"),
                        nova_ui::widget::button(ButtonSpec::control("Don't show again").ghost()),
                        nova_ui::widget::ButtonCueType::Back,
                        observe(on_dismiss_field_notes),
                    ));
                });
            });
    });
}

// -- Observers --

/// Open or close the handbook from the menu card's `Lessons` row.
///
/// It does NOT touch the selection: the list default-selects, and a default
/// selection deliberately marks nothing Viewed. `Open lessons` on the prompt
/// is the one that puts the player on Start Here on purpose.
pub(crate) fn on_training(
    _activate: On<Activate>,
    mut panel: Single<&mut Visibility, With<TrainingPanel>>,
) {
    **panel = match **panel {
        Visibility::Hidden => Visibility::Visible,
        _ => Visibility::Hidden,
    };
}

pub(crate) fn on_training_back(
    _activate: On<Activate>,
    mut panel: Single<&mut Visibility, With<TrainingPanel>>,
) {
    close_screen(&mut panel);
}

/// Select a lesson: the ONE path into [`SelectedTrainingEntry`] that marks a lesson
/// Viewed.
///
/// A default or repaired selection deliberately does NOT come through here.
/// Opening the handbook puts a lesson on screen without the player having
/// chosen it, and a record that called that reading would have every player
/// arrive with the first lesson already ticked off.
fn select_lesson(id: &str, selected: &mut SelectedTrainingEntry, progress: &mut TrainingProgress) {
    selected.0 = Some(TrainingEntryType::Lesson(id.to_string()));
    progress.mark_viewed(id);
}

/// Select the Basic Training row. It launches nothing: the details pane's
/// `Start` button does, so one stray click cannot start the course.
pub(crate) fn on_basic_training_select(
    _activate: On<Activate>,
    mut selected: ResMut<SelectedTrainingEntry>,
) {
    selected.0 = Some(TrainingEntryType::BasicTraining);
}

pub(crate) fn on_lesson_row_select(
    activate: On<Activate>,
    rows: Query<&LessonRow>,
    mut selected: ResMut<SelectedTrainingEntry>,
    mut progress: ResMut<TrainingProgress>,
) {
    let Ok(row) = rows.get(activate.entity) else {
        return;
    };
    select_lesson(&row.id, &mut selected, &mut progress);
}

/// Launch a [`LessonPractice`] scenario through the SAME New Game hand-off the
/// Scenarios picker uses. There is no second launch path.
pub(crate) fn on_lesson_practice(
    activate: On<Activate>,
    practices: Query<&LessonPractice>,
    mut pick: ResMut<NewGameScenario>,
    mut mode: ResMut<GameMode>,
    mut state: ResMut<NextState<GameStates>>,
) {
    let Ok(practice) = practices.get(activate.entity) else {
        return;
    };
    pick.0 = Some(practice.scenario.clone());
    *mode = GameMode::NewGame;
    state.set(GameStates::Playing);
}

/// `Start Basic Training` plays the base manifest's [`TrainingStart`] through
/// the same New Game hand-off the Scenarios picker uses. New Game itself opens
/// the world setup modal, so the offer names its scenario instead of taking
/// the declared start. [`sync_menu_aside`] hides the offer when base declares
/// no training start.
///
/// Taking the offer answers it: the prompt does not come back on the next
/// launch, and Settings > Interface is where a player who wants it back goes.
pub(crate) fn on_first_pilot_start(
    _activate: On<Activate>,
    mut pick: ResMut<NewGameScenario>,
    mut mode: ResMut<GameMode>,
    mut state: ResMut<NextState<GameStates>>,
    mut prompt: ResMut<TrainingPromptSetting>,
    training: Res<TrainingStart>,
) {
    let Some(start) = &training.0 else {
        error!("on_first_pilot_start: the base manifest declares no training_scenario");
        return;
    };
    *prompt = TrainingPromptSetting::Hidden;
    pick.0 = Some(start.clone());
    *mode = GameMode::NewGame;
    state.set(GameStates::Playing);
}

/// The prompt's lessons action opens the handbook on the first lesson - Start
/// Here. Reading is not answering the offer, so this leaves the prompt alone.
pub(crate) fn on_open_handbook(
    _activate: On<Activate>,
    catalog: Res<TrainingCatalog>,
    mut panel: Single<&mut Visibility, With<TrainingPanel>>,
    mut selected: ResMut<SelectedTrainingEntry>,
    mut progress: ResMut<TrainingProgress>,
) {
    if let Some(id) = catalog.first_id().cloned() {
        select_lesson(&id, &mut selected, &mut progress);
    }
    **panel = Visibility::Visible;
}

/// The note card's `Open lesson` opens the handbook AT the lesson the fact came
/// from, which is the whole reason the card carries one. Choosing it is a
/// choice, so unlike a default selection it marks the lesson Viewed.
pub(crate) fn on_open_note_lesson(
    activate: On<Activate>,
    notes: Query<&MenuFieldNoteLesson>,
    mut panel: Single<&mut Visibility, With<TrainingPanel>>,
    mut selected: ResMut<SelectedTrainingEntry>,
    mut progress: ResMut<TrainingProgress>,
) {
    let Ok(note) = notes.get(activate.entity) else {
        return;
    };
    select_lesson(&note.id, &mut selected, &mut progress);
    **panel = Visibility::Visible;
}

/// `Don't show again` on the note card switches the corner's field notes off.
///
/// The same shape as `Not now` on the offer: a card carries the way to turn
/// itself off, and Settings > Interface carries the way back. It is the SETTING
/// that is written, not the card - `sync_menu_aside` takes the notice down on
/// the next frame, and the next launch reads the saved answer.
pub(crate) fn on_dismiss_field_notes(_activate: On<Activate>, mut notes: ResMut<FieldNoteSetting>) {
    *notes = FieldNoteSetting::Hidden;
}

/// `Not now` is the other way to answer the offer. It is a SETTING, so the
/// answer survives a restart without the handbook owning a save file of its
/// own.
pub(crate) fn on_first_pilot_dismiss(
    _activate: On<Activate>,
    mut prompt: ResMut<TrainingPromptSetting>,
) {
    *prompt = TrainingPromptSetting::Hidden;
}

// -- Refreshers --

pub(crate) fn training_list_dirty(
    catalog: Res<TrainingCatalog>,
    spawned: Query<(), Added<TrainingList>>,
) -> bool {
    // The just-spawned pane is the load-bearing trigger, not a convenience.
    // The catalog is inserted when the plugin is built, which is BEFORE the
    // `Update` schedule first initializes, so its change tick is already old
    // the first time this condition is asked. The menu, by contrast, is
    // rebuilt on every entry to it: an empty pane is always newly spawned, and
    // that is what this reads.
    //
    // Neither the SELECTION nor the PROGRESS record is a signal here. One click
    // moves both (`select_lesson` marks the lesson Viewed), and rebuilding on
    // either despawned and respawned all sixty-odd rows to move one highlight
    // one place - the flash the handbook twitched with, and the scroll position
    // with it. `sync_lesson_rows` moves the highlight and rewrites the one
    // badge that changed instead.
    !spawned.is_empty() || catalog.is_changed()
}

/// The one-line count above the two panes. Written by both the rebuild and the
/// per-row sync, because the record moves on a click the list no longer
/// rebuilds for - and a stale "0 opened" over a row that reads READ is the
/// screen disagreeing with itself.
fn write_progress_label(
    catalog: &TrainingCatalog,
    progress: &TrainingProgress,
    labels: &mut Query<&mut Text, With<TrainingProgressLabel>>,
) {
    let (viewed, completed, total) = progress.counts(catalog);
    for mut label in labels {
        label.0 = format!("{completed} of {total} completed - {viewed} opened");
    }
}

/// Move the row highlight and the row state badges without rebuilding the list.
///
/// The counterpart to the two signals [`training_list_dirty`] no longer reads.
/// Only rows whose highlight or state actually moved are touched, so the list
/// under the pointer holds still.
pub(crate) fn sync_lesson_rows(
    mut commands: Commands,
    catalog: Res<TrainingCatalog>,
    selected: Res<SelectedTrainingEntry>,
    progress: Res<TrainingProgress>,
    rows: Query<(Entity, &LessonRow, Has<Selected>, Option<&Children>)>,
    basic_rows: Query<(Entity, Has<Selected>), With<BasicTrainingRow>>,
    badges: Query<(Entity, &LessonStatusBadge)>,
    mut labels: Query<&mut Text, With<TrainingProgressLabel>>,
) {
    if !selected.is_changed() && !progress.is_changed() {
        return;
    }
    write_progress_label(&catalog, &progress, &mut labels);
    let selected_lesson = selected.0.as_ref().and_then(TrainingEntryType::lesson_id);
    for (entity, marked) in &basic_rows {
        let highlighted = selected.0 == Some(TrainingEntryType::BasicTraining);
        set_row_highlight(&mut commands, entity, highlighted, marked);
    }
    for (entity, row, marked, children) in &rows {
        let highlighted = selected_lesson == Some(row.id.as_str());
        set_row_highlight(&mut commands, entity, highlighted, marked);
        let status = progress.status(&row.id);
        // An untouched lesson draws no badge at all, so what SHOULD be on the
        // row is an `Option` too, and "nothing, correctly" has to compare equal
        // to "nothing" rather than count as a change every frame.
        let wanted = status_badge(status).map(|_| status);
        let drawn = children
            .into_iter()
            .flatten()
            .find_map(|child| badges.get(*child).ok());
        if drawn.map(|(_, badge)| badge.0) == wanted {
            continue;
        }
        if let Some((badge_entity, _)) = drawn {
            commands.entity(badge_entity).try_despawn();
        }
        if let Some((kind, text)) = status_badge(status) {
            let name = format!("Lesson Status: {}", row.id);
            commands.entity(entity).with_children(|parent| {
                parent.spawn((Name::new(name), LessonStatusBadge(status), tag(text, kind)));
            });
        }
    }
}

/// Move a row's `Selected` highlight when it disagrees with the selection.
fn set_row_highlight(commands: &mut Commands, row: Entity, highlighted: bool, marked: bool) {
    if highlighted == marked {
        return;
    }
    // `try_*`: a row can be despawned the same frame this deferred command is
    // queued (the menu tearing down under a state change).
    let mut ent = commands.entity(row);
    if highlighted {
        ent.try_insert(Selected);
    } else {
        ent.try_remove::<Selected>();
    }
}

pub(crate) fn training_details_dirty(
    catalog: Res<TrainingCatalog>,
    progress: Res<TrainingProgress>,
    selected: Res<SelectedTrainingEntry>,
    bindings: Option<Res<InputBindings>>,
    spawned: Query<(), Added<TrainingDetailsPanel>>,
) -> bool {
    // Same just-spawned rule as the list: see `training_list_dirty`.
    !spawned.is_empty()
        || catalog.is_changed()
        || progress.is_changed()
        || selected.is_changed()
        // A rebind taken in Settings must reach a chip the handbook is already
        // drawing: the lesson names the ACTION, and the chip is the answer.
        || bindings.is_some_and(|bindings| bindings.is_changed())
}

/// Rebuild the lesson list: the Basic Training row, then a header per non-empty
/// category and its lessons as rows carrying their state. A default/repaired selection keeps the details
/// pane fed without claiming the player read anything.
pub(crate) fn refresh_training_list(
    mut commands: Commands,
    catalog: Res<TrainingCatalog>,
    progress: Res<TrainingProgress>,
    mut selected: ResMut<SelectedTrainingEntry>,
    lists: Query<Entity, With<TrainingList>>,
    mut labels: Query<&mut Text, With<TrainingProgressLabel>>,
) {
    let Ok(list) = lists.single() else {
        return;
    };
    commands.entity(list).despawn_related::<Children>();

    let valid = match &selected.0 {
        Some(TrainingEntryType::BasicTraining) => true,
        Some(TrainingEntryType::Lesson(id)) => catalog.get(id).is_some(),
        None => false,
    };
    if !valid {
        // Bypasses `select_lesson` on purpose: see its doc comment.
        selected.0 = Some(
            catalog
                .first_id()
                .cloned()
                .map_or(TrainingEntryType::BasicTraining, TrainingEntryType::Lesson),
        );
    }
    let selected_lesson = selected.0.as_ref().and_then(TrainingEntryType::lesson_id);

    write_progress_label(&catalog, &progress, &mut labels);

    commands.entity(list).with_children(|list| {
        // Basic Training heads the list, above every category, because New
        // Game opens the open world: this row is the handbook's own door into
        // the first-flight course. It selects like a lesson row; the details
        // pane's `Start` button launches. It never touches the record.
        let mut basic = list.spawn((
            Name::new("Training Basic Training"),
            BasicTrainingRow,
            list_row(),
            Button,
            Hovered::default(),
            observe(on_basic_training_select),
            children![(
                Name::new("Training Basic Training Title"),
                UiText,
                Text::new(BASIC_TRAINING_TITLE),
                TextFont {
                    font_size: FontSize::Px(15.0),
                    ..default()
                },
                TextColor(Color::NONE),
                ThemedText::new(UiColorType::TextBody),
            )],
        ));
        if selected.0 == Some(TrainingEntryType::BasicTraining) {
            basic.insert(Selected);
        }
        if catalog.is_empty() {
            return;
        }
        for (category, lessons) in catalog.by_category() {
            list.spawn((
                Name::new(format!("Training Category: {}", category.title())),
                Node {
                    flex_shrink: 0.0,
                    ..button_stack()
                },
            ))
            .with_children(|group| {
                group.spawn((
                    Name::new("Training Category Label"),
                    text(category.title(), TextRole::Heading),
                ));
                group
                    .spawn(row_group("Training Category Rows"))
                    .with_children(|rows| {
                        for lesson in lessons {
                            spawn_lesson_row(
                                rows,
                                lesson,
                                progress.status(&lesson.id),
                                selected_lesson == Some(lesson.id.as_str()),
                            );
                        }
                    });
            });
        }
    });
}

/// One lesson row: the lesson's title, with the state badge on the right.
///
/// A title and nothing else. The list is the handbook's table of contents, and
/// the tip itself is one screen away - a per-row blurb here would be the tip
/// said twice, in the smaller of the two places.
fn spawn_lesson_row(
    list: &mut ChildSpawnerCommands,
    lesson: &Lesson,
    status: LessonStatus,
    selected: bool,
) {
    let mut row = list.spawn((
        Name::new(format!("Lesson Row: {}", lesson.id)),
        LessonRow {
            id: lesson.id.clone(),
        },
        list_row(),
        Button,
        Hovered::default(),
        observe(on_lesson_row_select),
    ));
    if selected {
        row.insert(Selected);
    }
    row.with_children(|row| {
        row.spawn((
            Name::new("Lesson Title"),
            UiText,
            Text::new(lesson.title.clone()),
            TextFont {
                font_size: FontSize::Px(15.0),
                ..default()
            },
            TextColor(Color::NONE),
            ThemedText::new(UiColorType::TextBody),
            Node {
                flex_grow: 1.0,
                // Without this a long title refuses to wrap and pushes the
                // badge off the pane at the narrow window.
                min_width: px(0),
                ..default()
            },
        ));
        if let Some((kind, text)) = status_badge(status) {
            row.spawn((
                Name::new(format!("Lesson Status: {}", lesson.id)),
                LessonStatusBadge(status),
                tag(text, kind),
            ));
        }
    });
}

/// The badge a row's state draws, or `None` for a lesson nobody has opened -
/// an untouched list should read as a list, not as a column of tags.
fn status_badge(status: LessonStatus) -> Option<(UiColorType, &'static str)> {
    match status {
        LessonStatus::New => None,
        LessonStatus::Viewed => Some((UiColorType::TextSecondary, "read")),
        LessonStatus::Completed => Some((UiColorType::Nominal, "done")),
    }
}

/// Rebuild the details pane from the selected entry.
///
/// One tip, one screen: the demonstration takes the width of the pane at 16:9,
/// and the text box under it holds everything else - the title, the whole body,
/// the live binding chips and the way on. There is no page cursor, because
/// there are no pages.
///
/// Basic Training draws in the same frame and box from its scenario: the
/// thumbnail, the name, the description and a `Start` button. With no
/// tutorial scenario loaded it logs an error and draws no `Start`.
#[expect(
    clippy::too_many_arguments,
    reason = "the pane draws from the catalog, the record, the selection, the scenarios, the \
              binding table and the asset stack; splitting it would only move the argument list"
)]
pub(crate) fn refresh_training_details(
    mut commands: Commands,
    catalog: Res<TrainingCatalog>,
    progress: Res<TrainingProgress>,
    selected: Res<SelectedTrainingEntry>,
    training: Res<TrainingStart>,
    scenarios: Option<Res<GameScenarios>>,
    bindings: Option<Res<InputBindings>>,
    hud_assets: Option<Res<NovaHudAssets>>,
    asset_server: Option<Res<AssetServer>>,
    images: Option<Res<Assets<Image>>>,
    layouts: Option<ResMut<Assets<TextureAtlasLayout>>>,
    mut pending: ResMut<PendingLessonMedia>,
    panels: Query<Entity, With<TrainingDetailsPanel>>,
) {
    let Ok(pane) = panels.single() else {
        return;
    };
    commands.entity(pane).despawn_related::<Children>();
    // The keycap art lives inside the HUD's asset bundle, the same place
    // the settings rebind rows read it from. A rig without it falls back to
    // the chip's own text.
    let glyphs = hud_assets.as_deref().map(|assets| &assets.key_glyphs);
    let bindings = bindings.as_deref();
    // Resolved BEFORE the pane is built: cutting a sheet into cells needs a
    // mutable atlas-layout store, which a child-spawning closure cannot hold.
    // `None` is the fallback frame, and says nothing about why - a missing
    // asset stack, an image still loading, and a texture the UI cannot bind all
    // leave the lesson readable.
    pending.0 = None;

    // The demonstration over the text box, a group gap apart.
    let stack = commands
        .spawn((
            Name::new("Training Details Stack"),
            Node {
                flex_grow: 1.0,
                min_height: px(0),
                ..group_stack()
            },
            ChildOf(pane),
        ))
        .id();

    match &selected.0 {
        Some(TrainingEntryType::BasicTraining) => {
            let scenario = training.0.as_ref().and_then(|start| {
                scenarios
                    .as_deref()
                    .and_then(|scenarios| scenarios.get(start))
            });
            let thumbnail = scenario
                .and_then(|scenario| scenario.thumbnail.as_ref())
                .and_then(|thumb| {
                    loaded_2d_image(
                        thumb,
                        asset_server.as_deref(),
                        images.as_deref(),
                        &mut pending,
                    )
                })
                .map(|(handle, _)| ResolvedMedia::Still(handle));
            // The base manifest names the training start and lint checks it,
            // so a catalog without it is broken content: Start would hand New
            // Game an id it refuses.
            match (&training.0, scenario) {
                (None, _) => error!(
                    "refresh_training_details: the base manifest declares no \
                     training_scenario; Basic Training draws no Start"
                ),
                (Some(start), None) => error!(
                    "refresh_training_details: no scenario '{start}' is loaded; Basic \
                     Training draws no Start"
                ),
                (Some(_), Some(_)) => {}
            }
            let title = scenario.map_or(BASIC_TRAINING_TITLE, |scenario| scenario.name.as_str());
            let body = scenario.map_or("", |scenario| scenario.description.as_str());
            commands.entity(stack).with_children(|details| {
                spawn_media_frame(details, None, thumbnail);
                spawn_text_box(
                    details,
                    title,
                    None,
                    body,
                    |_| {},
                    |box_| {
                        let Some(scenario) = scenario else {
                            return;
                        };
                        box_.spawn((
                            Name::new("Training Start Actions"),
                            action_row(JustifyContent::FlexStart),
                        ))
                        .with_child((
                            Name::new("Training Start Button"),
                            nova_ui::widget::button(ButtonSpec::control(START_LABEL).primary()),
                            LessonPractice {
                                scenario: scenario.id.clone(),
                            },
                            observe(on_lesson_practice),
                        ));
                    },
                );
            });
        }
        Some(TrainingEntryType::Lesson(id)) => {
            // A stale id draws an empty pane: the list repairs the pick the
            // same frame.
            let Some(lesson) = catalog.get(id).cloned() else {
                return;
            };
            let status = status_badge(progress.status(&lesson.id));
            let media = resolve_media(
                &lesson.media,
                asset_server.as_deref(),
                images.as_deref(),
                layouts,
                &mut pending,
            );
            let fallback = if lesson.media.is_loop() {
                (UiColorType::Accent, "loop")
            } else {
                (UiColorType::Info, "still")
            };
            commands.entity(stack).with_children(|details| {
                spawn_media_frame(
                    details,
                    Some((fallback.0, fallback.1, lesson.media.alt().to_string())),
                    media,
                );
                spawn_text_box(
                    details,
                    &lesson.title,
                    status,
                    &lesson.body,
                    |body| {
                        if !lesson.actions.is_empty() {
                            body.spawn(row_group("Lesson Bindings"))
                                .with_children(|list| {
                                    for action in &lesson.actions {
                                        spawn_binding_row(list, action, bindings, glyphs);
                                    }
                                });
                        }
                    },
                    |box_| spawn_lesson_actions(box_, &lesson),
                );
            });
        }
        // The list always selects an entry, so `None` is the frame before it
        // populates: the pane stays empty.
        None => {}
    }
}

/// The details text box: a heading with the title and an optional state tag,
/// a scrolling body of text plus whatever `body_extra` adds under it, and the
/// action strip `actions` fills.
fn spawn_text_box(
    details: &mut ChildSpawnerCommands,
    title: &str,
    status: Option<(UiColorType, &'static str)>,
    body: &str,
    body_extra: impl FnOnce(&mut ChildSpawnerCommands),
    actions: impl FnOnce(&mut ChildSpawnerCommands),
) {
    details
        .spawn((
            Name::new("Lesson Text Box"),
            Node {
                // Takes whatever the 16:9 frame leaves: about a quarter of
                // the pane on a desk monitor. Below `TEXT_BOX_MIN_H` the
                // frame gives instead, so the picture does not hide the text.
                flex_grow: 1.0,
                flex_basis: px(0),
                min_height: px(TEXT_BOX_MIN_H),
                flex_direction: FlexDirection::Column,
                row_gap: px(GAP),
                padding: UiRect::all(px(GAP_L)),
                border: UiRect::all(px(theme::BORDER_W)),
                ..default()
            },
            ThemedRadius::control(),
            BorderColor::all(Color::NONE),
            ThemedBorder::new(UiColorType::TextMuted),
            BackgroundColor(Color::NONE),
            ThemedFill::new(UiColorType::Surface),
        ))
        .with_children(|box_| {
            box_.spawn((
                Name::new("Lesson Heading"),
                Node {
                    flex_direction: FlexDirection::Row,
                    align_items: AlignItems::Center,
                    column_gap: px(GAP),
                    ..default()
                },
            ))
            .with_children(|head| {
                head.spawn((
                    Name::new("Lesson Details Title"),
                    UiText,
                    Text::new(title.to_string()),
                    TextFont {
                        font_size: FontSize::Px(17.0),
                        ..default()
                    },
                    TextColor(Color::NONE),
                    ThemedText::new(UiColorType::TextBody),
                    Node {
                        flex_grow: 1.0,
                        min_width: px(0),
                        ..default()
                    },
                ));
                if let Some((kind, text)) = status {
                    head.spawn((Name::new("Lesson Details Status"), tag(text, kind)));
                }
            });

            // The body scrolls and the action strip below it does not, so
            // the way on stays on screen even if a lesson is written over
            // the box it was measured for.
            box_.spawn((Name::new("Lesson Body Row"), scroll_row()))
                .with_children(|row| {
                    row.spawn((
                        Name::new("Lesson Body"),
                        // The words, then the keys: two parts, so the
                        // control gap takes the place of the row gap.
                        Node {
                            row_gap: px(GAP),
                            ..scroll_column()
                        },
                        scroll_viewport(),
                    ))
                    .with_children(|column| {
                        column.spawn((
                            Name::new("Lesson Body Text"),
                            MessageText::new(body, 14.0, UiColorType::TextBody),
                        ));
                        body_extra(column);
                    });
                    row.spawn((Name::new("Lesson Body Scroll Bar"), scroll_bar()));
                });

            actions(box_);
        });
}

/// A lesson's demonstration, loaded and ready to mount.
enum ResolvedMedia {
    /// One still frame.
    Still(Handle<Image>),
    /// A sprite sheet, its cells already laid out.
    Loop {
        sheet: Handle<Image>,
        layout: Handle<TextureAtlasLayout>,
        frames: u32,
        seconds_per_frame: f32,
    },
}

/// Turn an authored media ref into something mountable, or `None`.
///
/// Three guards, all of which fall back rather than fail. The asset stack may
/// be absent (headless rigs have no `AssetServer`). The image may still be
/// loading, in which case the handle is parked in [`PendingLessonMedia`] so the
/// refresh re-runs when it lands. And the image must be a plain 2D single-layer
/// texture: the UI pipeline binds a D2 texture, so a cube or array image - a
/// lesson pointed at a skybox, say - would make wgpu reject the bind group,
/// which is a hard render crash on native AND web.
fn resolve_media(
    media: &LessonMedia,
    asset_server: Option<&AssetServer>,
    images: Option<&Assets<Image>>,
    mut layouts: Option<ResMut<Assets<TextureAtlasLayout>>>,
    pending: &mut PendingLessonMedia,
) -> Option<ResolvedMedia> {
    let (handle, size) = loaded_2d_image(media.source(), asset_server, images, pending)?;
    match media {
        LessonMedia::Image { .. } => Some(ResolvedMedia::Still(handle)),
        LessonMedia::Loop {
            columns,
            rows,
            frames,
            frames_per_second,
            ..
        } => {
            // The grid is AUTHORED and the sheet is just pixels, so a grid the
            // image cannot be cut by is an authoring error the content lint
            // reports. Here it degrades to the fallback rather than drawing a
            // sliver of somebody else's frame.
            if *columns == 0 || *rows == 0 || size.x % columns != 0 || size.y % rows != 0 {
                warn!(
                    "a lesson loop authors a {columns}x{rows} grid over a {}x{} sheet, which \
                     does not divide evenly; drawing the fallback instead.",
                    size.x, size.y
                );
                return None;
            }
            let cell = UVec2::new(size.x / columns, size.y / rows);
            let layout = layouts.as_mut()?.add(TextureAtlasLayout::from_grid(
                cell, *columns, *rows, None, None,
            ));
            Some(ResolvedMedia::Loop {
                sheet: handle,
                layout,
                frames: (*frames).min(columns * rows),
                seconds_per_frame: 1.0 / frames_per_second.max(1.0),
            })
        }
    }
}

/// Resolve `source` to a loaded plain 2D image and its size, or `None`.
///
/// A still-loading image is parked in [`PendingLessonMedia`] so the refresh
/// re-runs when it lands.
fn loaded_2d_image(
    source: &AssetRef<Image>,
    asset_server: Option<&AssetServer>,
    images: Option<&Assets<Image>>,
    pending: &mut PendingLessonMedia,
) -> Option<(Handle<Image>, UVec2)> {
    let server = asset_server?;
    let handle = source.resolve(server);
    if !server.is_loaded_with_dependencies(&handle) {
        pending.0 = Some(handle);
        return None;
    }
    let size = images?.get(&handle)?.texture_descriptor.size;
    if size.depth_or_array_layers != 1 {
        warn!(
            "a handbook image is not a 2D image (cube/array/3D texture); drawing the \
             fallback instead - handbook media must be a plain 2D image."
        );
        return None;
    }
    Some((handle, UVec2::new(size.width, size.height)))
}

/// The media frame: a 16:9 box carrying the demonstration, or - while it loads,
/// or when it cannot be drawn - the alternate text that says what is in it and
/// a tag saying which FORM.
///
/// The frame keeps its size either way. That is the point of it: the text box
/// below takes whatever is left, so a lesson whose art is still arriving does
/// not shove the prose up the pane and then back down again. In a small window
/// the frame gets lower to leave the box [`TEXT_BOX_MIN_H`], and the art is
/// letterboxed in it.
///
/// `fallback` is the tag and alternate text drawn while there is no image;
/// `None` leaves the frame empty instead.
fn spawn_media_frame(
    body: &mut ChildSpawnerCommands,
    fallback: Option<(UiColorType, &'static str, String)>,
    resolved: Option<ResolvedMedia>,
) {
    body.spawn((
        Name::new("Lesson Media Frame"),
        Node {
            width: percent(100),
            aspect_ratio: Some(16.0 / 9.0),
            // An aspect ratio is also an automatic least height: without this
            // the frame never gives way to the text box.
            min_height: px(0),
            flex_direction: FlexDirection::Column,
            align_items: AlignItems::Center,
            justify_content: JustifyContent::Center,
            padding: UiRect::all(px(GAP_L)),
            row_gap: px(GAP),
            border: UiRect::all(px(theme::BORDER_W)),
            overflow: Overflow::clip(),
            ..default()
        },
        ThemedRadius::control(),
        BorderColor::all(Color::NONE),
        ThemedBorder::new(UiColorType::TextMuted),
        BackgroundColor(Color::NONE),
        ThemedFill::new(UiColorType::Surface),
    ))
    .with_children(|frame| match resolved {
        Some(ResolvedMedia::Still(handle)) => {
            frame.spawn((
                Name::new("Lesson Media Image"),
                ImageNode::new(handle),
                media_node(),
            ));
        }
        Some(ResolvedMedia::Loop {
            sheet,
            layout,
            frames,
            seconds_per_frame,
        }) => {
            frame.spawn((
                Name::new("Lesson Media Loop"),
                ImageNode::from_atlas_image(sheet, TextureAtlas { layout, index: 0 }),
                media_node(),
                LessonLoop {
                    frames,
                    timer: Timer::from_seconds(seconds_per_frame, TimerMode::Repeating),
                },
            ));
        }
        None => {
            let Some((kind, word, alt)) = fallback else {
                return;
            };
            frame.spawn((Name::new("Lesson Media Tag"), tag(word, kind)));
            frame.spawn((
                Name::new("Lesson Media Legend"),
                UiText,
                Text::new(alt),
                TextFont {
                    font_size: FontSize::Px(12.0),
                    ..default()
                },
                TextColor(Color::NONE),
                ThemedText::new(UiColorType::TextSecondary),
                TextLayout {
                    justify: Justify::Center,
                    ..default()
                },
            ));
        }
    });
}

/// How a mounted demonstration fills its frame: the whole box, letterboxed
/// rather than cropped, so an authored sheet that is not 16:9 is drawn whole.
fn media_node() -> Node {
    Node {
        width: percent(100),
        height: percent(100),
        ..default()
    }
}

/// While the selected lesson's demonstration is still loading (parked in
/// [`PendingLessonMedia`] by `refresh_training_details`), re-arm that refresh
/// the moment it lands, so it can validate the texture and mount the image.
/// Without this a lesson opened before its art arrived would keep the fallback
/// until the player clicked another row.
pub(crate) fn poll_lesson_media(
    pending: Res<PendingLessonMedia>,
    asset_server: Option<Res<AssetServer>>,
    mut selected: ResMut<SelectedTrainingEntry>,
) {
    let (Some(handle), Some(server)) = (pending.0.as_ref(), asset_server.as_ref()) else {
        return;
    };
    if server.is_loaded_with_dependencies(handle) {
        // `training_details_dirty` keys off `selected.is_changed()`; re-running
        // the refresh mounts the now-loaded image and clears `pending`.
        selected.set_changed();
    }
}

/// Step every running demonstration to its next cell.
///
/// `Time<Real>` on purpose: this is menu chrome, and the menu's virtual clock
/// is held while a modal is open. A loop that stopped when the player opened
/// the handbook would be a loop nobody ever sees run.
pub(crate) fn advance_lesson_loops(
    time: Res<Time<Real>>,
    mut loops: Query<(&mut LessonLoop, &mut ImageNode)>,
) {
    for (mut running, mut node) in &mut loops {
        if running.frames == 0 {
            continue;
        }
        running.timer.tick(time.delta());
        let steps = running.timer.times_finished_this_tick();
        if steps == 0 {
            continue;
        }
        if let Some(atlas) = node.texture_atlas.as_mut() {
            atlas.index = (atlas.index + steps as usize) % running.frames as usize;
        }
    }
}

/// One action's live binding row: its registry LABEL, then its current chips.
///
/// The label and the keys both come from [`InputBindings`], so a rebind moves
/// them and no lesson has ever written a key down.
fn spawn_binding_row(
    body: &mut ChildSpawnerCommands,
    action: &str,
    bindings: Option<&InputBindings>,
    glyphs: Option<&KeyGlyphs>,
) {
    let binding = bindings.and_then(|bindings| bindings.get(action));
    let label = binding.map_or_else(
        // An action the registry does not know is an authoring error, and it
        // says so on the screen rather than drawing a blank row. Nothing
        // rejects it earlier: the screen is the only thing that catches it.
        || format!("unknown action `{action}`"),
        |binding| binding.label.to_string(),
    );
    let chips = binding
        .map(|binding| binding.keyboard_chips())
        .unwrap_or_default();
    body.spawn((
        Name::new(format!("Lesson Binding: {action}")),
        Node {
            flex_direction: FlexDirection::Row,
            align_items: AlignItems::Center,
            column_gap: px(GAP),
            ..default()
        },
    ))
    .with_children(|row| {
        row.spawn((
            UiText,
            Text::new(label),
            TextFont {
                font_size: FontSize::Px(13.0),
                ..default()
            },
            TextColor(Color::NONE),
            ThemedText::new(UiColorType::TextBody),
            Node {
                flex_grow: 1.0,
                flex_basis: px(0),
                min_width: px(0),
                ..default()
            },
        ));
        row.spawn((
            Name::new("Lesson Binding Chips"),
            Node {
                flex_direction: FlexDirection::Row,
                align_items: AlignItems::Center,
                column_gap: px(GAP_S),
                ..default()
            },
        ))
        .with_children(|slot| {
            spawn_binding_chips(slot, &chips, glyphs, UiColorType::TextBody, None);
        });
    });
}

/// The strip along the bottom of the text box: the way on, and where the
/// complete manual continues.
///
/// Inside the box rather than under it, because the box is the lesson's one
/// piece of furniture and a button floating below it would read as belonging to
/// the screen instead of to the tip.
fn spawn_lesson_actions(box_: &mut ChildSpawnerCommands, lesson: &Lesson) {
    box_.spawn((
        Name::new("Lesson Actions"),
        // The wiki link is anchored to the RIGHT edge either way. With
        // `SpaceBetween` alone a lesson without a Practice button would be the
        // only child and slide to the left, so the link would move across the
        // box as the player walks the list.
        action_row(if lesson.practice.is_some() {
            JustifyContent::SpaceBetween
        } else {
            JustifyContent::FlexEnd
        }),
    ))
    .with_children(|actions| {
        if let Some(scenario) = &lesson.practice {
            actions.spawn((
                Name::new("Lesson Practice Button"),
                nova_ui::widget::button(ButtonSpec::control(PRACTICE_LABEL).primary()),
                LessonPractice {
                    scenario: scenario.clone(),
                },
                observe(on_lesson_practice),
            ));
        }
        // The PAGE, not the anchor. A lesson links to the heading its claim
        // sits under, and that path has no spaces in it, so the whole
        // `wiki/flight-autopilot#the-autopilot-flies-the-hull` is one
        // unbreakable word that would run out of the box at the narrow floor.
        // The page is also what a player would type.
        let page = lesson
            .wiki_path
            .split_once('#')
            .map_or(lesson.wiki_path.as_str(), |(page, _)| page);
        actions.spawn((
            Name::new("Lesson Wiki Link"),
            UiText,
            Text::new(format!("Full manual: {page}")),
            TextFont {
                font_size: FontSize::Px(12.0),
                ..default()
            },
            TextColor(Color::NONE),
            ThemedText::new(UiColorType::TextMuted),
        ));
    });
}

/// Keep the menu card and the notice corner out of the way of whatever window
/// is open, and take each notice off the corner once the player has switched
/// that notice off.
///
/// The CARD and the CORNER are about containment: a window is narrower than
/// the screen, so a panel at the screen edge would otherwise show half under
/// it. Both hide while a menu screen, the New Game window or the safe-mode
/// report is up, and the window stands alone over the backdrop. The PROMPT is
/// about the offer: answering it is permanent, and the setting is what
/// remembers. The NOTE is not an offer - it outlives the answer to the offer -
/// but it has a switch of its own, so it reads its own setting.
///
/// Losing the corner loses nothing: `Lessons` in the menu card is the
/// permanent way into the handbook, and Settings > Interface brings both
/// notices back.
pub(crate) fn sync_menu_aside(
    prompt: Res<TrainingPromptSetting>,
    training: Res<TrainingStart>,
    field_note: Res<FieldNoteSetting>,
    // The `Without`s are what make the queries provably disjoint: all of them
    // read `Visibility`, and three of them write it.
    screens: Query<
        &Visibility,
        (
            With<MenuScreen>,
            Without<MenuAside>,
            Without<MenuCardFrame>,
            Without<TrainingPromptCard>,
            Without<MenuFieldNoteCard>,
        ),
    >,
    // Spawned on demand and despawned on close, so being there is being open.
    overlays: Query<(), Or<(With<WorldSetupOverlay>, With<ModReportOverlay>)>>,
    mut behind: Query<
        &mut Visibility,
        (
            Or<(With<MenuAside>, With<MenuCardFrame>)>,
            Without<TrainingPromptCard>,
            Without<MenuFieldNoteCard>,
        ),
    >,
    mut offer: Query<&mut Visibility, (With<TrainingPromptCard>, Without<MenuFieldNoteCard>)>,
    mut note: Query<&mut Visibility, With<MenuFieldNoteCard>>,
) {
    let window_open = !overlays.is_empty()
        || screens
            .iter()
            .any(|visibility| *visibility == Visibility::Visible);
    set_all(
        &mut behind,
        if window_open {
            Visibility::Hidden
        } else {
            Visibility::Visible
        },
    );
    // Inherited, not Visible: a notice is only ever on screen when the corner
    // holding it is, and a modal must not leave one card behind.
    set_all(
        &mut offer,
        if prompt.shown() && training.0.is_some() {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        },
    );
    set_all(
        &mut note,
        if field_note.shown() {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        },
    );
}

/// Write `wanted` to every match, and only where it is not already there.
fn set_all<F: bevy::ecs::query::QueryFilter>(
    query: &mut Query<&mut Visibility, F>,
    wanted: Visibility,
) {
    for mut visibility in query {
        if *visibility != wanted {
            *visibility = wanted;
        }
    }
}
