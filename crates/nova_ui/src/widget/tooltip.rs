//! The hover hints: a node that carries a [`Tooltip`] shows its text, and a
//! node that carries a [`TooltipCard`] shows an item's facts, in a panel
//! while the pointer is over it. Every hint wears the [`tooltip_frame`], an
//! editor hint panel included.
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
    cell_icon,
    metrics::{GAP, GAP_L, GAP_S},
    recipe::recipe_hover,
    text, text_toned, value_unit_toned, RecipeChainStep, TextRole, ThemedRadius, ThemedRoleBorder,
    UiPaintType,
};
use crate::{
    layer::TOOLTIP_Z,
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
    /// The game's icon for the item (its category mask).
    pub icon: Handle<Image>,
    /// The icon's tint (the category colour).
    pub tone: UiColorType,
    /// The item's whole name; it wraps.
    pub name: String,
    /// The item's category.
    pub category: String,
    /// The mass of one unit, such as `0.2 kg`.
    pub mass: String,
    /// The blocks under the item, in order. A fact with no data has none.
    pub blocks: Vec<TooltipBlock>,
}

/// One block of a [`TooltipCard`]: a heading over its rows and its recipe.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TooltipBlock {
    /// The heading.
    pub title: String,
    /// The word beside the heading, such as a tier; empty for none.
    pub tag: String,
    /// The figures at the heading's right end, such as `x8` and `128 kg`.
    pub figures: Vec<String>,
    /// The rows under the heading.
    pub rows: Vec<TooltipRow>,
    /// The recipe under the rows.
    pub recipe: Option<RecipeChainStep>,
}

/// One row of a [`TooltipBlock`]: a label, its value and a note.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TooltipRow {
    /// What the value is.
    pub label: String,
    /// The value.
    pub value: String,
    /// The dim words after the value, such as `cr, fees 2`; empty for none.
    pub unit: String,
    /// The small note after the value, such as `+4 % vs ref`; empty for none.
    pub note: String,
    /// The player cannot cover the value: it reads red.
    pub short: bool,
}

/// The panel a [`Tooltip`] or a [`TooltipCard`] node spawns as its child.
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

/// The panel's padding, each side.
const TOOLTIP_PAD: Vec2 = Vec2::new(8.0, 5.0);

/// Horizontal padding plus border of the panel, both sides, in logical px.
const TOOLTIP_CHROME_W: f32 = 2.0 * (TOOLTIP_PAD.x + BORDER_W);

/// Advance of the 12 px panel text, in logical px. The UI font is monospace
/// (Iosevka Term), so a text's width is its length.
const TOOLTIP_ADVANCE: f32 = 6.0;

/// The gap between a card's icon and its name.
const CARD_ICON_GAP: f32 = 6.0;

/// The margin over a card's icon, which centres it on the name's first line.
const CARD_ICON_DROP: f32 = 1.0;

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
            let recipe = card.blocks.iter().any(|block| block.recipe.is_some());
            node.width = Val::Px(if recipe { TOOLTIP_RECIPE_W } else { TOOLTIP_W });
            commands
                .entity(panel)
                .despawn_children()
                .with_children(|parts| spawn_card(parts, &card))
                .insert_recursive::<Children>(Pickable::IGNORE);
        } else if shown {
            node.display = Display::None;
            commands.entity(panel).despawn_children();
        }
    }
}

/// Spawn a card's parts: the item, then its blocks.
fn spawn_card(panel: &mut ChildSpawnerCommands, card: &TooltipCard) {
    panel
        .spawn(Node {
            align_items: AlignItems::FlexStart,
            column_gap: px(CARD_ICON_GAP),
            ..default()
        })
        .with_children(|line| {
            line.spawn(cell_icon(card.icon.clone(), card.tone))
                .entry::<Node>()
                .and_modify(|mut node| node.margin = UiRect::top(px(CARD_ICON_DROP)));
            line.spawn((
                text(&card.name, TextRole::Value),
                TextLayout::new(Justify::Left, LineBreak::WordOrCharacter),
                // Grows from a zero basis: a text that only shrinks wraps at
                // its narrowest.
                Node {
                    flex_basis: px(0),
                    flex_grow: 1.0,
                    min_width: px(0),
                    ..default()
                },
            ));
        });
    panel
        .spawn(Node {
            align_items: AlignItems::Center,
            column_gap: px(GAP_L),
            ..default()
        })
        .with_children(|line| {
            line.spawn(text(&card.category, TextRole::Label));
            line.spawn(text(&card.mass, TextRole::Value));
        });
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
                    if !block.tag.is_empty() {
                        head.spawn(text(&block.tag, TextRole::Label));
                    }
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
                parts
                    .spawn(Node {
                        display: Display::Grid,
                        grid_template_columns: vec![
                            GridTrack::flex(1.0),
                            GridTrack::auto(),
                            GridTrack::auto(),
                        ],
                        align_items: AlignItems::Center,
                        ..default()
                    })
                    .with_children(|grid| {
                        for row in &block.rows {
                            spawn_card_row(grid, row);
                        }
                    });
            }
            if let Some(recipe) = &block.recipe {
                parts
                    .spawn(Node {
                        flex_direction: FlexDirection::Column,
                        margin: UiRect::vertical(px(GAP_S)),
                        ..default()
                    })
                    .with_child(recipe_hover(recipe.clone()));
            }
        });
}

/// Spawn the three cells of a card row into its block's grid.
fn spawn_card_row(grid: &mut ChildSpawnerCommands, row: &TooltipRow) {
    grid.spawn(text(&row.label, TextRole::Label));
    let tone = if row.short {
        UiColorType::Danger
    } else {
        TextRole::Value.tone()
    };
    let mut value = if row.unit.is_empty() {
        grid.spawn((
            text_toned(&row.value, TextRole::Value, tone),
            TextLayout::no_wrap(),
        ))
    } else {
        grid.spawn(value_unit_toned(&row.value, &row.unit, tone))
    };
    value.insert(Node {
        justify_self: JustifySelf::End,
        ..default()
    });
    // A row with no note keeps its cell, so its value lines up with the
    // others; a column of empty notes takes no width.
    grid.spawn((
        text(&row.note, TextRole::Label),
        TextLayout::no_wrap(),
        Node {
            justify_self: JustifySelf::End,
            margin: if row.note.is_empty() {
                UiRect::ZERO
            } else {
                UiRect::left(px(GAP))
            },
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
}
