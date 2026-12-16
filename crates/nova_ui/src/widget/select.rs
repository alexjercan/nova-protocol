//! A select: a button that shows one choice and drops the list of all of them.
//!
//! The list is a [`popup`](super::spawn_popup). A pick writes [`Select::chosen`]
//! and the button label, and triggers [`SelectChanged`] on the select. A
//! [`select_icons`] select also draws each option's icon, in the list and on
//! the button. A [`SelectDimmed`] select draws an option the player cannot
//! pick now dim, with a chip that says what it lacks; that row takes no
//! pick.

use bevy::{
    picking::hover::Hovered,
    prelude::*,
    ui::{InteractionDisabled, UiScale},
    ui_widgets::{Activate, Button},
};

use super::{
    metrics::{CONTROL_H, ROW_H, TEXT},
    popup_icon_row, popup_row, spawn_popup, tag, ThemedImageTint, ThemedRadius, ThemedText, UiText,
    POPUP_ICON_PX,
};
use crate::theme::{density, ActiveUiTheme, FieldState, UiColorType, BORDER_W};

/// The state of a [`select`].
#[derive(Component, Clone, Debug, PartialEq, Eq)]
pub struct Select {
    /// The list, in the order it drops.
    pub options: Vec<String>,
    /// The index of the shown option.
    pub chosen: usize,
    /// The rung the list opens on.
    pub z: i32,
}

/// The text of a [`select`] button.
#[derive(Component)]
pub struct SelectLabel;

/// The icon of a [`select_icons`] option: a picture and the theme colour it
/// is tinted with.
#[derive(Clone, Debug, PartialEq)]
pub struct SelectIcon {
    /// The picture.
    pub image: Handle<Image>,
    /// The theme colour it is tinted with.
    pub tone: UiColorType,
}

/// The icons of a [`select_icons`] select, by option index; `None` for an
/// option with no icon.
#[derive(Component, Clone, Debug, PartialEq)]
pub struct SelectIcons(pub Vec<Option<SelectIcon>>);

/// The options of a select the player cannot pick now, by option index:
/// `Some` chip word draws the option dim with that chip, in the accent, and
/// the row takes no pick; `None` is a live option. Insert it beside a
/// [`select`].
#[derive(Component, Clone, Debug, Default, PartialEq)]
pub struct SelectDimmed(pub Vec<Option<String>>);

impl SelectDimmed {
    /// The chip of option `index`, when it is dim.
    pub fn chip(&self, index: usize) -> Option<&str> {
        self.0.get(index).and_then(|chip| chip.as_deref())
    }
}

/// The icon on a [`select_icons`] button: the shown option's.
#[derive(Component)]
pub struct SelectLabelIcon;

/// A row of an open list: the select it belongs to, and the option it picks.
#[derive(Component)]
pub struct SelectOption {
    select: Entity,
    index: usize,
}

/// A [`select`] took a new choice.
#[derive(EntityEvent, Clone, Copy, Debug)]
pub struct SelectChanged {
    /// The select.
    pub entity: Entity,
    /// The index it now shows.
    pub chosen: usize,
}

/// A select showing `options[chosen]`, whose list opens on rung `z`: a
/// [`CONTROL_H`] field with the choice on the left and a dim `v` on the
/// right.
pub fn select(options: Vec<String>, chosen: usize, z: i32) -> impl Bundle {
    select_sized(options, chosen, z, CONTROL_H)
}

/// A [`select`] [`ROW_H`] high, for a section head or a table row.
pub fn select_row(options: Vec<String>, chosen: usize, z: i32) -> impl Bundle {
    select_sized(options, chosen, z, ROW_H)
}

/// The left padding of a select's label.
const SELECT_PAD_LEFT: f32 = 8.0;
/// The right padding of a select's `v`.
const SELECT_PAD_RIGHT: f32 = 6.0;
/// The gap between a select's label and its `v`.
const SELECT_GAP: f32 = 10.0;

/// The gap between a [`select_icons`] button's icon and its label.
const SELECT_ICON_GAP: f32 = 6.0;

/// One line of a select button's text, in the theme colour `colour`.
fn select_text(line: String, colour: UiColorType) -> impl Bundle {
    (
        UiText,
        Text::new(line),
        TextLayout {
            linebreak: LineBreak::NoWrap,
            ..default()
        },
        TextFont {
            font_size: FontSize::Px(TEXT),
            ..default()
        },
        TextColor(Color::NONE),
        ThemedText::new(colour),
    )
}

/// The field of a select button `height` high.
fn select_field(height: f32) -> impl Bundle {
    (
        Button,
        Hovered::default(),
        Node {
            height: px(height),
            min_height: px(height),
            flex_direction: FlexDirection::Row,
            flex_shrink: 0.0,
            align_items: AlignItems::Center,
            justify_content: JustifyContent::SpaceBetween,
            column_gap: px(SELECT_GAP),
            padding: UiRect {
                left: px(SELECT_PAD_LEFT),
                right: px(SELECT_PAD_RIGHT),
                ..default()
            },
            border: UiRect::all(px(BORDER_W)),
            ..default()
        },
        // The face of an idle text field: a select is a field whose value
        // comes from a list. `paint_selects` paints it from the field role.
        ThemedRadius::control(),
        BorderColor::all(Color::NONE),
        BackgroundColor(Color::NONE),
    )
}

fn select_sized(options: Vec<String>, chosen: usize, z: i32, height: f32) -> impl Bundle {
    let label = options.get(chosen).cloned().unwrap_or_default();
    (
        Select { options, chosen, z },
        select_field(height),
        children![
            (SelectLabel, select_text(label, UiColorType::Text)),
            select_text("v".to_string(), UiColorType::TextSecondary),
        ],
    )
}

/// A [`select`] whose options each carry an icon or none: the list draws
/// each option's icon before its label, and the button the shown one's.
pub fn select_icons(
    options: Vec<(String, Option<SelectIcon>)>,
    chosen: usize,
    z: i32,
) -> impl Bundle {
    let (labels, icons): (Vec<String>, Vec<Option<SelectIcon>>) = options.into_iter().unzip();
    let label = labels.get(chosen).cloned().unwrap_or_default();
    let shown = icons.get(chosen).cloned().flatten();
    (
        Select {
            options: labels,
            chosen,
            z,
        },
        SelectIcons(icons),
        select_field(CONTROL_H),
        children![
            (
                Node {
                    flex_direction: FlexDirection::Row,
                    align_items: AlignItems::Center,
                    column_gap: px(SELECT_ICON_GAP),
                    ..default()
                },
                Pickable::IGNORE,
                children![
                    label_icon(shown),
                    (SelectLabel, select_text(label, UiColorType::Text)),
                ],
            ),
            select_text("v".to_string(), UiColorType::TextSecondary),
        ],
    )
}

/// The button icon of a [`select_icons`] select showing an option with
/// `icon`: none draws no room.
fn label_icon(icon: Option<SelectIcon>) -> impl Bundle {
    let (image, tone, display) = match icon {
        Some(icon) => (icon.image, icon.tone, Display::Flex),
        None => (Handle::default(), UiColorType::Text, Display::None),
    };
    (
        SelectLabelIcon,
        ImageNode::new(image),
        Node {
            display,
            width: px(POPUP_ICON_PX),
            height: px(POPUP_ICON_PX),
            flex_shrink: 0.0,
            ..default()
        },
        ThemedImageTint::new(tone),
        Pickable::IGNORE,
    )
}

/// Paint selects as text fields: the idle field's face, and its hover frame
/// under the pointer. On a theme change, on spawn and on hover.
#[expect(
    clippy::type_complexity,
    reason = "a select's hover against its two paint targets"
)]
pub(super) fn paint_selects(
    theme: Res<ActiveUiTheme>,
    mut q: Query<(Entity, &Hovered, &mut BackgroundColor, &mut BorderColor), With<Select>>,
    changed: Query<Entity, (With<Select>, Or<(Added<Select>, Changed<Hovered>)>)>,
) {
    let restyle_all = theme.is_changed();
    if !restyle_all && changed.is_empty() {
        return;
    }
    for (entity, hovered, mut bg, mut border) in &mut q {
        if !restyle_all && !changed.contains(entity) {
            continue;
        }
        let paint = theme.text_field(FieldState::resolve(false, false, hovered.get()));
        *bg = paint.fill.base.into();
        border.set_all(paint.border);
    }
}

/// Drop the list under the select that was pressed.
pub(super) fn open_select(
    activate: On<Activate>,
    mut commands: Commands,
    scale: Option<Res<UiScale>>,
    selects: Query<(
        &Select,
        Option<&SelectIcons>,
        Option<&SelectDimmed>,
        &ComputedNode,
        &UiGlobalTransform,
    )>,
) {
    let Ok((select, icons, dimmed, computed, at)) = selects.get(activate.entity) else {
        return;
    };
    let icons = icons.cloned();
    let dimmed = dimmed.cloned().unwrap_or_default();
    let scale = scale.map_or(1.0, |scale| scale.0);
    let bottom_left = at.translation + computed.size() * Vec2::new(-0.5, 0.5);
    let owner = activate.entity;
    let options = select.options.clone();
    spawn_popup(
        &mut commands,
        bottom_left * computed.inverse_scale_factor() * scale,
        select.z,
        |rows| {
            for (index, option) in options.iter().enumerate() {
                let row = SelectOption {
                    select: owner,
                    index,
                };
                let name = Name::new(select_option_name(option));
                if let Some(chip) = dimmed.chip(index) {
                    rows.spawn((name, dim_option_row(option, chip), row));
                    continue;
                }
                match &icons {
                    Some(icons) => {
                        let icon = icons
                            .0
                            .get(index)
                            .cloned()
                            .flatten()
                            .map(|icon| (icon.image, icon.tone));
                        rows.spawn((name, popup_icon_row(option, icon), row));
                    }
                    None => {
                        rows.spawn((name, popup_row(option, ""), row));
                    }
                }
            }
        },
    );
}

/// A dim row of an open list: the label in the muted ink and the chip in
/// the accent. It is no list row, so it takes no hover fill, and its
/// button is disabled, so it takes no pick.
fn dim_option_row(label: &str, chip: &str) -> impl Bundle {
    (
        Button,
        InteractionDisabled,
        Node {
            min_height: px(density::ROW_H),
            flex_direction: FlexDirection::Row,
            align_items: AlignItems::Center,
            justify_content: JustifyContent::SpaceBetween,
            column_gap: px(18),
            padding: UiRect::axes(px(8), px(0)),
            border: UiRect::all(px(BORDER_W)),
            ..default()
        },
        ThemedRadius::control(),
        BorderColor::all(Color::NONE),
        BackgroundColor(Color::NONE),
        children![
            select_text(label.to_string(), UiColorType::TextMuted),
            tag(chip, UiColorType::Accent),
        ],
    )
}

/// Commit a pick from an open list: the label, and a [`select_icons`]
/// button's icon. A [`SelectDimmed`] option takes no pick.
pub(super) fn pick_select_option(
    activate: On<Activate>,
    mut commands: Commands,
    options: Query<&SelectOption>,
    mut selects: Query<(&mut Select, Option<&SelectIcons>, Option<&SelectDimmed>)>,
    children: Query<&Children>,
    mut labels: Query<&mut Text, With<SelectLabel>>,
    mut icons: Query<(&mut ImageNode, &mut Node, &mut ThemedImageTint), With<SelectLabelIcon>>,
) {
    let Ok(option) = options.get(activate.entity) else {
        return;
    };
    let Ok((mut select, shown, dimmed)) = selects.get_mut(option.select) else {
        return;
    };
    if dimmed.is_some_and(|dimmed| dimmed.chip(option.index).is_some()) {
        return;
    }
    select.chosen = option.index;
    let shown = shown.and_then(|icons| icons.0.get(option.index).cloned().flatten());
    for child in children.iter_descendants(option.select) {
        if let Ok(mut text) = labels.get_mut(child) {
            text.0.clone_from(&select.options[option.index]);
        }
        if let Ok((mut image, mut node, mut tint)) = icons.get_mut(child) {
            match &shown {
                Some(icon) => {
                    image.image = icon.image.clone();
                    tint.color = icon.tone;
                    node.display = Display::Flex;
                }
                None => node.display = Display::None,
            }
        }
    }
    commands.trigger(SelectChanged {
        entity: option.select,
        chosen: option.index,
    });
}

/// The `Name` of the popup row of `option`: `Select Option <option>`.
pub fn select_option_name(option: &str) -> String {
    format!("Select Option {option}")
}

#[cfg(test)]
mod tests {
    use bevy::{prelude::*, ui_widgets::Activate};

    use super::{
        select, select_icons, Select, SelectChanged, SelectDimmed, SelectIcon, SelectLabel,
        SelectLabelIcon, SelectOption,
    };
    use crate::{
        theme::UiColorType,
        widget::{fixtures::themed_app, ThemedImageTint},
    };

    #[derive(Resource, Default)]
    struct Picked(Option<usize>);

    #[test]
    fn picking_an_option_writes_the_label_and_says_so() {
        let mut app = themed_app(crate::theme::config::PHOSPHOR_THEME_ID);
        app.init_resource::<Picked>();
        app.add_observer(|change: On<SelectChanged>, mut picked: ResMut<Picked>| {
            picked.0 = Some(change.chosen);
        });
        let owner = app
            .world_mut()
            .spawn(select(vec!["All".into(), "Hulls".into()], 0, 1))
            .id();
        app.update();
        let row = app
            .world_mut()
            .spawn(SelectOption {
                select: owner,
                index: 1,
            })
            .id();

        app.world_mut().trigger(Activate { entity: row });
        app.world_mut().flush();

        assert_eq!(app.world().resource::<Picked>().0, Some(1));
        assert_eq!(app.world().get::<Select>(owner).unwrap().chosen, 1);
        let world = app.world_mut();
        let label = world
            .query_filtered::<&Text, With<SelectLabel>>()
            .single(world)
            .expect("the select draws one label");
        assert_eq!(label.0, "Hulls");
    }

    #[test]
    fn a_dim_option_takes_no_pick() {
        let mut app = themed_app(crate::theme::config::PHOSPHOR_THEME_ID);
        app.init_resource::<Picked>();
        app.add_observer(|change: On<SelectChanged>, mut picked: ResMut<Picked>| {
            picked.0 = Some(change.chosen);
        });
        let owner = app
            .world_mut()
            .spawn((
                select(vec!["Iron plate".into(), "base/Steel".into()], 0, 1),
                SelectDimmed(vec![None, Some("T2".into())]),
            ))
            .id();
        app.update();
        let row = app
            .world_mut()
            .spawn(SelectOption {
                select: owner,
                index: 1,
            })
            .id();

        app.world_mut().trigger(Activate { entity: row });
        app.world_mut().flush();

        assert_eq!(app.world().resource::<Picked>().0, None);
        assert_eq!(app.world().get::<Select>(owner).unwrap().chosen, 0);
    }

    #[test]
    fn picking_an_iconed_option_shows_its_icon_and_an_iconless_one_hides_it() {
        let mut app = themed_app(crate::theme::config::PHOSPHOR_THEME_ID);
        let icon = SelectIcon {
            image: Handle::default(),
            tone: UiColorType::Accent,
        };
        let owner = app
            .world_mut()
            .spawn(select_icons(
                vec![("Nearest".into(), None), ("Iron ore".into(), Some(icon))],
                0,
                1,
            ))
            .id();
        app.update();
        let display = |app: &mut App| {
            let world = app.world_mut();
            let (node, tint) = world
                .query_filtered::<(&Node, &ThemedImageTint), With<SelectLabelIcon>>()
                .single(world)
                .expect("the select draws one button icon");
            (node.display, tint.color)
        };
        assert_eq!(display(&mut app).0, Display::None);
        let pick = |app: &mut App, index: usize| {
            let row = app
                .world_mut()
                .spawn(SelectOption {
                    select: owner,
                    index,
                })
                .id();
            app.world_mut().trigger(Activate { entity: row });
            app.world_mut().flush();
        };

        pick(&mut app, 1);
        assert_eq!(display(&mut app), (Display::Flex, UiColorType::Accent));
        pick(&mut app, 0);
        assert_eq!(display(&mut app).0, Display::None);
        let world = app.world_mut();
        let label = world
            .query_filtered::<&Text, With<SelectLabel>>()
            .single(world)
            .expect("the select draws one label");
        assert_eq!(label.0, "Nearest");
    }
}
