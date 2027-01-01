//! The two sizes of the main menu: the list of entries on the right and the
//! notice corner on the left.
//!
//! The full size needs a window with room for both. In a smaller one, such as
//! 640x600 at 150%, every part takes its compact measure, so the list fits
//! without scrolling and the corner stays clear of it.

use bevy::{prelude::*, ui::UiScale, window::PrimaryWindow};
use nova_ui::widget::{
    metrics::{GAP, GAP_L, GAP_S, GAP_XL, PANEL_PAD_MENU},
    ui_width, TileRowSizeType, BESIDE_MIN_W,
};

/// The least UI height, in logical px, that holds the full-size list with
/// every entry.
const FULL_MIN_H: f32 = 620.0;

/// Which of its two sizes the main menu has. Written by [`fit_menu`].
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum MenuRoomType {
    /// The desktop size.
    #[default]
    Full,
    /// The size for a narrow or a short window.
    Compact,
}

impl MenuRoomType {
    /// The size for a UI of `width` by `height` logical px.
    fn of(width: f32, height: f32) -> Self {
        if width < BESIDE_MIN_W || height < FULL_MIN_H {
            Self::Compact
        } else {
            Self::Full
        }
    }
}

/// A part of the main menu that [`fit_menu`] measures. The [`Node`] and font
/// fields that its size sets are this component's; the spawn site leaves them
/// out.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum MenuFitType {
    /// The window-sized frame that centres the list on the right.
    Frame,
    /// The dark fall-off behind the list.
    Shade,
    /// The game's name over the list.
    Title,
    /// The scrolling row that holds the entries.
    List,
    /// The column of the entry groups.
    Groups,
    /// One group of entries.
    Group,
    /// The notice corner.
    Corner,
    /// The box of one notice.
    Notice,
    /// The words of a notice.
    NoticeText,
}

impl MenuFitType {
    fn fit(
        self,
        room: MenuRoomType,
        node: &mut Node,
        font: Option<Mut<TextFont>>,
        shade: Option<Mut<BackgroundGradient>>,
    ) {
        let pick = |full: f32, compact: f32| match room {
            MenuRoomType::Full => full,
            MenuRoomType::Compact => compact,
        };
        let size = |size: f32| {
            if let Some(mut font) = font {
                font.font_size = FontSize::Px(size);
            }
        };
        match self {
            Self::Frame => {
                node.padding = UiRect::axes(px(pick(64.0, GAP_L)), px(pick(PANEL_PAD_MENU, GAP)));
                node.row_gap = px(pick(18.0, 7.0));
            }
            Self::Shade => {
                node.width = px(pick(620.0, 330.0));
                if let Some(mut shade) = shade {
                    *shade = list_shade(room);
                }
            }
            Self::Title => size(pick(44.0, 24.0)),
            Self::List => node.width = px(pick(300.0, 208.0)),
            Self::Groups => node.row_gap = px(pick(GAP_XL, 6.0)),
            Self::Group => node.row_gap = px(pick(GAP_S, 0.0)),
            Self::Corner => {
                node.left = px(pick(40.0, GAP_L));
                node.bottom = px(pick(40.0, GAP_L));
            }
            Self::Notice => {
                node.padding = UiRect::all(px(pick(GAP_L, GAP)));
                node.row_gap = px(pick(GAP, 6.0));
            }
            Self::NoticeText => size(pick(13.0, 11.0)),
        }
    }
}

/// The shade behind the list: black, strongest at the window's right edge.
/// The entries have no box, and a bright rock or station can stand behind
/// them.
fn list_shade(room: MenuRoomType) -> BackgroundGradient {
    let (edge, middle, at) = match room {
        MenuRoomType::Full => (0.84, 0.6, 52.0),
        MenuRoomType::Compact => (0.88, 0.76, 62.0),
    };
    let black = |alpha: f32| Color::BLACK.with_alpha(alpha);
    BackgroundGradient(vec![LinearGradient::new(
        LinearGradient::TO_LEFT,
        vec![
            ColorStop::percent(black(edge), 0.0),
            ColorStop::percent(black(middle), at),
            ColorStop::percent(black(0.0), 100.0),
        ],
    )
    .in_color_space(InterpolationColorSpace::Srgba)
    .into()])
}

/// Size each new part of the menu, and every part when the window crosses
/// between the two sizes.
pub(crate) fn fit_menu(
    window: Single<&Window, With<PrimaryWindow>>,
    scale: Res<UiScale>,
    mut room: ResMut<MenuRoomType>,
    mut parts: Query<(
        Ref<MenuFitType>,
        &mut Node,
        Option<&mut TextFont>,
        Option<&mut BackgroundGradient>,
    )>,
    mut rows: Query<&mut TileRowSizeType>,
) {
    let now = MenuRoomType::of(ui_width(&window, &scale), window.height() / scale.0);
    let crossed = room.set_if_neq(now);
    for (part, mut node, font, shade) in &mut parts {
        if crossed || part.is_added() {
            part.fit(now, &mut node, font, shade);
        }
    }
    let size = match now {
        MenuRoomType::Full => TileRowSizeType::Full,
        MenuRoomType::Compact => TileRowSizeType::Compact,
    };
    for mut row in &mut rows {
        row.set_if_neq(size);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_window_too_narrow_or_too_short_for_the_full_list_takes_the_compact_one() {
        assert_eq!(MenuRoomType::of(1280.0, 720.0), MenuRoomType::Full);
        // 1280x720 at 150%.
        assert_eq!(MenuRoomType::of(853.3, 480.0), MenuRoomType::Compact);
        // 640x600 at 150%.
        assert_eq!(MenuRoomType::of(426.7, 400.0), MenuRoomType::Compact);
        assert_eq!(MenuRoomType::of(640.0, 900.0), MenuRoomType::Compact);
    }
}
