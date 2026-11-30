//! The Name block of an owned hull: a kit text field holding its name and
//! Rename, in the Ships detail, the Stations detail and the Hull pane. One
//! block for ships and stations alike; [`HullRenameCommand`] names either.
//!
//! Rename is disabled while the typed name breaks the rule
//! ([`OwnedHulls::check`]) or names the hull as it is, and the field shows
//! its invalid outline while it breaks the rule. No line of text says why.

use bevy::{prelude::*, ui_widgets::Activate};
use nova_gameplay::prelude::play_menu_select;
use nova_sound::prelude::{SoundBank, UiSfx};
use nova_ui::{prelude::*, theme::UiThemeSystems};
use nova_world_base::prelude::{
    apply_hull_renames, HullRenameCommand, HullRenameTargetType, OwnedHulls, HULL_NAME_MAX_CHARS,
};

use crate::{
    hull::HullPaneSystems, pane::gated_verb, ships::ShipsPaneSystems, stations::StationsPaneSystems,
};

/// The name of a Name block's field.
pub const HULL_RENAME_FIELD: &str = "HullRenameField";
/// The name of a Name block's Rename.
pub const HULL_RENAME: &str = "HullRename";

/// The pane a Name block sits in: a pane keeps its detail while its own
/// field holds an edit, whatever the other panes' fields hold.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RenamePlaceType {
    Ships,
    Stations,
    Hull,
}

/// A Name block's field: the hull it names, the name it showed when it
/// spawned or last renamed, and its pane.
#[derive(Component, Clone, Debug)]
pub(crate) struct RenameField {
    target: HullRenameTargetType,
    current: String,
    place: RenamePlaceType,
}

/// A Name block's Rename: the field it reads.
#[derive(Component, Clone, Copy, Debug)]
pub(crate) struct RenameButton {
    field: Entity,
}

/// The Name block of `target`, named `current`, in `place`.
pub(crate) fn spawn_rename(
    panel: &mut ChildSpawnerCommands,
    target: HullRenameTargetType,
    current: &str,
    place: RenamePlaceType,
) {
    panel.spawn(block()).with_children(|block| {
        block.spawn(block_header("Name", ""));
        block
            .spawn(control_row(JustifyContent::FlexStart))
            .with_children(|row| {
                let field = row
                    .spawn((
                        Name::new(HULL_RENAME_FIELD),
                        text_field(
                            TextFieldSpec::new(current.to_string())
                                .tool()
                                .outline_only()
                                .max_chars(HULL_NAME_MAX_CHARS),
                        ),
                        RenameField {
                            target,
                            current: current.to_string(),
                            place,
                        },
                    ))
                    .entry::<Node>()
                    .and_modify(|mut node| {
                        node.width = Val::Auto;
                        node.flex_grow = 1.0;
                        node.min_width = px(0);
                    })
                    .entity()
                    .id();
                gated_verb(
                    row,
                    HULL_RENAME.to_string(),
                    ButtonSpec::control("Rename"),
                    VerbGate::Disabled,
                )
                .insert(RenameButton { field })
                .observe(on_rename);
            });
    });
}

/// Name the hull what the field holds. The button widget drops a press on
/// a disabled Rename, and this guard one whose gate is not ready.
fn on_rename(
    activate: On<Activate>,
    q_button: Query<(&RenameButton, &VerbGate)>,
    mut q_field: Query<(&TextFieldValue, &mut RenameField)>,
    mut writer: MessageWriter<HullRenameCommand>,
    bank: Option<Res<SoundBank<UiSfx>>>,
    mut commands: Commands,
) {
    let Ok((button, VerbGate::Ready)) = q_button.get(activate.entity) else {
        return;
    };
    let Ok((value, mut field)) = q_field.get_mut(button.field) else {
        return;
    };
    // The field shows the new name, so its pane rebuilds the detail again.
    field.current = value.0.trim().to_string();
    writer.write(HullRenameCommand {
        target: field.target.clone(),
        name: value.0.clone(),
    });
    play_menu_select(&mut commands, bank.as_deref());
}

/// Gate each Rename on its field: Ready while the typed name keeps the rule
/// and differs from the hull's name, and the field's invalid outline while
/// it breaks the rule.
pub(crate) fn gate_hull_renames(
    mut commands: Commands,
    hulls: OwnedHulls,
    q_field: Query<(&TextFieldValue, &RenameField, Has<TextFieldError>)>,
    mut q_button: Query<(&RenameButton, &mut VerbGate)>,
) {
    for (button, mut gate) in &mut q_button {
        let Ok((value, field, outlined)) = q_field.get(button.field) else {
            continue;
        };
        let checked = hulls.check(&field.target, &value.0);
        let changed = checked
            .as_ref()
            .is_ok_and(|name| hulls.name_of(&field.target).as_ref() != Some(name));
        gate.set_if_neq(if changed {
            VerbGate::Ready
        } else {
            VerbGate::Disabled
        });
        match (checked.is_err(), outlined) {
            (true, false) => {
                commands
                    .entity(button.field)
                    .insert(TextFieldError(String::new()));
            }
            (false, true) => {
                commands.entity(button.field).remove::<TextFieldError>();
            }
            _ => {}
        }
    }
}

/// Whether a Name block in `place` holds an edit: its field has the focus,
/// or holds other than the name it showed. Its pane keeps the detail then,
/// so a rebuild never drops what the player typed or the press on Rename.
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

/// Register the gate, before the theme paints the gates and outlines. The
/// panes read the world after the renames of the frame land, so a renamed
/// hull's row and detail show the new name on the frame of the press.
pub(crate) fn build(app: &mut App) {
    app.add_message::<HullRenameCommand>();
    app.add_systems(Update, gate_hull_renames.before(UiThemeSystems));
    app.configure_sets(
        Update,
        (ShipsPaneSystems, StationsPaneSystems, HullPaneSystems).after(apply_hull_renames),
    );
}
