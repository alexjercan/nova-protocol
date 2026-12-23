//! Draw the achievement art from the catalog.
//!
//! ```fish
//! # The menu's badge masks, written into the asset tree:
//! nix develop --command cargo run -p nova_achievements --example achievement_art -- glyphs
//! # The Steamworks Bulk Import files:
//! nix develop --command cargo run -p nova_achievements --example achievement_art -- steam /tmp/steam-achievements
//! ```
//!
//! `glyphs` writes one white-on-transparent mask per
//! [`AchievementGlyphType`] to `assets/icons/achievements/`; the menu tints
//! it with the theme. Rerun it after changing a glyph; never edit the PNGs.
//!
//! `steam` writes the definitions CSV, the English localization CSV, and a
//! 256x256 achieved and unachieved PNG per achievement. Drag every file onto
//! Steamworks > Stats & Achievements > Bulk Import/Export. The format follows
//! Valve's achievements guide and Steamworks' own export: definitions keyed by
//! `api_name`, names and descriptions in the localization file (`field` =
//! `name` or `description`), icons named `<api_name>_ACHIEVED.png` and
//! `<api_name>_UNACHIEVED.png`. The API name is the catalog id the game passes
//! to Steam, so the catalog is the one source.
//!
//! The glyphs are the design handoff's (`tasks/20261220-193356/
//! achievements-design.html`). A Steam icon draws one on the Phosphor badge;
//! a tiered set shares a glyph and adds one pip per tier.

use std::{fs, path::PathBuf};

use nova_achievements::prelude::{AchievementGlyphType, AchievementType};
use tiny_skia::{
    Color, FillRule, LineCap, LineJoin, Paint, Path, PathBuilder, Pixmap, Rect, Stroke, Transform,
};

/// Steam's recommended icon edge, in px.
const ICON_PX: u32 = 256;

/// One stroked or filled shape of a glyph.
struct Shape {
    path: Path,
    /// Stroke width in glyph units; `None` fills.
    stroke: Option<f32>,
}

fn stroked(path: Option<Path>, width: f32) -> Shape {
    Shape {
        path: path.expect("a glyph path is well formed"),
        stroke: Some(width),
    }
}

fn filled(path: Option<Path>) -> Shape {
    Shape {
        path: path.expect("a glyph path is well formed"),
        stroke: None,
    }
}

fn rect(x: f32, y: f32, w: f32, h: f32) -> Option<Path> {
    Rect::from_xywh(x, y, w, h).map(PathBuilder::from_rect)
}

fn line(x1: f32, y1: f32, x2: f32, y2: f32) -> Option<Path> {
    let mut pb = PathBuilder::new();
    pb.move_to(x1, y1);
    pb.line_to(x2, y2);
    pb.finish()
}

fn polygon(points: &[(f32, f32)]) -> Option<Path> {
    let mut pb = PathBuilder::new();
    pb.move_to(points[0].0, points[0].1);
    for &(x, y) in &points[1..] {
        pb.line_to(x, y);
    }
    pb.close();
    pb.finish()
}

/// Append an SVG endpoint arc (`A r r 0 large sweep x y`) as line segments.
fn arc_to(
    pb: &mut PathBuilder,
    from: (f32, f32),
    to: (f32, f32),
    r: f32,
    large: bool,
    sweep: bool,
) {
    let (x1, y1) = from;
    let (x2, y2) = to;
    let (dx, dy) = ((x1 - x2) / 2.0, (y1 - y2) / 2.0);
    let r = r.max((dx * dx + dy * dy).sqrt());
    let sign = if large == sweep { -1.0 } else { 1.0 };
    let num = (r * r - dx * dx - dy * dy).max(0.0);
    let coef = sign * (num / (dx * dx + dy * dy)).sqrt();
    let (cx, cy) = (coef * dy + (x1 + x2) / 2.0, -coef * dx + (y1 + y2) / 2.0);
    let start = (y1 - cy).atan2(x1 - cx);
    let mut delta = (y2 - cy).atan2(x2 - cx) - start;
    let tau = std::f32::consts::TAU;
    if sweep && delta < 0.0 {
        delta += tau;
    } else if !sweep && delta > 0.0 {
        delta -= tau;
    }
    const STEPS: u32 = 24;
    for step in 1..=STEPS {
        let angle = start + delta * step as f32 / STEPS as f32;
        pb.line_to(cx + r * angle.cos(), cy + r * angle.sin());
    }
}

/// The design's SVG for each glyph, shape for shape.
fn shapes(glyph: AchievementGlyphType) -> Vec<Shape> {
    match glyph {
        AchievementGlyphType::Dock => vec![
            stroked(rect(6.0, 13.0, 8.0, 10.0), 1.8),
            stroked(rect(22.0, 13.0, 8.0, 10.0), 1.8),
            stroked(line(14.0, 18.0, 22.0, 18.0), 2.0),
        ],
        AchievementGlyphType::Orbit => {
            let ellipse = Rect::from_xywh(5.0, 12.0, 26.0, 12.0)
                .and_then(PathBuilder::from_oval)
                .and_then(|path| path.transform(Transform::from_rotate_at(-24.0, 18.0, 18.0)));
            vec![
                filled(PathBuilder::from_circle(18.0, 18.0, 4.0)),
                stroked(ellipse, 1.6),
            ]
        }
        AchievementGlyphType::Star => vec![stroked(
            polygon(&[
                (18.0, 5.0),
                (21.5, 13.5),
                (30.5, 14.2),
                (23.5, 20.0),
                (25.8, 29.0),
                (18.0, 24.2),
                (10.2, 29.0),
                (12.5, 20.0),
                (5.5, 14.2),
                (14.5, 13.5),
            ]),
            1.7,
        )],
        AchievementGlyphType::Map => vec![
            stroked(
                polygon(&[
                    (6.0, 10.0),
                    (14.0, 7.0),
                    (22.0, 11.0),
                    (30.0, 8.0),
                    (30.0, 26.0),
                    (22.0, 29.0),
                    (14.0, 25.0),
                    (6.0, 28.0),
                ]),
                1.6,
            ),
            stroked(line(14.0, 7.0, 14.0, 25.0), 1.4),
            stroked(line(22.0, 11.0, 22.0, 29.0), 1.4),
        ],
        AchievementGlyphType::Mine => vec![
            stroked(
                polygon(&[
                    (18.0, 6.0),
                    (28.0, 12.0),
                    (26.0, 24.0),
                    (16.0, 29.0),
                    (8.0, 22.0),
                    (10.0, 11.0),
                ]),
                1.7,
            ),
            stroked(line(18.0, 6.0, 18.0, 18.0), 1.4),
        ],
        AchievementGlyphType::Wrench => {
            // M25 8 a6 6 0 0 0-7.6 7.6 L9 24 l3 3 8.4-8.4 A6 6 0 0 0 28 11
            // l-3.5 3.5-3-3Z
            let mut pb = PathBuilder::new();
            pb.move_to(25.0, 8.0);
            arc_to(&mut pb, (25.0, 8.0), (17.4, 15.6), 6.0, false, false);
            pb.line_to(9.0, 24.0);
            pb.line_to(12.0, 27.0);
            pb.line_to(20.4, 18.6);
            arc_to(&mut pb, (20.4, 18.6), (28.0, 11.0), 6.0, false, false);
            pb.line_to(24.5, 14.5);
            pb.line_to(21.5, 11.5);
            pb.close();
            vec![stroked(pb.finish(), 1.6)]
        }
        AchievementGlyphType::Cargo => vec![
            stroked(rect(8.0, 9.0, 20.0, 18.0), 1.7),
            stroked(line(8.0, 15.0, 28.0, 15.0), 1.4),
            stroked(line(18.0, 15.0, 18.0, 27.0), 1.4),
        ],
        AchievementGlyphType::Credits => vec![
            stroked(rect(6.0, 10.0, 24.0, 16.0), 1.7),
            stroked(PathBuilder::from_circle(18.0, 18.0, 4.0), 1.6),
        ],
        AchievementGlyphType::Job => vec![
            stroked(rect(9.0, 6.0, 18.0, 24.0), 1.6),
            stroked(line(13.0, 13.0, 23.0, 13.0), 1.5),
            stroked(line(13.0, 18.0, 23.0, 18.0), 1.5),
            stroked(line(13.0, 23.0, 19.0, 23.0), 1.5),
        ],
        AchievementGlyphType::Crosshair => vec![
            stroked(PathBuilder::from_circle(18.0, 18.0, 9.0), 1.6),
            stroked(line(18.0, 5.0, 18.0, 12.0), 1.6),
            stroked(line(18.0, 24.0, 18.0, 31.0), 1.6),
            stroked(line(5.0, 18.0, 12.0, 18.0), 1.6),
            stroked(line(24.0, 18.0, 31.0, 18.0), 1.6),
        ],
        AchievementGlyphType::Tech => vec![
            stroked(
                polygon(&[
                    (18.0, 6.0),
                    (28.0, 12.0),
                    (28.0, 24.0),
                    (18.0, 30.0),
                    (8.0, 24.0),
                    (8.0, 12.0),
                ]),
                1.6,
            ),
            filled(PathBuilder::from_circle(18.0, 18.0, 3.0)),
        ],
        AchievementGlyphType::Station => vec![
            stroked(rect(13.0, 6.0, 10.0, 24.0), 1.6),
            stroked(rect(5.0, 14.0, 26.0, 8.0), 1.6),
        ],
        AchievementGlyphType::Fleet => vec![
            stroked(
                polygon(&[(18.0, 7.0), (23.0, 19.0), (18.0, 16.0), (13.0, 19.0)]),
                1.6,
            ),
            stroked(
                polygon(&[(9.0, 19.0), (13.0, 28.0), (9.0, 26.0), (5.0, 28.0)]),
                1.4,
            ),
            stroked(
                polygon(&[(27.0, 19.0), (31.0, 28.0), (27.0, 26.0), (23.0, 28.0)]),
                1.4,
            ),
        ],
        AchievementGlyphType::Signal => {
            let arc = |from: (f32, f32), to: (f32, f32), r: f32| {
                let mut pb = PathBuilder::new();
                pb.move_to(from.0, from.1);
                arc_to(&mut pb, from, to, r, false, true);
                pb.finish()
            };
            vec![
                filled(PathBuilder::from_circle(18.0, 24.0, 2.5)),
                stroked(arc((12.0, 19.0), (24.0, 19.0), 8.5), 1.6),
                stroked(arc((8.0, 14.0), (28.0, 14.0), 14.0), 1.6),
            ]
        }
    }
}

/// The design's Phosphor badge colours for one state.
struct Palette {
    face: [u8; 3],
    border: [u8; 3],
    ink: [u8; 3],
    glow: bool,
}

/// `.gm-badge.unlocked`.
const ACHIEVED: Palette = Palette {
    face: [0x05, 0x29, 0x10],
    border: [0x36, 0xff, 0x79],
    ink: [0x36, 0xff, 0x79],
    glow: true,
};

/// `.gm-badge` (locked).
const UNACHIEVED: Palette = Palette {
    face: [0x02, 0x1b, 0x08],
    border: [0x0b, 0x42, 0x22],
    ink: [0x19, 0xa6, 0x4f],
    glow: false,
};

fn paint(rgb: [u8; 3], alpha: u8) -> Paint<'static> {
    let mut paint = Paint::default();
    paint.set_color_rgba8(rgb[0], rgb[1], rgb[2], alpha);
    paint.anti_alias = true;
    paint
}

fn draw_shapes(
    pixmap: &mut Pixmap,
    shapes: &[Shape],
    ts: Transform,
    rgb: [u8; 3],
    alpha: u8,
    grow: f32,
) {
    let paint = paint(rgb, alpha);
    for shape in shapes {
        let width = shape.stroke.unwrap_or(0.0) + grow;
        if width > 0.0 {
            let stroke = Stroke {
                width,
                line_cap: LineCap::Square,
                line_join: LineJoin::Miter,
                ..Stroke::default()
            };
            pixmap.stroke_path(&shape.path, &paint, &stroke, ts, None);
        }
        if shape.stroke.is_none() {
            pixmap.fill_path(&shape.path, &paint, FillRule::Winding, ts, None);
        }
    }
}

fn icon(glyph: AchievementGlyphType, tier: u8, palette: &Palette) -> Pixmap {
    let size = ICON_PX as f32;
    let mut pixmap = Pixmap::new(ICON_PX, ICON_PX).expect("a non-zero icon");
    let [r, g, b] = palette.face;
    pixmap.fill(Color::from_rgba8(r, g, b, 255));

    // Scanlines: the Phosphor face is a CRT.
    let scan = paint([0, 0, 0], 40);
    for y in (0..ICON_PX).step_by(4) {
        if let Some(row) = Rect::from_xywh(0.0, y as f32, size, 1.0) {
            pixmap.fill_rect(row, &scan, Transform::identity(), None);
        }
    }

    let border = 10.0;
    let frame = rect(border / 2.0, border / 2.0, size - border, size - border)
        .expect("a frame inside the icon");
    let stroke = Stroke {
        width: border,
        line_join: LineJoin::Miter,
        ..Stroke::default()
    };
    pixmap.stroke_path(
        &frame,
        &paint(palette.border, 255),
        &stroke,
        Transform::identity(),
        None,
    );

    // The 36-unit glyph box at 160 px, lifted to leave room for pips.
    let scale = 160.0 / 36.0;
    let lift = if tier > 0 { 14.0 } else { 0.0 };
    let ts = Transform::from_row(
        scale,
        0.0,
        0.0,
        scale,
        (size - 160.0) / 2.0,
        (size - 160.0) / 2.0 - lift,
    );
    let glyph = shapes(glyph);
    if palette.glow {
        draw_shapes(&mut pixmap, &glyph, ts, palette.ink, 40, 2.4);
        draw_shapes(&mut pixmap, &glyph, ts, palette.ink, 70, 1.0);
    }
    draw_shapes(&mut pixmap, &glyph, ts, palette.ink, 255, 0.0);

    // Tier pips: square, like the HUD's chips.
    let pip = 14.0;
    let gap = 10.0;
    let width = f32::from(tier) * pip + f32::from(tier.saturating_sub(1)) * gap;
    let ink = paint(palette.ink, 255);
    for index in 0..tier {
        let x = (size - width) / 2.0 + f32::from(index) * (pip + gap);
        if let Some(square) = Rect::from_xywh(x, size - 52.0, pip, pip) {
            pixmap.fill_rect(square, &ink, Transform::identity(), None);
        }
    }
    pixmap
}

/// One CSV field, quoted when it holds a comma, quote or newline.
fn csv(field: &str) -> String {
    if field.contains([',', '"', '\n']) {
        format!("\"{}\"", field.replace('"', "\"\""))
    } else {
        field.to_string()
    }
}

/// The definitions header exactly as Steamworks exports it, notes included.
const DEFINITIONS_HEADER: &str = "\"api_name (required, unique; the name your game passes to the \
     API)\",setid (optional; the id of a set that already exists),\"permission (one of Client, \
     GameServer, OfficialGameServer)\",spoiler (true or false),archived (true or false),\
     \"progress_stat_name (optional; the name of a stat that already exists, blank for no \
     progress bar)\",\"progress_stat_min (number, no lower than the stat's own min)\",\
     \"progress_stat_max (number, above min and no higher than the stat's own max)\"";

/// The localization header. Taken from Valve's guide, not from an export:
/// an app with no achievements exports no localization file.
const LOCALIZATION_HEADER: &str = "api_name,field,english";

/// A CSV in the shape Steamworks exports: UTF-8 BOM, CRLF line ends, no
/// line end after the last row.
fn steam_csv(header: &str, rows: &[String]) -> String {
    let mut text = String::from("\u{feff}");
    text.push_str(header);
    for row in rows {
        text.push_str("\r\n");
        text.push_str(row);
    }
    text
}

/// Where `glyphs` writes, from the crate root.
const GLYPH_DIR: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../assets/icons/achievements"
);

/// The menu mask edge, in px: twice the badge glyph's on-screen size.
const GLYPH_PX: u32 = 96;

/// One white-on-transparent glyph filling its box, for the menu to tint.
fn glyph_mask(glyph: AchievementGlyphType) -> Pixmap {
    let mut pixmap = Pixmap::new(GLYPH_PX, GLYPH_PX).expect("a non-zero mask");
    let scale = GLYPH_PX as f32 / 36.0;
    let ts = Transform::from_scale(scale, scale);
    draw_shapes(&mut pixmap, &shapes(glyph), ts, [255, 255, 255], 255, 0.0);
    pixmap
}

fn write_glyphs() {
    let out = PathBuf::from(GLYPH_DIR);
    fs::create_dir_all(&out).expect("create the glyph folder");
    for glyph in AchievementGlyphType::ALL {
        let path = out.join(format!("{}.png", glyph.stem()));
        glyph_mask(glyph)
            .save_png(&path)
            .unwrap_or_else(|error| panic!("write {}: {error}", path.display()));
    }
    println!(
        "wrote {} glyphs to {}",
        AchievementGlyphType::ALL.len(),
        out.display()
    );
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args
        .iter()
        .map(String::as_str)
        .collect::<Vec<_>>()
        .as_slice()
    {
        ["glyphs"] => write_glyphs(),
        ["steam", out] => write_steam(PathBuf::from(out)),
        _ => {
            eprintln!("usage: achievement_art glyphs | achievement_art steam <out-dir>");
            std::process::exit(2);
        }
    }
}

fn write_steam(out: PathBuf) {
    fs::create_dir_all(&out).expect("create the output folder");

    // `Client`: the game sets the achievement. No set (Steam files it under
    // the base game set), no spoilers, no archived entries and no progress
    // stat; the catalog has none, and Steam's own export writes 0,0 then.
    let mut definitions = Vec::new();
    let mut localization = Vec::new();
    for achievement in AchievementType::ALL {
        let id = csv(achievement.id());
        definitions.push(format!("{id},,Client,false,false,,0,0"));
        localization.push(format!("{id},name,{}", csv(achievement.title())));
        localization.push(format!(
            "{id},description,{}",
            csv(achievement.description())
        ));
        let (glyph, tier) = achievement.glyph();
        for (suffix, palette) in [("ACHIEVED", &ACHIEVED), ("UNACHIEVED", &UNACHIEVED)] {
            let path = out.join(format!("{id}_{suffix}.png"));
            icon(glyph, tier, palette)
                .save_png(&path)
                .unwrap_or_else(|error| panic!("write {}: {error}", path.display()));
        }
    }
    fs::write(
        out.join("achievements-definitions.csv"),
        steam_csv(DEFINITIONS_HEADER, &definitions),
    )
    .expect("write the definitions CSV");
    fs::write(
        out.join("achievements-localization.csv"),
        steam_csv(LOCALIZATION_HEADER, &localization),
    )
    .expect("write the localization CSV");
    println!(
        "wrote {} achievements to {}",
        AchievementType::ALL.len(),
        out.display()
    );
}
