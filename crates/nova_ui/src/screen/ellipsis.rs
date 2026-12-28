//! One-line text that ends in `...` when its cell is too narrow.
//!
//! A `NoWrap` label in a clipped cell loses its tail without a sign that
//! anything is missing. [`EllipsisText`] holds the whole text; the fitter
//! shortens what the label draws and restores it when the cell widens.

use bevy::{
    prelude::*,
    text::{ComputedTextBlock, TextLayoutInfo},
};

/// What a shortened text ends in.
const ELLIPSIS: &str = "...";

/// The whole text of a one-line label that shortens to fit its cell.
///
/// Put it on a `Text` node with `LineBreak::NoWrap` whose parent is the cell:
/// a node with `min_width: px(0)` and `Overflow::clip()`, so the cell can be
/// narrower than the text. Replace the component to change the text.
#[derive(Component, Clone, Debug, PartialEq, Eq)]
#[require(EllipsisFit)]
pub struct EllipsisText(pub String);

/// What [`fit_ellipsis_texts`] remembers of one label.
///
/// The cut belongs to one text: `source` is the whole text it was made for,
/// so a replaced text shows whole and is fitted again, even when the old cut
/// happens to be a prefix of the new text. `overflowed_at` is the cell width,
/// in physical px, at which the text was last cut, zero while the whole text
/// shows.
///
/// A cut text goes back to the whole text only when its cell is wider than
/// `overflowed_at`. Asking whether the whole text would fit needs its width,
/// and the one way to learn that is to lay it out; at an unchanged cell width
/// that answer is already known, and asking again would flip the label
/// between the two texts every frame.
#[derive(Component, Clone, Debug, Default, PartialEq)]
pub struct EllipsisFit {
    source: String,
    overflowed_at: f32,
}

/// One place the shown text may be cut: a laid-out glyph starts at byte
/// `byte`, `x` physical px from the left edge of the text. The last edge of a
/// text is its end.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Edge {
    byte: usize,
    x: f32,
}

/// Fit each [`EllipsisText`] to its cell with [`fit`]. It reads this frame's
/// text layout, so a cut or restored text draws one frame after its label
/// spawns, its text changes or its cell resizes.
pub(crate) fn fit_ellipsis_texts(
    mut labels: Query<(
        &EllipsisText,
        &mut EllipsisFit,
        &mut Text,
        &TextLayoutInfo,
        &ComputedTextBlock,
        &ChildOf,
    )>,
    cells: Query<&ComputedNode>,
) {
    for (full, mut state, mut text, layout, block, child_of) in &mut labels {
        // A new text has no layout yet: draw it whole and fit it next frame.
        // The content decides, not the change tick: a surface that writes
        // the same text again every frame leaves the cut one alone.
        let replaced = state.source != full.0;
        if replaced || (text.0 != full.0 && !is_cut_of(&text.0, &full.0)) {
            if text.0 != full.0 {
                text.0.clone_from(&full.0);
            }
            if replaced {
                state.source.clone_from(&full.0);
            }
            if state.overflowed_at != 0.0 {
                state.overflowed_at = 0.0;
            }
            continue;
        }
        let Ok(cell) = cells.get(child_of.parent()) else {
            continue;
        };
        // Both widths are physical px: the text layout keeps its size
        // unscaled, and so does the cell's computed node.
        let shown_width = layout.size.x;
        let width = cell.content_box().size().x;
        let Some((fitted, overflowed_at)) =
            fit(&full.0, &text.0, shown_width, width, &state, || {
                measured_edges(block)
            })
        else {
            continue;
        };
        if text.0 != fitted {
            text.0 = fitted;
        }
        if state.overflowed_at != overflowed_at {
            state.overflowed_at = overflowed_at;
        }
    }
}

/// Whether `shown` is `full` cut to a prefix with the ellipsis after it.
fn is_cut_of(shown: &str, full: &str) -> bool {
    shown
        .strip_suffix(ELLIPSIS)
        .is_some_and(|kept| full.starts_with(kept))
}

/// Where a laid-out text starts each glyph, from the shaper's own clusters.
///
/// The shaper reports a base plus its combining mark, or an emoji ZWJ
/// sequence, as several clusters of which only the first holds the glyphs;
/// the rest are ligature continuations, and a cut before one would draw half
/// of the glyph. `x` adds the cluster advances in logical order, so the text
/// must be left to right and on one line, as an `EllipsisText` is.
fn measured_edges(block: &ComputedTextBlock) -> Vec<Edge> {
    let mut edges = Vec::new();
    let mut x = 0.0;
    let mut end = 0;
    if let Some(line) = block.buffer().lines().next() {
        for run in line.runs() {
            for cluster in run.clusters() {
                let range = cluster.text_range();
                if !cluster.is_ligature_continuation() {
                    edges.push(Edge {
                        byte: range.start,
                        x,
                    });
                }
                x += cluster.advance();
                end = range.end;
            }
        }
    }
    edges.push(Edge { byte: end, x });
    edges
}

/// A cell must be this much wider than at the last cut, in physical px,
/// before the whole text is tried again: under it the difference is the
/// layout's own rounding.
const REGROW_PX: f32 = 0.5;

/// The text a `width` cell shows for `full`, and the cell width it was cut
/// at (zero for the whole text), given the `shown` text laid out
/// `shown_width` wide, or `None` to keep both. The widths are physical px.
/// `edges` measures the shown text and is asked for only when it overflows.
///
/// An overflowing text is cut to the longest prefix, ending where a glyph
/// starts, whose measured width plus the ellipsis fits; see [`cut`]. A cut
/// text goes back to the whole text when its cell is wider than at the cut,
/// and the next frame cuts it for the new width if it still overflows.
fn fit(
    full: &str,
    shown: &str,
    shown_width: f32,
    width: f32,
    state: &EllipsisFit,
    edges: impl FnOnce() -> Vec<Edge>,
) -> Option<(String, f32)> {
    // Not laid out yet: nothing is measured.
    if shown.is_empty() || shown_width <= 0.0 {
        return None;
    }
    if shown_width > width {
        // The bare ellipsis is the shortest cut. A cell narrower than it has
        // nothing left to drop, so it is not measured again each frame.
        if shown == ELLIPSIS {
            return None;
        }
        return Some((cut(full, shown, &edges(), width), width));
    }
    (shown != full && width > state.overflowed_at + REGROW_PX).then(|| (full.to_string(), 0.0))
}

/// `full` cut at a glyph start, with the ellipsis after it, for a `width`
/// cell, from the `edges` of the overflowing `shown` text.
///
/// The cut is the longest that fits and always shorter than `shown`, so at
/// one cell width the text only gets shorter and settles. The ellipsis width
/// is read from `shown` when it ends in one. A whole text has none to
/// measure: it is three of the narrowest glyph advance in the text, exact for
/// the monospace UI font and never too wide, and the next frame measures the
/// real one and cuts again if it overflows.
fn cut(full: &str, shown: &str, edges: &[Edge], width: f32) -> String {
    let kept_len = if shown == full {
        None
    } else {
        shown
            .strip_suffix(ELLIPSIS)
            .filter(|kept| full.starts_with(kept))
            .map(str::len)
    };
    let end = edges.last().map_or(0.0, |edge| edge.x);
    let measured = kept_len.and_then(|len| {
        edges
            .iter()
            .find(|edge| edge.byte == len)
            .map(|edge| end - edge.x)
    });
    let ellipsis = measured.unwrap_or_else(|| {
        let narrowest = edges
            .windows(2)
            .map(|pair| pair[1].x - pair[0].x)
            .filter(|advance| *advance > 0.0)
            .fold(f32::INFINITY, f32::min);
        if narrowest.is_finite() {
            narrowest * ELLIPSIS.len() as f32
        } else {
            0.0
        }
    });
    let limit = kept_len.unwrap_or(full.len());
    let kept = edges
        .iter()
        .filter(|edge| edge.byte < limit && full.is_char_boundary(edge.byte))
        .take_while(|edge| (edge.x + ellipsis).ceil() <= width)
        .last()
        .map_or("", |edge| &full[..edge.byte]);
    format!("{}{ELLIPSIS}", kept.trim_end())
}

/// Wire the fitter.
pub(crate) fn build(app: &mut App) {
    // Reads the frame's text layout, which the UI writes in PostLayout.
    app.add_systems(
        PostUpdate,
        fit_ellipsis_texts.after(bevy::ui::UiSystems::PostLayout),
    );
}
