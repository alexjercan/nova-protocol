//! The narrow layout: what a page changes where the UI has no room for a
//! list beside its detail.
//!
//! A part that changes carries a [`NarrowFitType`]; [`fit_narrow_parts`]
//! writes its [`Node`] before the layout, so a part never shows a frame in
//! the wrong shape.

use bevy::{prelude::*, ui::UiScale, window::PrimaryWindow};

use super::{
    metrics::{GAP, GAP_L, GAP_S},
    table::{ColumnNarrowType, ColumnWidthType},
};

/// The narrowest UI, in logical px, that holds a detail panel beside its
/// list or view. Under it the detail stands below, or a 640 px window at
/// 150% leaves the list no width.
pub const BESIDE_MIN_W: f32 = 760.0;

/// The width the UI lays out in, in logical px: the window's logical width
/// over the [`UiScale`]. `Window::width` is before the scale, so at 150% on a
/// 1280 px window the UI has 853 px. Every layout breakpoint reads this.
pub fn ui_width(window: &Window, scale: &UiScale) -> f32 {
    window.width() / scale.0
}

/// How a part changes in a UI narrower than [`BESIDE_MIN_W`]. The named
/// [`Node`] fields are this component's: their owner does not write them.
#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub enum NarrowFitType {
    /// A row of panels, `gap` apart: a column, [`GAP`] apart.
    Stack {
        /// The gap of the row.
        gap: f32,
    },
    /// A column `width` px wide: the whole width and `height` percent of the
    /// page.
    Below {
        /// The width beside the other panel.
        width: f32,
        /// The share of the page's height below it, in percent.
        height: f32,
    },
    /// A detail panel `width` px wide: the whole width, half the page's
    /// height, and [`TightScroll`](Self::TightScroll) padding.
    Detail {
        /// The width beside the other panel.
        width: f32,
    },
    /// [`GAP_L`] padding and row gap: [`GAP`] padding, [`GAP_S`] row gap.
    Tight,
    /// [`Tight`](Self::Tight), but [`GAP_L`] at the sides: the room an edge
    /// scroll bar takes.
    TightScroll,
    /// A flex node: not shown.
    Hidden,
    /// A table cell: its column's narrow width.
    Cell {
        /// The column's width.
        width: ColumnWidthType,
        /// The column's change.
        narrow: ColumnNarrowType,
    },
}

impl NarrowFitType {
    /// Write this part's fields into `node`.
    fn fit(self, node: &mut Node, narrow: bool) {
        let below = |node: &mut Node, width: f32, height: f32| {
            (node.width, node.height) = if narrow {
                (percent(100), percent(height))
            } else {
                (px(width), Val::Auto)
            };
        };
        let tight = |node: &mut Node, side: f32| {
            let (padding, gap) = if narrow { (GAP, GAP_S) } else { (GAP_L, GAP_L) };
            node.padding = UiRect::axes(px(if narrow { side } else { GAP_L }), px(padding));
            node.row_gap = px(gap);
        };
        match self {
            Self::Stack { gap } => {
                node.flex_direction = if narrow {
                    FlexDirection::Column
                } else {
                    FlexDirection::Row
                };
                node.column_gap = px(gap);
                node.row_gap = px(GAP);
            }
            Self::Below { width, height } => below(node, width, height),
            Self::Detail { width } => {
                below(node, width, 50.0);
                tight(node, GAP_L);
            }
            Self::Tight => tight(node, GAP),
            Self::TightScroll => tight(node, GAP_L),
            Self::Hidden => {
                node.display = if narrow { Display::None } else { Display::Flex };
            }
            Self::Cell {
                width,
                narrow: change,
            } => {
                let (width, shown) = match (narrow, change) {
                    (false, _) | (true, ColumnNarrowType::Same) => (width, true),
                    (true, ColumnNarrowType::Width(width)) => (width, true),
                    (true, ColumnNarrowType::Hidden) => (width, false),
                };
                (node.width, node.flex_grow, node.flex_basis) = width.flex();
                node.display = if shown { Display::Flex } else { Display::None };
            }
        }
    }
}

/// Fit each new part, and every part when the UI crosses [`BESIDE_MIN_W`].
pub(super) fn fit_narrow_parts(
    q_window: Query<&Window, With<PrimaryWindow>>,
    scale: Option<Res<UiScale>>,
    mut was_narrow: Local<bool>,
    mut q_part: Query<(Ref<NarrowFitType>, &mut Node)>,
) {
    let (Ok(window), Some(scale)) = (q_window.single(), scale) else {
        return;
    };
    let narrow = ui_width(window, &scale) < BESIDE_MIN_W;
    let crossed = *was_narrow != narrow;
    *was_narrow = narrow;
    for (part, mut node) in &mut q_part {
        if !crossed && !part.is_changed() {
            continue;
        }
        let mut fit = node.clone();
        part.fit(&mut fit, narrow);
        node.set_if_neq(fit);
    }
}

#[cfg(test)]
mod tests {
    use bevy::window::WindowResolution;

    use super::*;

    #[test]
    fn a_narrow_ui_stacks_the_detail_and_a_wide_one_puts_it_back() {
        let mut app = App::new();
        app.insert_resource(UiScale(1.5))
            .add_systems(Update, fit_narrow_parts);
        let window = app
            .world_mut()
            .spawn((
                PrimaryWindow,
                Window {
                    resolution: WindowResolution::new(640, 600),
                    ..default()
                },
            ))
            .id();
        let mut part = |fit: NarrowFitType| app.world_mut().spawn((fit, Node::default())).id();
        let split = part(NarrowFitType::Stack { gap: 16.0 });
        let detail = part(NarrowFitType::Detail { width: 360.0 });
        let dropped = part(NarrowFitType::Cell {
            width: ColumnWidthType::Px(90.0),
            narrow: ColumnNarrowType::Hidden,
        });
        let node = |app: &App, part| app.world().get::<Node>(part).expect("a part").clone();

        app.update();
        assert_eq!(node(&app, split).flex_direction, FlexDirection::Column);
        assert_eq!(node(&app, detail).width, percent(100));
        assert_eq!(node(&app, detail).height, percent(50));
        assert_eq!(node(&app, dropped).display, Display::None);

        app.world_mut()
            .get_mut::<Window>(window)
            .expect("the window")
            .resolution
            .set(1280.0, 720.0);
        app.update();
        assert_eq!(node(&app, split).flex_direction, FlexDirection::Row);
        assert_eq!(node(&app, detail).width, px(360));
        assert_eq!(node(&app, detail).height, Val::Auto);
        assert_eq!(node(&app, detail).padding, UiRect::all(px(GAP_L)));
        assert_eq!(node(&app, dropped).display, Display::Flex);
        assert_eq!(node(&app, dropped).width, px(90));
    }
}
