//! What the user draws on the picture.
//!
//! A mark is kept in the pixels of the picture, so it stays on its spot
//! whatever the size of the box. The box paints it with egui, and
//! [`marked`] paints the same strokes into the file.

use image::{Rgba, RgbaImage};
use nova_debug::bevy_egui::egui::{
    self,
    epaint::text::{FontDefinitions, Fonts, TextOptions},
    pos2, vec2, Color32, FontId, Pos2, Vec2,
};

/// Seen on a dark sky and on a bright planet, with [`EDGE`] around it.
const INK: Color32 = Color32::from_rgb(255, 64, 128);
const EDGE: Color32 = Color32::BLACK;

/// Of the height of the picture: 4 pixels at 1080.
const WIDTH_SHARE: f32 = 1.0 / 270.0;
/// The height of the letters: 32 pixels at 1080.
const TEXT_SHARE: f32 = 8.0 / 270.0;
/// The two short lines of an arrow head.
const HEAD_LENGTH: f32 = 6.0;
const HEAD_ANGLE: f32 = 0.45;

/// The tools of the box.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum MarkType {
    /// A rectangle around something.
    #[default]
    Box,
    /// Points from the first place to the second.
    Arrow,
    /// A straight line.
    Line,
    /// Free drawing.
    Pen,
    /// A short text at a place.
    Text,
}

impl MarkType {
    /// Every tool with its name on the button.
    pub const ALL: [(Self, &'static str); 5] = [
        (Self::Box, "Box"),
        (Self::Arrow, "Arrow"),
        (Self::Line, "Line"),
        (Self::Pen, "Pen"),
        (Self::Text, "Text"),
    ];
}

/// One mark, in pixels of the picture.
#[derive(Debug, Clone, PartialEq)]
pub struct Mark {
    /// The tool that made it.
    pub kind: MarkType,
    /// The path of the pen. Any other mark has its two ends, a text only its
    /// left top corner.
    pub points: Vec<Pos2>,
    /// The words of a text.
    pub text: String,
}

impl Mark {
    /// Start a mark where the user pressed.
    pub fn start(kind: MarkType, at: Pos2) -> Self {
        Self {
            kind,
            points: vec![at],
            text: String::new(),
        }
    }

    /// Follow the pointer.
    pub fn drag(&mut self, to: Pos2) {
        match self.kind {
            MarkType::Pen => {
                if self.points.last() != Some(&to) {
                    self.points.push(to);
                }
            }
            MarkType::Text => {}
            MarkType::Box | MarkType::Arrow | MarkType::Line => {
                self.points.truncate(1);
                self.points.push(to);
            }
        }
    }

    /// Whether it shows anything: a click without a drag makes no line, and an
    /// empty text no words.
    pub fn is_visible(&self) -> bool {
        match self.kind {
            MarkType::Text => !self.text.trim().is_empty(),
            _ => self.points.len() > 1 && self.points.iter().any(|at| *at != self.points[0]),
        }
    }

    /// The straight lines of the mark.
    fn strokes(&self, width: f32) -> Vec<[Pos2; 2]> {
        let pairs = |points: &[Pos2]| points.windows(2).map(|pair| [pair[0], pair[1]]).collect();
        let (Some(&from), Some(&to)) = (self.points.first(), self.points.last()) else {
            return Vec::new();
        };
        match self.kind {
            MarkType::Text => Vec::new(),
            MarkType::Pen | MarkType::Line => pairs(&self.points),
            MarkType::Box => {
                let (right, left) = (pos2(to.x, from.y), pos2(from.x, to.y));
                pairs(&[from, right, to, left, from])
            }
            MarkType::Arrow => {
                let back = (from - to).normalized() * (HEAD_LENGTH * width);
                let side = |angle: f32| {
                    let (sin, cos) = angle.sin_cos();
                    to + vec2(back.x * cos - back.y * sin, back.x * sin + back.y * cos)
                };
                vec![[from, to], [to, side(HEAD_ANGLE)], [to, side(-HEAD_ANGLE)]]
            }
        }
    }
}

/// The passes over a stroke or a text: a dark edge, then the ink.
fn passes(width: f32) -> [(f32, Color32); 2] {
    [(width * 2.0, EDGE), (width, INK)]
}

/// Where the dark copies of a text go, in stroke widths.
const TEXT_EDGES: [Vec2; 4] = [
    vec2(-0.5, 0.0),
    vec2(0.5, 0.0),
    vec2(0.0, -0.5),
    vec2(0.0, 0.5),
];

/// Paint the marks over the picture in the box. `scale` is from its pixels to
/// the points of egui, and `origin` is its left top corner.
pub(crate) fn paint<'a>(
    painter: &egui::Painter,
    marks: impl IntoIterator<Item = &'a Mark>,
    picture_height: f32,
    origin: Pos2,
    scale: f32,
) {
    let place = |at: Pos2| origin + at.to_vec2() * scale;
    let width = picture_height * WIDTH_SHARE;
    for mark in marks {
        for (width, color) in passes(width) {
            for [from, to] in mark.strokes(picture_height * WIDTH_SHARE) {
                let ends = [place(from), place(to)];
                painter.line_segment(ends, (width * scale, color));
                for end in ends {
                    painter.circle_filled(end, width * scale / 2.0, color);
                }
            }
        }
        if mark.kind == MarkType::Text {
            let font = FontId::proportional(picture_height * TEXT_SHARE * scale);
            let at = place(mark.points[0]);
            let write = |offset: Vec2, color| {
                let at = at + offset * width * scale;
                painter.text(at, egui::Align2::LEFT_TOP, &mark.text, font.clone(), color);
            };
            for offset in TEXT_EDGES {
                write(offset, EDGE);
            }
            write(Vec2::ZERO, INK);
        }
    }
}

/// A copy of the picture with the marks in it.
pub fn marked(picture: &RgbaImage, marks: &[Mark]) -> RgbaImage {
    let mut picture = picture.clone();
    #[expect(
        clippy::cast_precision_loss,
        reason = "no screen has 2^24 rows of pixels"
    )]
    let height = picture.height() as f32;
    let width = height * WIDTH_SHARE;
    for mark in marks {
        for (width, color) in passes(width) {
            // One stroke at a time would blend the soft edges twice where two
            // of them meet.
            let strokes = mark.strokes(height * WIDTH_SHARE);
            draw_strokes(&mut picture, &strokes, width / 2.0, color);
        }
        if mark.is_visible() && mark.kind == MarkType::Text {
            draw_text(&mut picture, mark, height * TEXT_SHARE, width);
        }
    }
    picture
}

/// Fill every pixel nearer than `radius` to one of the strokes.
fn draw_strokes(picture: &mut RgbaImage, strokes: &[[Pos2; 2]], radius: f32, color: Color32) {
    let mut cover = std::collections::HashMap::new();
    for &[from, to] in strokes {
        let area = egui::Rect::from_two_pos(from, to).expand(radius + 1.0);
        let along = to - from;
        for (x, y) in pixels(area, picture) {
            let at = center(x, y);
            let share = if along == Vec2::ZERO {
                0.0
            } else {
                ((at - from).dot(along) / along.length_sq()).clamp(0.0, 1.0)
            };
            let distance = at.distance(from + along * share);
            let alpha = (radius + 0.5 - distance).clamp(0.0, 1.0);
            let most: &mut f32 = cover.entry((x, y)).or_default();
            *most = most.max(alpha);
        }
    }
    for ((x, y), alpha) in cover {
        blend(picture.get_pixel_mut(x, y), color, alpha);
    }
}

/// Copy the letters from the font of egui.
fn draw_text(picture: &mut RgbaImage, mark: &Mark, size: f32, width: f32) {
    let mut fonts = Fonts::new(TextOptions::default(), FontDefinitions::default());
    // One point is one pixel here.
    let mut view = fonts.with_pixels_per_point(1.0);
    let galley = view.layout_no_wrap(mark.text.clone(), FontId::proportional(size), INK);
    let atlas = view.image();
    let mut write = |offset: Vec2, color| {
        for row in &galley.rows {
            for glyph in &row.glyphs {
                let uv = glyph.uv_rect;
                let corner = mark.points[0]
                    + offset * width
                    + row.pos.to_vec2()
                    + glyph.pos.to_vec2()
                    + uv.offset;
                let [columns, lines] = [0, 1].map(|axis| u32::from(uv.max[axis] - uv.min[axis]));
                let area =
                    egui::Rect::from_min_size(corner.round(), vec2(columns as f32, lines as f32));
                for (x, y) in pixels(area.shrink(0.5), picture) {
                    let from = center(x, y) - area.min;
                    let texel = [
                        usize::from(uv.min[0]) + from.x as usize,
                        usize::from(uv.min[1]) + from.y as usize,
                    ];
                    let alpha = f32::from(atlas[(texel[0], texel[1])].a()) / 255.0;
                    blend(picture.get_pixel_mut(x, y), color, alpha);
                }
            }
        }
    };
    for offset in TEXT_EDGES {
        write(offset, EDGE);
    }
    write(Vec2::ZERO, INK);
}

fn center(x: u32, y: u32) -> Pos2 {
    pos2(x as f32 + 0.5, y as f32 + 0.5)
}

/// The pixels of the picture that touch an area.
fn pixels(area: egui::Rect, picture: &RgbaImage) -> impl Iterator<Item = (u32, u32)> {
    // A negative number becomes 0.
    let range = |from: f32, to: f32, end: u32| (from as u32).min(end)..(to.ceil() as u32).min(end);
    let columns = range(area.min.x, area.max.x, picture.width());
    range(area.min.y, area.max.y, picture.height())
        .flat_map(move |y| columns.clone().map(move |x| (x, y)))
}

fn blend(pixel: &mut Rgba<u8>, color: Color32, alpha: f32) {
    for (old, new) in pixel.0.iter_mut().zip([color.r(), color.g(), color.b()]) {
        *old = (f32::from(*old) + (f32::from(new) - f32::from(*old)) * alpha).round() as u8;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const INK_PIXEL: [u8; 3] = [INK.r(), INK.g(), INK.b()];

    /// Draws one mark into a grey picture of 540 x 270: a stroke is one pixel
    /// wide there.
    fn draw(kind: MarkType, points: &[Pos2], text: &str) -> RgbaImage {
        let mut mark = Mark::start(kind, points[0]);
        for point in &points[1..] {
            mark.drag(*point);
        }
        mark.text = text.to_owned();
        assert!(mark.is_visible());
        marked(
            &RgbaImage::from_pixel(540, 270, Rgba([90, 90, 90, 255])),
            &[mark],
        )
    }

    fn is_ink(picture: &RgbaImage, x: u32, y: u32) -> bool {
        picture.get_pixel(x, y).0[..3] == INK_PIXEL
    }

    #[test]
    fn a_box_has_four_sides_and_an_empty_middle() {
        // Drawn from the right bottom corner to the left top one.
        let picture = draw(MarkType::Box, &[pos2(100.5, 60.5), pos2(20.5, 10.5)], "");
        for (x, y) in [(20, 30), (100, 30), (60, 10), (60, 60)] {
            assert!(is_ink(&picture, x, y), "{x} {y}");
        }
        assert_eq!(picture.get_pixel(60, 30).0, [90, 90, 90, 255]);
        assert_eq!(picture.get_pixel(110, 30).0, [90, 90, 90, 255]);
    }

    #[test]
    fn the_arrow_head_is_at_the_second_place() {
        let picture = draw(MarkType::Arrow, &[pos2(20.5, 50.5), pos2(100.5, 50.5)], "");
        assert!(is_ink(&picture, 60, 50));
        let ink = |columns: std::ops::Range<u32>| {
            let place = columns.flat_map(|x| (40..50).map(move |y| (x, y)));
            // A slanted line this thin has only soft pixels.
            place
                .filter(|(x, y)| picture.get_pixel(*x, *y).0[0] > 170)
                .count()
        };
        assert!(ink(90..101) > 0);
        assert_eq!(ink(10..90), 0);
    }

    #[test]
    fn a_text_stands_at_its_place() {
        let picture = draw(MarkType::Text, &[pos2(200.0, 100.0)], "HERE");
        let ink: Vec<_> = picture
            .enumerate_pixels()
            .filter(|(_, _, pixel)| pixel.0[0] > 200)
            .map(|(x, y, _)| (x, y))
            .collect();
        assert!(ink.len() > 20, "{}", ink.len());
        assert!(ink
            .iter()
            .all(|(x, y)| (200..240).contains(x) && (100..112).contains(y)));
    }

    #[test]
    fn a_mark_can_leave_the_picture() {
        draw(
            MarkType::Line,
            &[pos2(-50.0, -50.0), pos2(900.0, 900.0)],
            "",
        );
        draw(MarkType::Text, &[pos2(530.0, 265.0)], "At the edge");
    }

    #[test]
    fn a_click_is_no_mark() {
        for (kind, _) in MarkType::ALL {
            let mut mark = Mark::start(kind, pos2(1.0, 1.0));
            assert!(!mark.is_visible());
            mark.drag(pos2(1.0, 1.0));
            assert!(!mark.is_visible(), "{kind:?}");
        }
    }
}
