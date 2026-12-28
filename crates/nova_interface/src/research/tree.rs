//! Where the Research tree draws each node chip and each needs link.
//!
//! The tree reads left to right: a column per complexity band and
//! prerequisite depth ([`GameResearchTree::layout`]), a row per node in merge
//! order, each column centred on the tallest one.
//!
//! No two links share a run, and no link runs behind a chip it does not
//! join. A link leaves its need at its own port on the need's right edge and
//! enters its node at its own port on the node's left edge, ports in the
//! order of the chips at the other end. It turns in its own lane of a column
//! gap; turns that do not touch share a lane, and the lane order is the one
//! that crosses least. A need alone in its column sends the links to the next
//! column's nodes above and below it from its top and bottom edges, so a wide
//! fan out keeps an 8 px pitch. A link that skips columns runs at a free
//! height between the chips it passes, at the cheapest of its routes. Two
//! links still cross where the chips' order forces it.

use std::collections::BTreeMap;

use bevy::math::{Rect, Vec2};
use nova_gameplay::prelude::*;
use nova_ui::{prelude::metrics, theme::BORDER_W};

/// The width of a node chip: the longest shipped name, 21 characters, beside
/// its state.
pub(crate) const CHIP_W: f32 = 220.0;

/// The height of a node chip: its name row, the gap and the units bar, in
/// its border.
pub(crate) const CHIP_H: f32 = metrics::LIST_ROW_H + 2.0 + metrics::BAR_H + 2.0 * BORDER_W;

/// The gap between two columns, where the links turn.
const COLUMN_GAP: f32 = 28.0;

/// The gap between two chips of a column.
const ROW_GAP: f32 = metrics::GAP_L;

/// The band over the columns that holds the band heads.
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

/// One band head over its columns: the band, its left edge and its width.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct TreeHead {
    pub(crate) band: usize,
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
        let mut columns: Vec<(usize, u32)> = places
            .iter()
            .map(|place| (place.band, place.depth))
            .collect();
        columns.sort();
        columns.dedup();
        let column_of = |place: &ResearchNodePlace| {
            columns
                .iter()
                .position(|key| *key == (place.band, place.depth))
                .unwrap_or_default()
        };
        let tallest = columns
            .iter()
            .map(|key| {
                places
                    .iter()
                    .filter(|place| (place.band, place.depth) == *key)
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
                .filter(|place| (place.band, place.depth) == *key)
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
        let mut ends = Vec::new();
        let mut pairs = Vec::new();
        for place in places {
            let to_column = column_of(place);
            let Some(to) = chips.iter().position(|(_, chip)| chip.node == place.node) else {
                continue;
            };
            for need in needs(&place.node) {
                let Some(from) = chips.iter().position(|(_, chip)| chip.node == *need) else {
                    continue;
                };
                if chips[from].0 >= to_column {
                    continue;
                }
                ends.push((from, to));
                pairs.push((need.clone(), place.node.clone()));
            }
        }
        let height = HEAD_H + (tallest as f32 * pitch_y - ROW_GAP).max(0.0);
        let links: Vec<TreeLink> = pairs
            .into_iter()
            .zip(Router::new(&chips, &ends, columns.len()).route(height))
            .map(|((need, node), points)| TreeLink {
                need,
                node,
                runs: runs(&points),
            })
            .collect();
        let reach = links
            .iter()
            .flat_map(|link| &link.runs)
            .fold(height, |reach, run| reach.max(run.max.y));
        let heads = columns.iter().enumerate().fold(
            Vec::<TreeHead>::new(),
            |mut heads, (index, (band, _))| {
                match heads.last_mut() {
                    Some(head) if head.band == *band => {
                        head.width = index as f32 * pitch_x + CHIP_W - head.x;
                    }
                    _ => heads.push(TreeHead {
                        band: *band,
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
                reach,
            ),
            heads,
            chips: chips.into_iter().map(|(_, chip)| chip).collect(),
            links,
        }
    }
}

/// The most room between two ports on one chip edge, or between two lanes
/// of one gap.
const LINE_PITCH: f32 = 6.0;

/// The room between a chip's corner and the outermost port on its edge.
const PORT_MARGIN: f32 = 3.0;

/// The room between two exits on a chip's top or bottom edge.
const EXIT_PITCH: f32 = 8.0;

/// The room between a chip's right edge and its nearest top or bottom exit.
const EXIT_MARGIN: f32 = 8.0;

/// The room between a gap's edge and its outermost lane.
const LANE_MARGIN: f32 = 3.0;

/// The room a link that skips columns keeps from the chips it passes.
const CLEARANCE: f32 = 5.0;

/// The shortest step a link that skips columns takes off a port's height: a
/// shorter one reads as a kink.
const MIN_STEP: f32 = 6.0;

/// The lanes a gap holds at a readable pitch. A route that needs more pays
/// [`CROWD_COST`].
const GAP_LANES: usize = 6;

/// The price of a turn: a straighter route wins a tie.
const TURN_COST: f32 = 0.3;

/// The price of a turn past [`GAP_LANES`] in its gap.
const CROWD_COST: f32 = 100.0;

/// The price of a lane order that puts two runs at one height: never paid
/// while another order exists.
const SHARE_COST: f32 = 1000.0;

/// The left edge of column `column`.
fn column_x(column: usize) -> f32 {
    column as f32 * (CHIP_W + COLUMN_GAP)
}

/// The left edge of the gap after column `column`.
fn gap_x(column: usize) -> f32 {
    column_x(column) + CHIP_W
}

/// The heights of `count` ports on an edge of the chip whose top is `top`.
/// One port meets the middle of the name row; more spread about the chip's
/// middle.
fn ports(count: usize, top: f32) -> Vec<f32> {
    if count == 1 {
        return vec![top + BORDER_W + metrics::LIST_ROW_H / 2.0];
    }
    let pitch = LINE_PITCH.min((CHIP_H - 2.0 * PORT_MARGIN) / (count - 1) as f32);
    let middle = top + CHIP_H / 2.0;
    (0..count)
        .map(|index| middle + (index as f32 - (count - 1) as f32 / 2.0) * pitch)
        .collect()
}

/// Whether a port at `from` on the edge of the chip whose top is `top` may
/// move to `to`: it stays on the edge, keeps its order among the `others`,
/// and keeps clear of them.
fn fits(top: f32, others: &[f32], from: f32, to: f32) -> bool {
    (top + PORT_MARGIN..=top + CHIP_H - PORT_MARGIN).contains(&to)
        && others
            .iter()
            .all(|other| (other - to).abs() >= LINK_W + 1.0 && (other < &from) == (other < &to))
}

/// One link's vertical run in a gap: it comes in from the left at `from` and
/// leaves to the right at `to`.
#[derive(Clone, Copy, Debug)]
struct Turn {
    from: f32,
    to: f32,
}

impl Turn {
    fn low(self) -> f32 {
        self.from.min(self.to)
    }

    fn high(self) -> f32 {
        self.from.max(self.to)
    }

    /// The crossings with `other` while this turn's lane is left of
    /// `other`'s: this run out crosses `other`'s turn, or `other`'s run in
    /// crosses this turn.
    fn cost_left_of(self, other: Self) -> f32 {
        let mut cost = 0.0;
        if other.low() < self.to && self.to < other.high() {
            cost += 1.0;
        }
        if self.low() < other.from && other.from < self.high() {
            cost += 1.0;
        }
        if (self.to - other.from).abs() < LINK_W + 1.0 {
            cost += SHARE_COST;
        }
        cost
    }

    /// Whether the two turns would touch in one lane.
    fn near(self, other: Self) -> bool {
        self.low() < other.high() + LINK_W + 1.0 && other.low() < self.high() + LINK_W + 1.0
    }
}

/// The lane of each of `turns` in the gap whose left edge is `left`: the
/// order that crosses least, found by insertion then neighbour swaps, packed
/// into the fewest lanes that keep it. Two turns that touch never share a
/// lane.
fn lanes(turns: &[Turn], left: f32) -> Vec<f32> {
    let total = |order: &[usize]| -> f32 {
        let mut cost = 0.0;
        for (index, first) in order.iter().enumerate() {
            for second in &order[index + 1..] {
                cost += turns[*first].cost_left_of(turns[*second]);
            }
        }
        cost
    };
    let mut by_low: Vec<usize> = (0..turns.len()).collect();
    by_low.sort_by(|a, b| turns[*a].low().total_cmp(&turns[*b].low()));
    let mut order: Vec<usize> = Vec::with_capacity(turns.len());
    for turn in by_low {
        let mut best: Option<(f32, usize)> = None;
        for at in 0..=order.len() {
            let mut trial = order.clone();
            trial.insert(at, turn);
            let cost = total(&trial);
            if best.is_none_or(|(least, _)| cost < least) {
                best = Some((cost, at));
            }
        }
        order.insert(best.map_or(0, |(_, at)| at), turn);
    }
    // Each swap lowers the total, so the passes end.
    let mut swapped = true;
    while swapped {
        swapped = false;
        for index in 0..order.len().saturating_sub(1) {
            let (a, b) = (turns[order[index]], turns[order[index + 1]]);
            if b.cost_left_of(a) < a.cost_left_of(b) {
                order.swap(index, index + 1);
                swapped = true;
            }
        }
    }
    let mut lane = vec![0_usize; order.len()];
    for (index, turn) in order.iter().map(|turn| turns[*turn]).enumerate() {
        let near: Vec<usize> = (0..index)
            .filter(|earlier| turns[order[*earlier]].near(turn))
            .collect();
        let mut at = near
            .iter()
            .filter(|earlier| {
                let other = turns[order[**earlier]];
                other.cost_left_of(turn) != turn.cost_left_of(other)
            })
            .map(|earlier| lane[*earlier] + 1)
            .max()
            .unwrap_or_default();
        while near.iter().any(|earlier| lane[*earlier] == at) {
            at += 1;
        }
        lane[index] = at;
    }
    let count = lane.iter().max().map_or(0, |most| most + 1);
    let low = left + LANE_MARGIN + LINK_W / 2.0;
    let high = left + COLUMN_GAP - LANE_MARGIN - LINK_W / 2.0;
    let pitch = if count > 1 {
        LINE_PITCH.min((high - low) / (count - 1) as f32)
    } else {
        0.0
    };
    let first = (low + high) / 2.0 - pitch * count.saturating_sub(1) as f32 / 2.0;
    let mut xs = vec![0.0; turns.len()];
    for (index, turn) in order.iter().enumerate() {
        xs[*turn] = first + lane[index] as f32 * pitch;
    }
    xs
}

/// Routes the links of one tree so no two share a run.
struct Router<'a> {
    chips: &'a [(usize, TreeChip)],
    /// Each link's need chip and node chip, by index into `chips`.
    ends: &'a [(usize, usize)],
    /// Per gap, the heights each link routed so far comes in and leaves at.
    spans: Vec<Vec<(f32, f32)>>,
    /// The horizontal runs routed so far: height, left and right.
    tracks: Vec<(f32, f32, f32)>,
}

impl<'a> Router<'a> {
    fn new(chips: &'a [(usize, TreeChip)], ends: &'a [(usize, usize)], columns: usize) -> Self {
        Self {
            chips,
            ends,
            spans: vec![Vec::new(); columns],
            tracks: Vec::new(),
        }
    }

    fn column(&self, chip: usize) -> usize {
        self.chips[chip].0
    }

    fn top(&self, chip: usize) -> f32 {
        self.chips[chip].1.at.y
    }

    fn middle(&self, chip: usize) -> f32 {
        self.top(chip) + CHIP_H / 2.0
    }

    /// Whether a run at `y` across `columns` would touch a chip there.
    fn blocked(&self, y: f32, columns: std::ops::Range<usize>) -> bool {
        self.chips.iter().any(|(column, chip)| {
            columns.contains(column)
                && chip.at.y - CLEARANCE < y
                && y < chip.at.y + CHIP_H + CLEARANCE
        })
    }

    /// The turns a run at `y` crosses through whole `gaps`.
    fn crossings(&self, y: f32, gaps: std::ops::Range<usize>) -> f32 {
        gaps.flat_map(|gap| &self.spans[gap])
            .filter(|(from, to)| from.min(*to) < y && y < from.max(*to))
            .count() as f32
    }

    /// The price of a turn from `from` to `to` in `gap`: about half the runs
    /// it passes cross it, as do about half the turns its run out passes.
    fn turn_cost(&self, gap: usize, from: f32, to: f32) -> f32 {
        let (low, high) = (from.min(to), from.max(to));
        if (high - low).abs() < f32::EPSILON {
            return 0.0;
        }
        let mut cost = TURN_COST;
        let mut depth = 1;
        for (in_y, out_y) in &self.spans[gap] {
            for y in [in_y, out_y] {
                if low < *y && *y < high {
                    cost += 0.5;
                }
            }
            if in_y.min(*out_y) < to && to < in_y.max(*out_y) {
                cost += 0.5;
            }
            if in_y.min(*out_y) < high + LINK_W + 1.0 && low - LINK_W - 1.0 < in_y.max(*out_y) {
                depth += 1;
            }
        }
        if depth > GAP_LANES {
            cost += CROWD_COST;
        }
        cost
    }

    /// Whether `y` is too near a height a link comes in or leaves at in
    /// `gaps`.
    fn near_port(&self, y: f32, gaps: [usize; 2]) -> bool {
        gaps.iter()
            .flat_map(|gap| &self.spans[*gap])
            .any(|(from, to)| (y - from).abs() < LINK_W + 1.0 || (y - to).abs() < LINK_W + 1.0)
    }

    /// Whether a run at `y` from `left` to `right` would share a routed run.
    fn clashes(&self, y: f32, left: f32, right: f32) -> bool {
        self.tracks.iter().any(|(height, from, to)| {
            (y - height).abs() < LINK_W + 1.0 && left < *to && *from < right
        })
    }

    /// The points of each link, from its need to its node. `height` bounds
    /// the heights a link that skips columns may run at.
    fn route(mut self, height: f32) -> Vec<Vec<Vec2>> {
        let ends = self.ends;
        let count = ends.len();
        let mut outs: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
        let mut ins: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
        for (link, (need, node)) in ends.iter().enumerate() {
            outs.entry(*need).or_default().push(link);
            ins.entry(*node).or_default().push(link);
        }
        // A need alone in its column leaves to the next column's nodes above
        // and below it from its top and bottom edges: the outermost node
        // from the exit furthest from the corner, so the links nest.
        let exits = ((CHIP_W - EXIT_MARGIN) / EXIT_PITCH) as usize;
        let mut exit: Vec<Option<Vec2>> = vec![None; count];
        for (need, links) in &outs {
            let column = self.column(*need);
            if self
                .chips
                .iter()
                .filter(|(each, _)| *each == column)
                .count()
                != 1
            {
                continue;
            }
            let at = self.chips[*need].1.at;
            let next = links
                .iter()
                .copied()
                .filter(|link| self.column(ends[*link].1) == column + 1);
            let mut up: Vec<usize> = next
                .clone()
                .filter(|link| self.top(ends[*link].1) + CHIP_H < at.y)
                .collect();
            up.sort_by(|a, b| self.top(ends[*a].1).total_cmp(&self.top(ends[*b].1)));
            let mut down: Vec<usize> = next
                .filter(|link| self.top(ends[*link].1) > at.y + CHIP_H)
                .collect();
            down.sort_by(|a, b| self.top(ends[*b].1).total_cmp(&self.top(ends[*a].1)));
            for (edge, side) in [(at.y, up), (at.y + CHIP_H, down)] {
                let side = &side[..side.len().min(exits)];
                for (index, link) in side.iter().enumerate() {
                    let x =
                        at.x + CHIP_W - EXIT_MARGIN - (side.len() - 1 - index) as f32 * EXIT_PITCH;
                    exit[*link] = Some(Vec2::new(x, edge));
                }
            }
        }
        // Ports in the order of the chips at the other end, so the links
        // out of one edge, or into one, do not cross each other.
        let mut out_y = vec![0.0; count];
        for (need, links) in &outs {
            let mut right: Vec<usize> = links
                .iter()
                .copied()
                .filter(|link| exit[*link].is_none())
                .collect();
            right.sort_by(|a, b| {
                let (a, b) = (ends[*a].1, ends[*b].1);
                self.middle(a)
                    .total_cmp(&self.middle(b))
                    .then(self.column(a).cmp(&self.column(b)))
            });
            for (link, y) in right.iter().zip(ports(right.len(), self.top(*need))) {
                out_y[*link] = y;
            }
        }
        let mut in_y = vec![0.0; count];
        for (node, links) in &ins {
            let mut sorted = links.clone();
            sorted.sort_by(|a, b| {
                let (a, b) = (ends[*a].0, ends[*b].0);
                self.middle(a)
                    .total_cmp(&self.middle(b))
                    .then(self.column(b).cmp(&self.column(a)))
            });
            for (link, y) in sorted.iter().zip(ports(sorted.len(), self.top(*node))) {
                in_y[*link] = y;
            }
        }
        // Ports a step shorter than MIN_STEP apart read as a kink: move one
        // to the other's height where its edge has room.
        for link in 0..count {
            let off = (out_y[link] - in_y[link]).abs();
            if exit[link].is_some() || off == 0.0 || off >= MIN_STEP {
                continue;
            }
            let (need, node) = ends[link];
            let into: Vec<f32> = (0..count)
                .filter(|other| *other != link && ends[*other].1 == node)
                .map(|other| in_y[other])
                .collect();
            let out: Vec<f32> = (0..count)
                .filter(|other| *other != link && ends[*other].0 == need && exit[*other].is_none())
                .map(|other| out_y[other])
                .collect();
            if fits(self.top(node), &into, in_y[link], out_y[link]) {
                in_y[link] = out_y[link];
            } else if fits(self.top(need), &out, out_y[link], in_y[link]) {
                out_y[link] = in_y[link];
            }
        }
        for (link, (need, node)) in ends.iter().enumerate() {
            let (from, to) = (self.column(*need), self.column(*node));
            if let Some(at) = exit[link] {
                self.spans[from].push((in_y[link], in_y[link]));
                self.tracks.push((in_y[link], at.x, column_x(to)));
            } else if to == from + 1 {
                self.spans[from].push((out_y[link], in_y[link]));
            }
        }
        // A link that skips columns turns in one gap, or steps through a
        // free height between two turns; the cheapest route wins, the
        // shortest links first.
        let mut skips: Vec<usize> = (0..count)
            .filter(|link| self.column(ends[*link].1) > self.column(ends[*link].0) + 1)
            .collect();
        skips.sort_by_key(|link| self.column(ends[*link].1) - self.column(ends[*link].0));
        let mut steps: Vec<(usize, f32, usize)> = vec![(0, 0.0, 0); count];
        let heights: Vec<f32> = (HEAD_H as usize..(height + ROW_GAP) as usize)
            .map(|y| y as f32)
            .collect();
        for link in skips {
            let (from, to) = (self.column(ends[link].0), self.column(ends[link].1));
            let (out, into) = (out_y[link], in_y[link]);
            let mut best: Option<(f32, usize, f32, usize)> = None;
            for first in from..to {
                if self.blocked(out, from + 1..first + 1) {
                    break;
                }
                for second in first..to {
                    if self.blocked(into, second + 1..to) {
                        continue;
                    }
                    let candidates = if first == second {
                        std::slice::from_ref(&out)
                    } else {
                        heights.as_slice()
                    };
                    for y in candidates.iter().copied() {
                        let mut cost = self.crossings(out, from + 1..first)
                            + self.crossings(into, second + 1..to)
                            + 0.001 * ((y - out).abs() + (y - into).abs());
                        if first == second {
                            cost += self.turn_cost(first, out, into);
                        } else {
                            let off_out = (y - out).abs();
                            let off_into = (y - into).abs();
                            if (off_out > 0.0 && off_out < MIN_STEP)
                                || (off_into > 0.0 && off_into < MIN_STEP)
                                || self.blocked(y, first + 1..second + 1)
                                || (off_out > 0.0
                                    && off_into > 0.0
                                    && self.near_port(y, [first, second]))
                                || self.clashes(y, gap_x(first), gap_x(second) + COLUMN_GAP)
                            {
                                continue;
                            }
                            cost += self.turn_cost(first, out, y)
                                + self.crossings(y, first + 1..second)
                                + self.turn_cost(second, y, into);
                        }
                        if best.is_none_or(|(least, ..)| cost < least) {
                            best = Some((cost, first, y, second));
                        }
                    }
                }
            }
            // No route clears every chip: turn in the first gap and pass
            // behind the chips at the node's height.
            let (_, first, y, second) = best.unwrap_or((0.0, from, into, from));
            let y = if first == second { into } else { y };
            steps[link] = (first, y, second);
            self.spans[first].push((out, y));
            if first != second {
                self.spans[second].push((y, into));
            }
            for gap in from + 1..first {
                self.spans[gap].push((out, out));
            }
            for gap in first + 1..second {
                self.spans[gap].push((y, y));
            }
            for gap in second + 1..to {
                self.spans[gap].push((into, into));
            }
            self.tracks
                .push((out, gap_x(from), gap_x(first) + COLUMN_GAP));
            self.tracks
                .push((y, gap_x(first), gap_x(second) + COLUMN_GAP));
            self.tracks.push((into, gap_x(second), column_x(to)));
        }
        // Each gap's turns, then their lanes.
        let mut turns: Vec<Vec<(usize, usize, Turn)>> = vec![Vec::new(); self.spans.len()];
        for (link, (need, node)) in ends.iter().enumerate() {
            let (from, to) = (self.column(*need), self.column(*node));
            let mut turn = |gap: usize, slot: usize, from: f32, to: f32| {
                if (from - to).abs() > f32::EPSILON {
                    turns[gap].push((link, slot, Turn { from, to }));
                }
            };
            if exit[link].is_some() {
            } else if to == from + 1 {
                turn(from, 0, out_y[link], in_y[link]);
            } else {
                let (first, y, second) = steps[link];
                turn(first, 0, out_y[link], y);
                if first != second {
                    turn(second, 1, y, in_y[link]);
                }
            }
        }
        let mut lane: Vec<[Option<f32>; 2]> = vec![[None; 2]; count];
        for (gap, gap_turns) in turns.iter().enumerate() {
            let shapes: Vec<Turn> = gap_turns.iter().map(|(.., turn)| *turn).collect();
            for ((link, slot, _), x) in gap_turns.iter().zip(lanes(&shapes, gap_x(gap))) {
                lane[*link][*slot] = Some(x);
            }
        }
        ends.iter()
            .enumerate()
            .map(|(link, (need, node))| {
                let end = Vec2::new(column_x(self.column(*node)), in_y[link]);
                let mut points = Vec::with_capacity(6);
                if let Some(at) = exit[link] {
                    points.extend([at, Vec2::new(at.x, end.y)]);
                } else {
                    let out = out_y[link];
                    points.push(Vec2::new(self.chips[*need].1.at.x + CHIP_W, out));
                    let y = if self.column(*node) == self.column(*need) + 1 {
                        end.y
                    } else {
                        steps[link].1
                    };
                    if let Some(x) = lane[link][0] {
                        points.extend([Vec2::new(x, out), Vec2::new(x, y)]);
                    }
                    if let Some(x) = lane[link][1] {
                        points.extend([Vec2::new(x, y), Vec2::new(x, end.y)]);
                    }
                }
                points.push(end);
                straighten(points)
            })
            .collect()
    }
}

/// `points` without repeats and without a middle point on a straight run.
fn straighten(points: Vec<Vec2>) -> Vec<Vec2> {
    let mut kept: Vec<Vec2> = Vec::with_capacity(points.len());
    for point in points {
        if kept.last() == Some(&point) {
            continue;
        }
        if let [.., before, last] = kept.as_slice() {
            let straight = (before.x == last.x && last.x == point.x)
                || (before.y == last.y && last.y == point.y);
            if straight {
                kept.pop();
            }
        }
        kept.push(point);
    }
    kept
}

/// The runs that draw the path through `points`, each [`LINK_W`] thick. A
/// run reaches half a line past an inner corner so the two runs meet
/// square; the ends stop at the chip edges.
fn runs(points: &[Vec2]) -> Vec<Rect> {
    let half = LINK_W / 2.0;
    let last = points.len().saturating_sub(2);
    points
        .windows(2)
        .enumerate()
        .map(|(index, pair)| {
            let dir = (pair[1] - pair[0]).normalize_or_zero();
            let start = if index > 0 {
                pair[0] - dir * half
            } else {
                pair[0]
            };
            let end = if index < last {
                pair[1] + dir * half
            } else {
                pair[1]
            };
            let mut run = Rect::from_corners(start, end);
            if dir.x == 0.0 {
                run.min.x -= half;
                run.max.x += half;
            } else {
                run.min.y -= half;
                run.max.y += half;
            }
            run
        })
        .collect()
}
