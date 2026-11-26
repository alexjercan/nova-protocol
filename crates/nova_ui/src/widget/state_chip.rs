//! State chips: a pip and a word that say what a thing does now (Running,
//! Waiting, Blocked, Idle). A [`tag`](super::tag) says what a thing is; a
//! chip says what it does.
//!
//! The chip spawns unpainted; [`reconcile_state_chips`] paints the pip and
//! the word from [`StateChip`], so a caller moves a chip by writing it.

use bevy::{platform::collections::HashSet, prelude::*};

use super::{metrics::TEXT, UiText};
use crate::theme::{ActiveUiTheme, UiColorType};

/// The side of a chip's square pip.
const PIP_PX: f32 = 6.0;
/// The gap between the pip and the word.
const PIP_GAP: f32 = 6.0;
/// The blur of the glow round a working pip.
const PIP_GLOW_BLUR: f32 = 4.0;
/// The alpha of the glow round a working pip.
const PIP_GLOW_ALPHA: f32 = 0.45;

/// What a [`state_chip`] reports.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StateChipType {
    /// It works: mining, selling, running. A lit pip.
    Working,
    /// It waits on something that will come: a dock slot, a timer. Amber.
    Waiting,
    /// It cannot go on: blocked, damaged, out of stock. Red.
    Fault,
    /// It moves with or toward something the player owns: following. Cyan.
    Nav,
    /// It does nothing, or is gone: idle, lost. A dark pip and a dim word.
    Off,
}

impl StateChipType {
    /// The pip's colour.
    fn pip(self) -> UiColorType {
        match self {
            Self::Working => UiColorType::Text,
            Self::Waiting => UiColorType::Accent,
            Self::Fault => UiColorType::Danger,
            Self::Nav => UiColorType::Nav,
            Self::Off => UiColorType::TextMuted,
        }
    }

    /// The word's colour.
    fn word(self) -> UiColorType {
        match self {
            Self::Off => UiColorType::TextSecondary,
            _ => UiColorType::TextBody,
        }
    }
}

/// A [`state_chip`]'s state. Write it to move the chip; write the
/// [`StateChipLabel`] text to change its word.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub struct StateChip(pub StateChipType);

/// Marks a chip's pip.
#[derive(Component)]
pub(super) struct StateChipPip;

/// Marks a chip's word.
#[derive(Component)]
pub struct StateChipLabel;

/// A state chip: a [`PIP_PX`] square pip, then `word` at body size.
pub fn state_chip(word: &str, state: StateChipType) -> impl Bundle {
    (
        StateChip(state),
        Node {
            flex_direction: FlexDirection::Row,
            align_items: AlignItems::Center,
            column_gap: px(PIP_GAP),
            flex_shrink: 0.0,
            ..default()
        },
        Pickable::IGNORE,
        children![
            (
                StateChipPip,
                Node {
                    width: px(PIP_PX),
                    height: px(PIP_PX),
                    flex_shrink: 0.0,
                    ..default()
                },
                BackgroundColor(Color::NONE),
            ),
            (
                StateChipLabel,
                UiText,
                Text::new(word),
                TextLayout::new(Justify::Left, LineBreak::NoWrap),
                TextFont {
                    font_size: FontSize::Px(TEXT),
                    ..default()
                },
                TextColor(Color::NONE),
            ),
        ],
    )
}

/// Paint chips on a theme change and whenever their state is written: the
/// pip's colour and, on a working pip, its glow; the word's colour.
pub(super) fn reconcile_state_chips(
    theme: Res<ActiveUiTheme>,
    mut commands: Commands,
    q_chip: Query<(Entity, &StateChip, &Children)>,
    changed: Query<Entity, Changed<StateChip>>,
    mut q_pip: Query<&mut BackgroundColor, With<StateChipPip>>,
    mut q_word: Query<&mut TextColor, With<StateChipLabel>>,
) {
    let restyle_all = theme.is_changed();
    let dirty: HashSet<Entity> = changed.iter().collect();
    if !restyle_all && dirty.is_empty() {
        return;
    }
    for (entity, chip, children) in &q_chip {
        if !restyle_all && !dirty.contains(&entity) {
            continue;
        }
        let state = chip.0;
        for &child in children {
            if let Ok(mut fill) = q_pip.get_mut(child) {
                *fill = theme.color(state.pip()).into();
                // `try_`: a chip can go with its screen in the same flush.
                if state == StateChipType::Working {
                    commands.entity(child).try_insert(BoxShadow::new(
                        theme.color_alpha(UiColorType::Text, PIP_GLOW_ALPHA),
                        Val::ZERO,
                        Val::ZERO,
                        Val::ZERO,
                        px(PIP_GLOW_BLUR),
                    ));
                } else {
                    commands.entity(child).try_remove::<BoxShadow>();
                }
            }
            if let Ok(mut color) = q_word.get_mut(child) {
                *color = TextColor(theme.color(state.word()));
            }
        }
    }
}
