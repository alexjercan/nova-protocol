//! Where the Research tree draws each node chip and each needs link.
//!
//! The tree reads left to right: a column per tier and depth (T1 core, the
//! T1 branches, the T2 nodes T2 metallurgy needs, T2 metallurgy, the T2
//! branches, ...), a row per node in merge order, each column centred on the tallest one. A link runs from the right
//! edge of a need to the left edge of the node that needs it: across to the
//! middle of the gap after the need's column, up or down to the node's row,
//! then across into the node. The links of one need share that gap, so a
//! need with three nodes after it reads as one bus.

use bevy::math::{Rect, Vec2};
use nova_gameplay::prelude::*;
use nova_ui::{prelude::metrics, theme::BORDER_W};

/// The width of a node chip.
pub(crate) const CHIP_W: f32 = 180.0;

/// The height of a node chip: its name row, the gap and the units bar, in
/// its border.
pub(crate) const CHIP_H: f32 = metrics::LIST_ROW_H + 2.0 + metrics::BAR_H + 2.0 * BORDER_W;

/// The gap between two columns, where the links turn.
const COLUMN_GAP: f32 = 28.0;

/// The gap between two chips of a column.
const ROW_GAP: f32 = metrics::GAP_L;

/// The band over the columns that holds the tier heads.
pub(crate) const HEAD_H: f32 = 32.0;

/// The thickness of a link.
pub(crate) const LINK_W: f32 = 2.0;

/// One chip's place: its top left corner in the tree.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct TreeChip {
    pub(crate) node: ResearchNodeDesignId,
    pub(crate) at: Vec2,
}

/// One needs link: `need` must be done before `node`, drawn as the runs it
/// takes, in order from the need to the node.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct TreeLink {
    pub(crate) need: ResearchNodeDesignId,
    pub(crate) node: ResearchNodeDesignId,
    pub(crate) runs: Vec<Rect>,
}

/// One tier head over its columns: the tier, its left edge and its width.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct TreeHead {
    pub(crate) tier: CraftTierType,
    pub(crate) x: f32,
    pub(crate) width: f32,
}

/// The tree's geometry, in logical pixels from its top left corner.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct TreeLayout {
    pub(crate) size: Vec2,
    pub(crate) heads: Vec<TreeHead>,
    pub(crate) chips: Vec<TreeChip>,
    pub(crate) links: Vec<TreeLink>,
}

impl TreeLayout {
    /// Lay out `places` ([`GameResearchTree::layout`]) with each node's
    /// needs read from `needs`. A need that is not placed, or that is not in
    /// an earlier column, draws no link.
    pub(crate) fn new<'a>(
        places: &[ResearchNodePlace],
        needs: impl Fn(&ResearchNodeDesignId) -> &'a [ResearchNodeDesignId],
    ) -> Self {
        let mut columns: Vec<(CraftTierType, u32)> = places
            .iter()
            .map(|place| (place.tier, place.depth))
            .collect();
        columns.sort();
        columns.dedup();
        let column_of = |place: &ResearchNodePlace| {
            columns
                .iter()
                .position(|key| *key == (place.tier, place.depth))
                .unwrap_or_default()
        };
        let tallest = columns
            .iter()
            .map(|key| {
                places
                    .iter()
                    .filter(|place| (place.tier, place.depth) == *key)
                    .count()
            })
            .max()
            .unwrap_or_default();
        let pitch_x = CHIP_W + COLUMN_GAP;
        let pitch_y = CHIP_H + ROW_GAP;
        let mut chips: Vec<(usize, TreeChip)> = Vec::with_capacity(places.len());
        for (index, key) in columns.iter().enumerate() {
            let mut column: Vec<&ResearchNodePlace> = places
                .iter()
                .filter(|place| (place.tier, place.depth) == *key)
                .collect();
            column.sort_by_key(|place| place.row);
            let offset = (tallest - column.len()) as f32 / 2.0;
            for (row, place) in column.into_iter().enumerate() {
                chips.push((
                    index,
                    TreeChip {
                        node: place.node.clone(),
                        at: Vec2::new(
                            index as f32 * pitch_x,
                            HEAD_H + (offset + row as f32) * pitch_y,
                        ),
                    },
                ));
            }
        }
        let mut links = Vec::new();
        for place in places {
            let to_column = column_of(place);
            let Some((_, to)) = chips.iter().find(|(_, chip)| chip.node == place.node) else {
                continue;
            };
            for need in needs(&place.node) {
                let Some((from_column, from)) = chips.iter().find(|(_, chip)| chip.node == *need)
                else {
                    continue;
                };
                if *from_column >= to_column {
                    continue;
                }
                links.push(TreeLink {
                    need: need.clone(),
                    node: place.node.clone(),
                    runs: link_runs(from.at, to.at),
                });
            }
        }
        let heads = columns.iter().enumerate().fold(
            Vec::<TreeHead>::new(),
            |mut heads, (index, (tier, _))| {
                match heads.last_mut() {
                    Some(head) if head.tier == *tier => {
                        head.width = index as f32 * pitch_x + CHIP_W - head.x;
                    }
                    _ => heads.push(TreeHead {
                        tier: *tier,
                        x: index as f32 * pitch_x,
                        width: CHIP_W,
                    }),
                }
                heads
            },
        );
        Self {
            size: Vec2::new(
                (columns.len() as f32 * pitch_x - COLUMN_GAP).max(0.0),
                HEAD_H + (tallest as f32 * pitch_y - ROW_GAP).max(0.0),
            ),
            heads,
            chips: chips.into_iter().map(|(_, chip)| chip).collect(),
            links,
        }
    }
}

/// The height on a chip its links meet: the middle of its name row.
fn link_y(chip: Vec2) -> f32 {
    chip.y + BORDER_W + metrics::LIST_ROW_H / 2.0
}

/// The runs of a link from the chip at `from` to the chip at `to`: across
/// to the gap after `from`, then to `to`'s row, then across into `to`. A
/// run of no length is left out.
fn link_runs(from: Vec2, to: Vec2) -> Vec<Rect> {
    let half = LINK_W / 2.0;
    let start = Vec2::new(from.x + CHIP_W, link_y(from));
    let turn = start.x + COLUMN_GAP / 2.0;
    let end = Vec2::new(to.x, link_y(to));
    let mut runs = vec![Rect::new(
        start.x,
        start.y - half,
        turn + half,
        start.y + half,
    )];
    if (end.y - start.y).abs() > f32::EPSILON {
        runs.push(Rect::new(turn - half, start.y, turn + half, end.y));
    }
    runs.push(Rect::new(turn - half, end.y - half, end.x, end.y + half));
    runs
}
