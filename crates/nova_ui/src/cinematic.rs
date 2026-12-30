//! The cinematic bands: the size unit, the dark bars and the entrance motion
//! that the intro title card and the VICTORY / DEFEAT screen share.
//!
//! Every size is authored in units of a 1280 x 720 screen and multiplied by
//! [`CinematicScale::u`], so a band covers the same third of any window. The
//! motion runs on the age its owner writes into [`CinematicEntrance`]: the
//! intro card's scenario clock, the outcome's real clock.

use bevy::{
    platform::collections::HashMap,
    prelude::*,
    text::{LetterSpacing, LineHeight},
    ui::{InterpolationColorSpace, UiScale, UiSystems},
};

use crate::widget::UiText;

/// The cinematic size unit, bars, text and entrance motion.
pub mod prelude {
    pub use super::{
        cinematic_bar, cinematic_button_column, cinematic_line, cinematic_shade,
        cinematic_wipe_width, cinematic_words, CinematicBarType, CinematicEntrance,
        CinematicLineType, CinematicScale, EaseType, EntrancePart,
    };
}

/// The window width, in logical px, under which the words and the buttons
/// stack. At this width the side-by-side layout draws its message at 12 px.
const NARROW_WIDTH: f32 = 896.0;

/// The line height of every line but the title.
const LINE: f32 = 1.25;
/// The line height of the title.
const TITLE_LINE: f32 = 1.05;
/// The width of one letter of the UI face, as a share of its size.
const LETTER_WIDTH: f32 = 0.5;

/// The width of the words column, its rule and its padding.
const WORDS_RULE: f32 = 5.0;
const WORDS_PAD: f32 = 20.0;

/// The size of one authored unit in this window, and which layout it takes.
///
/// It does not follow the player's interface scale: a band is a share of the
/// screen, and at 150% it would cover the scene that it frames.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CinematicScale {
    /// One authored unit, in UI px.
    pub u: f32,
    /// The words stand over the buttons instead of beside them.
    pub narrow: bool,
    /// The window width, in units.
    pub width: f32,
    /// Screen pixels in one UI px.
    pub pixels: f32,
}

impl CinematicScale {
    /// The scale of a 1280 x 720 window at 100%.
    pub const REFERENCE: Self = Self {
        u: 1.0,
        narrow: false,
        width: 1280.0,
        pixels: 1.0,
    };

    /// The scale of `window` under the interface scale. A headless rig has no
    /// window and takes [`REFERENCE`](Self::REFERENCE).
    pub fn of(window: Option<&Window>, ui_scale: Option<&UiScale>) -> Self {
        window.map_or(Self::REFERENCE, |window| {
            let ui_scale = ui_scale.map_or(1.0, |scale| scale.0);
            Self {
                pixels: window.scale_factor() * ui_scale,
                ..Self::of_size(window.width(), window.height(), ui_scale)
            }
        })
    }

    fn of_size(width: f32, height: f32, ui_scale: f32) -> Self {
        let narrow = width < NARROW_WIDTH;
        let (design_w, design_h) = if narrow {
            (560.0, 700.0)
        } else {
            (1280.0, 720.0)
        };
        // A minimized window has no size, and no size is no scale to divide by.
        let unit = (width / design_w).min(height / design_h).max(0.01);
        Self {
            u: unit / ui_scale,
            narrow,
            width: width / unit,
            pixels: ui_scale,
        }
    }

    /// `units` authored units.
    pub fn px(&self, units: f32) -> Val {
        Val::Px(units * self.u)
    }

    /// A one-unit line, never thinner than one px.
    pub fn hairline(&self) -> Val {
        Val::Px(self.u.max(1.0))
    }

    /// The gap between the words and the side of the screen, in units.
    fn side(&self) -> f32 {
        if self.narrow {
            24.0
        } else {
            64.0
        }
    }

    /// The width of the words column, in units.
    fn words_width(&self) -> f32 {
        if self.narrow {
            512.0
        } else {
            840.0
        }
    }
}

/// One dark bar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CinematicBarType {
    /// The top third behind the intro words: black at the edge, clear below.
    TopThird,
    /// The lower third behind the outcome words: black at the edge, clear above.
    LowerThird,
    /// A plain letterbox bar on the top edge.
    TopLetterbox,
    /// A plain letterbox bar on the bottom edge.
    BottomLetterbox,
}

/// Black that darkens what is behind it as CSS black at `alpha` does.
///
/// Bevy UI blends in linear light and a page in sRGB, so the same alpha leaves
/// a bright scene much brighter in the game than in the design.
pub fn cinematic_shade(alpha: f32) -> Color {
    Color::srgba(0.0, 0.0, 0.0, 1.0 - Srgba::gamma_function(1.0 - alpha))
}

/// The (coverage, share of the height) stops as a smooth ramp over `height`
/// units. Coverage is not linear in the drawn alpha, so each ramp takes steps
/// between its ends.
///
/// Bevy draws the piece between two stops on its own, and a pixel row whose
/// middle is on a stop is drawn by both pieces, as a dark line. So each stop
/// stands on the edge between two pixel rows.
fn shade_stops(stops: &[(f32, f32)], height: f32, scale: &CinematicScale) -> Vec<ColorStop> {
    const STEPS: usize = 8;
    let rows = height * scale.u * scale.pixels;
    let stop =
        |alpha, at: f32| ColorStop::px(cinematic_shade(alpha), (at * rows).round() / scale.pixels);
    let (first_alpha, first_at) = stops[0];
    let mut ramp = vec![stop(first_alpha, first_at)];
    for pair in stops.windows(2) {
        let ((from, start), (to, end)) = (pair[0], pair[1]);
        ramp.extend((1..=STEPS).map(|step| {
            let share = step as f32 / STEPS as f32;
            stop(from.lerp(to, share), start.lerp(end, share))
        }));
    }
    ramp
}

/// A bar across the whole width. It takes no pick.
pub fn cinematic_bar(bar: CinematicBarType, scale: &CinematicScale) -> impl Bundle {
    let (top, height) = match bar {
        CinematicBarType::TopThird => (true, 240.0),
        CinematicBarType::LowerThird => (false, if scale.narrow { 420.0 } else { 230.0 }),
        CinematicBarType::TopLetterbox => (true, 52.0),
        CinematicBarType::BottomLetterbox => (false, if scale.narrow { 190.0 } else { 52.0 }),
    };
    // The authored coverage at each share of the height, from the top.
    let stops: &[(f32, f32)] = match bar {
        CinematicBarType::TopThird => &[(1.0, 0.0), (0.88, 0.66), (0.0, 1.0)],
        CinematicBarType::LowerThird => &[(0.0, 0.0), (0.88, 0.34), (1.0, 1.0)],
        CinematicBarType::TopLetterbox | CinematicBarType::BottomLetterbox => {
            &[(1.0, 0.0), (1.0, 1.0)]
        }
    };
    (
        Node {
            position_type: PositionType::Absolute,
            left: px(0),
            right: px(0),
            top: if top { px(0) } else { Val::Auto },
            bottom: if top { Val::Auto } else { px(0) },
            height: scale.px(height),
            ..default()
        },
        BackgroundGradient(vec![LinearGradient::new(
            LinearGradient::TO_BOTTOM,
            shade_stops(stops, height, scale),
        )
        .in_color_space(InterpolationColorSpace::Srgba)
        .into()]),
        UiTransform::default(),
        Pickable::IGNORE,
    )
}

/// The words column, with its accent rule on the left. `below` hangs it from
/// the top of the screen instead of standing it on the bottom.
///
/// Returns the clip window the entrance wipes open, and the column inside it.
/// The column keeps its width while the window is narrow, so no line wraps
/// anew during the wipe.
pub fn cinematic_words(
    scale: &CinematicScale,
    accent: Color,
    below: bool,
) -> (impl Bundle, impl Bundle) {
    let at = if below {
        40.0
    } else if scale.narrow {
        186.0
    } else {
        34.0
    };
    (
        (
            Node {
                position_type: PositionType::Absolute,
                left: scale.px(scale.side()),
                top: if below { scale.px(at) } else { Val::Auto },
                bottom: if below { Val::Auto } else { scale.px(at) },
                ..default()
            },
            UiTransform::default(),
            Pickable::IGNORE,
        ),
        (
            Node {
                width: scale.px(scale.words_width()),
                flex_shrink: 0.0,
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::FlexStart,
                row_gap: scale.px(6.0),
                border: UiRect::left(scale.px(WORDS_RULE)),
                padding: UiRect::left(scale.px(WORDS_PAD)),
                ..default()
            },
            BorderColor::all(accent),
            Pickable::IGNORE,
        ),
    )
}

/// One line of the words.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CinematicLineType {
    /// The small capitals over the title: which story this is.
    Eyebrow,
    /// The title. It never wraps.
    Title,
    /// The line under the title.
    Message,
    /// The last, smaller line.
    Tip,
}

/// The size of the title `text`, in units: 74, or 54 in the narrow layout, and
/// less only for a title that would leave the screen.
fn title_size(text: &str, scale: &CinematicScale) -> f32 {
    let size = if scale.narrow { 54.0_f32 } else { 74.0 };
    let room = scale.width - 2.0 * scale.side() - WORDS_RULE - WORDS_PAD;
    size.min(room / letters_width(text))
}

/// The width of `text` as a multiple of its size.
fn letters_width(text: &str) -> f32 {
    text.chars().count().max(1) as f32 * LETTER_WIDTH
}

/// The width the entrance opens the words to, in UI px: the column, or a title
/// that runs out of it.
pub fn cinematic_wipe_width(title: &str, scale: &CinematicScale) -> f32 {
    let title = WORDS_RULE + WORDS_PAD + title_size(title, scale) * letters_width(title);
    scale.words_width().max(title) * scale.u
}

/// One line of the words, in `color`.
pub fn cinematic_line(
    line: CinematicLineType,
    text: &str,
    color: Color,
    scale: &CinematicScale,
) -> impl Bundle {
    let title = line == CinematicLineType::Title;
    let (size, spacing) = match line {
        CinematicLineType::Eyebrow => (14.0, 0.06 * 14.0),
        CinematicLineType::Title => (title_size(text, scale), 0.0),
        CinematicLineType::Message => (17.0, 0.0),
        CinematicLineType::Tip => (15.0, 0.0),
    };
    (
        UiText,
        Text::new(match line {
            CinematicLineType::Eyebrow => text.to_uppercase(),
            _ => text.to_string(),
        }),
        TextLayout::new(
            Justify::Left,
            if title {
                LineBreak::NoWrap
            } else {
                LineBreak::WordBoundary
            },
        ),
        TextFont {
            font_size: FontSize::Px(size * scale.u),
            ..default()
        },
        LineHeight::RelativeToFont(if title { TITLE_LINE } else { LINE }),
        LetterSpacing::Px(spacing * scale.u),
        TextColor(color),
        Node {
            max_width: if title { Val::Auto } else { percent(100) },
            ..default()
        },
        UiTransform::default(),
        Pickable::IGNORE,
    )
}

/// The button column at the bottom right, or across the bottom when narrow.
pub fn cinematic_button_column(scale: &CinematicScale) -> Node {
    Node {
        position_type: PositionType::Absolute,
        left: if scale.narrow {
            scale.px(24.0)
        } else {
            Val::Auto
        },
        right: scale.px(scale.side()),
        bottom: scale.px(34.0),
        width: if scale.narrow {
            Val::Auto
        } else {
            scale.px(220.0)
        },
        flex_direction: FlexDirection::Column,
        align_items: AlignItems::Stretch,
        row_gap: scale.px(8.0),
        ..default()
    }
}

/// A timing curve: the two control points of a CSS `cubic-bezier`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EaseType {
    /// CSS `ease`.
    Ease,
    /// CSS `ease-in`.
    In,
    /// CSS `ease-out`.
    Out,
    /// Fast at first with a long landing: words and buttons that arrive.
    Settle,
    /// A late, hard stop: the DEFEAT words.
    Drop,
}

impl EaseType {
    /// The eased share of the way at the share `x` of the time.
    pub fn at(self, x: f32) -> f32 {
        let (x1, y1, x2, y2) = match self {
            Self::Ease => (0.25, 0.1, 0.25, 1.0),
            Self::In => (0.42, 0.0, 1.0, 1.0),
            Self::Out => (0.0, 0.0, 0.58, 1.0),
            Self::Settle => (0.2, 0.8, 0.2, 1.0),
            Self::Drop => (0.3, 0.0, 0.2, 1.0),
        };
        if x <= 0.0 {
            return 0.0;
        }
        if x >= 1.0 {
            return 1.0;
        }
        let bezier = |a: f32, b: f32, t: f32| {
            let s = 1.0 - t;
            3.0 * s * s * t * a + 3.0 * s * t * t * b + t * t * t
        };
        // The curve's x only grows with t, so halving finds the t of this x.
        let (mut low, mut high) = (0.0, 1.0);
        for _ in 0..20 {
            let mid = 0.5 * (low + high);
            if bezier(x1, x2, mid) < x {
                low = mid;
            } else {
                high = mid;
            }
        }
        bezier(y1, y2, 0.5 * (low + high))
    }
}

/// The root of a set of [`EntrancePart`]s. Its owner writes both fields.
#[derive(Component, Clone, Debug)]
pub struct CinematicEntrance {
    /// Seconds since the set came up.
    pub age: f32,
    /// The strength of the whole set, for a card that leaves.
    pub opacity: f32,
    /// The set stood still and complete at the last pass.
    settled: bool,
}

impl CinematicEntrance {
    /// A set that is `age` seconds old.
    pub fn at(age: f32) -> Self {
        Self {
            age,
            opacity: 1.0,
            settled: false,
        }
    }
}

/// How one node under a [`CinematicEntrance`] arrives. The node carries a
/// [`UiTransform`].
#[derive(Component, Clone, Copy, Debug)]
pub struct EntrancePart {
    /// Seconds before it starts.
    pub delay: f32,
    /// Seconds it takes.
    pub secs: f32,
    /// Its timing curve.
    pub ease: EaseType,
    /// Where it comes from, relative to its place.
    pub from: Val2,
    /// It and all in it come up from clear.
    pub fade: bool,
    /// It opens from its left side to this width, in UI px.
    pub wipe: Option<f32>,
}

impl EntrancePart {
    /// A part that only waits, `delay` seconds in and `secs` long.
    pub fn new(delay: f32, secs: f32, ease: EaseType) -> Self {
        Self {
            delay,
            secs,
            ease,
            from: Val2::ZERO,
            fade: false,
            wipe: None,
        }
    }

    /// Come from `x`, `y` beside its place.
    pub fn from(mut self, x: Val, y: Val) -> Self {
        self.from = Val2::new(x, y);
        self
    }

    /// Come up from clear.
    pub fn fade(mut self) -> Self {
        self.fade = true;
        self
    }

    /// Open from the left to `width` UI px.
    pub fn wipe(mut self, width: f32) -> Self {
        self.wipe = Some(width);
        self
    }

    /// The eased share of the way at `age`.
    fn progress(&self, age: f32) -> f32 {
        self.ease.at((age - self.delay) / self.secs)
    }
}

/// The paint of one node at full strength, beside what the last pass wrote. A
/// value that is not the written one was painted since, so it is the new base.
#[derive(Default)]
struct FadedPaint {
    text: Option<(TextColor, TextColor)>,
    fill: Option<(BackgroundColor, BackgroundColor)>,
    border: Option<(BorderColor, BorderColor)>,
    gradient: Option<(BackgroundGradient, BackgroundGradient)>,
    shadow: Option<(BoxShadow, BoxShadow)>,
}

fn write_faded<T: Component<Mutability = bevy::ecs::component::Mutable> + Clone + PartialEq>(
    kept: &mut Option<(T, T)>,
    now: Option<Mut<T>>,
    fade: impl Fn(&mut T),
) {
    let Some(mut now) = now else {
        *kept = None;
        return;
    };
    let base = match kept.take() {
        Some((base, wrote)) if wrote == *now => base,
        _ => now.clone(),
    };
    let mut faded = base.clone();
    fade(&mut faded);
    if *now != faded {
        *now = faded.clone();
    }
    *kept = Some((base, faded));
}

fn dim(color: &mut Color, opacity: f32) {
    *color = color.with_alpha(color.alpha() * opacity);
}

type Paint = (
    Option<&'static mut TextColor>,
    Option<&'static mut BackgroundColor>,
    Option<&'static mut BorderColor>,
    Option<&'static mut BackgroundGradient>,
    Option<&'static mut BoxShadow>,
);

/// Move, wipe and fade every part to the age of its root.
///
/// In `PostUpdate`, so it dims what the theme painted this frame, and before
/// the layout, which reads the wipe width.
fn play_entrances(
    mut q_root: Query<(Entity, &mut CinematicEntrance)>,
    q_children: Query<&Children>,
    mut q_part: Query<(&EntrancePart, &mut UiTransform, &mut Node)>,
    mut q_paint: Query<Paint>,
    mut paints: Local<HashMap<Entity, FadedPaint>>,
) {
    let mut stack = Vec::new();
    for (root, mut entrance) in &mut q_root {
        let mut settled = entrance.opacity >= 1.0;
        if settled
            && entrance.settled
            && q_children
                .iter_descendants(root)
                .filter_map(|node| q_part.get(node).ok())
                .all(|(part, ..)| entrance.age >= part.delay + part.secs)
        {
            continue;
        }
        stack.push((root, entrance.opacity));
        while let Some((node, mut opacity)) = stack.pop() {
            if let Ok((part, mut transform, mut layout)) = q_part.get_mut(node) {
                let share = part.progress(entrance.age);
                settled &= share >= 1.0;
                let left = 1.0 - share;
                let translation = Val2::new(part.from.x * left, part.from.y * left);
                if transform.translation != translation {
                    transform.translation = translation;
                }
                if let Some(width) = part.wipe {
                    let (width, overflow) = if share >= 1.0 {
                        (Val::Auto, Overflow::visible())
                    } else {
                        (Val::Px(width * share), Overflow::clip_x())
                    };
                    if layout.width != width {
                        layout.width = width;
                        layout.overflow = overflow;
                    }
                }
                if part.fade {
                    opacity *= share;
                }
            }
            if let Ok((text, fill, border, gradient, shadow)) = q_paint.get_mut(node) {
                let kept = paints.entry(node).or_default();
                write_faded(&mut kept.text, text, |color| dim(&mut color.0, opacity));
                write_faded(&mut kept.fill, fill, |color| dim(&mut color.0, opacity));
                write_faded(&mut kept.border, border, |border| {
                    for side in [
                        &mut border.top,
                        &mut border.right,
                        &mut border.bottom,
                        &mut border.left,
                    ] {
                        dim(side, opacity);
                    }
                });
                write_faded(&mut kept.gradient, gradient, |gradient| {
                    for gradient in &mut gradient.0 {
                        // The bars and the themed faces are all linear.
                        if let Gradient::Linear(linear) = gradient {
                            for stop in &mut linear.stops {
                                dim(&mut stop.color, opacity);
                            }
                        }
                    }
                });
                write_faded(&mut kept.shadow, shadow, |shadow| {
                    for style in &mut shadow.0 {
                        dim(&mut style.color, opacity);
                    }
                });
            }
            if let Ok(children) = q_children.get(node) {
                stack.extend(children.iter().map(|child| (child, opacity)));
            }
        }
        entrance.settled = settled;
    }
    paints.retain(|node, _| q_paint.contains(*node));
}

pub(crate) fn build(app: &mut App) {
    app.add_systems(PostUpdate, play_entrances.before(UiSystems::Prepare));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_unit_is_the_same_share_of_the_window_at_every_interface_scale() {
        let full = CinematicScale::of_size(1920.0, 1080.0, 1.0);
        let large = CinematicScale::of_size(1920.0, 1080.0, 1.5);
        assert_eq!(full.u, 1.5);
        assert_eq!(large.u * 1.5, full.u);
        assert!(!full.narrow);
        // A wide window keeps the bands a third of its height.
        assert_eq!(CinematicScale::of_size(3440.0, 720.0, 1.0).u, 1.0);

        let small = CinematicScale::of_size(640.0, 600.0, 1.5);
        assert!(small.narrow);
        // The outcome words and buttons need 700 units of height at most.
        assert!(700.0 * small.u * 1.5 <= 600.0 + 1e-3);
    }

    /// A stop in the middle of a pixel row drew a dark line across the scene.
    #[test]
    fn every_stop_of_a_bar_stands_between_two_pixel_rows() {
        for (width, height, ui_scale) in [(640.0, 600.0, 1.5), (1366.0, 768.0, 1.0)] {
            let scale = CinematicScale::of_size(width, height, ui_scale);
            for stop in shade_stops(&[(0.0, 0.0), (0.88, 0.34), (1.0, 1.0)], 420.0, &scale) {
                let Val::Px(at) = stop.point else {
                    panic!("a stop in px");
                };
                let row = at * scale.pixels;
                assert!((row - row.round()).abs() < 1e-3, "{row}");
            }
        }
    }

    #[test]
    fn a_title_shrinks_only_when_it_would_leave_the_screen() {
        let scale = CinematicScale::REFERENCE;
        assert_eq!(title_size("SATURN, THE INNER LANES", &scale), 74.0);
        let long = "A".repeat(60);
        let size = title_size(&long, &scale);
        assert!(size * 0.5 * 60.0 <= 1280.0 - 128.0 && size < 74.0);
    }

    #[test]
    fn an_entrance_fades_its_buttons_and_gives_their_paint_back() {
        let mut app = App::new();
        app.add_systems(PostUpdate, play_entrances);
        let label = app.world_mut().spawn(TextColor(Color::WHITE)).id();
        let part = app
            .world_mut()
            .spawn((
                EntrancePart::new(1.0, 1.0, EaseType::Out)
                    .from(px(0), px(10))
                    .fade(),
                UiTransform::default(),
                Node::default(),
                BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.5)),
            ))
            .add_child(label)
            .id();
        let root = app
            .world_mut()
            .spawn(CinematicEntrance::at(0.0))
            .add_child(part)
            .id();
        let alpha = |app: &App| app.world().get::<TextColor>(label).unwrap().0.alpha();

        app.update();
        assert_eq!(alpha(&app), 0.0);
        assert_eq!(
            app.world().get::<UiTransform>(part).unwrap().translation.y,
            px(10)
        );

        // The theme paints the label again in the middle of the fade.
        app.world_mut().get_mut::<TextColor>(label).unwrap().0 = Color::BLACK;
        app.world_mut()
            .get_mut::<CinematicEntrance>(root)
            .unwrap()
            .age = 1.5;
        app.update();
        assert!(alpha(&app) > 0.0 && alpha(&app) < 1.0);

        app.world_mut()
            .get_mut::<CinematicEntrance>(root)
            .unwrap()
            .age = 2.0;
        app.update();
        assert_eq!(app.world().get::<TextColor>(label).unwrap().0, Color::BLACK);
        assert_eq!(
            app.world().get::<BackgroundColor>(part).unwrap().0.alpha(),
            0.5
        );
    }
}
