//! The name of an owned hull, renamed in place: [`rename_title`] shows the
//! name with a pen beside it at the top of a detail, and the pen swaps the
//! name for a kit text field. One title for ships and stations alike;
//! [`HullRenameCommand`] names either.
//!
//! The title has no layout of its own past one shrinking row, so each pane
//! places it in its own head: the Hull summary in a plain row, the Ships
//! detail in the first of its three tracks, the Stations detail in its
//! compact head beside Show on map.
//!
//! Enter, or a press elsewhere, commits a name that keeps the rule
//! ([`OwnedHulls::check`]) and differs from the hull's. Escape, or a press
//! elsewhere on a name that breaks the rule, puts the name back. Enter on a
//! name that breaks the rule keeps the caret. The field shows its invalid
//! outline while the name breaks the rule; no line of text says why.
//!
//! While the field edits, a clear catcher covers the window under it, so the
//! press that leaves the field only commits and never also presses what lies
//! under the pointer.

use bevy::{
    ecs::relationship::RelatedSpawner,
    input::{
        keyboard::{Key, KeyboardInput},
        ButtonState,
    },
    prelude::*,
    ui_widgets::Activate,
};
use nova_gameplay::prelude::{play_menu_deny, play_menu_select};
use nova_sound::prelude::{SoundBank, UiSfx};
use nova_ui::{prelude::*, theme::UiThemeSystems};
use nova_world_base::prelude::{
    apply_hull_renames, HullRenameCommand, HullRenameTargetType, OwnedHulls, HULL_NAME_MAX_CHARS,
};

use crate::{
    hull::HullPaneSystems, icons::InterfaceIcons, ships::ShipsPaneSystems,
    stations::StationsPaneSystems,
};

/// The name of a title's field.
pub const HULL_RENAME_FIELD: &str = "HullRenameField";
/// The name of a title's pen.
pub const HULL_RENAME: &str = "HullRename";

/// The pane a title sits in: a pane keeps its detail while its
/// own field holds an edit, whatever the other panes' fields hold.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RenamePlaceType {
    Ships,
    Stations,
    Hull,
}

/// A rename field: the hull it names, the name it showed when it spawned or
/// last renamed, and its pane.
#[derive(Component, Clone, Debug)]
pub(crate) struct RenameField {
    target: HullRenameTargetType,
    current: String,
    place: RenamePlaceType,
}

/// A title's pen: the name cell and the field wrapper it swaps, and the
/// field.
#[derive(Component, Clone, Copy, Debug)]
pub(crate) struct RenamePen {
    name: Entity,
    edit: Entity,
    field: Entity,
}

/// The text of a title's name.
#[derive(Component)]
pub(crate) struct RenameTitleText;

/// The clear catcher over the window while the title of `field` edits.
#[derive(Component, Clone, Copy, Debug)]
pub(crate) struct RenameCatcher {
    field: Entity,
}

/// The title of `target`, named `current`, in `place`: one row that
/// shrinks to its container, the name at title size cut with an ellipsis,
/// then the pen. The caller spawns it into its own head layout.
pub(crate) fn rename_title(
    target: HullRenameTargetType,
    current: &str,
    place: RenamePlaceType,
) -> impl Bundle {
    let current = current.to_string();
    (
        Node {
            flex_direction: FlexDirection::Row,
            align_items: AlignItems::Center,
            column_gap: px(metrics::GAP_S),
            min_width: px(0),
            min_height: px(metrics::CONTROL_H),
            flex_shrink: 1.0,
            ..default()
        },
        Pickable::IGNORE,
        Children::spawn(SpawnWith(move |row: &mut RelatedSpawner<ChildOf>| {
            let name = row
                .spawn((
                    Node {
                        min_width: px(0),
                        flex_shrink: 1.0,
                        overflow: Overflow::clip(),
                        ..default()
                    },
                    // Hovered for the whole name while it is cut; the presses
                    // go through to the pane.
                    Tooltip::default(),
                    Pickable {
                        should_block_lower: false,
                        is_hoverable: true,
                    },
                ))
                .with_child((
                    RenameTitleText,
                    DetailName,
                    UiText,
                    Text::new(current.clone()),
                    TextLayout::new(Justify::Left, LineBreak::NoWrap),
                    TextFont {
                        font_size: FontSize::Px(metrics::TEXT_TITLE),
                        ..default()
                    },
                    TextColor(Color::NONE),
                    ThemedText::new(UiColorType::Text),
                    EllipsisText(current.clone()),
                ))
                .id();
            let edit = row
                .spawn((
                    Node {
                        display: Display::None,
                        flex_grow: 1.0,
                        min_width: px(0),
                        ..default()
                    },
                    Pickable::IGNORE,
                ))
                .id();
            let field = row
                .world_mut()
                .spawn((
                    ChildOf(edit),
                    Name::new(HULL_RENAME_FIELD),
                    text_field(
                        TextFieldSpec::new(current.clone())
                            .tool()
                            .outline_only()
                            .max_chars(HULL_NAME_MAX_CHARS),
                    ),
                    RenameField {
                        target: target.clone(),
                        current: current.clone(),
                        place,
                    },
                ))
                .id();
            row.spawn((
                Name::new(HULL_RENAME),
                icon_image_button(IconButtonType::Confirm, Handle::default(), "Rename"),
                RenamePen { name, edit, field },
            ))
            .observe(on_pen);
        })),
    )
}

/// Draw the pen mask on each new pen. The title is a bundle and cannot read
/// [`InterfaceIcons`], so its pen spawns with an empty image.
fn draw_pen_marks(
    icons: Res<InterfaceIcons>,
    q_pen: Query<&Children, Added<RenamePen>>,
    mut q_image: Query<&mut ImageNode, With<IconButtonImage>>,
) {
    for children in &q_pen {
        for child in children.iter() {
            if let Ok(mut image) = q_image.get_mut(child) {
                image.image = icons.pen();
            }
        }
    }
}

/// Swap a title's name for its focused field, and cover the window with the
/// catcher under the field.
fn on_pen(
    activate: On<Activate>,
    q_pen: Query<&RenamePen>,
    q_value: Query<&TextFieldValue>,
    mut q_node: Query<&mut Node>,
    mut commands: Commands,
) {
    let Ok(pen) = q_pen.get(activate.entity) else {
        return;
    };
    let Ok(value) = q_value.get(pen.field) else {
        return;
    };
    show_editing(&mut q_node, *pen, activate.entity, true);
    commands.entity(pen.field).insert((
        TextFieldFocused::at_end_on_release(&value.0),
        GlobalZIndex(MENU_POPUP_Z),
        ZIndex(1),
    ));
    commands.spawn((
        Name::new("Rename Catcher"),
        RenameCatcher { field: pen.field },
        GlobalZIndex(MENU_POPUP_Z),
        Node {
            position_type: PositionType::Absolute,
            left: px(0),
            top: px(0),
            width: percent(100),
            height: percent(100),
            ..default()
        },
    ));
}

/// Show a title's field and hide its name and pen, or the reverse.
fn show_editing(q_node: &mut Query<&mut Node>, pen: RenamePen, pen_entity: Entity, editing: bool) {
    let (shown, hidden) = if editing {
        (Display::None, Display::Flex)
    } else {
        (Display::Flex, Display::None)
    };
    for (entity, display) in [(pen.name, shown), (pen_entity, shown), (pen.edit, hidden)] {
        if let Ok(mut node) = q_node.get_mut(entity) {
            if node.display != display {
                node.display = display;
            }
        }
    }
}

/// Commit, keep or put back each title's edit, and take the catcher away
/// once its field stops editing.
///
/// A commit is the field's [`TextFieldSubmitted`]: Enter, or the press on the
/// catcher. Escape drops the focus with no submit and puts the typed name
/// back itself. Runs after the field reads its keys and its presses; the
/// rename it writes applies on the next frame, and the pane redraws then.
#[expect(
    clippy::too_many_arguments,
    reason = "one system owns the whole end of an edit"
)]
pub(crate) fn finish_rename_titles(
    mut commands: Commands,
    hulls: OwnedHulls,
    mut submitted: MessageReader<TextFieldSubmitted>,
    mut keyboard: MessageReader<KeyboardInput>,
    bank: Option<Res<SoundBank<UiSfx>>>,
    mut writer: MessageWriter<HullRenameCommand>,
    mut q_field: Query<(&mut TextFieldValue, &mut RenameField, Has<TextFieldFocused>)>,
    q_pen: Query<(Entity, &RenamePen)>,
    q_catcher: Query<(Entity, &RenameCatcher)>,
    mut q_text: Query<&mut EllipsisText, With<RenameTitleText>>,
    q_children: Query<&Children>,
    mut q_node: Query<&mut Node>,
) {
    // The field's own keys, not `ButtonInput<Key>`: a key written after the
    // input systems reaches the field this frame and the button state the next.
    let enter = keyboard
        .read()
        .any(|key| key.state == ButtonState::Pressed && key.logical_key == Key::Enter);
    let mut kept = Vec::new();
    for submit in submitted.read() {
        let Some((_, pen)) = q_pen.iter().find(|(_, pen)| pen.field == submit.entity) else {
            continue;
        };
        let Ok((_, mut field, _)) = q_field.get_mut(pen.field) else {
            continue;
        };
        match hulls.check(&field.target, &submit.value) {
            Ok(name) => {
                if hulls.name_of(&field.target).as_ref() != Some(&name) {
                    writer.write(HullRenameCommand {
                        target: field.target.clone(),
                        name: submit.value.clone(),
                    });
                    play_menu_select(&mut commands, bank.as_deref());
                    field.current = name;
                }
            }
            Err(_) if enter => {
                commands
                    .entity(pen.field)
                    .insert(TextFieldFocused::at_end(&submit.value));
                play_menu_deny(&mut commands, bank.as_deref());
                kept.push(pen.field);
            }
            Err(_) => {}
        }
    }
    for (catcher, held) in &q_catcher {
        let pen = q_pen.iter().find(|(_, pen)| pen.field == held.field);
        let editing = q_field
            .get(held.field)
            .is_ok_and(|(_, _, focused)| focused || kept.contains(&held.field));
        if editing && pen.is_some() {
            continue;
        }
        commands.entity(catcher).despawn();
        let Some((pen_entity, pen)) = pen else {
            continue;
        };
        let Ok((mut value, field, _)) = q_field.get_mut(pen.field) else {
            continue;
        };
        if value.0 != field.current {
            value.0.clone_from(&field.current);
        }
        if let Ok(children) = q_children.get(pen.name) {
            for child in children.iter() {
                if let Ok(mut text) = q_text.get_mut(child) {
                    if text.0 != field.current {
                        text.0.clone_from(&field.current);
                    }
                }
            }
        }
        show_editing(&mut q_node, *pen, pen_entity, false);
        commands
            .entity(pen.field)
            .try_remove::<(GlobalZIndex, ZIndex)>();
    }
}

/// Put the whole name in its cell's tooltip while the fitter shows it cut,
/// and nothing while it shows whole.
pub(crate) fn hint_cut_titles(
    q_title: Query<
        (&Text, &EllipsisText, &ChildOf),
        (
            With<RenameTitleText>,
            Or<(Changed<Text>, Changed<EllipsisText>)>,
        ),
    >,
    mut q_tip: Query<&mut Tooltip>,
) {
    for (shown, whole, cell) in &q_title {
        let Ok(mut tip) = q_tip.get_mut(cell.parent()) else {
            continue;
        };
        let hint = if shown.0 == whole.0 {
            ""
        } else {
            whole.0.as_str()
        };
        if tip.0 != hint {
            hint.clone_into(&mut tip.0);
        }
    }
}

/// Outline each rename field while the typed name breaks the rule.
pub(crate) fn gate_hull_renames(
    mut commands: Commands,
    hulls: OwnedHulls,
    q_field: Query<(Entity, &TextFieldValue, &RenameField, Has<TextFieldError>)>,
) {
    for (entity, value, field, outlined) in &q_field {
        match (hulls.check(&field.target, &value.0).is_err(), outlined) {
            (true, false) => {
                commands
                    .entity(entity)
                    .insert(TextFieldError(String::new()));
            }
            (false, true) => {
                commands.entity(entity).remove::<TextFieldError>();
            }
            _ => {}
        }
    }
}

/// Whether a rename field in `place` holds an edit: it has the focus, or
/// holds other than the name it showed. Its pane keeps the detail then, so
/// a rebuild never drops what the player typed or the commit.
pub(crate) fn editing(
    q_field: &Query<(&TextFieldValue, &RenameField, Has<TextFieldFocused>)>,
    place: RenamePlaceType,
) -> bool {
    q_field.iter().any(|(value, field, focused)| {
        field.place == place && (focused || value.0 != field.current)
    })
}

/// The fields [`editing`] reads.
pub(crate) type RenameEdits<'w, 's> = Query<
    'w,
    's,
    (
        &'static TextFieldValue,
        &'static RenameField,
        Has<TextFieldFocused>,
    ),
>;

/// Register the gate, before the theme paints the gates and outlines, and
/// the end of a title's edit, after the field reads its keys. The panes read
/// the world after the renames of the frame land, so a renamed hull's row
/// and detail show the new name on the frame the rename applies.
///
/// The end of an edit has no edge to [`apply_hull_renames`]: the field set
/// runs after the theme, the panes before it and after the renames, so an
/// edge from the field set to the renames closes a cycle. Its rename lands
/// on the next frame; the title shows the new name at once.
pub(crate) fn build(app: &mut App) {
    app.add_message::<HullRenameCommand>();
    app.add_systems(
        Update,
        (
            gate_hull_renames.before(UiThemeSystems),
            draw_pen_marks.run_if(resource_exists::<InterfaceIcons>),
            hint_cut_titles,
            finish_rename_titles.after(TextFieldSystems),
        ),
    );
    app.configure_sets(
        Update,
        (ShipsPaneSystems, StationsPaneSystems, HullPaneSystems).after(apply_hull_renames),
    );
}
