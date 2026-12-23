//! The Achievements screen: a main-menu modal reached from the `Achievements`
//! row of the menu card.
//!
//! One flat list in catalog order beside one details pane, in the menu's own
//! list-beside-details language. No category headers and no filters: 31
//! titles fit one scroll, and the head carries the whole summary. The record
//! belongs to `nova_achievements`; this screen only reads it.

use bevy::{
    picking::hover::Hovered,
    prelude::*,
    ui_widgets::{observe, Activate, Button},
};
use nova_achievements::prelude::{AchievementProgress, AchievementType};
use nova_gameplay::prelude::GameStates;
use nova_scenario::prelude::GameStartRoles;
use nova_ui::{
    screen::{
        details_pane, footer_back_slot, list_detail_screen, list_pane, overlay_root, scroll_bar,
        scroll_column, scroll_row, scroll_viewport,
    },
    theme,
    theme::UiColorType,
    widget::{
        list_row,
        metrics::{GAP, GAP_L, PANEL_PAD_MENU, TEXT_LABEL},
        panel, panel_head, tag, text, PanelHeadType, Selected, TextRole, ThemedBorder, ThemedFill,
        ThemedRadius, ThemedText, UiText,
    },
};

use crate::widgets::{back_button, close_screen, MenuScreen};

/// Marker for the Achievements modal root, toggled by its menu button.
#[derive(Component)]
pub(crate) struct AchievementsPanel;

/// The scrollable column of achievement rows.
#[derive(Component)]
pub(crate) struct AchievementsList;

/// The selected achievement's details pane.
#[derive(Component)]
pub(crate) struct AchievementsDetailsPanel;

/// The `X / 31 UNLOCKED · Y%` readout in the head row.
#[derive(Component)]
pub(crate) struct AchievementsCountLabel;

/// One clickable achievement row.
#[derive(Component)]
pub(crate) struct AchievementRow(pub(crate) AchievementType);

/// The achievement the details pane renders. `None` until the list fills;
/// the list then selects the first entry.
#[derive(Resource, Default)]
pub(crate) struct SelectedAchievement(pub(crate) Option<AchievementType>);

/// The modal's share of the window, matching the Lessons screen.
const PANEL_PCT: f32 = 85.0;

/// Where one achievement stands, as the list and the pane draw it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum AchievementStateType {
    Unlocked,
    /// A counted achievement part of the way: have, need.
    Progress(u64, u64),
    Locked,
}

impl AchievementStateType {
    fn of(
        achievement: AchievementType,
        progress: &AchievementProgress,
        roles: Option<&GameStartRoles>,
    ) -> Self {
        if progress.is_unlocked(achievement) {
            return Self::Unlocked;
        }
        let counted = match achievement {
            AchievementType::AllRolesCharter => roles
                .map(|roles| progress.roles_chartered(roles.0.iter().map(|role| role.id.as_str()))),
            _ => progress.counter_progress(achievement),
        };
        match counted {
            Some((have, need)) if have > 0 => Self::Progress(have.min(need), need),
            _ => Self::Locked,
        }
    }

    /// The row's leading mark.
    fn mark(self) -> &'static str {
        match self {
            Self::Unlocked => "[+]",
            Self::Progress(..) => "[~]",
            Self::Locked => "[ ]",
        }
    }

    /// The row's trailing word and the ink both mark and word take.
    fn meta(self) -> (String, UiColorType) {
        match self {
            Self::Unlocked => ("UNLOCKED".to_string(), UiColorType::Nominal),
            Self::Progress(have, need) => (format!("{have} / {need}"), UiColorType::Accent),
            Self::Locked => ("LOCKED".to_string(), UiColorType::TextMuted),
        }
    }
}

/// The head readout: unlocked count over the catalog, and the share rounded
/// to the nearest percent.
pub(crate) fn count_label(progress: &AchievementProgress) -> String {
    let total = AchievementType::ALL.len();
    let unlocked = progress.unlocked_count();
    let pct = (unlocked * 100 + total / 2) / total;
    format!("{unlocked} / {total} UNLOCKED \u{b7} {pct}%")
}

/// Spawn the Achievements modal, hidden until its button toggles it. Both
/// panes spawn empty; the refreshers fill them on the first Update.
pub(crate) fn spawn_achievements_panel(commands: &mut Commands) {
    commands
        .spawn((
            DespawnOnExit(GameStates::MainMenu),
            Name::new("Achievements Panel Root"),
            AchievementsPanel,
            MenuScreen,
            overlay_root(),
        ))
        .with_children(|parent| {
            parent
                .spawn((
                    Name::new("Achievements Panel"),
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
                    parent
                        .spawn((
                            Name::new("Achievements Head"),
                            panel_head("Achievements", PanelHeadType::Inset, &[]),
                        ))
                        .with_child((
                            Name::new("Achievements Count"),
                            AchievementsCountLabel,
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
                        Name::new("Achievements Content"),
                        list_detail_screen(
                            (
                                Name::new("Achievements Left Pane"),
                                list_pane(),
                                children![(
                                    Name::new("Achievements List Row"),
                                    scroll_row(),
                                    children![
                                        (
                                            Name::new("Achievements List"),
                                            AchievementsList,
                                            scroll_column(),
                                            scroll_viewport(),
                                        ),
                                        (Name::new("Achievements List Scroll Bar"), scroll_bar()),
                                    ],
                                )],
                            ),
                            (
                                Name::new("Achievements Details Panel"),
                                AchievementsDetailsPanel,
                                details_pane(),
                            ),
                        ),
                    ));

                    parent.spawn((
                        Name::new("Achievements Footer"),
                        footer_back_slot((
                            Name::new("Achievements Back Button"),
                            back_button("Back"),
                            observe(on_achievements_back),
                        )),
                    ));
                });
        });
}

pub(crate) fn on_achievements(
    _activate: On<Activate>,
    mut panel: Single<&mut Visibility, With<AchievementsPanel>>,
) {
    **panel = match **panel {
        Visibility::Hidden => Visibility::Visible,
        _ => Visibility::Hidden,
    };
}

fn on_achievements_back(
    _activate: On<Activate>,
    mut panel: Single<&mut Visibility, With<AchievementsPanel>>,
) {
    close_screen(&mut panel);
}

fn on_achievement_row_select(
    activate: On<Activate>,
    rows: Query<&AchievementRow>,
    mut selected: ResMut<SelectedAchievement>,
) {
    if let Ok(row) = rows.get(activate.entity) {
        selected.0 = Some(row.0);
    }
}

/// Rebuild the list on a fresh pane or a record change. A selection change
/// alone only moves the highlight ([`sync_achievement_rows`]), so the list
/// under the pointer holds still.
pub(crate) fn achievements_list_dirty(
    progress: Res<AchievementProgress>,
    spawned: Query<(), Added<AchievementsList>>,
) -> bool {
    !spawned.is_empty() || progress.is_changed()
}

/// Rebuild the flat list and the head readout.
pub(crate) fn refresh_achievements_list(
    mut commands: Commands,
    progress: Res<AchievementProgress>,
    roles: Option<Res<GameStartRoles>>,
    mut selected: ResMut<SelectedAchievement>,
    lists: Query<Entity, With<AchievementsList>>,
    mut labels: Query<&mut Text, With<AchievementsCountLabel>>,
) {
    let Ok(list) = lists.single() else {
        return;
    };
    for mut label in &mut labels {
        label.0 = count_label(&progress);
    }
    if selected.0.is_none() {
        selected.0 = Some(AchievementType::ALL[0]);
    }
    commands.entity(list).despawn_related::<Children>();
    commands.entity(list).with_children(|list| {
        for achievement in AchievementType::ALL {
            let state = AchievementStateType::of(achievement, &progress, roles.as_deref());
            spawn_achievement_row(list, achievement, state, selected.0 == Some(achievement));
        }
    });
}

fn spawn_achievement_row(
    list: &mut ChildSpawnerCommands,
    achievement: AchievementType,
    state: AchievementStateType,
    selected: bool,
) {
    let (meta, tone) = state.meta();
    let mut row = list.spawn((
        Name::new(format!("Achievement Row: {}", achievement.id())),
        AchievementRow(achievement),
        list_row(),
        Button,
        Hovered::default(),
        observe(on_achievement_row_select),
    ));
    if selected {
        row.insert(Selected);
    }
    row.with_children(|row| {
        row.spawn((
            Name::new("Achievement Mark"),
            UiText,
            Text::new(state.mark()),
            TextFont {
                font_size: FontSize::Px(TEXT_LABEL),
                ..default()
            },
            TextColor(Color::NONE),
            ThemedText::new(tone),
        ));
        row.spawn((
            Name::new("Achievement Title"),
            UiText,
            Text::new(achievement.title()),
            TextFont {
                font_size: FontSize::Px(15.0),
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
        row.spawn((
            Name::new("Achievement State"),
            UiText,
            Text::new(meta),
            TextFont {
                font_size: FontSize::Px(TEXT_LABEL),
                ..default()
            },
            TextLayout::new(Justify::Right, LineBreak::NoWrap),
            TextColor(Color::NONE),
            ThemedText::new(tone),
            Node {
                flex_shrink: 0.0,
                ..default()
            },
        ));
    });
}

/// Move the row highlight to the selection without rebuilding the list.
pub(crate) fn sync_achievement_rows(
    mut commands: Commands,
    selected: Res<SelectedAchievement>,
    rows: Query<(Entity, &AchievementRow, Has<Selected>)>,
) {
    if !selected.is_changed() {
        return;
    }
    for (entity, row, marked) in &rows {
        let highlighted = selected.0 == Some(row.0);
        if highlighted == marked {
            continue;
        }
        let mut ent = commands.entity(entity);
        if highlighted {
            ent.try_insert(Selected);
        } else {
            ent.try_remove::<Selected>();
        }
    }
}

pub(crate) fn achievements_details_dirty(
    progress: Res<AchievementProgress>,
    selected: Res<SelectedAchievement>,
    spawned: Query<(), Added<AchievementsDetailsPanel>>,
) -> bool {
    !spawned.is_empty() || progress.is_changed() || selected.is_changed()
}

/// Rebuild the details pane: title, state tag, description and, for a
/// counted achievement, how far along it is.
pub(crate) fn refresh_achievements_details(
    mut commands: Commands,
    progress: Res<AchievementProgress>,
    roles: Option<Res<GameStartRoles>>,
    selected: Res<SelectedAchievement>,
    panes: Query<Entity, With<AchievementsDetailsPanel>>,
) {
    let Ok(pane) = panes.single() else {
        return;
    };
    commands.entity(pane).despawn_related::<Children>();
    let Some(achievement) = selected.0 else {
        return;
    };
    let state = AchievementStateType::of(achievement, &progress, roles.as_deref());
    let (meta, tone) = state.meta();
    commands.entity(pane).with_children(|pane| {
        pane.spawn((
            Name::new("Achievement Text Box"),
            Node {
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
                Name::new("Achievement Heading"),
                Node {
                    flex_direction: FlexDirection::Row,
                    align_items: AlignItems::Center,
                    column_gap: px(GAP),
                    ..default()
                },
            ))
            .with_children(|head| {
                head.spawn((
                    Name::new("Achievement Details Title"),
                    UiText,
                    Text::new(achievement.title()),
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
                head.spawn((Name::new("Achievement Details State"), tag(&meta, tone)));
            });
            box_.spawn((
                Name::new("Achievement Description"),
                text(achievement.description(), TextRole::Body),
            ));
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_head_counts_unlocked_over_the_catalog() {
        let mut progress = AchievementProgress::default();
        assert_eq!(count_label(&progress), "0 / 31 UNLOCKED \u{b7} 0%");
        for achievement in &AchievementType::ALL[..13] {
            progress.unlock(*achievement);
        }
        assert_eq!(count_label(&progress), "13 / 31 UNLOCKED \u{b7} 42%");
    }
}
