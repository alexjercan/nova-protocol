//! The hover hints: a node that carries a [`Tooltip`] shows its text, a node
//! that carries a [`TooltipCard`] shows an item's facts, and a node that
//! carries a [`TooltipSheet`] shows a titled note or calculation, in a panel
//! while the pointer is over it. Every hint wears the [`tooltip_frame`], an
//! editor hint panel included. An [`EllipsisTooltip`] text gives its cell the
//! whole text as a hint while the text is cut.
//!
//! A panel hangs under its node, a text from the node's left edge and a card
//! at its right end. Where that side leaves the screen it takes the other
//! one, above the node or from its other edge; where neither fits it moves
//! onto the screen, over its node if it must.
//!
//! The panel is a child of the node, so it renders through the same UI camera
//! as the node, a NOVA OS image included. [`OverrideClip`] keeps a scrolling
//! ancestor from cutting it off, and [`TOOLTIP_Z`] puts it over the node's
//! later siblings.

use bevy::{
    math::Affine2,
    picking::hover::Hovered,
    platform::collections::HashSet,
    prelude::*,
    ui::{ComputedUiRenderTargetInfo, OverrideClip, UiGlobalTransform},
};

use super::{
    divider,
    metrics::{GAP, GAP_S},
    recipe_plan, section_heading, spawn_figure_note, spawn_item_head, text, text_toned,
    value_unit_toned, FigureNote, ItemHeadSpec, RecipePlanColumns, RecipePlanStep, TextRole,
    ThemedRadius, ThemedRoleBorder, UiPaintType, TABLE_ICON_PX,
};
use crate::{
    layer::TOOLTIP_Z,
    screen::EllipsisText,
    theme::{ActiveUiTheme, UiColorType, BORDER_W},
};

/// The hover hint of a node. An empty text shows no panel, so a caller keeps
/// the component and writes the text only when there is something to say.
#[derive(Component, Clone, Debug, Default, PartialEq, Eq)]
#[require(Hovered)]
pub struct Tooltip(pub String);

/// The item card a node shows while hovered: what the item is, the same for
/// one item wherever it lists, then a block for each thing the node knows
/// about it.
#[derive(Component, Clone, Debug, PartialEq)]
#[require(Hovered)]
pub struct TooltipCard {
    /// The item, as its detail shows it, with no place.
    pub item: ItemHeadSpec,
    /// Original batches, directly below the description.
    pub recipes: Vec<RecipePlanStep>,
    /// Context outside the item presentation, such as a market quote.
    pub blocks: Vec<TooltipBlock>,
}

/// Context below the item presentation, such as a market quote.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TooltipBlock {
    /// The heading.
    pub title: String,
    /// The figures at the heading's right end, such as `x8` and `128 kg`.
    pub figures: Vec<String>,
    /// The rows under the heading.
    pub rows: Vec<TooltipRow>,
}

/// A titled hover over a label or a figure: what it means and, for a
/// computed figure, the rows it comes from and the result under a rule. An
/// empty title shows no panel, so a caller keeps the component.
#[derive(Component, Clone, Debug, Default, PartialEq)]
#[require(Hovered)]
pub struct TooltipSheet {
    /// The heading, such as `Total time`.
    pub title: String,
    /// The sentence under the heading; empty for none.
    pub about: String,
    /// The inputs of the figure, in the order they apply.
    pub rows: Vec<TooltipRow>,
    /// The result under a rule: the formula as the label, the figure as the
    /// value.
    pub total: Option<TooltipRow>,
}

impl TooltipSheet {
    /// A heading and its sentence, with no figures.
    pub fn note(title: impl Into<String>, about: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            about: about.into(),
            ..default()
        }
    }
}

/// Marks an [`EllipsisText`] whose parent cell hovers the whole text while
/// the text is cut. Give the cell a [`Tooltip`]; [`sync_ellipsis_tooltips`]
/// writes it, empty while the whole text shows.
#[derive(Component, Clone, Copy, Debug, Default)]
pub struct EllipsisTooltip;

/// One row of a [`TooltipBlock`] or a [`TooltipSheet`]: a label, its value
/// and a note.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TooltipRow {
    /// What the value is.
    pub label: String,
    /// The value.
    pub value: String,
    /// The dim words after the value, such as `cr, fees 2`; empty for none.
    pub unit: String,
    /// The small note after the value, such as a quote's `(16 cr −28%)`;
    /// empty for none.
    pub note: FigureNote,
    /// The value's ink in place of the value ink: [`UiColorType::Danger`]
    /// for a figure the player cannot cover, [`UiColorType::Nominal`] for a
    /// bonus. `None` for the value ink.
    pub tone: Option<UiColorType>,
}

impl TooltipRow {
    /// A label and its value, in the value ink.
    pub fn new(label: impl Into<String>, value: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            value: value.into(),
            ..default()
        }
    }

    /// The row with its value in `tone`.
    #[must_use]
    pub fn toned(mut self, tone: UiColorType) -> Self {
        self.tone = Some(tone);
        self
    }
}

/// The panel a [`Tooltip`], a [`TooltipCard`] or a [`TooltipSheet`] node
/// spawns as its child.
#[derive(Component)]
pub struct TooltipPanel;

/// The end of its node a panel hangs from while it fits there.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum TooltipEdgeType {
    /// The panel's left edge on the node's: a text hint.
    Left,
    /// The panel's right edge on the node's: a card, so a list's names stay
    /// readable under it.
    Right,
}

/// Marks a hint panel, which [`reconcile_tooltip_frames`] paints.
#[derive(Component)]
pub struct TooltipFrame;

/// The frame of every hint: opaque, so nothing under it reads through, and
/// edged in a label's ink, so it stands off the panel it lies on. The panel's
/// own `Node` sets its padding and its border width.
pub fn tooltip_frame() -> impl Bundle {
    (
        TooltipFrame,
        BackgroundColor(Color::NONE),
        BorderColor::all(Color::NONE),
        ThemedRadius::control(),
    )
}

/// Paint hint frames on a theme change and on spawn: the raised surface, the
/// secondary ink and the panel's shadow.
pub(super) fn reconcile_tooltip_frames(
    theme: Res<ActiveUiTheme>,
    mut commands: Commands,
    mut q: Query<(Entity, &mut BackgroundColor, &mut BorderColor), With<TooltipFrame>>,
    added: Query<Entity, Added<TooltipFrame>>,
) {
    let restyle_all = theme.is_changed();
    let just_added: HashSet<Entity> = added.iter().collect();
    if !restyle_all && just_added.is_empty() {
        return;
    }
    for (entity, mut fill, mut border) in &mut q {
        if !restyle_all && !just_added.contains(&entity) {
            continue;
        }
        fill.0 = theme.color_alpha(UiColorType::SurfaceRaised, 1.0);
        border.set_all(theme.color(UiColorType::TextSecondary));
        // `try_*`: the panel can be despawned the frame this is queued.
        match &theme.panel().shadow {
            Some(shadow) => {
                commands.entity(entity).try_insert(shadow.clone());
            }
            None => {
                commands.entity(entity).try_remove::<BoxShadow>();
            }
        }
    }
}

/// The gap between the node and its panel.
const TOOLTIP_GAP: f32 = 4.0;

/// The widest text hint, and a card. Set, never auto, because an absolute
/// child takes its node's width as the space to wrap in, and a button is
/// narrower than its reason. A shorter text gets a narrower panel
/// ([`tooltip_width`]).
const TOOLTIP_W: f32 = 240.0;

/// A card with a recipe: the recipe's well is as wide as in a detail panel.
const TOOLTIP_RECIPE_W: f32 = 352.0;

/// The narrowest and the widest [`TooltipSheet`]. Between them a sheet takes
/// its longest line ([`sheet_width`]).
const SHEET_MIN_W: f32 = 190.0;
const SHEET_MAX_W: f32 = 352.0;

/// The longest sentence line of a sheet, in chars: a longer `about` wraps.
const SHEET_ABOUT_CHARS: usize = 40;

/// The panel's padding, each side: one spacing for every hint.
const TOOLTIP_PAD: Vec2 = Vec2::new(8.0, 6.0);

/// Horizontal padding plus border of the panel, both sides, in logical px.
const TOOLTIP_CHROME_W: f32 = 2.0 * (TOOLTIP_PAD.x + BORDER_W);

/// Advance of the 12 px panel text, in logical px. The UI font is monospace
/// (Iosevka Term), so a text's width is its length.
const TOOLTIP_ADVANCE: f32 = 6.0;

/// A hidden panel, `width` wide, for a node's child.
fn tooltip_panel(edge: TooltipEdgeType, width: f32) -> impl Bundle {
    (
        Name::new("Tooltip"),
        TooltipPanel,
        edge,
        GlobalZIndex(TOOLTIP_Z),
        OverrideClip,
        // A panel that took the hover would take it from its own node.
        Pickable::IGNORE,
        Node {
            display: Display::None,
            position_type: PositionType::Absolute,
            flex_direction: FlexDirection::Column,
            top: Val::Px(0.0),
            left: Val::Px(0.0),
            width: Val::Px(width),
            padding: UiRect::axes(Val::Px(TOOLTIP_PAD.x), Val::Px(TOOLTIP_PAD.y)),
            border: UiRect::all(Val::Px(BORDER_W)),
            ..default()
        },
        tooltip_frame(),
    )
}

/// Give a new [`Tooltip`] node its hidden panel.
pub(super) fn spawn_tooltip_panel(add: On<Add<Tooltip>>, mut commands: Commands) {
    commands.entity(add.entity).with_child((
        tooltip_panel(TooltipEdgeType::Left, TOOLTIP_W),
        children![(text("", TextRole::Body), Pickable::IGNORE)],
    ));
}

/// Give a new [`TooltipCard`] node its hidden panel. The card's parts spawn
/// when it shows.
pub(super) fn spawn_card_panel(add: On<Add<TooltipCard>>, mut commands: Commands) {
    commands
        .entity(add.entity)
        .with_child(tooltip_panel(TooltipEdgeType::Right, TOOLTIP_W));
}

/// Give a new [`TooltipSheet`] node its hidden panel. The sheet's parts
/// spawn when it shows.
pub(super) fn spawn_sheet_panel(add: On<Add<TooltipSheet>>, mut commands: Commands) {
    commands
        .entity(add.entity)
        .with_child(tooltip_panel(TooltipEdgeType::Left, SHEET_MIN_W));
}

/// The panel width a `sheet` needs, in logical px: its longest line and one
/// spare char between [`SHEET_MIN_W`] and [`SHEET_MAX_W`]. The rows share
/// one grid ([`card_rows`]), so their line is the widest label, the widest
/// value with its unit and the widest note, each [`GAP`] apart; the total
/// stands in a grid of its own. The sentence wraps past
/// [`SHEET_ABOUT_CHARS`].
fn sheet_width(sheet: &TooltipSheet) -> f32 {
    let cells = |row: &TooltipRow| {
        let unit = if row.unit.is_empty() {
            0
        } else {
            row.unit.chars().count() + 1
        };
        let note = if row.note.is_empty() {
            0
        } else {
            row.note.text().chars().count() + 2
        };
        (
            row.label.chars().count(),
            row.value.chars().count() + unit,
            note,
        )
    };
    let grid = |rows: &[TooltipRow]| {
        let (label, value, note) = rows.iter().map(cells).fold((0, 0, 0), |most, row| {
            (most.0.max(row.0), most.1.max(row.1), most.2.max(row.2))
        });
        label + value + note + 2
    };
    let longest = [
        grid(&sheet.rows),
        sheet
            .total
            .as_ref()
            .map_or(0, |total| grid(std::slice::from_ref(total))),
        sheet.title.chars().count(),
        sheet.about.chars().count().min(SHEET_ABOUT_CHARS),
    ]
    .into_iter()
    .max()
    .unwrap_or(0) as f32;
    ((longest + 1.0) * TOOLTIP_ADVANCE + TOOLTIP_CHROME_W).clamp(SHEET_MIN_W, SHEET_MAX_W)
}

/// The panel width a `text` needs, in logical px: its longest line and one
/// spare char, up to [`TOOLTIP_W`], so a short hint such as a price does not
/// sit in a wide empty panel. The UI font is monospace, so the width is
/// exact, and the spare char keeps a rounding error from wrapping it.
fn tooltip_width(text: &str) -> f32 {
    let longest = text
        .lines()
        .map(|line| line.chars().count())
        .max()
        .unwrap_or(0) as f32;
    ((longest + 1.0) * TOOLTIP_ADVANCE + TOOLTIP_CHROME_W).min(TOOLTIP_W)
}

/// Show each text hint while its node is hovered and its text is not empty,
/// and keep the panel's text and width equal to the node's [`Tooltip`].
pub(super) fn sync_tooltips(
    q_owner: Query<(&Tooltip, &Hovered, &Children)>,
    mut q_panel: Query<(&mut Node, &Children), With<TooltipPanel>>,
    mut q_text: Query<&mut Text>,
) {
    for (tooltip, hovered, children) in &q_owner {
        let Some(panel) = children.iter().find(|child| q_panel.contains(*child)) else {
            continue;
        };
        let Ok((mut node, lines)) = q_panel.get_mut(panel) else {
            continue;
        };
        let display = if hovered.get() && !tooltip.0.is_empty() {
            Display::Flex
        } else {
            Display::None
        };
        if node.display != display {
            node.display = display;
        }
        let width = Val::Px(tooltip_width(&tooltip.0));
        if node.width != width {
            node.width = width;
        }
        for line in lines.iter() {
            if let Ok(mut text) = q_text.get_mut(line) {
                if text.0 != tooltip.0 {
                    text.0.clone_from(&tooltip.0);
                }
            }
        }
    }
}

/// Replace what `panel` holds with `parts`, which let the pointer through.
///
/// Does nothing for a panel that is gone: the page that owns it can close in
/// this same frame.
fn refill(
    commands: &mut Commands,
    panel: Entity,
    parts: impl FnOnce(&mut ChildSpawnerCommands) + Send + 'static,
) {
    commands
        .entity(panel)
        .queue_silenced(move |mut panel: EntityWorldMut| {
            let id = panel.id();
            panel.world_scope(|world| {
                world
                    .commands()
                    .entity(id)
                    .despawn_children()
                    .with_children(parts)
                    .insert_recursive::<Children>(Pickable::IGNORE);
                world.flush();
            });
        });
}

/// Show each card while its node is hovered: spawn its parts when it shows
/// and when the card changes, and drop them when the pointer leaves.
pub(super) fn sync_tooltip_cards(
    mut commands: Commands,
    q_owner: Query<(Ref<TooltipCard>, &Hovered, &Children)>,
    mut q_panel: Query<&mut Node, With<TooltipPanel>>,
) {
    for (card, hovered, children) in &q_owner {
        let Some(panel) = children.iter().find(|child| q_panel.contains(*child)) else {
            continue;
        };
        let Ok(mut node) = q_panel.get_mut(panel) else {
            continue;
        };
        let shown = node.display == Display::Flex;
        if hovered.get() {
            if shown && !card.is_changed() {
                continue;
            }
            node.display = Display::Flex;
            let recipe = !card.recipes.is_empty();
            node.width = Val::Px(if recipe { TOOLTIP_RECIPE_W } else { TOOLTIP_W });
            let card = TooltipCard::clone(&card);
            refill(&mut commands, panel, move |parts| spawn_card(parts, &card));
        } else if shown {
            node.display = Display::None;
            refill(&mut commands, panel, |_| {});
        }
    }
}

/// Show each sheet while its node is hovered and its title is not empty:
/// spawn its parts when it shows and when the sheet changes, and drop them
/// when the pointer leaves.
pub(super) fn sync_tooltip_sheets(
    mut commands: Commands,
    q_owner: Query<(Ref<TooltipSheet>, &Hovered, &Children)>,
    mut q_panel: Query<&mut Node, With<TooltipPanel>>,
) {
    for (sheet, hovered, children) in &q_owner {
        let Some(panel) = children.iter().find(|child| q_panel.contains(*child)) else {
            continue;
        };
        let Ok(mut node) = q_panel.get_mut(panel) else {
            continue;
        };
        let shown = node.display == Display::Flex;
        if hovered.get() && !sheet.title.is_empty() {
            if shown && !sheet.is_changed() {
                continue;
            }
            node.display = Display::Flex;
            node.width = Val::Px(sheet_width(&sheet));
            let sheet = TooltipSheet::clone(&sheet);
            refill(&mut commands, panel, move |parts| {
                spawn_sheet(parts, &sheet)
            });
        } else if shown {
            node.display = Display::None;
            refill(&mut commands, panel, |_| {});
        }
    }
}

/// Spawn a sheet: its title, its sentence, its rows and its total under a
/// rule.
fn spawn_sheet(panel: &mut ChildSpawnerCommands, sheet: &TooltipSheet) {
    panel
        .spawn(Node {
            flex_direction: FlexDirection::Column,
            row_gap: px(GAP_S),
            ..default()
        })
        .with_children(|parts| {
            parts.spawn((
                text(&sheet.title, TextRole::Value),
                TextLayout::new(Justify::Left, LineBreak::WordBoundary),
            ));
            if !sheet.about.is_empty() {
                parts.spawn((
                    text(&sheet.about, TextRole::Label),
                    TextLayout::new(Justify::Left, LineBreak::WordBoundary),
                ));
            }
            if !sheet.rows.is_empty() {
                parts.spawn(card_rows()).with_children(|grid| {
                    for row in &sheet.rows {
                        spawn_card_row(grid, row);
                    }
                });
            }
            if let Some(total) = &sheet.total {
                parts.spawn(divider());
                parts.spawn(card_rows()).with_children(|grid| {
                    spawn_card_row(grid, total);
                });
            }
        });
}

/// The grid of label, value and note rows a card block and a sheet share.
fn card_rows() -> Node {
    Node {
        display: Display::Grid,
        grid_template_columns: vec![GridTrack::flex(1.0), GridTrack::auto(), GridTrack::auto()],
        align_items: AlignItems::Center,
        row_gap: px(2),
        ..default()
    }
}

/// Keep the hint of each [`EllipsisTooltip`] text's cell on the whole text
/// while the text is cut, and empty while it shows whole.
pub(super) fn sync_ellipsis_tooltips(
    q_text: Query<(&EllipsisText, &Text, &ChildOf), With<EllipsisTooltip>>,
    mut q_cell: Query<&mut Tooltip>,
) {
    for (full, shown, child_of) in &q_text {
        let Ok(mut tip) = q_cell.get_mut(child_of.parent()) else {
            continue;
        };
        let wanted = if shown.0 == full.0 {
            ""
        } else {
            full.0.as_str()
        };
        if tip.0 != wanted {
            tip.0 = wanted.to_string();
        }
    }
}

/// Draw the same item presentation in a detail or in a hover, its recipe in
/// `columns`. The optional `recipe_name` identifies the recipe node for
/// callers that address it.
pub fn spawn_item_presentation(
    panel: &mut ChildSpawnerCommands,
    card: &TooltipCard,
    (role, icon_px): (TextRole, f32),
    columns: RecipePlanColumns,
    recipe_name: Option<&'static str>,
) {
    spawn_item_head(panel, &card.item, role, icon_px);
    if !card.recipes.is_empty() {
        let recipes = card.recipes.clone();
        panel
            .spawn((
                Node {
                    flex_direction: FlexDirection::Column,
                    row_gap: px(GAP_S),
                    margin: UiRect::top(px(GAP_S)),
                    min_width: px(0),
                    ..default()
                },
                Pickable::IGNORE,
            ))
            .with_children(|section| {
                section.spawn(section_heading("Recipe"));
                let mut recipe = section.spawn(recipe_plan(recipes, columns));
                if let Some(name) = recipe_name {
                    recipe.insert(Name::new(name));
                }
            });
    }
}

/// Spawn a card's item presentation and any contextual blocks.
fn spawn_card(panel: &mut ChildSpawnerCommands, card: &TooltipCard) {
    spawn_item_presentation(
        panel,
        card,
        (TextRole::Value, TABLE_ICON_PX),
        RecipePlanColumns::TOOLTIP,
        None,
    );
    for block in &card.blocks {
        spawn_card_block(panel, block);
    }
}

/// Spawn one block of a card under its rule.
fn spawn_card_block(panel: &mut ChildSpawnerCommands, block: &TooltipBlock) {
    panel
        .spawn((
            Node {
                flex_direction: FlexDirection::Column,
                margin: UiRect::top(px(GAP_S)),
                padding: UiRect::top(px(GAP_S)),
                border: UiRect::top(px(BORDER_W)),
                ..default()
            },
            BackgroundColor(Color::NONE),
            BorderColor::all(Color::NONE),
            ThemedRoleBorder(UiPaintType::Divider),
        ))
        .with_children(|parts| {
            parts
                .spawn(Node {
                    align_items: AlignItems::Center,
                    column_gap: px(GAP),
                    ..default()
                })
                .with_children(|head| {
                    head.spawn(text(&block.title, TextRole::Heading));
                    // Takes the rest of the line, so the figures end it.
                    head.spawn(Node {
                        flex_grow: 1.0,
                        ..default()
                    });
                    for figure in &block.figures {
                        head.spawn(text(figure, TextRole::Value));
                    }
                });
            if !block.rows.is_empty() {
                parts.spawn(card_rows()).with_children(|grid| {
                    for row in &block.rows {
                        spawn_card_row(grid, row);
                    }
                });
            }
        });
}

/// Spawn the cells of a card row into its block's grid. A row with a note
/// fills all three; a row with none spans its value over the note column, so
/// every value without a note ends on the grid's right edge.
fn spawn_card_row(grid: &mut ChildSpawnerCommands, row: &TooltipRow) {
    grid.spawn(text(&row.label, TextRole::Label));
    let tone = row.tone.unwrap_or(TextRole::Value.tone());
    let mut value = if row.unit.is_empty() {
        grid.spawn((
            text_toned(&row.value, TextRole::Value, tone),
            TextLayout::no_wrap(),
        ))
    } else {
        grid.spawn(value_unit_toned(&row.value, &row.unit, tone))
    };
    if row.note.is_empty() {
        value.insert(Node {
            justify_self: JustifySelf::End,
            grid_column: GridPlacement::span(2),
            ..default()
        });
        return;
    }
    value.insert(Node {
        justify_self: JustifySelf::End,
        ..default()
    });
    spawn_figure_note(grid, &row.note).insert((
        TextLayout::no_wrap(),
        Node {
            justify_self: JustifySelf::End,
            margin: UiRect::left(px(GAP)),
            ..default()
        },
    ));
}

/// Put each shown panel where [`tooltip_corner`] says. It runs after the
/// layout, which measures the panel on the frame it shows, so it moves the
/// laid-out nodes as well as the panel's `Node`: the panel draws in place on
/// its first frame.
pub(super) fn place_tooltips(
    mut q_panel: Query<
        (
            Entity,
            &ChildOf,
            &TooltipEdgeType,
            &ComputedNode,
            &ComputedUiRenderTargetInfo,
            &mut Node,
        ),
        With<TooltipPanel>,
    >,
    q_owner: Query<&ComputedNode>,
    q_children: Query<&Children>,
    mut q_at: Query<&mut UiGlobalTransform>,
) {
    for (panel, parent, edge, computed, target, mut node) in &mut q_panel {
        if node.display == Display::None || computed.size() == Vec2::ZERO {
            continue;
        }
        let owner = parent.parent();
        let (Ok(owner_box), Ok(at), Ok(panel_at)) =
            (q_owner.get(owner), q_at.get(owner), q_at.get(panel))
        else {
            continue;
        };
        let owner = Rect::from_center_size(at.translation, owner_box.size());
        // Physical px throughout: the boxes and the target are stored so.
        let inverse = computed.inverse_scale_factor();
        let wanted = tooltip_corner(
            owner,
            computed.size(),
            TOOLTIP_GAP / inverse,
            *edge,
            target.physical_size().as_vec2(),
        );
        let moved = wanted - (panel_at.translation - computed.size() / 2.0);
        // The layout rounds to whole pixels.
        if moved.abs().max_element() < 1.0 {
            continue;
        }
        let shift = |value: Val, by: f32| match value {
            Val::Px(now) => Val::Px(now + by * inverse),
            _ => unreachable!("a tooltip panel stands at px offsets"),
        };
        node.left = shift(node.left, moved.x);
        node.top = shift(node.top, moved.y);
        for entity in [panel]
            .into_iter()
            .chain(q_children.iter_descendants(panel))
        {
            if let Ok(mut at) = q_at.get_mut(entity) {
                *at = (Affine2::from_translation(moved) * at.affine()).into();
            }
        }
    }
}

/// The top left corner of a `panel` box on a `target`, for a node on `owner`:
/// under the node and from `edge`, else above it or from its other edge, else
/// on the target as near as it fits. All in one unit. A `target` with no
/// size, which is a camera not measured yet, bounds nothing.
fn tooltip_corner(owner: Rect, panel: Vec2, gap: f32, edge: TooltipEdgeType, target: Vec2) -> Vec2 {
    let (left, right) = (owner.min.x, owner.max.x - panel.x);
    let (near, far) = match edge {
        TooltipEdgeType::Left => (left, right),
        TooltipEdgeType::Right => (right, left),
    };
    let (under, above) = (owner.max.y + gap, owner.min.y - gap - panel.y);
    if target.x <= 0.0 || target.y <= 0.0 {
        return Vec2::new(near, under);
    }
    let room = target - panel;
    let pick = |near: f32, far: f32, room: f32| {
        let fits = |at: f32| (0.0..=room).contains(&at);
        if fits(near) || !fits(far) {
            near
        } else {
            far
        }
    };
    Vec2::new(pick(near, far, room.x), pick(under, above, room.y))
        .clamp(Vec2::ZERO, room.max(Vec2::ZERO))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_short_tooltip_fits_its_text_and_a_long_one_stops_at_the_widest_panel() {
        let short = tooltip_width("Pays 1,200 cr");
        assert_eq!(short, 14.0 * TOOLTIP_ADVANCE + TOOLTIP_CHROME_W);
        assert!(short < TOOLTIP_W);
        assert_eq!(tooltip_width(&"x".repeat(80)), TOOLTIP_W);
    }

    #[test]
    fn a_tooltip_near_the_bottom_or_right_edge_hangs_on_the_side_that_stays_on_screen() {
        let target = Vec2::new(1280.0, 720.0);
        let panel = Vec2::new(240.0, 60.0);
        let owner = |x, y| Rect::from_center_size(Vec2::new(x, y), Vec2::new(120.0, 34.0));
        let place = |x, y, edge| tooltip_corner(owner(x, y), panel, 4.0, edge, target);
        let (left, right) = (TooltipEdgeType::Left, TooltipEdgeType::Right);
        assert_eq!(place(300.0, 300.0, left), Vec2::new(240.0, 321.0));
        assert_eq!(place(300.0, 300.0, right), Vec2::new(120.0, 321.0));
        assert_eq!(place(300.0, 690.0, left), Vec2::new(240.0, 609.0));
        assert_eq!(place(1200.0, 690.0, left), Vec2::new(1020.0, 609.0));
        assert_eq!(place(100.0, 300.0, right), Vec2::new(40.0, 321.0));
        // Neither side fits: the panel covers its node and stays on screen.
        let tall = Vec2::new(1270.0, 700.0);
        assert_eq!(
            tooltip_corner(owner(300.0, 300.0), tall, 4.0, left, target),
            Vec2::new(10.0, 20.0)
        );
        // No target size yet (first frame): the default side.
        assert_eq!(
            tooltip_corner(owner(300.0, 300.0), panel, 4.0, left, Vec2::ZERO),
            Vec2::new(240.0, 321.0)
        );
    }

    /// A page can close in the frame the pointer reaches one of its nodes: the
    /// despawn is then queued before the hint fills its panel.
    #[test]
    fn a_hint_whose_page_closes_in_the_same_frame_is_let_go() {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins);
        app.add_observer(spawn_sheet_panel);
        let owner = app
            .world_mut()
            .spawn((
                TooltipSheet {
                    title: "Price".to_string(),
                    ..default()
                },
                Hovered(true),
            ))
            .id();
        app.world_mut().flush();
        let close = move |mut commands: Commands| commands.entity(owner).despawn();
        app.add_systems(Update, (close, sync_tooltip_sheets).chain_ignore_deferred());

        app.update();

        assert!(app.world().get_entity(owner).is_err(), "the page is gone");
    }

    #[test]
    fn a_hovered_sheet_fills_its_panel_and_empties_it_when_the_pointer_leaves() {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins);
        app.add_observer(spawn_sheet_panel);
        app.add_systems(Update, sync_tooltip_sheets);
        let owner = app
            .world_mut()
            .spawn((
                TooltipSheet {
                    title: "Price".to_string(),
                    ..default()
                },
                Hovered(true),
            ))
            .id();
        app.update();
        let panel = app.world().get::<Children>(owner).unwrap()[0];
        let parts = |app: &App| app.world().get::<Children>(panel).map_or(0, |c| c.len());
        assert_eq!(parts(&app), 1, "one sheet, not one more for each frame");
        let sheet = app.world().get::<Children>(panel).unwrap()[0];
        assert_eq!(
            app.world().get::<Pickable>(sheet),
            Some(&Pickable::IGNORE),
            "the hint does not take the pointer from its node"
        );

        app.world_mut().entity_mut(owner).insert(Hovered(false));
        app.update();
        assert_eq!(parts(&app), 0);
    }
}
