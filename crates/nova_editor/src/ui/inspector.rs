//! The right-hand Inspector: what the selected node IS, and the fields you
//! change it by.
//!
//! The rows come from [`crate::inspect`], which reads them off the node's own
//! config by reflection. This module only turns a row into a widget and a
//! widget back into an edit, which is why there is no field name anywhere in
//! it: a config that grows a field grows a row here without a line changing.
//!
//! THE SHAPE IS REBUILT, THE VALUES ARE NOT. A frame that changed a number
//! repaints the box that holds it; only a frame that changed which ROWS exist -
//! another node inspected, an optional struct appearing - respawns the list.
//! That is what lets a builder type into a field at all: a list rebuilt every
//! frame would despawn the box under the caret.

use std::collections::HashSet;

use bevy::{
    ecs::{component::Mutable, relationship::RelatedSpawnerCommands, system::SystemParam},
    picking::hover::Hovered,
    prelude::*,
    ui::UiScale,
    ui_widgets::{observe, Activate, Button},
    window::PrimaryWindow,
};
use nova_assets::draft::prelude::AssetDraft;
use nova_events::units::prelude::*;
use nova_scenario::prelude::{Names, ScenarioObjectKind};
use nova_ship::prelude::{GameSections, WellTargetType};
use nova_ui::{
    prelude::{
        button, panel, scroll_bar, scroll_column, scroll_row, scroll_viewport, segmented_container,
        segmented_container_wrapping, segmented_option_fit, text, text_field, tooltip_frame,
        ButtonLabel, ButtonSpec, ButtonVariant, Selected, TextFieldError, TextFieldFocused,
        TextFieldSpec, TextFieldSubmitted, TextFieldValue, TextRole, ThemedButton, UiText,
    },
    theme,
    theme::{density, ActiveUiTheme, GameUiThemes, UiColorType, UiPalette},
    widget::{
        checkbox, icon_button,
        metrics::{GAP, PAD_X},
        swatch, ButtonCueType, IconButtonType, ThemedBorder, ThemedCheckbox, ThemedRadius,
        ThemedText, CLOSE_GLYPH,
    },
};

use crate::{
    asset::{
        item_name, mesh_pose_mut,
        verbs::{add_socket, rename_open_asset},
        AssetNode, AssetPartType, ItemUseNode, SocketNode,
    },
    asset_index::prelude::{AssetIndex, AssetSort},
    bundle::{FileWindowKind, FileWindowRequest},
    config::{EditorOverlays, EditorSays, SceneRow, SelectedNode},
    event::{
        action_config, action_config_mut, expr_config_mut, filter_config_mut, retype_script_node,
        ActionNode, EventNode, ExprKind, ExpressionNode, FilterNode, GateNode, StepNode,
    },
    frame::CameraFraming,
    gizmo::GizmoAxis,
    glyph::{OPEN, SHUT},
    history::commit_edit,
    inspect::{
        action_rows, append_item, asset_kind_mut, asset_rows, authored_hull_row, axis_step,
        choose_field, content_reflect_mut, curated_object_rows, curated_section_rows, driver_label,
        edit_section, event_rows, filter_rows, form_fault, gate_rows, inherited_palette, inspected,
        item_text, nudge_field, object_config_mut, object_rows, operand_path, operand_row,
        parse_colour, part_rows, pretty, query_rows, remove_item, reset_field, rotation_degrees,
        rotation_from_degrees, scale_framed_drags, scenario_rows, script_name, section_config_mut,
        section_rows, section_scope, set_item_text, set_well_target, ship_rows, socket_rows,
        step_rows, toggle_field, well_target_label, write_field, AssetPressType, CatalogType,
        DocumentIds, DragRule, FieldRoot, InspectTarget, InspectorRow, MeshPose, NodeKinds,
        Operand, PaletteEntry, PathStep, RowValue, ScriptNames, ADD, GRIP_GONE, ROTATION_UNIT,
    },
    keybind::on_rebind_action,
    node::{
        default_allegiance, id_order, EditContext, NodeId, ObjectBodyStale, ObjectNode,
        ScenarioNode, SectionNode, SectionNodes, ShipDriver, ShipNode,
    },
    preview::body_is_drawn_from,
    problems::Problems,
    project::{verbs::pressed, ModProject},
    scenario::lower_ship,
    station::StationCatalogs,
    ui::{
        files::PathPurposeType,
        layer,
        list_field::{content_ids, spawn_list_row},
        pick::{on_open_choice_list, on_open_ref_list},
        picker::on_open_colour_window,
        rail::SceneRowHint,
        shell::validity_tint,
    },
};

/// Panel width IN SCENE MODE. Wider than the rail because every row is a name
/// AND a value side by side; still narrow enough to leave the stage its centre,
/// which is where the placement raycast goes.
///
/// The events editor is not bound by that - it has no stage to keep clickable -
/// and takes whatever the rail leaves instead. See `crate::ui::shell::sync_panels`.
pub(crate) const PANEL_W: f32 = 300.0;
/// The name column. Fixed rather than proportional so the value boxes of every
/// row line up, which is what makes a column of numbers readable. Wide enough
/// for the longest name the curated rows carry (`Projectile Lifetime`), which
/// is what the panel's own widening bought.
const LABEL_W: f32 = 92.0;

/// The right-hand panel's root, hidden when there is nothing to inspect.
#[derive(Component)]
pub(crate) struct InspectorPanel;

/// The line under the header saying WHAT is being inspected.
#[derive(Component)]
pub(crate) struct InspectorTitle;

/// The kind mark in front of the title: the mark the node's tree row wears.
#[derive(Component)]
pub(crate) struct InspectorGlyph;

/// The word beside the title: what the Problems tab says about this node.
#[derive(Component)]
pub(crate) struct InspectorValidity;

/// A group heading that folds, and the group path it folds.
#[derive(Component)]
pub(crate) struct InspectorFold(String);

/// The group paths the builder folded. Keyed by path, not by node: a builder
/// who shuts `Muzzle` on one turret wants it shut on the next. Nothing persists.
#[derive(Resource, Default)]
pub(crate) struct InspectorFolds(pub(crate) HashSet<String>);

/// The node's ID, under the title.
///
/// A SPAN of the title's own text rather than a node of its own: it is the
/// second half of one sentence, and a `TextSpan` shares the title's layout
/// while keeping its own colour and size.
#[derive(Component)]
pub(crate) struct InspectorId;

/// The row container, refilled when the row shape changes.
#[derive(Component)]
pub(crate) struct InspectorList;

/// Which row a widget belongs to.
///
/// An INDEX rather than the field it edits, because two rows of one node can
/// name the same path (an `Option` and the struct inside it) and the repaint
/// has to tell them apart. Safe because any change to the row list rebuilds
/// the whole list.
#[derive(Component, Clone, Copy)]
pub(crate) struct InspectorSlot(usize);

/// What a widget edits: the node, and where in it the value lives.
///
/// Compared by VALUE, so a floating window opened from a row can find the row
/// it belongs to again after the panel has repainted.
#[derive(Component, Clone, Debug, PartialEq)]
pub(crate) struct InspectorField {
    pub(crate) node: Entity,
    root: FieldRoot,
    path: Vec<PathStep>,
    optional: bool,
}

impl InspectorField {
    /// What `row` of `node` writes to.
    pub(crate) fn of_row(node: Entity, row: &InspectorRow) -> Self {
        Self {
            node: row.owner.unwrap_or(node),
            root: row.root,
            path: row.path.clone(),
            optional: row.optional,
        }
    }

    /// The typed expression inside the leaf `node`.
    pub(crate) fn of_operand(node: Entity) -> Self {
        Self {
            node,
            root: FieldRoot::Config,
            path: operand_path(),
            optional: false,
        }
    }

    /// Where in its root the field sits.
    pub(crate) fn path(&self) -> &[PathStep] {
        &self.path
    }

    /// Whether the field may hold nothing.
    pub(crate) fn is_optional(&self) -> bool {
        self.optional
    }

    /// The palette colour a [`FieldRoot::PaletteColour`] field names.
    fn palette_name(&self) -> &str {
        match self.path.first() {
            Some(PathStep::Field(name)) => name,
            _ => "",
        }
    }

    /// The undo step an edit of this field records, named as the row is.
    pub(crate) fn edit_label(&self) -> String {
        match self.root {
            FieldRoot::Label => "Edit Name".to_string(),
            FieldRoot::Pose => "Edit Position".to_string(),
            FieldRoot::Rotation => "Edit Rotation".to_string(),
            FieldRoot::Kind => "Edit Kind".to_string(),
            FieldRoot::Station => "Edit Station".to_string(),
            FieldRoot::Prop => "Edit Prop".to_string(),
            FieldRoot::AssetId => "Edit Id".to_string(),
            FieldRoot::AssetText(kind) => kind.edit_label().to_string(),
            FieldRoot::AssetList(kind) => kind.edit_label().to_string(),
            FieldRoot::MeshPose => "Edit Mesh Transform".to_string(),
            FieldRoot::AssetPress(_) => "Press".to_string(),
            FieldRoot::SocketId => "Edit Socket Id".to_string(),
            FieldRoot::PaletteColour => format!("Edit Colour {}", self.palette_name()),
            FieldRoot::Config | FieldRoot::Asset | FieldRoot::AssetKind | FieldRoot::Socket => {
                let leaf = self.path.iter().rev().find_map(|step| match step {
                    PathStep::Field(name) => Some(pretty(name)),
                    _ => None,
                });
                format!("Edit {}", leaf.as_deref().unwrap_or("Field"))
            }
        }
    }
}

/// The chip that opens the picker on a row that NAMES something, and what
/// kind of name it is.
///
/// Beside the box rather than instead of it: an id can be typed, including one
/// for an object the builder is about to add, and the picker is the shortcut
/// for the ones that already exist.
#[derive(Component, Clone)]
pub(crate) struct InspectorRef {
    /// What the field names, which decides what the picker lists.
    pub(crate) offers: Offers,
}

/// The two vocabularies a row can name out of.
///
/// A file is not an id: the DOCUMENT cannot grow one, so the list comes from
/// what the installed bundles declare and a path outside it is a path that will
/// not load.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Offers {
    /// An id the document declares: an object, a variable, a timer.
    Named(Names),
    /// A file an installed bundle ships.
    File(AssetSort),
    /// Authored content the mod sees: a ship design, an item.
    Content(CatalogType),
}

impl Offers {
    /// What a row offers, or `None` for a row that names nothing.
    pub(crate) fn of(row: &InspectorRow) -> Option<Self> {
        row.names
            .map(Offers::Named)
            .or_else(|| row.asset.map(Offers::File))
            .or_else(|| row.catalog.map(Offers::Content))
    }
}

/// A reference row whose text names nothing this document holds.
///
/// On the UNIT, which is the slot a row already borrows to say what is wrong
/// with it - the same place a refused edit puts its reason.
#[derive(Component)]
pub(crate) struct InspectorFault;

/// What the unit slot of an unresolved reference reads.
///
/// The lowering DROPS a handler that names an id nothing spawns, so this word
/// is the warning before the drop.
const UNRESOLVED: &str = "unknown";

/// The picker chip: a caret in a box the width of a swatch.
fn ref_chip() -> impl Bundle {
    (
        Node {
            width: px(22),
            height: px(22),
            flex_shrink: 0.0,
            align_items: AlignItems::Center,
            justify_content: JustifyContent::Center,
            border: UiRect::all(px(theme::BORDER_W)),
            ..default()
        },
        ThemedRadius::control(),
        BorderColor::all(Color::NONE),
        ThemedBorder::alpha(UiColorType::Text, 0.4),
        BackgroundColor(Color::NONE),
        children![(
            UiText,
            Text::new(crate::glyph::PICK),
            TextFont {
                font_size: FontSize::Px(11.0),
                ..default()
            },
            TextColor(Color::NONE),
            ThemedText::new(UiColorType::TextMuted),
        )],
    )
}

/// The chip an OVERRIDDEN row wears: the mark that this placement tuned the
/// field away from the part it names, and the control that takes the tuning
/// back off.
///
/// One widget for both, because they are one fact: the mark is only ever on a
/// row that can be reset, and a builder who sees it has the gesture under the
/// pointer already.
#[derive(Component)]
pub(crate) struct InspectorReset;

/// The reset chip: the inherit mark in a box the width of the picker's.
fn reset_chip() -> impl Bundle {
    (
        Node {
            width: px(16),
            height: px(16),
            flex_shrink: 0.0,
            align_items: AlignItems::Center,
            justify_content: JustifyContent::Center,
            border: UiRect::all(px(theme::BORDER_W)),
            ..default()
        },
        ThemedRadius::control(),
        BorderColor::all(Color::NONE),
        ThemedBorder::alpha(UiColorType::Accent, 0.5),
        BackgroundColor(Color::NONE),
        children![(
            UiText,
            Text::new(crate::glyph::INHERIT),
            TextFont {
                font_size: FontSize::Px(10.0),
                ..default()
            },
            TextColor(Color::NONE),
            ThemedText::new(UiColorType::Accent),
        )],
    )
}

/// Put the reset chip beside an overridden row's name, and nothing at all
/// beside a row that inherits - which is every row of everything but a section
/// that names a catalog part and tunes it.
fn spawn_override_mark(
    parent: &mut RelatedSpawnerCommands<ChildOf>,
    row: &InspectorRow,
    field: &InspectorField,
    slot: usize,
) {
    if !row.overridden {
        return;
    }
    parent.spawn((
        Name::new(format!("Inspector Reset {}", row.label)),
        InspectorSlot(slot),
        InspectorReset,
        field.clone(),
        Button,
        Hovered::default(),
        reset_chip(),
        ButtonCueType::Owned,
        observe(on_inspector_reset),
    ));
}

/// What a row's name is painted in: the panel's own label tone, or the accent
/// that says this value is the placement's rather than the part's.
fn label_colour(row: &InspectorRow) -> UiColorType {
    if row.overridden {
        UiColorType::Accent
    } else {
        UiColorType::TextMuted
    }
}

/// The unit beside a row's value, and what that slot says when the value is
/// good.
///
/// A REFUSED edit borrows the slot for its reason. The panel has no line of its
/// own to put a reason on, and the only other free space is the next row's.
#[derive(Component)]
pub(crate) struct InspectorUnit(&'static str);

/// A number's name, which is also the grip that scrubs it: the rule the drag
/// moves the value by, and what a live drag has to remember between frames.
///
/// The NAME rather than a control of its own, because the panel is 240px wide
/// and a row that spends pixels on a grip spends them on the box holding the
/// number. It rides beside an [`InspectorField`], which says what it writes to.
#[derive(Component, Clone, Copy)]
pub(crate) struct InspectorDrag {
    /// How far one pixel takes the number, and where it stops.
    rule: DragRule,
    /// Pixels this drag has travelled that did not add up to a whole step yet.
    ///
    /// Kept rather than dropped, because one physical pixel is HALF a logical
    /// one at 2x scale: a grip that truncated each frame on its own would
    /// refuse to move on exactly the displays this range exists to support.
    residual: f32,
    /// How far the last wrap teleported the pointer.
    ///
    /// `bevy_picking` measures its delta from the last cursor position it SAW,
    /// so the warp reaches the next frame as a move like any other. Only the
    /// grip that asked for it knows to take it back.
    warped: f32,
}

impl InspectorDrag {
    /// A grip that has not been dragged yet.
    pub(crate) fn new(rule: DragRule) -> Self {
        Self {
            rule,
            residual: 0.0,
            warped: 0.0,
        }
    }
}

/// How close to a window edge a scrub gets before the pointer wraps to the
/// other side. The test is `at or past`, so a drag fast enough to leap the band
/// in one frame still lands inside it.
const WRAP_EDGE: f32 = 24.0;

/// A checkbox standing for a `bool` field.
#[derive(Component)]
pub(crate) struct InspectorFlag;

/// The Key row's chip: press it to arm the rebind.
#[derive(Component)]
pub(crate) struct InspectorKey;

/// Which component of a vector row's value a box holds: 0, 1 or 2.
///
/// The three boxes share one [`InspectorSlot`] - they are one row - so this is
/// what tells the repaint which of the three numbers belongs in which box.
#[derive(Component, Clone, Copy)]
pub(crate) struct InspectorAxis(usize);

/// A read-only row's text, so the repaint can tell it from the title and from
/// a checkbox's glyph.
#[derive(Component)]
pub(crate) struct InspectorFixed;

/// One option of the ship's driver row.
#[derive(Component, Clone, Copy)]
pub(crate) struct InspectorDriver {
    ship: Entity,
    driver: ShipDriver,
}

/// A heading over the rows that share a group. Text like a readout, so the
/// repaint has to be able to tell the two apart.
#[derive(Component)]
pub(crate) struct InspectorGroup;

/// The colour block beside a colour field, so the repaint can find it and
/// recolour it when the hex beside it is retyped.
///
/// It carries its row's LABEL because it is also the way into the colour
/// picker, and a floating window has to be able to say which field it is on.
#[derive(Component)]
pub(crate) struct InspectorSwatch {
    pub(crate) label: String,
    /// Whether the field's format holds an alpha, so its picker has a strip
    /// for one.
    pub(crate) alpha: bool,
}

/// One option of a unit-enum row: the variant this segment selects.
#[derive(Component, Clone)]
pub(crate) struct InspectorChoice {
    variant: String,
}

/// One option of a well-target row: the target this segment writes. The
/// `Authored` option writes an empty id for the builder to fill.
#[derive(Component, Clone)]
pub(crate) struct InspectorWellTarget(Option<WellTargetType>);

/// Everything the panel reads to decide what it is showing.
#[derive(SystemParam)]
pub(crate) struct Document<'w, 's> {
    catalog: Option<Res<'w, GameSections>>,
    context: Res<'w, EditContext>,
    /// What the camera is framing, which is the scale every distance row is
    /// dragged at. Optional for the same reason the tab is.
    framing: Option<Res<'w, CameraFraming>>,
    overlays: Res<'w, EditorOverlays>,
    selected: Res<'w, SelectedNode>,
    kinds: NodeKinds<'w, 's>,
    ids: Query<'w, 's, &'static NodeId>,
    children: Query<'w, 's, &'static Children>,
    parents: Query<'w, 's, &'static ChildOf>,
    scenarios: Query<'w, 's, &'static ScenarioNode>,
    ships: Query<'w, 's, (&'static ShipNode, &'static Transform)>,
    sections: Query<'w, 's, &'static SectionNode>,
    objects: Query<'w, 's, (&'static ObjectNode, &'static Transform)>,
    events: Query<'w, 's, &'static EventNode>,
    filters: Query<'w, 's, &'static FilterNode>,
    actions: Query<'w, 's, &'static ActionNode>,
    steps: Query<'w, 's, &'static StepNode>,
    gates: Query<'w, 's, &'static GateNode>,
    expressions: Query<'w, 's, &'static ExpressionNode>,
    names: ScriptNames<'w, 's>,
    /// Every section node with its pose: what a ship marked as a station is
    /// lowered from to lint it.
    section_nodes: SectionNodes<'w, 's>,
    /// The catalogs that lint is run against.
    stations: StationCatalogs<'w>,
    bench: BenchRead<'w, 's>,
}

/// What the panel reads of the bench.
#[derive(SystemParam)]
pub(crate) struct BenchRead<'w, 's> {
    assets: Query<'w, 's, &'static AssetNode>,
    item_uses: Query<'w, 's, &'static ItemUseNode>,
    parts: Query<'w, 's, (&'static AssetPartType, &'static ChildOf)>,
    sockets: Query<'w, 's, (&'static NodeId, &'static SocketNode, &'static Transform)>,
    problems: Option<Res<'w, Problems>>,
    /// The mod's own themes, which a theme it holds may inherit first.
    project: Option<Res<'w, ModProject>>,
    /// The game's themes, which a theme inherits when the mod has no theme of
    /// that id.
    themes: Option<Res<'w, GameUiThemes>>,
}

impl BenchRead<'_, '_> {
    /// The rows of the item on the bench.
    fn item_rows(&self, node: Entity) -> Option<Vec<InspectorRow>> {
        if let Ok(held) = self.item_uses.get(node) {
            return crate::inspect::item_use_rows(&held.0);
        }
        let item = &self.assets.get(node).ok()?.0;
        let inherited = match item {
            AssetDraft::UiTheme(theme) => inherited_palette(theme, |id| {
                let own = self.project.as_deref().and_then(|project| {
                    match project.data.item("ui theme", id)? {
                        AssetDraft::UiTheme(theme) => Some(theme.as_ref()),
                        _ => None,
                    }
                });
                own.or_else(|| self.themes.as_deref()?.get(id))
            }),
            _ => UiPalette::default(),
        };
        Some(asset_rows(item, &inherited))
    }

    /// The rows of the collider or mesh handle `node`.
    fn part_rows(&self, node: Entity) -> Option<Vec<InspectorRow>> {
        let (part, owner) = self.parts.get(node).ok()?;
        let root = owner.parent();
        let asset = self.assets.get(root).ok()?;
        // The lint's word, not a look at the disk: this runs every frame.
        let fault = self.problems.as_deref().and_then(|problems| {
            problems
                .list
                .iter()
                .find(|problem| problem.node == Some(node))
                .map(|problem| problem.message.clone())
        });
        Some(part_rows(*part, asset, root, fault))
    }
}

impl Document<'_, '_> {
    /// The operands under `node`, in authored order.
    fn operands_of(&self, node: Entity) -> Vec<Entity> {
        let Ok(children) = self.children.get(node) else {
            return Vec::new();
        };
        let mut found: Vec<(u64, Entity)> = children
            .iter()
            .filter(|child| self.expressions.contains(*child))
            .filter_map(|child| Some((id_order(&self.ids.get(child).ok()?.0).1, child)))
            .collect();
        found.sort_unstable();
        found.into_iter().map(|(_, child)| child).collect()
    }

    /// The expression under a filter or an action, as ONE PAGE: a row per node
    /// of the tree, each writing to its own entity.
    ///
    /// A page rather than a branch of the rail because an expression is not
    /// part of the document's shape - it is one field of one node, written in a
    /// grammar that happens to have a shape of its own. The tree says
    /// `Expression` or `Variable Set` and stops; everything below it is here.
    fn operand_rows(
        &self,
        node: Entity,
        place: &str,
        role: Operand,
        depth: usize,
        rows: &mut Vec<InspectorRow>,
    ) {
        let Ok(expression) = self.expressions.get(node) else {
            return;
        };
        let row = operand_row(node, expression, place, role, depth);
        if let ExprKind::Query(operand) = &expression.kind {
            let group = row.group.clone();
            rows.push(row);
            rows.extend(
                query_rows(node, operand)
                    .into_iter()
                    .map(|picked| InspectorRow {
                        group: group.clone(),
                        depth: depth + 1,
                        ..picked
                    }),
            );
        } else {
            rows.push(row);
        }
        for (side, operand) in SIDES.into_iter().zip(self.operands_of(node)) {
            self.operand_rows(operand, side, role.inside(), depth + 1, rows);
        }
    }

    /// The filter or action holding the marked reporter: an operand is one
    /// field of that block, and its page is where it is edited.
    fn operand_owner(&self) -> Option<InspectTarget> {
        let marked = self.selected.primary()?;
        self.expressions.get(marked).ok()?;
        self.parents.iter_ancestors(marked).find_map(|node| {
            if self.filters.contains(node) {
                Some(InspectTarget::Filter(node))
            } else {
                self.actions
                    .contains(node)
                    .then_some(InspectTarget::Action(node))
            }
        })
    }

    /// The node the panel is on and the rows it wants, or `None` with nothing
    /// to inspect.
    pub(crate) fn inspection(&self) -> Option<(InspectTarget, Vec<InspectorRow>)> {
        let target = inspected(&self.selected, &self.context, &self.kinds)
            .or_else(|| self.operand_owner())?;
        let mut rows = match target {
            // The document root holds ships and objects rather than fields of
            // its own. It gets a panel anyway: one that vanished at the root
            // would read as the inspector breaking every time you left a ship.
            InspectTarget::Scenario(scenario) => self.scenario_rows(scenario),
            InspectTarget::Ship(ship) => {
                let (node, pose) = self.ships.get(ship).ok()?;
                // Linted only while the mark is on: an unmarked ship has no
                // check row, and a big hull is not resolved for nothing.
                let faults = if node.station {
                    let id = self.ids.get(ship).ok()?;
                    self.stations
                        .faults_of(&lower_ship(ship, id, node, *pose, &self.section_nodes))
                } else {
                    Vec::new()
                };
                let posed = (self.context.ship() != Some(ship)).then_some(pose);
                ship_rows(node, posed, &faults)
            }
            // CURATED unless the View menu says otherwise: a turret's whole
            // config is a joint tree nobody authors from a scenario, and the
            // panel's job is to answer what the thing does before it answers
            // what it declares.
            InspectTarget::Section(section) => {
                let node = self.sections.get(section).ok()?;
                if self.overlays.all_fields {
                    section_rows(node, self.catalog.as_deref())
                } else {
                    curated_section_rows(node, self.catalog.as_deref())
                }
            }
            InspectTarget::Object(object) => {
                let (node, pose) = self.objects.get(object).ok()?;
                let rows = if self.overlays.all_fields {
                    object_rows(node, pose)
                } else {
                    curated_object_rows(node, pose)
                };
                authored_hull_row(&node.kind)
                    .into_iter()
                    .chain(rows)
                    .collect()
            }
            // The script's nodes are NEVER curated: a handler has four fields
            // between it and its children, and a curated action would hide the
            // one field the builder came to set.
            InspectTarget::Event(node) => event_rows(self.events.get(node).ok()?),
            InspectTarget::Filter(node) => {
                let mut rows = filter_rows(self.filters.get(node).ok()?);
                if let Some(root) = self.operands_of(node).into_iter().next() {
                    self.operand_rows(root, COMPARE, Operand::Test, 0, &mut rows);
                }
                rows
            }
            // A `VariableSet` gets the same page under its key: the value it
            // writes is an expression, and an expression is a tree whether it
            // is one number or a sum of four.
            InspectTarget::Action(node) => {
                let mut rows = action_rows(self.actions.get(node).ok()?);
                if let Some(root) = self.operands_of(node).into_iter().next() {
                    self.operand_rows(root, WRITES, Operand::Value, 0, &mut rows);
                }
                rows
            }
            InspectTarget::Step(node) => step_rows(self.steps.get(node).ok()?),
            InspectTarget::Gate(node) => gate_rows(self.gates.get(node).ok()?),
            InspectTarget::Asset(node) => self.bench.item_rows(node)?,
            InspectTarget::AssetPart(node) => self.bench.part_rows(node)?,
            InspectTarget::Socket(node) => {
                let (id, socket, pose) = self.bench.sockets.get(node).ok()?;
                socket_rows(&id.0, socket, pose)
            }
        };
        let framing = self.framing.as_deref().copied().unwrap_or_default();
        scale_framed_drags(&mut rows, framing.distance);
        Some((target, rows))
    }

    /// What the document holds, counted off the root's own children.
    ///
    /// The CHILDREN rather than every ship in the world: a second document
    /// cannot exist today, and counting by component would start lying the day
    /// one can.
    fn scenario_rows(&self, scenario: Entity) -> Vec<InspectorRow> {
        let children: Vec<Entity> = self
            .children
            .get(scenario)
            .map(|children| children.iter().collect())
            .unwrap_or_default();
        let ships: Vec<Entity> = children
            .iter()
            .copied()
            .filter(|child| self.ships.contains(*child))
            .collect();
        let objects = children
            .iter()
            .filter(|child| self.objects.contains(**child))
            .count();
        let flown = ships.iter().copied().find(|ship| {
            self.ships
                .get(*ship)
                .is_ok_and(|(node, _)| node.driver == ShipDriver::Player)
        });
        scenario_rows(
            self.scenarios.get(scenario).ok(),
            ships.len(),
            objects,
            flown.map(|ship| self.name_of(ship)),
        )
    }

    /// What a node is CALLED: the authored name, or the id it was minted under.
    /// The same rule the tree row uses, so the panel and the rail agree.
    fn name_of(&self, node: Entity) -> String {
        let id = self
            .ids
            .get(node)
            .map_or_else(|_| String::new(), |id| id.0.clone());
        let authored = self
            .ships
            .get(node)
            .map(|(ship, _)| ship.name.clone())
            .or_else(|_| {
                self.objects
                    .get(node)
                    .map(|(object, _)| object.name.clone())
            })
            .unwrap_or_default();
        let (name, ordinal) = super::tree_text(&authored, &id);
        if ordinal.is_empty() {
            name
        } else {
            format!("{name} {ordinal}")
        }
    }

    /// The node's ID, said out loud rather than hidden behind a hover.
    ///
    /// The one string an event's filter, a spawn action and a save file all
    /// name a node by, so it belongs where a builder can read it off the panel
    /// they are already looking at.
    fn id_of(&self, node: Entity) -> String {
        if let Some((id, _)) = self
            .bench
            .item_uses
            .get(node)
            .ok()
            .and_then(|held| held.0.item_use_repair())
        {
            return id.to_string();
        }
        if let Ok(asset) = self.bench.assets.get(node) {
            return asset.0.id().to_string();
        }
        self.ids
            .get(node)
            .map_or_else(|_| String::new(), |id| id.0.clone())
    }

    /// The title line: what kind of node, and which one.
    ///
    /// The node wears the same name its tree row does, so the panel and the row
    /// that opened it read alike - and so a minted section id fits the line
    /// instead of wrapping mid-word.
    ///
    /// A seeded HULL says SHIP rather than OBJECT: it is filed with the rocks
    /// only because of how a scenario stores it, and the panel is the one place
    /// the reader is asked what they are looking at.
    fn title(&self, target: InspectTarget) -> String {
        if let InspectTarget::Asset(node) = target {
            if let Some((id, _)) = self
                .bench
                .item_uses
                .get(node)
                .ok()
                .and_then(|held| held.0.item_use_repair())
            {
                return format!("CONSUMABLE  {id}");
            }
            if let Ok(asset) = self.bench.assets.get(node) {
                return format!("{}  {}", asset.0.kind().to_uppercase(), item_name(&asset.0));
            }
        }
        let tag = match target {
            InspectTarget::Object(object)
                if self.objects.get(object).is_ok_and(|(node, _)| {
                    matches!(node.kind, ScenarioObjectKind::Spaceship(_))
                }) =>
            {
                "SHIP"
            }
            target => target.tag(),
        };
        // A script node is named by what it IS - `On Start`, `Entity`,
        // `Sequence` - because its minted id is plumbing, and the tree row
        // that opened the panel shows the same word.
        let name = script_name(target, &self.names);
        let name = if name.is_empty() {
            self.name_of(target.node())
        } else {
            name
        };
        format!("{tag}  {name}")
    }
}

/// The panel, built empty. Its rows are [`sync_inspector`]'s, because which
/// rows exist is a question about the document rather than about the scene.
pub(crate) fn inspector_panel() -> impl Bundle {
    (
        Name::new("Editor Inspector"),
        InspectorPanel,
        Node {
            // Its width is `ScriptMount`'s, which the mode decides.
            width: percent(100),
            height: percent(100),
            flex_direction: FlexDirection::Column,
            align_items: AlignItems::Stretch,
            // Bounded, so the list inside it has something to scroll WITHIN.
            // Without this the panel simply grew to its content and a long
            // config ran off the bottom of the screen.
            min_height: px(0),
            max_height: percent(100),
            padding: UiRect::all(px(density::PANEL_PAD)),
            border: UiRect::left(px(theme::BORDER_W)),
            overflow: Overflow::clip(),
            ..default()
        },
        panel(),
        children![
            (
                Name::new("Inspector Head"),
                Node {
                    width: percent(100),
                    flex_direction: FlexDirection::Row,
                    align_items: AlignItems::FlexStart,
                    column_gap: px(density::GAP_S),
                    margin: UiRect::bottom(px(density::GAP_S)),
                    ..default()
                },
                children![
                    (
                        Name::new("Inspector Glyph"),
                        InspectorGlyph,
                        UiText,
                        Text::new(""),
                        TextFont {
                            font_size: FontSize::Px(13.0),
                            ..default()
                        },
                        TextColor(Color::NONE),
                        ThemedText::new(UiColorType::TextSecondary),
                    ),
                    (
                        Name::new("Inspector Title"),
                        InspectorTitle,
                        UiText,
                        Text::new(""),
                        // WRAPS, on any character. A node id is one word with
                        // underscores in it, so a word-boundary break never
                        // fires and `pdc_kinetic_turret_section_7` used to run
                        // off the panel edge and be cut - which loses the digit
                        // that says WHICH turret is on screen.
                        TextLayout {
                            linebreak: LineBreak::AnyCharacter,
                            ..default()
                        },
                        TextFont {
                            font_size: FontSize::Px(11.0),
                            ..default()
                        },
                        TextColor(Color::NONE),
                        ThemedText::new(UiColorType::Accent),
                        // Grows from a zero basis: a shrink-only text child of
                        // a row lays out at zero size.
                        Node {
                            flex_grow: 1.0,
                            flex_basis: px(0),
                            min_width: px(0),
                            ..default()
                        },
                        children![(
                            Name::new("Inspector Id"),
                            InspectorId,
                            TextSpan::new(""),
                            TextFont {
                                font_size: FontSize::Px(10.0),
                                ..default()
                            },
                            TextColor(Color::NONE),
                            ThemedText::new(UiColorType::TextMuted),
                        )],
                    ),
                    (
                        Name::new("Inspector Validity"),
                        InspectorValidity,
                        UiText,
                        Text::new(""),
                        TextFont {
                            font_size: FontSize::Px(10.0),
                            ..default()
                        },
                        TextColor(Color::NONE),
                    ),
                ],
            ),
            // SCROLLS. A turret's joint tree is thirty rows deep, and a panel
            // that simply ran off the bottom of the screen put its muzzle's
            // fire rate somewhere no pointer could reach. The bar beside it
            // says HOW deep, which a wheel alone never did.
            (
                Name::new("Inspector Scroll"),
                scroll_row(),
                children![
                    (
                        Name::new("Inspector List"),
                        InspectorList,
                        Node {
                            align_items: AlignItems::Stretch,
                            ..scroll_column()
                        },
                        scroll_viewport(),
                    ),
                    (Name::new("Inspector Scrollbar"), scroll_bar()),
                ],
            ),
        ],
    )
}

/// One row's shell: the name on the left, the value on the right.
fn row_shell() -> Node {
    Node {
        width: percent(100),
        flex_direction: FlexDirection::Row,
        align_items: AlignItems::Center,
        column_gap: px(density::GAP_S),
        ..default()
    }
}

/// What one row IS, revealed while the pointer rests on it.
///
/// Carried by the row rather than looked up from the node, so the sentence and
/// the widget come out of the same pass over the config and cannot disagree
/// about which field is being explained.
#[derive(Component, Clone)]
pub(crate) struct InspectorHint {
    /// The row's whole name, headings included. The name COLUMN is clipped -
    /// this is where a builder reads the end of one that did not fit.
    pub(crate) title: String,
    /// One sentence saying what goes in it, or empty for a row the config
    /// says nothing about.
    pub(crate) body: String,
}

/// The one hint panel, parked off-screen until a row is hovered.
#[derive(Component)]
pub(crate) struct InspectorTooltip;

/// Gap between the row's left edge and the hint standing beside it.
const HINT_GAP: f32 = GAP;

/// The space a block row (a name line over its control) keeps under it. With
/// the list's `GAP_S` it sets the block [`GAP`] off from the next row, wider
/// than the block's own `GAP_S`, so its name reads with its control.
pub(crate) const BLOCK_TAIL: f32 = GAP - density::GAP_S;

/// How wide the hint is. FIXED rather than sized to its longest line, because
/// the panel is anchored by its RIGHT edge and nothing knows how wide a line
/// is until it has been laid out - a hint that measured itself would land in
/// the wrong place on the frame it appeared.
const HINT_W: f32 = 220.0;

/// The hint a row reveals: what it is called, and what it is for.
///
/// Hovering the ROW rather than its name, because the thing a builder points
/// at when they do not know what a field wants is the box they were about to
/// type into.
pub(crate) fn row_hint(row: &InspectorRow) -> impl Bundle {
    let mut title = row.group.join(" / ");
    if !title.is_empty() {
        title.push_str(" / ");
    }
    title.push_str(&row.label);
    let mut body = row.hint.clone();
    if row.overridden {
        // Said in the hint as well as marked in amber, because the mark says
        // THAT the row was tuned and this says what the chip beside it does.
        if !body.is_empty() {
            body.push(' ');
        }
        body.push_str(OVERRIDDEN);
    }
    (Hovered::default(), InspectorHint { title, body })
}

/// What the hint adds on a row this placement tuned away from its part.
const OVERRIDDEN: &str =
    "Tuned for this ship. Reset puts it back to the part's value, and a later      change to the part reaches it again.";

/// The hint panel: the row's name over the sentence that explains it,
/// absolutely positioned by [`sync_inspector_tooltip`].
///
/// Deaf to the pointer: it stands beside the row it describes, over the panel
/// the pointer is already inside, and a hint that took the hover would take it
/// from the row that raised it and flicker itself away.
pub(crate) fn inspector_tooltip() -> impl Bundle {
    (
        Name::new("Inspector Hint"),
        InspectorTooltip,
        GlobalZIndex(layer::TOOLTIP_Z),
        Pickable::IGNORE,
        Node {
            display: Display::None,
            position_type: PositionType::Absolute,
            left: px(0),
            top: px(0),
            width: px(HINT_W),
            flex_direction: FlexDirection::Column,
            align_items: AlignItems::FlexStart,
            row_gap: px(density::GAP_S),
            padding: super::hint_padding(),
            border: UiRect::all(px(theme::BORDER_W)),
            ..default()
        },
        tooltip_frame(),
        children![
            (Name::new("Inspector Hint Title"), text("", TextRole::Label),),
            (Name::new("Inspector Hint Body"), text("", TextRole::Body),)
        ],
    )
}

/// Put the hint beside the row under the pointer, and take it away again when
/// the pointer leaves.
///
/// On whichever SIDE of the row has room for it: beside the rows in EVENTS
/// mode, where the panel is the screen and the space is to their right, and
/// over the stage in SCENE mode, where the panel stands against the right edge
/// and a hint drawn on its right would be a hint off the screen.
///
/// Positioned from the ROW's own laid-out box rather than from the pointer, so
/// the hint sits still while the pointer moves along a row on its way to the
/// box it came to type in. A row in the upper half of the screen has the hint
/// hang down from its top, and one in the lower half has it stand up from its
/// bottom, so a long hint of a low row does not run off the screen.
pub(crate) fn sync_inspector_tooltip(
    rows: Query<(&Hovered, &InspectorHint, &ComputedNode, &UiGlobalTransform)>,
    mut tooltips: Query<(&mut Node, &Children), With<InspectorTooltip>>,
    mut texts: Query<&mut Text>,
    window: Option<Single<&Window, With<PrimaryWindow>>>,
    ui_scale: Option<Res<UiScale>>,
) {
    // `Window::width` is before the UI scale and the row's box below is after
    // it, so the size is divided to compare the two.
    let screen =
        window.map_or(Vec2::ZERO, |window| window.size()) / ui_scale.map_or(1.0, |scale| scale.0);
    let hovered = rows
        .iter()
        .find(|(hovered, _, computed, _)| hovered.get() && computed.size().x > 0.0);
    for (mut node, children) in &mut tooltips {
        let Some((_, hint, computed, transform)) = hovered else {
            if node.display != Display::None {
                node.display = Display::None;
            }
            continue;
        };
        // Logical pixels: `Node` is written in them and the computed box is
        // not (see `ComputedNode::inverse_scale_factor`).
        let scale = computed.inverse_scale_factor();
        let row = Rect::from_center_size(transform.translation * scale, computed.size() * scale);
        let beside = row.max.x + HINT_GAP;
        let left = if beside + HINT_W <= screen.x {
            px(beside)
        } else {
            px((row.min.x - HINT_W - HINT_GAP).max(0.0))
        };
        // With no window to measure, the hint hangs down.
        let (top, bottom) = if screen.y > 0.0 && row.center().y * 2.0 > screen.y {
            (Val::Auto, px((screen.y - row.max.y).max(0.0)))
        } else {
            (px(row.min.y), Val::Auto)
        };
        if node.display != Display::Flex {
            node.display = Display::Flex;
        }
        if node.left != left {
            node.left = left;
        }
        if node.top != top {
            node.top = top;
        }
        if node.bottom != bottom {
            node.bottom = bottom;
        }
        for (index, wanted) in [hint.title.as_str(), hint.body.as_str()]
            .into_iter()
            .enumerate()
        {
            let Some(line) = children.iter().nth(index) else {
                continue;
            };
            let Ok(mut text) = texts.get_mut(line) else {
                continue;
            };
            if text.0 != wanted {
                text.0 = wanted.to_string();
            }
        }
    }
}

/// How far in a row or heading at `depth` stands. Capped, because a config
/// deep enough to run out of panel is a config the tree is already carrying:
/// past four levels the indent stops earning its pixels.
fn indent(depth: usize) -> f32 {
    depth.min(4) as f32 * 7.0
}

/// How far one level of an EXPRESSION steps in. Wider than a config's indent
/// because the page IS the tree: these steps are the only thing drawing its
/// shape, where a walked config already said where its rows sit in its
/// headings.
const OPERAND_STEP: f32 = 16.0;

/// The name column. Clipped rather than wrapped: a two-line name would push
/// its own value box out of the column the row above lined up with.
///
/// `taken` is what the row's own indent has already eaten, so the column ends
/// where every other row's does.
pub(crate) fn row_label(row: &InspectorRow, taken: f32) -> impl Bundle {
    (
        Node {
            width: px(LABEL_W - taken),
            flex_shrink: 0.0,
            overflow: Overflow::clip(),
            ..default()
        },
        UiText,
        Text::new(row.label.clone()),
        TextLayout {
            linebreak: LineBreak::NoWrap,
            ..default()
        },
        TextFont {
            font_size: FontSize::Px(11.0),
            ..default()
        },
        TextColor(Color::NONE),
        ThemedText::new(label_colour(row)),
    )
}

/// The value column, which takes whatever width the name leaves.
fn value_column() -> Node {
    Node {
        flex_basis: px(0),
        flex_grow: 1.0,
        min_width: px(0),
        flex_direction: FlexDirection::Row,
        align_items: AlignItems::Center,
        overflow: Overflow::clip(),
        ..default()
    }
}

/// The segmented control of a choice row: one option per variant, the current
/// one marked.
fn spawn_choice_options(
    parent: &mut RelatedSpawnerCommands<ChildOf>,
    label: &str,
    field: &InspectorField,
    slot: usize,
    options: &[String],
    marked: &[bool],
) {
    // A ROW SLOT around the control, because a segmented container sizes to
    // its content: as a flex item of a row it shrinks to the width it is given
    // and its options share it, and without one a three-option control simply
    // runs off the panel edge.
    //
    // WIDE choices WRAP, and their options are sized to their own labels: the
    // enum decides how many there are, and an event name has sixteen. A single
    // line put twelve of them past the panel edge where nothing could click
    // them, and full-width options in a wrapping bar put every one on a line of
    // its own. A short choice keeps the even share it reads best in.
    let wide = options.len() > WIDE_CHOICE;
    parent
        .spawn(Node {
            width: percent(100),
            min_width: px(0),
            flex_direction: FlexDirection::Row,
            ..default()
        })
        .with_children(|line| {
            let mut control = line.spawn(Name::new(format!("Inspector Choice {label}")));
            if wide {
                control.insert(segmented_container_wrapping());
            } else {
                control.insert(segmented_container());
            }
            control.with_children(|segments| {
                for (index, option) in options.iter().enumerate() {
                    let mut entity = segments.spawn((
                        Name::new(format!("Inspector Choice {label} {option}")),
                        InspectorSlot(slot),
                        InspectorChoice {
                            variant: option.clone(),
                        },
                        field.clone(),
                        ButtonCueType::Owned,
                        observe(on_inspector_choice),
                    ));
                    entity.insert(segmented_option_fit(option));
                    // A wrapping option is as wide as its label and the kit
                    // padding, not a verb's minimum: five kinds at 56 px each
                    // overran the 300 px panel and put the last on a line of
                    // its own.
                    if wide {
                        entity.entry::<Node>().and_modify(|mut node| {
                            node.min_width = Val::Auto;
                        });
                    }
                    if marked.get(index).copied().unwrap_or(false) {
                        entity.insert(Selected);
                    }
                }
            });
        });
}

/// The space over and under the lines of a words field that grows with its
/// text. Small enough that one line still lays out at `CONTROL_H`, and enough
/// that a second line clears the border.
const FIELD_LINE_PAD: f32 = 3.0;

/// How many options a choice may have before its control wraps. Three fit
/// across the value column at the panel's width; a fourth clips.
const WIDE_CHOICE: usize = 3;

/// How many options a choice may have before it stops being a bar of them at
/// all and becomes a PICKER: one button saying what is chosen, opening a list.
///
/// A handler's trigger has sixteen and an action has twenty-six. Wrapped into
/// a bar, twenty-six chips are six lines of them under one row's name, and
/// finding the one you want means reading all twenty-six every time. Six or
/// fewer still read as a bar - the eye takes them in at once, and one click
/// beats two.
const PICK_CHOICE: usize = 7;

/// What a condition's root is to the filter holding it: the comparison the
/// filter tests.
const COMPARE: &str = "Compare";

/// What a value's root is to the action holding it: what the action writes.
const WRITES: &str = "Writes";

/// What an operand is to the operator above it. The grammar has exactly two
/// sides, and naming them is what lets the page label a node at all - an
/// operand has no name of its own.
const SIDES: [&str; 2] = ["Left", "Right"];

/// A choice with too many options to draw: the button that opens the list.
///
/// The OPTIONS ride on the button rather than being looked up again by the
/// window: the row already resolved which kinds belong here, and a window that
/// asked a second time could offer a kind the row would not.
#[derive(Component, Clone)]
pub(crate) struct InspectorPick {
    /// Every option, in the row's own order.
    pub(crate) options: Vec<String>,
    /// What each option MEANS, one per option and in the same order. The
    /// window is where a builder meets the vocabulary, so it is where the
    /// vocabulary explains itself.
    pub(crate) hints: Vec<String>,
}

/// A long choice as ONE row: the name, and a button saying what is chosen.
fn spawn_pick_row(
    list: &mut RelatedSpawnerCommands<ChildOf>,
    row: &InspectorRow,
    field: &InspectorField,
    slot: usize,
    options: &[String],
    hints: &[String],
    chosen: usize,
    step: f32,
) {
    let picked = options.get(chosen).cloned().unwrap_or_default();
    list.spawn((
        Name::new(format!("Inspector Row {}", row.label)),
        row_hint(row),
        Node {
            padding: UiRect::left(px(step)),
            ..row_shell()
        },
    ))
    .with_children(|shell| {
        shell.spawn(row_label(row, step));
        spawn_override_mark(shell, row, field, slot);
        shell.spawn(value_column()).with_children(|value| {
            value.spawn((
                Name::new(format!("Inspector Choice {}", row.label)),
                InspectorPick {
                    options: options.to_vec(),
                    hints: hints.to_vec(),
                },
                field.clone(),
                Button,
                Hovered::default(),
                ThemedButton,
                ButtonVariant::Ghost,
                Node {
                    flex_grow: 1.0,
                    flex_basis: px(0),
                    min_width: px(0),
                    min_height: px(density::CONTROL_H),
                    padding: UiRect::axes(px(PAD_X), px(0)),
                    border: UiRect::all(px(theme::BORDER_W)),
                    flex_direction: FlexDirection::Row,
                    align_items: AlignItems::Center,
                    column_gap: px(density::GAP_S),
                    overflow: Overflow::clip(),
                    ..default()
                },
                ThemedRadius::control(),
                // The ghost face spelled out, like the Key row's: the
                // button reconciler repaints it on hover, and these are the
                // colours it lands on.
                BorderColor::all(Color::NONE),
                ThemedBorder::alpha(UiColorType::Text, 0.25),
                BackgroundColor(Color::NONE),
                observe(on_open_choice_list),
                children![
                    (
                        Name::new(format!("Inspector Pick {}", row.label)),
                        ButtonLabel,
                        InspectorSlot(slot),
                        InspectorFixed,
                        UiText,
                        Text::new(picked),
                        TextLayout {
                            linebreak: LineBreak::NoWrap,
                            ..default()
                        },
                        TextFont {
                            font_size: FontSize::Px(11.0),
                            ..default()
                        },
                        TextColor(Color::NONE),
                        ThemedText::new(UiColorType::Text),
                        Node {
                            flex_grow: 1.0,
                            flex_basis: px(0),
                            min_width: px(0),
                            overflow: Overflow::clip(),
                            ..default()
                        },
                    ),
                    (
                        UiText,
                        Text::new(crate::glyph::PICK),
                        TextFont {
                            font_size: FontSize::Px(11.0),
                            ..default()
                        },
                        TextColor(Color::NONE),
                        ThemedText::new(UiColorType::TextMuted),
                    ),
                ],
            ));
        });
        shell.spawn(unit_text(&row.label, row.unit, slot));
    });
}

/// A wide choice: the name on its own line and the options under it, across
/// the panel rather than squeezed into the value column.
fn spawn_choice_row(
    list: &mut RelatedSpawnerCommands<ChildOf>,
    row: &InspectorRow,
    field: &InspectorField,
    slot: usize,
    options: &[String],
    marked: &[bool],
    step: f32,
) {
    list.spawn((
        Name::new(format!("Inspector Row {}", row.label)),
        row_hint(row),
        Node {
            width: percent(100),
            flex_direction: FlexDirection::Column,
            padding: UiRect::left(px(step)),
            margin: UiRect::bottom(px(BLOCK_TAIL)),
            row_gap: px(density::GAP_S),
            ..default()
        },
    ))
    .with_children(|block| {
        // A NAME LINE rather than a bare label, because the reset chip stands
        // beside the name and this shape puts its control on the line below.
        block
            .spawn(Node {
                flex_direction: FlexDirection::Row,
                align_items: AlignItems::Center,
                column_gap: px(density::GAP_S),
                ..default()
            })
            .with_children(|line| {
                line.spawn((
                    UiText,
                    Text::new(row.label.clone()),
                    TextLayout {
                        linebreak: LineBreak::NoWrap,
                        ..default()
                    },
                    TextFont {
                        font_size: FontSize::Px(11.0),
                        ..default()
                    },
                    TextColor(Color::NONE),
                    ThemedText::new(label_colour(row)),
                ));
                spawn_override_mark(line, row, field, slot);
            });
        spawn_choice_options(block, &row.label, field, slot, options, marked);
    });
}

/// One node of a condition: the operators it may be, and - for a leaf - the
/// box holding what it holds.
///
/// Both in the VALUE COLUMN of one row, because the page's job is the SHAPE of
/// the tree: the name column carries each node's place, `Compare` over `Left`
/// over `Right`, and a builder finds the shape without reading one operator.
/// Stacking the kind over the value would make the page twice as tall as the
/// thing it draws.
#[expect(
    clippy::too_many_arguments,
    reason = "the row says what to draw, the field says where it writes"
)]
fn spawn_operand_row(
    list: &mut RelatedSpawnerCommands<ChildOf>,
    row: &InspectorRow,
    field: &InspectorField,
    slot: usize,
    options: &[String],
    chosen: usize,
    text: Option<&str>,
    step: f32,
) {
    list.spawn((
        Name::new(format!("Inspector Operand {}", row.label)),
        row_hint(row),
        Node {
            padding: UiRect::left(px(step)),
            ..row_shell()
        },
    ))
    .with_children(|shell| {
        shell.spawn(row_label(row, step));
        spawn_override_mark(shell, row, field, slot);
        shell.spawn(value_column()).with_children(|value| {
            // The control keeps its natural width so the box beside it takes
            // what is left: a segmented bar that shrank would clip the very
            // operator the row is showing.
            value
                .spawn(Node {
                    flex_shrink: 0.0,
                    ..default()
                })
                .with_children(|slot_node| {
                    slot_node
                        .spawn((
                            Name::new(format!("Inspector Choice {}", row.label)),
                            segmented_container(),
                        ))
                        .with_children(|segments| {
                            for (index, option) in options.iter().enumerate() {
                                let mut entity = segments.spawn((
                                    Name::new(format!("Inspector Choice {} {option}", row.label)),
                                    InspectorSlot(slot),
                                    InspectorChoice {
                                        variant: option.clone(),
                                    },
                                    field.clone(),
                                    segmented_option_fit(option),
                                    ButtonCueType::Owned,
                                    observe(on_inspector_choice),
                                ));
                                if index == chosen {
                                    entity.insert(Selected);
                                }
                            }
                        });
                });
            let Some(text) = text else {
                return;
            };
            // The LEAF's own field, not the row's: the operators beside it swap
            // the kind, and the box writes the value inside the kind they left
            // alone.
            let leaf = InspectorField {
                node: field.node,
                root: FieldRoot::Config,
                path: operand_path(),
                optional: false,
            };
            value
                .spawn(Node {
                    flex_grow: 1.0,
                    flex_basis: px(0),
                    min_width: px(0),
                    margin: UiRect::left(px(density::GAP_S)),
                    ..default()
                })
                .with_children(|box_slot| {
                    box_slot.spawn((
                        Name::new(format!("Inspector Field {}", row.label)),
                        InspectorSlot(slot),
                        leaf.clone(),
                        text_field(TextFieldSpec::new(text.to_string()).max_chars(64).tool()),
                    ));
                });
            // A VARIABLE is an identifier, not a value: the scenario declares
            // the set, so the leaf offers it rather than asking a builder to
            // remember how they spelled it. Not marked when it names something
            // else - a leaf holding `0` or `entity("courier").speed` is a leaf
            // holding an expression, which is the whole point of the box.
            value.spawn((
                Name::new(format!("Inspector Ref {}", row.label)),
                InspectorSlot(slot),
                InspectorRef {
                    offers: Offers::Named(Names::Variable),
                },
                leaf,
                Button,
                Hovered::default(),
                ref_chip(),
                observe(on_open_ref_list),
            ));
        });
        shell.spawn(unit_text(&row.label, row.unit, slot));
    });
}

/// The driver row, in the same block shape a three-option choice gets.
///
/// It IS a choice of three wearing another name, and three labels in the value
/// column is three labels clipped: `Player` came out as `Play`, and the option
/// a builder was looking for was the one they could not read.
fn spawn_driver_row(
    list: &mut RelatedSpawnerCommands<ChildOf>,
    row: &InspectorRow,
    node: Entity,
    slot: usize,
    driver: ShipDriver,
    step: f32,
) {
    list.spawn((
        Name::new(format!("Inspector Row {}", row.label)),
        row_hint(row),
        Node {
            width: percent(100),
            flex_direction: FlexDirection::Column,
            padding: UiRect::left(px(step)),
            margin: UiRect::bottom(px(BLOCK_TAIL)),
            row_gap: px(density::GAP_S),
            ..default()
        },
    ))
    .with_children(|block| {
        block.spawn((
            UiText,
            Text::new(row.label.clone()),
            TextLayout {
                linebreak: LineBreak::NoWrap,
                ..default()
            },
            TextFont {
                font_size: FontSize::Px(11.0),
                ..default()
            },
            TextColor(Color::NONE),
            ThemedText::new(UiColorType::TextMuted),
        ));
        block
            .spawn((Name::new("Inspector Driver"), segmented_container()))
            .with_children(|options| {
                for option in [ShipDriver::Player, ShipDriver::Ai, ShipDriver::Adrift] {
                    let label = driver_label(option);
                    let mut entity = options.spawn((
                        Name::new(format!("Inspector Driver {label}")),
                        InspectorSlot(slot),
                        InspectorDriver {
                            ship: node,
                            driver: option,
                        },
                        segmented_option_fit(label),
                        ButtonCueType::Owned,
                        observe(on_inspector_driver),
                    ));
                    if option == driver {
                        entity.insert(Selected);
                    }
                }
            });
    });
}

/// A well-target row: the name line, the three states under it, and for
/// `Authored` the id box and its picker.
///
/// The id box writes the id STRING inside the target, so typing and the picker
/// take the same `write_field` path as any other reference row, and the fault
/// paint finds it by slot. A switch of state rebuilds the row (see
/// [`ShownInspector`]), so the box exists only while the target holds an id.
fn spawn_well_target_row(
    list: &mut RelatedSpawnerCommands<ChildOf>,
    row: &InspectorRow,
    field: &InspectorField,
    slot: usize,
    target: Option<&WellTargetType>,
    step: f32,
) {
    let mut options = vec![
        Some(WellTargetType::Authored(String::new())),
        Some(WellTargetType::NearestToShip),
    ];
    if row.optional {
        options.insert(0, None);
    }
    let chosen = well_target_label(target);
    list.spawn((
        Name::new(format!("Inspector Row {}", row.label)),
        row_hint(row),
        Node {
            width: percent(100),
            flex_direction: FlexDirection::Column,
            padding: UiRect::left(px(step)),
            margin: UiRect::bottom(px(BLOCK_TAIL)),
            row_gap: px(density::GAP_S),
            ..default()
        },
    ))
    .with_children(|block| {
        block
            .spawn(Node {
                flex_direction: FlexDirection::Row,
                align_items: AlignItems::Center,
                column_gap: px(density::GAP_S),
                ..default()
            })
            .with_children(|line| {
                line.spawn((
                    UiText,
                    Text::new(row.label.clone()),
                    TextLayout {
                        linebreak: LineBreak::NoWrap,
                        ..default()
                    },
                    TextFont {
                        font_size: FontSize::Px(11.0),
                        ..default()
                    },
                    TextColor(Color::NONE),
                    ThemedText::new(label_colour(row)),
                ));
                spawn_override_mark(line, row, field, slot);
            });
        block
            .spawn((
                Name::new(format!("Inspector Choice {}", row.label)),
                segmented_container(),
            ))
            .with_children(|segments| {
                for option in options {
                    let label = well_target_label(option.as_ref());
                    let mut entity = segments.spawn((
                        Name::new(format!("Inspector Choice {} {label}", row.label)),
                        InspectorSlot(slot),
                        InspectorWellTarget(option),
                        field.clone(),
                        segmented_option_fit(label),
                        ButtonCueType::Owned,
                        observe(on_inspector_well_target),
                    ));
                    if label == chosen {
                        entity.insert(Selected);
                    }
                }
            });
        let Some(WellTargetType::Authored(id)) = target else {
            return;
        };
        let mut path = field.path.clone();
        if field.optional {
            path.push(PathStep::Slot(0));
        }
        path.push(PathStep::Slot(0));
        let id_field = InspectorField {
            node: field.node,
            root: field.root,
            path,
            optional: false,
        };
        block
            .spawn(Node {
                width: percent(100),
                flex_direction: FlexDirection::Row,
                align_items: AlignItems::Center,
                column_gap: px(density::GAP_S),
                ..default()
            })
            .with_children(|line| {
                line.spawn(Node {
                    flex_grow: 1.0,
                    flex_basis: px(0),
                    min_width: px(0),
                    ..default()
                })
                .with_children(|box_slot| {
                    box_slot.spawn((
                        Name::new(format!("Inspector Field {}", row.label)),
                        InspectorSlot(slot),
                        id_field.clone(),
                        text_field(TextFieldSpec::new(id.clone()).max_chars(64).tool()),
                    ));
                });
                if let Some(offers) = Offers::of(row) {
                    line.spawn((
                        Name::new(format!("Inspector Ref {}", row.label)),
                        InspectorSlot(slot),
                        InspectorRef { offers },
                        id_field,
                        Button,
                        Hovered::default(),
                        ref_chip(),
                        observe(on_open_ref_list),
                    ));
                }
                line.spawn(unit_text(&row.label, row.unit, slot));
            });
    });
}

/// The lead letter and colour of each box of a vector row.
///
/// The colours are the HANDLES' own, read off `crate::gizmo`: the number and
/// the arrow that drags it are the same axis, and a builder should not have to
/// learn that twice. A rotation's three numbers are yaw, pitch and roll - their
/// own initials - tinted by the axis each one turns ABOUT, so the letters and
/// the colours say the same thing.
///
/// A rotation is told by its UNIT rather than its root: one nested in a
/// config is walked from the config's root, and its boxes are still degrees.
fn axis_leads(row: &InspectorRow) -> [(&'static str, Color); 3] {
    match row.unit {
        ROTATION_UNIT => [
            ("Y", GizmoAxis::Y.colour()),
            ("P", GizmoAxis::X.colour()),
            ("R", GizmoAxis::Z.colour()),
        ],
        _ => GizmoAxis::ALL.map(|axis| (axis.label(), axis.colour())),
    }
}

/// The width every unit reserves, whether it has one to say or not.
///
/// A COLUMN, not a word: the boxes are what a builder's eye runs down, and
/// sized to their own unit they ended at a different x on every row - one
/// short by `m/s`, the next by nothing at all.
const UNIT_W: f32 = 26.0;

/// The unit beside a value: what the number in the box is measured in.
///
/// Muted and one step smaller than the value, because it is the same word on
/// every row of its kind - it has to be readable without being read.
fn unit_text(label: &str, unit: &'static str, slot: usize) -> impl Bundle {
    (
        Name::new(format!("Inspector Unit {label}")),
        InspectorSlot(slot),
        InspectorUnit(unit),
        UiText,
        Text::new(unit),
        TextLayout {
            linebreak: LineBreak::NoWrap,
            ..default()
        },
        TextFont {
            font_size: FontSize::Px(10.0),
            ..default()
        },
        TextColor(Color::NONE),
        ThemedText::new(UiColorType::TextSecondary),
        Node {
            min_width: px(if unit.is_empty() { 0.0 } else { UNIT_W }),
            flex_shrink: 0.0,
            ..default()
        },
    )
}

/// One vector row: its name and unit on one line, then a box per axis.
///
/// Stacked rather than three boxes across, because the panel is 240px wide: a
/// third of its value column is four characters, and a position of `-1234.567`
/// would be read four characters at a time.
/// A palette: one tile per colour, a swatch and its name, two to a line. A
/// swatch opens the picker on that colour. An inherited colour's name is dim
/// until the theme picks its own.
fn spawn_palette_row(
    list: &mut RelatedSpawnerCommands<ChildOf>,
    row: &InspectorRow,
    node: Entity,
    slot: usize,
    entries: &[PaletteEntry],
    step: f32,
) {
    list.spawn((
        Name::new(format!("Inspector Row {}", row.label)),
        row_hint(row),
        Node {
            width: percent(100),
            flex_direction: FlexDirection::Column,
            padding: UiRect::left(px(step)),
            margin: UiRect::bottom(px(BLOCK_TAIL)),
            row_gap: px(density::GAP_S),
            ..default()
        },
    ))
    .with_children(|block| {
        block.spawn(row_label(row, step));
        block
            .spawn((
                Name::new("Inspector Palette"),
                Node {
                    width: percent(100),
                    flex_direction: FlexDirection::Row,
                    flex_wrap: FlexWrap::Wrap,
                    row_gap: px(density::GAP_S),
                    ..default()
                },
            ))
            .with_children(|grid| {
                for entry in entries {
                    let field = InspectorField {
                        node,
                        root: FieldRoot::PaletteColour,
                        path: vec![PathStep::Field(entry.name.clone())],
                        optional: false,
                    };
                    grid.spawn((
                        Name::new(format!("Inspector Palette {}", entry.name)),
                        Node {
                            width: percent(50),
                            height: px(density::CONTROL_H),
                            flex_direction: FlexDirection::Row,
                            align_items: AlignItems::Center,
                            column_gap: px(density::GAP_S),
                            overflow: Overflow::clip(),
                            ..default()
                        },
                    ))
                    .with_children(|tile| {
                        tile.spawn((
                            Name::new(format!("Inspector Swatch {}", entry.name)),
                            InspectorSlot(slot),
                            InspectorSwatch {
                                label: entry.name.clone(),
                                alpha: false,
                            },
                            field,
                            Button,
                            Hovered::default(),
                            swatch(parse_colour(&entry.hex)),
                            observe(on_open_colour_window),
                        ));
                        tile.spawn((
                            UiText,
                            Text::new(entry.name.clone()),
                            TextLayout {
                                linebreak: LineBreak::NoWrap,
                                ..default()
                            },
                            TextFont {
                                font_size: FontSize::Px(11.0),
                                ..default()
                            },
                            TextColor(Color::NONE),
                            ThemedText::new(if entry.inherited {
                                UiColorType::TextMuted
                            } else {
                                UiColorType::TextBody
                            }),
                        ));
                    });
                }
            });
    });
}

fn spawn_axes_row(
    list: &mut RelatedSpawnerCommands<ChildOf>,
    row: &InspectorRow,
    field: &InspectorField,
    slot: usize,
    axes: &[String; 3],
    step: f32,
) {
    let leads = axis_leads(row);
    let unit = row.unit;
    let rule = DragRule {
        step: row.nudge,
        limit: row.limit,
    };
    let label = row.label.clone();
    list.spawn((
        Name::new(format!("Inspector Row {}", row.label)),
        row_hint(row),
        Node {
            width: percent(100),
            flex_direction: FlexDirection::Column,
            padding: UiRect::left(px(step)),
            margin: UiRect::bottom(px(BLOCK_TAIL)),
            row_gap: px(density::GAP_S),
            ..default()
        },
    ))
    .with_children(|block| {
        block
            .spawn(Node {
                width: percent(100),
                flex_direction: FlexDirection::Row,
                justify_content: JustifyContent::SpaceBetween,
                align_items: AlignItems::Center,
                column_gap: px(density::GAP_S),
                ..default()
            })
            .with_children(|line| {
                line.spawn((
                    UiText,
                    Text::new(label.clone()),
                    TextLayout {
                        linebreak: LineBreak::NoWrap,
                        ..default()
                    },
                    TextFont {
                        font_size: FontSize::Px(11.0),
                        ..default()
                    },
                    TextColor(Color::NONE),
                    ThemedText::new(label_colour(row)),
                ));
                spawn_override_mark(line, row, field, slot);
                line.spawn(unit_text(&label, unit, slot));
            });
        for (index, (lead, tint)) in leads.into_iter().enumerate() {
            let mut path = field.path.clone();
            path.push(axis_step(index));
            let axis_field = InspectorField {
                path,
                ..field.clone()
            };
            block
                .spawn(Node {
                    width: percent(100),
                    flex_direction: FlexDirection::Row,
                    align_items: AlignItems::Center,
                    column_gap: px(density::GAP_S),
                    ..default()
                })
                .with_children(|line| {
                    line.spawn((
                        UiText,
                        Text::new(lead),
                        TextFont {
                            font_size: FontSize::Px(11.0),
                            ..default()
                        },
                        TextColor(tint),
                        Node {
                            width: px(9),
                            flex_shrink: 0.0,
                            ..default()
                        },
                        // The axis letter is this box's name, so it is this
                        // box's grip: dragging Y slides the node along Y.
                        Name::new(format!("Inspector Grip {label} {lead}")),
                        InspectorDrag::new(rule),
                        axis_field.clone(),
                        observe(on_inspector_drag_start),
                        observe(on_inspector_drag),
                        observe(on_inspector_drag_end),
                    ));
                    line.spawn(Node {
                        flex_grow: 1.0,
                        flex_basis: px(0),
                        min_width: px(0),
                        ..default()
                    })
                    .with_children(|box_slot| {
                        box_slot.spawn((
                            Name::new(format!("Inspector Field {label} {lead}")),
                            InspectorSlot(slot),
                            InspectorAxis(index),
                            axis_field.clone(),
                            text_field(
                                TextFieldSpec::new(axes[index].clone()).max_chars(12).tool(),
                            ),
                        ));
                    });
                });
        }
    });
}

/// The key of one level of a group path.
fn fold_key(group: &[String], depth: usize) -> String {
    group[..=depth].join("/")
}

/// A press on a group heading shuts or opens it.
fn on_inspector_fold(
    activate: On<Activate>,
    headings: Query<&InspectorFold>,
    mut folds: ResMut<InspectorFolds>,
) {
    let Ok(InspectorFold(key)) = headings.get(activate.entity) else {
        return;
    };
    if !folds.0.remove(key) {
        folds.0.insert(key.clone());
    }
}

/// Fill the list with one widget per row.
///
/// The widget names are stable - the driven walks find these by name and
/// type into them.
/// How long a typed value may run. A bench row holds refs and lists, which run
/// past what a scenario's names do.
fn typed_limit(root: FieldRoot) -> usize {
    match root {
        FieldRoot::Asset | FieldRoot::AssetKind | FieldRoot::AssetText(_) => 1024,
        _ => 64,
    }
}

fn build_rows(
    list: &mut RelatedSpawnerCommands<ChildOf>,
    node: Entity,
    rows: &[InspectorRow],
    folds: &InspectorFolds,
) {
    let mut heading: Vec<String> = Vec::new();
    for (slot, row) in rows.iter().enumerate() {
        // The group as a TREE: only the levels this row does not share with
        // the one above it are drawn, each one step further in. A turret's
        // joint tree used to repeat its whole path over every handful of rows
        // - "Root Children 2", then "Root Children 2 Muzzle" - which is the
        // same eight words the split was supposed to get rid of.
        let shared = row
            .group
            .iter()
            .zip(&heading)
            .take_while(|(now, before)| now == before)
            .count();
        // The first shut level hides what is under it, rows and deeper
        // headings alike. A row still takes its slot number: the repaint pass
        // reads rows by slot, and a slot with no widget is simply not painted.
        let cut =
            (0..row.group.len()).find(|depth| folds.0.contains(&fold_key(&row.group, *depth)));
        let drawn = cut.map_or(row.group.len(), |cut| cut + 1);
        for (depth, level) in row.group.iter().enumerate().take(drawn).skip(shared) {
            let key = fold_key(&row.group, depth);
            let caret = if folds.0.contains(&key) { SHUT } else { OPEN };
            list.spawn((
                Name::new(format!("Inspector Group {level}")),
                InspectorGroup,
                InspectorFold(key),
                Button,
                observe(on_inspector_fold),
                UiText,
                Text::new(format!("{caret} {}", level.to_uppercase())),
                TextLayout {
                    linebreak: LineBreak::NoWrap,
                    ..default()
                },
                TextFont {
                    font_size: FontSize::Px(11.0),
                    ..default()
                },
                TextColor(Color::NONE),
                ThemedText::new(UiColorType::TextSecondary),
                // A rule under each level, so the eye can see where one part
                // of the config ends and the next begins without reading the
                // headings at all.
                Node {
                    width: percent(100),
                    // With the list gap over it, a level opens GAP_L under
                    // the group before.
                    margin: UiRect::top(px(GAP)),
                    padding: UiRect::left(px(indent(depth))),
                    border: UiRect::bottom(px(theme::BORDER_W)),
                    ..default()
                },
                BorderColor::all(Color::NONE),
                ThemedBorder::alpha(UiColorType::Text, 0.16),
            ));
        }
        row.group.clone_into(&mut heading);
        if cut.is_some() {
            continue;
        }
        let field = InspectorField {
            // A PAGE names its own node per row - a condition is several
            // entities under one filter, and each row edits its own.
            node: row.owner.unwrap_or(node),
            root: row.root,
            path: row.path.clone(),
            optional: row.optional,
        };
        // The row steps in with its group, and its NAME COLUMN gives up
        // exactly what the step took: the value boxes stay in one column down
        // the whole panel however deep the tree goes.
        let step = indent(row.group.len()) + row.depth as f32 * OPERAND_STEP;
        // A vector row has its own SHAPE - a name line over one box per axis -
        // so it is spawned whole rather than as a name column and a value
        // column: three boxes in the 140px value column would each hold four
        // characters.
        if let RowValue::Axes(axes) = &row.value {
            spawn_axes_row(list, row, &field, slot, axes, step);
            continue;
        }
        // A choice of THREE or more gets the same block shape. Three damage
        // types are wider than the value column, and a control that wrapped
        // inside it stacked one option per line with the row's own name
        // floating halfway down the stack.
        if let RowValue::Choice {
            options,
            hints,
            chosen,
        } = &row.value
        {
            if options.len() >= PICK_CHOICE {
                spawn_pick_row(list, row, &field, slot, options, hints, *chosen, step);
                continue;
            }
            if options.len() > 2 {
                spawn_choice_row(
                    list,
                    row,
                    &field,
                    slot,
                    options,
                    &one_marked(options.len(), *chosen),
                    step,
                );
                continue;
            }
        }
        // A SET is a choice row whose every held name is marked.
        if let RowValue::Set { options, on, .. } = &row.value {
            spawn_choice_row(list, row, &field, slot, options, on, step);
            continue;
        }
        // Several things to add are a bar of their own under the list's name,
        // like a wide choice: four job kinds do not fit the value column.
        if let RowValue::Append(options) = &row.value {
            if options.len() > 1 {
                spawn_append_row(list, row, &field, options, step);
                continue;
            }
        }
        if let RowValue::Driver(driver) = &row.value {
            spawn_driver_row(list, row, node, slot, *driver, step);
            continue;
        }
        if let RowValue::Palette(entries) = &row.value {
            spawn_palette_row(list, row, node, slot, entries, step);
            continue;
        }
        if let (RowValue::List(entries), FieldRoot::AssetList(kind)) = (&row.value, row.root) {
            spawn_list_row(list, row, field.node, kind, entries, step);
            continue;
        }
        if let RowValue::WellTarget(target) = &row.value {
            spawn_well_target_row(list, row, &field, slot, target.as_ref(), step);
            continue;
        }
        if let RowValue::Operand {
            options,
            chosen,
            text,
        } = &row.value
        {
            spawn_operand_row(
                list,
                row,
                &field,
                slot,
                options,
                *chosen,
                text.as_deref(),
                step,
            );
            continue;
        }
        list.spawn((
            Name::new(format!("Inspector Row {}", row.label)),
            row_hint(row),
            Node {
                padding: UiRect::left(px(step)),
                ..row_shell()
            },
        ))
        .with_children(|shell| {
            let mut label = shell.spawn(row_label(row, step));
            if row.nudge > 0.0 {
                label.insert((
                    Name::new(format!("Inspector Grip {}", row.label)),
                    InspectorDrag::new(DragRule {
                        step: row.nudge,
                        limit: row.limit,
                    }),
                    field.clone(),
                    observe(on_inspector_drag_start),
                    observe(on_inspector_drag),
                    observe(on_inspector_drag_end),
                ));
            }
            spawn_override_mark(shell, row, &field, slot);
            shell
                .spawn(value_column())
                .with_children(|value| match &row.value {
                    // One arm: a number is TYPED the way a name is, and the
                    // scrub it also answers to rides on the row's name, not in
                    // this column.
                    RowValue::Text(text) | RowValue::Number(text) => {
                        let words = matches!(row.value, RowValue::Text(_));
                        // The placeholder is the OPTIONAL row's whole affordance:
                        // an empty box that says "none" is what tells a builder
                        // that emptying it is allowed.
                        let mut spec = TextFieldSpec::new(text.clone())
                            .max_chars(typed_limit(row.root))
                            .tool();
                        if row.optional {
                            spec = spec.placeholder("none");
                        }
                        // The box sits in a slot of its own so the unit can
                        // stand beside it: the field is `width: 100%`, and two
                        // of those in one row is one of them off the panel.
                        value
                            .spawn(Node {
                                flex_grow: 1.0,
                                flex_basis: px(0),
                                min_width: px(0),
                                // A ref is one long word, which wraps nowhere.
                                overflow: Overflow::clip(),
                                ..default()
                            })
                            .with_children(|box_slot| {
                                let mut field_node = box_slot.spawn((
                                    Name::new(format!("Inspector Field {}", row.label)),
                                    InspectorSlot(slot),
                                    field.clone(),
                                    text_field(spec),
                                ));
                                // Words wrap: the box grows with its lines, so
                                // a description or a path reads whole instead
                                // of cut at the second line.
                                if words {
                                    field_node.entry::<Node>().and_modify(|mut node| {
                                        node.height = Val::Auto;
                                        node.min_height = px(density::CONTROL_H);
                                        node.padding.top = px(FIELD_LINE_PAD);
                                        node.padding.bottom = px(FIELD_LINE_PAD);
                                    });
                                }
                            });
                        // The picker, for a row the config said names
                        // something: what the document holds is a list only
                        // the document can write, and what a FILE ref may name
                        // is a list only the installed bundles can.
                        if let Some(offers) = Offers::of(row) {
                            value.spawn((
                                Name::new(format!("Inspector Ref {}", row.label)),
                                InspectorSlot(slot),
                                InspectorRef { offers },
                                field.clone(),
                                Button,
                                Hovered::default(),
                                ref_chip(),
                                observe(on_open_ref_list),
                            ));
                        }
                    }
                    RowValue::Colour(text) => {
                        // The swatch comes FIRST so a column of them reads as a
                        // palette down the panel: the eye finds the colour it
                        // wants without parsing six hex digits a row.
                        //
                        // And it OPENS the picker. A colour is the one value in
                        // a config that nobody can author by reading it, so the
                        // block showing it is the natural thing to press.
                        value.spawn((
                            Name::new(format!("Inspector Swatch {}", row.label)),
                            InspectorSlot(slot),
                            InspectorSwatch {
                                label: row.label.clone(),
                                alpha: true,
                            },
                            field.clone(),
                            Button,
                            Hovered::default(),
                            swatch(parse_colour(text)),
                            observe(on_open_colour_window),
                        ));
                        value.spawn((
                            Name::new(format!("Inspector Field {}", row.label)),
                            InspectorSlot(slot),
                            field.clone(),
                            text_field(TextFieldSpec::new(text.clone()).max_chars(9).tool()),
                        ));
                    }
                    RowValue::Choice {
                        options, chosen, ..
                    } => {
                        spawn_choice_options(
                            value,
                            &row.label,
                            &field,
                            slot,
                            options,
                            &one_marked(options.len(), *chosen),
                        );
                    }
                    RowValue::Flag(on) => {
                        value.spawn((
                            Name::new(format!("Inspector Flag {}", row.label)),
                            InspectorSlot(slot),
                            InspectorFlag,
                            field.clone(),
                            Button,
                            Hovered::default(),
                            checkbox(*on),
                            ButtonCueType::Owned,
                            observe(on_inspector_flag),
                        ));
                    }
                    // All spawned whole above, before the row shell exists:
                    // three axis boxes and three driver options each need the
                    // panel's width, and an operand carries two controls in one
                    // value column.
                    RowValue::Axes(_)
                    | RowValue::Driver(_)
                    | RowValue::Operand { .. }
                    | RowValue::WellTarget(_)
                    | RowValue::Palette(_)
                    | RowValue::List(_) => {}
                    RowValue::Key(binding) => {
                        // The ROW is the button. A binding named on one surface
                        // and armed from another - the top bar's Rebind - left
                        // this row as text beside a verb, with no way to guess
                        // the two were about the same thing.
                        value.spawn((
                            Name::new("Inspector Key"),
                            InspectorKey,
                            ThemedButton,
                            ButtonVariant::Ghost,
                            Button,
                            Hovered::default(),
                            Node {
                                min_height: px(density::CONTROL_H),
                                padding: UiRect::axes(px(PAD_X), px(0)),
                                border: UiRect::all(px(theme::BORDER_W)),
                                align_items: AlignItems::Center,
                                ..default()
                            },
                            ThemedRadius::control(),
                            // The ghost face, spelled out: the button reconciler
                            // repaints this on the frame it appears and on every
                            // hover after, so these are the colours it lands on.
                            BorderColor::all(Color::NONE),
                            ThemedBorder::alpha(UiColorType::Text, 0.25),
                            BackgroundColor(Color::NONE),
                            observe(on_rebind_action),
                            children![(
                                Name::new("Inspector Key Text"),
                                ButtonLabel,
                                InspectorSlot(slot),
                                InspectorFixed,
                                UiText,
                                Text::new(binding.clone()),
                                TextFont {
                                    font_size: FontSize::Px(11.0),
                                    ..default()
                                },
                                TextColor(Color::NONE),
                                ThemedText::new(UiColorType::Text),
                            )],
                        ));
                    }
                    RowValue::Append(options) => {
                        for option in options {
                            spawn_append_button(value, &row.label, &field, option);
                        }
                    }
                    RowValue::Remove => {
                        value.spawn((
                            Name::new(format!("Inspector Remove {}", row.label)),
                            InspectorRemove,
                            field.clone(),
                            icon_button(
                                IconButtonType::Delete,
                                CLOSE_GLYPH,
                                format!("Remove {}", row.label),
                            ),
                            observe(on_inspector_remove),
                        ));
                    }
                    // Spawned whole above, as a choice row.
                    RowValue::Set { .. } => {}
                    RowValue::Press(word) => {
                        value.spawn((
                            Name::new(format!("Inspector Press {}", row.label)),
                            field.clone(),
                            button(ButtonSpec::control(word.clone()).ghost()),
                            ButtonCueType::Owned,
                            observe(on_inspector_press),
                        ));
                    }
                    RowValue::Fixed(text) => {
                        value.spawn((
                            Name::new(format!("Inspector Readout {}", row.label)),
                            InspectorSlot(slot),
                            InspectorFixed,
                            UiText,
                            Text::new(text.clone()),
                            TextLayout {
                                linebreak: LineBreak::NoWrap,
                                ..default()
                            },
                            TextFont {
                                font_size: FontSize::Px(12.0),
                                ..default()
                            },
                            TextColor(Color::NONE),
                            ThemedText::new(UiColorType::TextMuted),
                        ));
                    }
                });
            // The unit stands OUTSIDE the value column. A row with no unit
            // keeps it at zero width, so the box takes the panel's full width.
            // It is also where a refused edit says why (`paint_field_reasons`),
            // so every row spawns it.
            shell.spawn(unit_text(&row.label, row.unit, slot));
        });
    }
}

/// What the list is showing, so a frame that changed a number does not respawn
/// the box that holds it.
///
/// The NODE is part of the signature: two asteroids have the same rows, and
/// switching between them still has to rebuild - the widgets carry the entity
/// they write to.
#[derive(Default)]
pub(crate) struct ShownInspector {
    shape: Option<(
        Entity,
        Vec<(
            String,
            FieldRoot,
            Vec<PathStep>,
            Option<Entity>,
            usize,
            bool,
            Option<String>,
        )>,
    )>,
}

/// The line the right column shows while nothing is selected.
#[derive(Component)]
pub(crate) struct InspectorEmpty;

/// That line. It stands where the hidden panel stood, so the column never reads
/// as a hole in the frame.
pub(crate) fn inspector_empty() -> impl Bundle {
    (
        Name::new("Inspector Empty"),
        InspectorEmpty,
        UiText,
        Text::new("Nothing selected.\nPick a row, or a body on the stage."),
        TextFont {
            font_size: FontSize::Px(11.0),
            ..default()
        },
        TextColor(Color::NONE),
        ThemedText::new(UiColorType::TextMuted),
        Node {
            display: Display::None,
            margin: UiRect::all(px(density::PANEL_PAD)),
            ..default()
        },
    )
}

/// Write the Inspector's header row: the node's mark, its validity word, and
/// the empty line when the panel is hidden.
pub(crate) fn sync_inspector_head(
    selected: Res<SelectedNode>,
    theme: Res<ActiveUiTheme>,
    problems: Res<Problems>,
    hints: Query<(&SceneRow, &SceneRowHint)>,
    mut glyphs: Query<&mut Text, (With<InspectorGlyph>, Without<InspectorValidity>)>,
    mut words: Query<(&mut Text, &mut TextColor), With<InspectorValidity>>,
    mut empties: Query<&mut Node, With<InspectorEmpty>>,
    panels: Query<&Node, (With<InspectorPanel>, Without<InspectorEmpty>)>,
) {
    let node = selected.primary();
    let lead = node
        .and_then(|node| hints.iter().find(|(row, _)| row.0 == node))
        .map_or("", |(_, hint)| hint.lead.as_str());
    for mut text in &mut glyphs {
        if text.0 != lead {
            text.0 = lead.to_string();
        }
    }
    let (errors, warnings) = node.map_or((0, 0), |node| problems.counts_of(node));
    let word = match (node, errors, warnings) {
        (None, ..) => String::new(),
        (_, 0, 0) => "OK".to_string(),
        (_, 0, warnings) => format!("{warnings} WARN"),
        (_, 1, _) => "1 ERROR".to_string(),
        (_, errors, _) => format!("{errors} ERRORS"),
    };
    let tint = validity_tint(&theme, errors, warnings);
    for (mut text, mut colour) in &mut words {
        if text.0 != word {
            text.0.clone_from(&word);
        }
        if colour.0 != tint {
            colour.0 = tint;
        }
    }
    let hidden = panels.iter().all(|panel| panel.display == Display::None);
    let display = if hidden { Display::Flex } else { Display::None };
    for mut empty in &mut empties {
        if empty.display != display {
            empty.display = display;
        }
    }
}

/// Show the inspected node: rebuild the rows when WHICH rows exist changes,
/// and repaint their values otherwise.
///
/// One system rather than two because both halves need the same rows, and a
/// reflection walk is the expensive part of either.
pub(crate) fn sync_inspector(
    mut commands: Commands,
    document: Document,
    mut panels: Query<&mut Node, With<InspectorPanel>>,
    mut titles: Query<&mut Text, With<InspectorTitle>>,
    mut node_ids: Query<&mut TextSpan, With<InspectorId>>,
    lists: Query<Entity, With<InspectorList>>,
    fresh: Query<(), Added<InspectorList>>,
    mut shown: Local<ShownInspector>,
    // A field that is BEING typed into, or that refused what was typed, keeps
    // its text: repainting the document value over a refusal would answer
    // "min 0" with a number that is already fine.
    mut fields: Query<
        (&InspectorSlot, Option<&InspectorAxis>, &mut TextFieldValue),
        (Without<TextFieldFocused>, Without<TextFieldError>),
    >,
    mut readouts: Query<
        (&InspectorSlot, &mut Text),
        (
            With<InspectorFixed>,
            Without<InspectorTitle>,
            Without<InspectorGroup>,
        ),
    >,
    mut flags: Query<(&InspectorSlot, &mut ThemedCheckbox), With<InspectorFlag>>,
    drivers: Query<(Entity, &InspectorSlot, &InspectorDriver, Has<Selected>)>,
    mut swatches: Query<
        (&InspectorSlot, &InspectorField, &mut BackgroundColor),
        With<InspectorSwatch>,
    >,
    choices: Query<(Entity, &InspectorSlot, &InspectorChoice, Has<Selected>)>,
    folds: Res<InspectorFolds>,
) {
    // A fold changes which widgets exist, not what any of them says.
    if folds.is_changed() {
        shown.shape = None;
    }
    // A fresh list holds no rows whatever this `Local` remembers - it survives
    // the state round-trip that despawned the panel. The same trap
    // `sync_scene_list` documents.
    if !fresh.is_empty() {
        shown.shape = None;
    }
    let inspection = document.inspection();
    // A detail view of a selection: it goes away with it.
    for mut node in &mut panels {
        let display = if inspection.is_some() {
            Display::Flex
        } else {
            Display::None
        };
        if node.display != display {
            node.display = display;
        }
    }
    let Some((target, rows)) = inspection else {
        shown.shape = None;
        return;
    };
    let title = document.title(target);
    for mut text in &mut titles {
        if text.0 != title {
            text.0.clone_from(&title);
        }
    }
    // Its own line under the title: the id is long, and a name and an id on
    // one line is a line that wraps mid-word.
    let said = format!("\n{}", document.id_of(target.node()));
    for mut span in &mut node_ids {
        if span.0 != said {
            span.0.clone_from(&said);
        }
    }
    let Ok(list) = lists.single() else {
        return;
    };
    let shape = (
        target.node(),
        // A row's heading is derived from its path, so a changed heading is a
        // changed path and this signature already catches it.
        // The OWNER and the DEPTH are part of it: a condition page has two
        // rows called `Left`, and without them a tree that changed shape would
        // repaint into the widgets of the tree it used to be. So is whether
        // the row is OVERRIDDEN: the reset chip is a widget, and a reset that
        // only repainted values would leave it standing over an inherited
        // field. So is a well target's STATE: only `Authored` has an id box. So
        // is a palette's set of names.
        rows.iter()
            .map(|row| {
                (
                    row.label.clone(),
                    row.root,
                    row.path.clone(),
                    row.owner,
                    row.depth,
                    row.overridden,
                    match &row.value {
                        RowValue::WellTarget(target) => {
                            Some(well_target_label(target.as_ref()).to_string())
                        }
                        // The swatches are widgets, one per name, and a dim
                        // name is an inherited one.
                        RowValue::Palette(entries) => Some(
                            entries
                                .iter()
                                .map(|entry| format!("{}:{}", entry.name, entry.inherited))
                                .collect::<Vec<_>>()
                                .join(","),
                        ),
                        // A list row is widgets per entry: any edit rebuilds.
                        RowValue::List(_) => Some(row.value.reading()),
                        _ => None,
                    },
                )
            })
            .collect::<Vec<_>>(),
    );
    if shown.shape.as_ref() != Some(&shape) {
        commands.entity(list).despawn_related::<Children>();
        commands.entity(list).with_children(|list| {
            build_rows(list, target.node(), &rows, &folds);
        });
        shown.shape = Some(shape);
        // The widgets just queued do not exist yet, and the ones that do have
        // been queued for despawn. Painting either is a write to an entity
        // that is about to stop existing - and they are built with the values
        // this pass would have written.
        return;
    }
    // Repaint in place. A FOCUSED field is skipped by its own query filter:
    // it holds what the builder is typing, and the document still holds what
    // it held before Enter. Overwriting it would delete the edit one character
    // in.
    for (slot, axis, mut value) in &mut fields {
        let text = match (rows.get(slot.0).map(|row| &row.value), axis) {
            (
                Some(
                    RowValue::Text(text)
                    | RowValue::Number(text)
                    | RowValue::Colour(text)
                    | RowValue::Operand {
                        text: Some(text), ..
                    }
                    | RowValue::WellTarget(Some(WellTargetType::Authored(text))),
                ),
                None,
            ) => text,
            // One row, three boxes: the box says which of the three numbers it
            // is holding.
            (Some(RowValue::Axes(axes)), Some(axis)) => {
                let Some(text) = axes.get(axis.0) else {
                    continue;
                };
                text
            }
            _ => continue,
        };
        if value.0 != *text {
            value.0.clone_from(text);
        }
    }
    for (slot, field, mut block) in &mut swatches {
        let text = match rows.get(slot.0).map(|row| &row.value) {
            Some(RowValue::Colour(text)) => text,
            Some(RowValue::Palette(entries)) => {
                let Some(entry) = entries
                    .iter()
                    .find(|entry| entry.name == field.palette_name())
                else {
                    continue;
                };
                &entry.hex
            }
            _ => continue,
        };
        let wanted = parse_colour(text).unwrap_or(Color::NONE);
        if block.0 != wanted {
            *block = wanted.into();
        }
    }
    for (slot, mut text) in &mut readouts {
        let Some(value) = rows.get(slot.0).map(|row| &row.value) else {
            continue;
        };
        let wanted = match value {
            RowValue::Fixed(text) | RowValue::Key(text) => text.clone(),
            // A PICKED choice reads in the button that opens its list, which
            // is a readout of the row like any other.
            RowValue::Choice { .. } => value.reading(),
            _ => continue,
        };
        if text.0 != wanted {
            text.0 = wanted;
        }
    }
    for (slot, mut state) in &mut flags {
        let Some(RowValue::Flag(on)) = rows.get(slot.0).map(|row| &row.value) else {
            continue;
        };
        // Written only on a real change: the checkbox reconciler restyles on
        // `Changed<ThemedCheckbox>`, so a write every frame would repaint every
        // flag in the panel every frame.
        let wanted = ThemedCheckbox(*on);
        if *state != wanted {
            *state = wanted;
        }
    }
    for (entity, slot, option, marked) in &choices {
        let wanted = match rows.get(slot.0).map(|row| &row.value) {
            Some(
                RowValue::Choice {
                    options, chosen, ..
                }
                | RowValue::Operand {
                    options, chosen, ..
                },
            ) => options
                .get(*chosen)
                .is_some_and(|name| *name == option.variant),
            // Every held name of a set is marked.
            Some(RowValue::Set { options, on, .. }) => options
                .iter()
                .position(|name| *name == option.variant)
                .and_then(|index| on.get(index).copied())
                .unwrap_or(false),
            _ => continue,
        };
        match (wanted, marked) {
            (true, false) => {
                commands.entity(entity).insert(Selected);
            }
            (false, true) => {
                commands.entity(entity).remove::<Selected>();
            }
            _ => {}
        }
    }
    for (entity, slot, option, marked) in &drivers {
        let Some(RowValue::Driver(driver)) = rows.get(slot.0).map(|row| &row.value) else {
            continue;
        };
        match (*driver == option.driver, marked) {
            (true, false) => {
                commands.entity(entity).insert(Selected);
            }
            (false, true) => {
                commands.entity(entity).remove::<Selected>();
            }
            _ => {}
        }
    }
}

/// Say WHY a box is red, in the slot the unit stands in.
///
/// Its own system rather than part of the repaint, because a refusal OUTLIVES
/// the edit that caused it: the box keeps the refused text until it is
/// corrected, and the reason has to keep with it.
pub(crate) fn paint_field_reasons(
    theme: Res<ActiveUiTheme>,
    refused: Query<(&InspectorSlot, &TextFieldError)>,
    mut units: Query<(
        &InspectorSlot,
        &InspectorUnit,
        Has<InspectorFault>,
        &mut Text,
        &mut TextColor,
    )>,
) {
    for (slot, unit, unresolved, mut text, mut colour) in &mut units {
        let reason = refused
            .iter()
            .find(|(refused, _)| refused.0 == slot.0)
            .map(|(_, error)| error.0.as_str());
        // A refusal FIRST: it is about what was just typed, and the reference
        // it names nothing is the state that was already there.
        let (wanted, tint) = match (reason, unresolved) {
            (Some(reason), _) => (reason, theme::semantic::THREAT),
            (None, true) => (UNRESOLVED, theme::semantic::THREAT),
            (None, false) => (unit.0, theme.color(UiColorType::TextSecondary)),
        };
        if text.0 != wanted {
            text.0 = wanted.to_string();
        }
        if colour.0 != tint {
            colour.0 = tint;
        }
    }
}

/// Mark the reference rows whose text names nothing the document holds.
///
/// Its own system, and not part of the repaint, because the answer changes
/// from OUTSIDE the panel: an object deleted on the stage makes a handler on
/// another node wrong without a row of it moving.
pub(crate) fn sync_reference_faults(
    mut commands: Commands,
    ids: DocumentIds,
    actions: Query<&ActionNode>,
    files: AssetIndex,
    project: Option<Res<ModProject>>,
    refs: Query<(&InspectorSlot, &InspectorRef, Option<&InspectorField>)>,
    boxes: Query<(&InspectorSlot, &TextFieldValue)>,
    units: Query<(Entity, &InspectorSlot, Has<InspectorFault>), With<InspectorUnit>>,
) {
    if refs.is_empty() {
        // The panel is on a node with no references at all, which is most of
        // them: nothing to name, so nothing to look up.
        for (entity, _, faulted) in &units {
            if faulted {
                commands.entity(entity).remove::<InspectorFault>();
            }
        }
        return;
    }
    let names = ids.names();
    for (entity, slot, faulted) in &units {
        let wrong = refs
            .iter()
            .find(|(row, ..)| row.0 == slot.0)
            .and_then(|(_, chip, field)| {
                let text = &boxes.iter().find(|(row, _)| row.0 == slot.0)?.1 .0;
                Some(match chip.offers {
                    Offers::Named(Names::Section) => {
                        let ship = field.and_then(|field| {
                            let action = actions.get(field.node).ok()?;
                            section_scope(action_config(&action.kind)?, field.path())
                        });
                        !names.resolves_in(Names::Section, text, ship.as_deref())
                    }
                    Offers::Named(named) => !names.resolves(named, text),
                    // A rig with nothing installed knows no file, and would
                    // otherwise mark every path on the panel wrong.
                    Offers::File(_) => !files.is_empty() && !files.resolves(text),
                    Offers::Content(catalog) => project.as_deref().is_some_and(|project| {
                        !text.is_empty()
                            && !content_ids(catalog.kind(), project, &files).contains(text)
                    }),
                })
            })
            .unwrap_or(false);
        match (wrong, faulted) {
            (true, false) => {
                commands.entity(entity).insert(InspectorFault);
            }
            (false, true) => {
                commands.entity(entity).remove::<InspectorFault>();
            }
            _ => {}
        }
    }
}

/// Light the border of the colour block the pointer is over.
///
/// The block IS the button that opens the picker, and a button that never
/// changes under the pointer reads as a readout. It cannot answer with its
/// background the way every other button does - that background is the value
/// it is showing - so the border is the whole of the affordance.
pub(crate) fn paint_swatch_hover(
    theme: Res<ActiveUiTheme>,
    mut swatches: Query<(&Hovered, &mut BorderColor), With<InspectorSwatch>>,
) {
    for (hovered, mut border) in &mut swatches {
        let wanted = if hovered.get() {
            theme.color(UiColorType::Text)
        } else {
            theme.color_alpha(UiColorType::Text, 0.4)
        };
        if border.top != wanted {
            border.set_all(wanted);
        }
    }
}

/// Where an edit lands on the node.
#[derive(SystemParam)]
pub(crate) struct EditTargets<'w, 's> {
    catalog: Option<Res<'w, GameSections>>,
    scenarios: Query<'w, 's, &'static mut ScenarioNode>,
    ships: Query<'w, 's, &'static mut ShipNode>,
    sections: Query<'w, 's, &'static mut SectionNode>,
    objects: Query<'w, 's, &'static mut ObjectNode>,
    events: Query<'w, 's, &'static mut EventNode>,
    filters: Query<'w, 's, &'static mut FilterNode>,
    actions: Query<'w, 's, &'static mut ActionNode>,
    steps: Query<'w, 's, &'static mut StepNode>,
    gates: Query<'w, 's, &'static mut GateNode>,
    expressions: Query<'w, 's, &'static mut ExpressionNode>,
    poses: Query<'w, 's, &'static mut Transform>,
    stale: MessageWriter<'w, ObjectBodyStale>,
    assets: Query<'w, 's, &'static mut AssetNode>,
    item_uses: Query<'w, 's, &'static mut ItemUseNode>,
    sockets: Query<'w, 's, &'static mut SocketNode>,
    socket_ids: Query<'w, 's, (&'static mut NodeId, &'static ChildOf), With<SocketNode>>,
}

/// Run `edit` against a component's innards WITHOUT marking it changed, and
/// mark it only where the edit took.
///
/// A refusal that marks the component anyway is a frame of work for everything
/// watching it - a transform propagation, a body rebuilt from a config that did
/// not move - and a held scrub can refuse once a frame for as long as it is
/// held.
fn if_it_took<T: Component<Mutability = Mutable>, R>(
    held: &mut Mut<T>,
    edit: impl FnOnce(&mut T) -> Result<R, String>,
) -> Result<R, String> {
    let took = edit(held.bypass_change_detection());
    if took.is_ok() {
        held.set_changed();
    }
    took
}

/// `text` as a palette holds a colour, `#rrggbb`, or why it cannot be one: a
/// theme's palette has no alpha.
fn palette_hex(text: &str) -> Result<String, String> {
    let text = text.trim();
    let digits = text.strip_prefix('#').unwrap_or(text);
    if digits.len() != 6 || !digits.chars().all(|digit| digit.is_ascii_hexdigit()) {
        return Err(format!(
            "{text} is not #rrggbb: a palette colour has no alpha"
        ));
    }
    Ok(format!("#{}", digits.to_ascii_lowercase()))
}

impl EditTargets<'_, '_> {
    /// Hand `edit` the value `field` points at.
    ///
    /// The ROUTING is here and the operation is the caller's, so typing a
    /// number and ticking a checkbox reach a section, an object and a pose the
    /// same way - including the copy-on-write a catalog-backed section needs.
    pub(crate) fn edit(
        &mut self,
        field: &InspectorField,
        edit: impl FnOnce(&mut dyn PartialReflect, &[PathStep], bool) -> Result<(), String>,
    ) -> Result<(), String> {
        match field.root {
            FieldRoot::Label => {
                if let Ok(mut ship) = self.ships.get_mut(field.node) {
                    return if_it_took(&mut ship, |ship| {
                        edit(&mut ship.name, &field.path, field.optional)
                    });
                }
                let mut object = self
                    .objects
                    .get_mut(field.node)
                    .map_err(|_| GRIP_GONE.to_string())?;
                if_it_took(&mut object, |object| {
                    edit(&mut object.name, &field.path, field.optional)
                })
            }
            FieldRoot::Pose => {
                let mut pose = self
                    .poses
                    .get_mut(field.node)
                    .map_err(|_| GRIP_GONE.to_string())?;
                // METERS on the way out, meters on the way back: a node's pose
                // is a Bevy transform, which counts world units, and every
                // number the panel shows is meters. The row crosses the seam
                // reading (`pose_rows`) and the edit crosses it writing, so
                // nothing between the two has to know the scale. A refusal
                // leaves the pose alone, which is why the translation is only
                // written once the edit took.
                if_it_took(&mut pose, |pose| {
                    let mut meters = Meters3::from_engine(pose.translation);
                    edit(&mut meters.0, &field.path, field.optional)?;
                    pose.translation = meters.to_engine();
                    Ok(())
                })
            }
            FieldRoot::Rotation => {
                let mut pose = self
                    .poses
                    .get_mut(field.node)
                    .map_err(|_| GRIP_GONE.to_string())?;
                // Degrees on the way out, degrees on the way back: the edit
                // never sees the quat. A refusal leaves the pose alone, which
                // is why the rotation is only rebuilt once the edit took.
                if_it_took(&mut pose, |pose| {
                    let mut degrees = rotation_degrees(pose);
                    edit(&mut degrees, &field.path, field.optional)?;
                    pose.rotation = rotation_from_degrees(degrees);
                    Ok(())
                })
            }
            // Handled before the routing: a kind is swapped on the node, not
            // written through a path. See [`on_inspector_choice`]. A rename and
            // a press are verbs, for the same reason. A list row writes a row at
            // a time through its own editor (`ui::list_field`).
            FieldRoot::Kind
            | FieldRoot::AssetId
            | FieldRoot::AssetPress(_)
            | FieldRoot::AssetList(_) => Err("not a field".to_string()),
            FieldRoot::Asset => {
                if let Ok(mut held) = self.item_uses.get_mut(field.node) {
                    return if_it_took(&mut held, |held| {
                        crate::inspect::edit_item_use(&mut held.0, &field.path, edit)
                    });
                }
                let mut asset = self.asset_of(field)?;
                if_it_took(&mut asset, |asset| {
                    let before = asset.0.clone();
                    let config = content_reflect_mut(&mut asset.0)
                        .ok_or_else(|| "not authored here".to_string())?;
                    edit(config, &field.path, field.optional)?;
                    // One field against another: the edit is taken back whole.
                    match form_fault(&asset.0) {
                        Some(fault) => {
                            asset.0 = before;
                            Err(fault)
                        }
                        None => Ok(()),
                    }
                })
            }
            FieldRoot::AssetKind => {
                let mut asset = self.asset_of(field)?;
                if_it_took(&mut asset, |asset| {
                    let config =
                        asset_kind_mut(&mut asset.0).ok_or_else(|| "not a section".to_string())?;
                    edit(config, &field.path, field.optional)
                })
            }
            FieldRoot::AssetText(kind) => {
                let mut asset = self.asset_of(field)?;
                if_it_took(&mut asset, |asset| {
                    let mut text = item_text(&asset.0, kind);
                    edit(&mut text, &field.path, field.optional)?;
                    set_item_text(&mut asset.0, kind, &text)
                })
            }
            FieldRoot::MeshPose => {
                let mut asset = self.asset_of(field)?;
                if_it_took(&mut asset, |asset| {
                    let AssetDraft::Section(config) = &mut asset.0 else {
                        return Err("not a section".to_string());
                    };
                    let held = mesh_pose_mut(&mut config.kind)
                        .ok_or_else(|| "a turret holds a mesh per joint".to_string())?;
                    let mut pose = MeshPose::of(*held);
                    edit(&mut pose, &field.path, field.optional)?;
                    *held = Some(pose.transform());
                    Ok(())
                })
            }
            FieldRoot::Socket => {
                let mut socket = self
                    .sockets
                    .get_mut(field.node)
                    .map_err(|_| GRIP_GONE.to_string())?;
                if_it_took(&mut socket, |socket| {
                    edit(socket.as_partial_reflect_mut(), &field.path, field.optional)
                })
            }
            FieldRoot::SocketId => {
                let (mut text, parent) = {
                    let (id, owner) = self
                        .socket_ids
                        .get(field.node)
                        .map_err(|_| GRIP_GONE.to_string())?;
                    (id.0.clone(), owner.parent())
                };
                edit(&mut text, &field.path, field.optional)?;
                let text = text.trim().to_string();
                if text.is_empty() {
                    return Err("a socket needs an id".to_string());
                }
                let clash = self
                    .socket_ids
                    .iter()
                    .any(|(id, owner)| owner.parent() == parent && id.0 == text);
                if clash {
                    return Err(format!("{text} is taken on this section"));
                }
                let (mut id, _) = self
                    .socket_ids
                    .get_mut(field.node)
                    .map_err(|_| GRIP_GONE.to_string())?;
                id.0 = text;
                Ok(())
            }
            FieldRoot::PaletteColour => {
                let name = field.palette_name();
                let color = UiColorType::from_name(name)
                    .ok_or_else(|| format!("{name} is not a palette colour"))?;
                let mut asset = self.asset_of(field)?;
                if_it_took(&mut asset, |asset| {
                    let AssetDraft::UiTheme(theme) = &mut asset.0 else {
                        return Err("not a UI theme".to_string());
                    };
                    let slot = theme.palette.slot_mut(color);
                    let mut text = slot.clone().unwrap_or_default();
                    edit(&mut text, &[], false)?;
                    // A colour the theme took from its parent becomes its own
                    // here: the unset field is set.
                    *slot = Some(palette_hex(&text)?);
                    Ok(())
                })
            }
            FieldRoot::Station => {
                let mut ship = self
                    .ships
                    .get_mut(field.node)
                    .map_err(|_| GRIP_GONE.to_string())?;
                // The flown ship is never a station: lowering routes it to the
                // player spawn, so a mark on it would be one the range never
                // reads. Refused while it is still a click, as a second
                // Player driver is.
                if ship.driver == ShipDriver::Player && !ship.station {
                    return Err(STATION_FLOWN.to_string());
                }
                if ship.prop {
                    return Err(PROP_MARKED.to_string());
                }
                if_it_took(&mut ship, |ship| {
                    edit(&mut ship.station, &field.path, field.optional)
                })
            }
            FieldRoot::Prop => {
                let mut ship = self
                    .ships
                    .get_mut(field.node)
                    .map_err(|_| GRIP_GONE.to_string())?;
                // The lint refuses a prop with a pilot, a side or a station's
                // sections. Refused here while it is still a click.
                if !ship.prop && (ship.driver != ShipDriver::Adrift || ship.station) {
                    return Err(PROP_FLOWN.to_string());
                }
                if_it_took(&mut ship, |ship| {
                    edit(&mut ship.prop, &field.path, field.optional)
                })
            }
            FieldRoot::Config => {
                if self.is_script(field.node) {
                    return self.edit_script(field, edit);
                }
                if let Ok(mut settings) = self.scenarios.get_mut(field.node) {
                    // The whole component IS the scenario's config, so it needs
                    // no root of its own: the document root is the one node
                    // whose fields are not inside a `kind`.
                    return if_it_took(&mut settings, |settings| {
                        edit(
                            settings.as_partial_reflect_mut(),
                            &field.path,
                            field.optional,
                        )
                    });
                }
                if let Ok(mut section) = self.sections.get_mut(field.node) {
                    let catalog = self.catalog.as_deref();
                    return if_it_took(&mut section, |section| {
                        edit_section(section, catalog, |config| {
                            edit(
                                section_config_mut(&mut config.kind),
                                &field.path,
                                field.optional,
                            )
                        })
                    });
                }
                let mut object = self
                    .objects
                    .get_mut(field.node)
                    .map_err(|_| GRIP_GONE.to_string())?;
                let took = if_it_took(&mut object, |object| {
                    let config = object_config_mut(&mut object.kind)
                        .ok_or_else(|| "not authored here".to_string())?;
                    edit(config, &field.path, field.optional)
                });
                // Only a config edit that TOOK, on a field the body is drawn
                // from, makes it stale. A name, a pose, a refusal and a rock's
                // seed all leave the mesh exactly as it was.
                if took.is_ok() && body_is_drawn_from(&object.kind, &field.path) {
                    self.stale.write(ObjectBodyStale(field.node));
                }
                took
            }
        }
    }

    /// The bench item `field` writes to.
    fn asset_of(&mut self, field: &InspectorField) -> Result<Mut<'_, AssetNode>, String> {
        self.assets
            .get_mut(field.node)
            .map_err(|_| GRIP_GONE.to_string())
    }

    /// Put the value `field` points at back to the one it INHERITS.
    ///
    /// Sections only: a patch is what a prototype REFERENCE carries, and
    /// nothing else in the document stands on one. The write itself is
    /// [`reset_field`], which writes the inherited value through the same
    /// [`edit_section`] every typed edit takes - so the patch field goes away
    /// instead of being set to what the part happens to say today.
    pub(crate) fn reset(&mut self, field: &InspectorField) -> Result<(), String> {
        let catalog = self.catalog.as_deref();
        let mut section = self
            .sections
            .get_mut(field.node)
            .map_err(|_| GRIP_GONE.to_string())?;
        if_it_took(&mut section, |section| {
            reset_field(section, catalog, &field.path)
        })
    }

    /// Whether `node` belongs to the script rather than to the world.
    fn is_script(&self, node: Entity) -> bool {
        self.events.contains(node)
            || self.filters.contains(node)
            || self.actions.contains(node)
            || self.steps.contains(node)
            || self.gates.contains(node)
            || self.expressions.contains(node)
    }

    /// Hand `edit` a SCRIPT node's config.
    ///
    /// Its own arm because the five kinds share nothing with the world's nodes:
    /// no pose to keep, no body to rebuild, and no catalog entry to copy before
    /// writing. A handler, a step and a gate ARE their config; a filter and an
    /// action carry one inside the kind they hold.
    fn edit_script(
        &mut self,
        field: &InspectorField,
        edit: impl FnOnce(&mut dyn PartialReflect, &[PathStep], bool) -> Result<(), String>,
    ) -> Result<(), String> {
        if let Ok(mut event) = self.events.get_mut(field.node) {
            return if_it_took(&mut event, |event| edit(event, &field.path, field.optional));
        }
        if let Ok(mut step) = self.steps.get_mut(field.node) {
            return if_it_took(&mut step, |step| edit(step, &field.path, field.optional));
        }
        if let Ok(mut gate) = self.gates.get_mut(field.node) {
            return if_it_took(&mut gate, |gate| edit(gate, &field.path, field.optional));
        }
        if let Ok(mut filter) = self.filters.get_mut(field.node) {
            return if_it_took(&mut filter, |filter| {
                let config = filter_config_mut(&mut filter.kind)
                    .ok_or_else(|| "nothing to author".to_string())?;
                edit(config, &field.path, field.optional)
            });
        }
        if let Ok(mut expression) = self.expressions.get_mut(field.node) {
            return if_it_took(&mut expression, |expression| {
                let config = expr_config_mut(&mut expression.kind)
                    .ok_or_else(|| "an operator holds its operands, not a value".to_string())?;
                edit(config, &field.path, field.optional)
            });
        }
        let mut action = self
            .actions
            .get_mut(field.node)
            .map_err(|_| GRIP_GONE.to_string())?;
        if_it_took(&mut action, |action| {
            let config = action_config_mut(&mut action.kind)
                .ok_or_else(|| "nothing to author".to_string())?;
            edit(config, &field.path, field.optional)
        })
    }
}

/// Commit a typed field to the document on Enter, or when the pointer leaves
/// it.
///
/// A refusal is written back ONTO THE FIELD as its error rather than logged:
/// the builder typed it, so the builder is who has to be told. The text stays
/// on screen so it can be corrected instead of retyped.
pub(crate) fn apply_inspector_edits(
    mut commands: Commands,
    mut submitted: MessageReader<TextFieldSubmitted>,
    fields: Query<&InspectorField>,
    mut targets: EditTargets,
    mut says: EditorSays,
) {
    for TextFieldSubmitted { entity, value } in submitted.read() {
        let Ok(field) = fields.get(*entity) else {
            continue;
        };
        // An id is a rename across the mod, which a verb does.
        if field.root == FieldRoot::AssetId {
            let typed = value.clone();
            commands.queue(move |world: &mut World| rename_open_asset(world, &typed));
            continue;
        }
        let written = targets.edit(field, |root, path, optional| {
            write_field(root, path, optional, value)
        });
        match written {
            Ok(()) => {
                commands.entity(*entity).remove::<TextFieldError>();
                commit_edit(&mut commands, field.edit_label());
            }
            Err(reason) => {
                // On the status line as well as beside the box: the box can
                // sit in a pop-up the next press closes.
                let label = field.edit_label();
                let named = label.strip_prefix("Edit ").unwrap_or(&label);
                says.refuse(format!("{named} refused: {reason}"));
                commands.entity(*entity).insert(TextFieldError(reason));
            }
        }
    }
}

/// Begin a scrub from a clean slate.
///
/// The pixels a previous drag left over, and a warp whose echo its release beat
/// out, both belong to that drag. Either one carried into this drag moves the
/// number before the pointer has.
pub(crate) fn on_inspector_drag_start(
    drag: On<PointerDragStart>,
    mut grips: Query<&mut InspectorDrag>,
) {
    let Ok(mut grip) = grips.get_mut(drag.entity) else {
        return;
    };
    grip.residual = 0.0;
    grip.warped = 0.0;
}

/// Scrub a number by dragging its name.
///
/// Continuous: every frame of the drag moves the value by that frame's pixels,
/// so the number under the pointer is the number the document holds - there is
/// no committed-on-release state to lose.
///
/// One pixel is one step of the ROW's rule, and the same rule then says where
/// the step lands. Reading the rule twice is what stalled this grip: the second
/// read only had the path of one vector component to go on, and `x` matches no
/// declaration, so a 0.05 field snapped to a 0.1 grid and came straight back.
///
/// A refusal is SAID rather than written onto a box: the grip is the row's
/// name, and a name has nowhere to wear an error.
pub(crate) fn on_inspector_drag(
    drag: On<PointerDrag>,
    mut commands: Commands,
    mut grips: Query<(&InspectorField, &mut InspectorDrag)>,
    mut windows: Query<&mut Window, With<PrimaryWindow>>,
    refused: Query<(Entity, &InspectorField), With<TextFieldError>>,
    mut targets: EditTargets,
    mut says: EditorSays,
) {
    if drag.button != PointerButton::Primary {
        return;
    }
    let Ok((field, mut grip)) = grips.get_mut(drag.entity) else {
        return;
    };
    let travel = grip.residual + drag.delta.x - grip.warped;
    grip.residual = travel.fract();
    grip.warped = match windows.single_mut() {
        Ok(mut window) => wrapped(&mut window, drag.pointer.position, drag.delta.x),
        Err(_) => 0.0,
    };
    let steps = f64::from(travel.trunc());
    if steps == 0.0 {
        return;
    }
    let rule = grip.rule;
    let moved = targets.edit(field, |root, path, optional| {
        nudge_field(root, path, optional, rule, steps)
    });
    if let Err(reason) = moved {
        says.flag(reason);
        return;
    }
    // A box left in the refused state is held out of the repaint, so the number
    // it is showing would stand while the scrub moved the document underneath
    // it. The scrub is the correction; the refusal it corrects goes with it.
    for (box_entity, _) in refused.iter().filter(|(_, held)| *held == field) {
        commands.entity(box_entity).remove::<TextFieldError>();
    }
}

/// A scrub is one edit however far it travelled, so it commits on release.
pub(crate) fn on_inspector_drag_end(
    drag: On<PointerDragEnd>,
    mut commands: Commands,
    grips: Query<&InspectorField, With<InspectorDrag>>,
) {
    if drag.button != PointerButton::Primary {
        return;
    }
    if let Ok(field) = grips.get(drag.entity) {
        commit_edit(&mut commands, field.edit_label());
    }
}

/// Put the pointer back on the far side of the window when a scrub reaches an
/// edge, and answer how far that moved it.
///
/// A drag that runs out of screen is a drag that stops, and a step of 0.05 runs
/// out of screen long before an ordinary coordinate is where it should be.
///
/// Only a drag travelling INTO the edge wraps. Sitting on the edge and easing
/// back the other way is the gesture that corrects an overshoot, and teleporting
/// it across the window would be the last thing it wants.
fn wrapped(window: &mut Window, at: Vec2, travel: f32) -> f32 {
    let width = window.width();
    if width < WRAP_EDGE * 4.0 {
        return 0.0;
    }
    let landing = if at.x <= WRAP_EDGE && travel < 0.0 {
        width - WRAP_EDGE * 2.0
    } else if at.x >= width - WRAP_EDGE && travel > 0.0 {
        WRAP_EDGE * 2.0
    } else {
        return 0.0;
    };
    window.set_cursor_position(Some(Vec2::new(landing, at.y)));
    landing - at.x
}

/// Why the Station mark is refused on the ship the player flies.
pub(crate) const STATION_FLOWN: &str = "the ship you fly cannot be a station - set it to AI first";

/// Why the Player driver is refused on a ship marked as a station.
pub(crate) const STATION_UNFLOWN: &str = "a station is not flown - clear Station first";

/// Why the Prop mark is refused on a flown hull or a station.
pub(crate) const PROP_FLOWN: &str =
    "a prop is an object nobody flies - set the driver to None and clear Station first";

/// Why a pilot or the Station mark is refused on a prop.
pub(crate) const PROP_MARKED: &str = "this hull is a prop - clear Prop first";

/// Flip a `bool` field.
pub(crate) fn on_inspector_flag(
    activate: On<Activate>,
    mut commands: Commands,
    boxes: Query<&InspectorField, With<InspectorFlag>>,
    mut targets: EditTargets,
    mut says: EditorSays,
) {
    let Ok(field) = boxes.get(activate.entity) else {
        return;
    };
    let flipped = targets.edit(field, |root, path, _| {
        toggle_field(root, path)
            .map(|_| ())
            .ok_or_else(|| "not a flag".to_string())
    });
    match flipped {
        Ok(()) => {
            commit_edit(&mut commands, field.edit_label());
            says.accept();
        }
        Err(reason) => says.refuse(reason),
    }
}

/// Do what a bench button says.
pub(crate) fn on_inspector_press(
    activate: On<Activate>,
    mut commands: Commands,
    fields: Query<&InspectorField>,
    mut request: ResMut<FileWindowRequest>,
    mut says: EditorSays,
) {
    let Ok(field) = fields.get(activate.entity) else {
        return;
    };
    match field.root {
        FieldRoot::AssetPress(AssetPressType::ImportMesh) => {
            request.0 = Some(FileWindowKind::PickPath(PathPurposeType::Mesh));
            says.accept();
        }
        FieldRoot::AssetPress(AssetPressType::AddSocket) => {
            commands.queue(|world: &mut World| pressed(world, add_socket));
        }
        _ => {}
    }
}

/// Put an overridden field back to the value its prototype says.
///
/// The chip only exists on a row that HAS something to inherit, so a refusal
/// here is a document that changed under the panel - a catalog entry an
/// overlay dropped - and it is said out loud rather than swallowed.
pub(crate) fn on_inspector_reset(
    activate: On<Activate>,
    mut commands: Commands,
    chips: Query<&InspectorField, With<InspectorReset>>,
    mut targets: EditTargets,
    mut says: EditorSays,
) {
    let Ok(field) = chips.get(activate.entity) else {
        return;
    };
    match targets.reset(field) {
        Ok(()) => {
            commit_edit(&mut commands, field.edit_label());
            says.accept();
        }
        Err(reason) => says.refuse(reason),
    }
}

/// One mark per option, only `chosen` set: a single choice's marks.
fn one_marked(count: usize, chosen: usize) -> Vec<bool> {
    (0..count).map(|index| index == chosen).collect()
}

/// The button that drops one entry of a walked list.
#[derive(Component)]
pub(crate) struct InspectorRemove;

/// One add button of a walked list: what the new entry starts as.
#[derive(Component, Clone)]
pub(crate) struct InspectorAppend {
    option: String,
}

/// One add button: `+ Add` for a list of one shape, `+ <variant>` otherwise.
fn spawn_append_button(
    parent: &mut RelatedSpawnerCommands<ChildOf>,
    label: &str,
    field: &InspectorField,
    option: &str,
) {
    let word = if option == ADD {
        ADD.to_string()
    } else {
        format!("+ {option}")
    };
    parent.spawn((
        Name::new(format!("Inspector Add {label} {option}")),
        InspectorAppend {
            option: option.to_string(),
        },
        field.clone(),
        button(ButtonSpec::control(word).ghost()),
        ButtonCueType::Owned,
        observe(on_inspector_append),
    ));
}

/// The foot of a list whose entries start as one of several variants: its
/// name over a wrapping bar of add buttons.
fn spawn_append_row(
    list: &mut RelatedSpawnerCommands<ChildOf>,
    row: &InspectorRow,
    field: &InspectorField,
    options: &[String],
    step: f32,
) {
    list.spawn((
        Name::new(format!("Inspector Row {}", row.label)),
        row_hint(row),
        Node {
            width: percent(100),
            flex_direction: FlexDirection::Column,
            padding: UiRect::left(px(step)),
            margin: UiRect::bottom(px(BLOCK_TAIL)),
            row_gap: px(density::GAP_S),
            ..default()
        },
    ))
    .with_children(|block| {
        block.spawn((
            UiText,
            Text::new(format!("Add to {}", row.label)),
            TextLayout {
                linebreak: LineBreak::NoWrap,
                ..default()
            },
            TextFont {
                font_size: FontSize::Px(11.0),
                ..default()
            },
            TextColor(Color::NONE),
            ThemedText::new(label_colour(row)),
        ));
        block
            .spawn(Node {
                width: percent(100),
                flex_direction: FlexDirection::Row,
                flex_wrap: FlexWrap::Wrap,
                column_gap: px(density::GAP_S),
                row_gap: px(density::GAP_S),
                ..default()
            })
            .with_children(|bar| {
                for option in options {
                    spawn_append_button(bar, &row.label, field, option);
                }
            });
    });
}

/// Add the entry this button names to the end of its list.
pub(crate) fn on_inspector_append(
    activate: On<Activate>,
    mut commands: Commands,
    buttons: Query<(&InspectorField, &InspectorAppend)>,
    mut targets: EditTargets,
    mut says: EditorSays,
) {
    let Ok((field, append)) = buttons.get(activate.entity) else {
        return;
    };
    match targets.edit(field, |root, path, _| {
        append_item(root, path, &append.option)
    }) {
        Ok(()) => {
            commit_edit(&mut commands, field.edit_label());
            says.accept();
        }
        Err(reason) => says.refuse(reason),
    }
}

/// Drop the entry this button heads.
pub(crate) fn on_inspector_remove(
    activate: On<Activate>,
    mut commands: Commands,
    buttons: Query<&InspectorField, With<InspectorRemove>>,
    mut targets: EditTargets,
    mut says: EditorSays,
) {
    let Ok(field) = buttons.get(activate.entity) else {
        return;
    };
    match targets.edit(field, |root, path, _| remove_item(root, path)) {
        Ok(()) => {
            commit_edit(&mut commands, field.edit_label());
            says.accept();
        }
        Err(reason) => says.refuse(reason),
    }
}

/// Switch a unit-enum field to the variant this segment names.
///
/// Its own entry point rather than a `write_field` of the variant name: the
/// value is not parsed out of text, it is one of a set the row already knows.
pub(crate) fn on_inspector_choice(
    activate: On<Activate>,
    mut commands: Commands,
    options: Query<(&InspectorField, &InspectorChoice)>,
    mut targets: EditTargets,
    mut says: EditorSays,
) {
    let Ok((field, option)) = options.get(activate.entity) else {
        return;
    };
    apply_choice(
        &mut commands,
        field,
        &option.variant,
        &mut targets,
        &mut says,
    );
}

/// Put `variant` into the field a choice row writes.
///
/// ONE place, because a choice is drawn two ways - a bar of options in the row,
/// and a picker window for a vocabulary too long to be one - and both have to
/// land the same edit.
pub(crate) fn apply_choice(
    commands: &mut Commands,
    field: &InspectorField,
    variant: &str,
    targets: &mut EditTargets,
    says: &mut EditorSays,
) {
    // The KIND row is not a field of anything: it replaces the config the rest
    // of the panel is walked from, so it is a swap on the node rather than a
    // write through a path.
    if field.root == FieldRoot::Kind {
        let (node, kind) = (field.node, variant.to_string());
        commands.queue(move |world: &mut World| retype_script_node(world, node, &kind));
        commit_edit(commands, field.edit_label());
        says.accept();
        return;
    }
    let chosen = targets.edit(field, |root, path, _| choose_field(root, path, variant));
    match chosen {
        Ok(()) => {
            commit_edit(commands, field.edit_label());
            says.accept();
        }
        Err(reason) => says.refuse(reason),
    }
}

/// Switch a well-target field to the state this segment names.
///
/// The segment already chosen writes nothing: pressing `Authored` again would
/// otherwise clear the id the builder typed.
pub(crate) fn on_inspector_well_target(
    activate: On<Activate>,
    mut commands: Commands,
    options: Query<(&InspectorField, &InspectorWellTarget, Has<Selected>)>,
    mut targets: EditTargets,
    mut says: EditorSays,
) {
    let Ok((field, option, chosen)) = options.get(activate.entity) else {
        return;
    };
    if chosen {
        says.accept();
        return;
    }
    let target = option.0.clone();
    let set = targets.edit(field, |root, path, optional| {
        set_well_target(root, path, optional, target)
    });
    match set {
        Ok(()) => {
            commit_edit(&mut commands, field.edit_label());
            says.accept();
        }
        Err(reason) => says.refuse(reason),
    }
}

/// Hand a ship to the player, to the AI, or to nobody.
///
/// The side goes with the controls. A hull taken off the player and given to a
/// pilot has to land somewhere, and the engine's answer for an unstated AI
/// allegiance is ENEMY - so a derelict flipped to AI would open fire. See
/// [`default_allegiance`].
pub(crate) fn on_inspector_driver(
    activate: On<Activate>,
    mut commands: Commands,
    options: Query<&InspectorDriver>,
    mut ships: Query<(Entity, &mut ShipNode, &NodeId)>,
    mut says: EditorSays,
) {
    let Ok(option) = options.get(activate.entity) else {
        return;
    };
    // One ship flies. Lowering keeps the LAST Player ship it reads and routes
    // the rest to the standing fleet, so a second one is a ship the document
    // quietly loses on the next save - refuse it while it is still a click.
    if option.driver == ShipDriver::Player {
        let flown = ships
            .iter()
            .find(|(entity, ship, _)| *entity != option.ship && ship.driver == ShipDriver::Player)
            .map(|(_, ship, id)| super::tree_text(&ship.name, &id.0).0);
        if let Some(name) = flown {
            says.refuse(format!("{name} already flies - set it to AI first"));
            return;
        }
    }
    let Ok((_, mut ship, _)) = ships.get_mut(option.ship) else {
        return;
    };
    if option.driver == ShipDriver::Player && ship.station {
        says.refuse(STATION_UNFLOWN);
        return;
    }
    if option.driver != ShipDriver::Adrift && ship.prop {
        says.refuse(PROP_MARKED);
        return;
    }
    if ship.driver != option.driver {
        ship.driver = option.driver;
        ship.allegiance = default_allegiance(option.driver);
        commit_edit(&mut commands, "Edit Driver");
    }
    says.accept();
}
