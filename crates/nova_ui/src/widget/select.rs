//! A select: a button that shows one choice and drops the list of all of them.
//!
//! The list is a [`popup`](super::spawn_popup). A pick writes [`Select::chosen`]
//! and the button label, and triggers [`SelectChanged`] on the select.

use bevy::{
    picking::hover::Hovered,
    prelude::*,
    ui::UiScale,
    ui_widgets::{Activate, Button},
};

use super::{
    metrics::{CONTROL_H, ROW_H, TEXT},
    popup_row, spawn_popup, ThemedRadius, ThemedText, UiText,
};
use crate::theme::{ActiveUiTheme, FieldState, UiColorType, BORDER_W};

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

fn select_sized(options: Vec<String>, chosen: usize, z: i32, height: f32) -> impl Bundle {
    let label = options.get(chosen).cloned().unwrap_or_default();
    let text = |line: String, colour: UiColorType| {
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
    };
    (
        Select { options, chosen, z },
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
        children![
            (SelectLabel, text(label, UiColorType::Text)),
            text("v".to_string(), UiColorType::TextSecondary),
        ],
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
    selects: Query<(&Select, &ComputedNode, &UiGlobalTransform)>,
) {
    let Ok((select, computed, at)) = selects.get(activate.entity) else {
        return;
    };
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
                rows.spawn((
                    Name::new(format!("Select Option {option}")),
                    popup_row(option, ""),
                    SelectOption {
                        select: owner,
                        index,
                    },
                ));
            }
        },
    );
}

/// Commit a pick from an open list.
pub(super) fn pick_select_option(
    activate: On<Activate>,
    mut commands: Commands,
    options: Query<&SelectOption>,
    mut selects: Query<(&mut Select, &Children)>,
    mut labels: Query<&mut Text, With<SelectLabel>>,
) {
    let Ok(option) = options.get(activate.entity) else {
        return;
    };
    let Ok((mut select, children)) = selects.get_mut(option.select) else {
        return;
    };
    select.chosen = option.index;
    for child in children {
        if let Ok(mut text) = labels.get_mut(*child) {
            text.0.clone_from(&select.options[option.index]);
        }
    }
    commands.trigger(SelectChanged {
        entity: option.select,
        chosen: option.index,
    });
}

#[cfg(test)]
mod tests {
    use bevy::{prelude::*, ui_widgets::Activate};

    use super::{select, Select, SelectChanged, SelectLabel, SelectOption};
    use crate::widget::fixtures::themed_app;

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
}
