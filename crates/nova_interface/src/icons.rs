//! The icon masks the interface panes draw: one silhouette per section
//! family, per kind of map body, per chart mark, per
//! job kind and per start role shape, plus the credit and pen marks and the
//! hatch tile.
//!
//! Each mask is a white shape whose alpha is its coverage, drawn once at
//! startup and tinted by the theme where it is shown, so a theme change never
//! redraws a mask.
//!
//! Touch this module when changing what a section family, a map body, a
//! chart mark, a job kind or a role icon looks like.

use bevy::{
    asset::RenderAssetUsages,
    image::ImageSampler,
    prelude::*,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
};
use nova_gameplay::prelude::{
    ItemCategoryIcons, ItemCategoryType, JobType, RoleIconType, SectionClass,
};
use nova_ui::{
    icon_mask::prelude::*,
    prelude::{RecipeNeed, RecipeTallyType},
    theme::UiColorType,
    widget::ThemedImageTint,
};

/// How the panes draw a section kind: one icon, tint and legend word per
/// family, so a weapon reads as a weapon whatever it fires.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum SectionIconType {
    Weapon,
    Thruster,
    Controller,
    Hull,
    Docking,
    Mining,
    CargoIntake,
}

/// What a map contact is, as the map draws it: a ship, a station, a rock, a
/// planet or a nav point.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum BodyIconType {
    Ship,
    Station,
    Asteroid,
    Planet,
    Objective,
}

/// What the Map's Sectors view, its detail panel and its legend draw a find
/// as: a cell, the found marks and the own ship.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum ChartIconType {
    /// A cell's pick.
    Sector,
    Station,
    Job,
    You,
}

/// What the Jobs pane draws a job kind as, so a board scans by shape.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum JobIconType {
    Bring,
    Recover,
    Escort,
    Answer,
    Neutralize,
    Supply,
}

/// What the main menu draws beside each of its entries.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum MenuIconType {
    /// A play triangle.
    Continue,
    /// A plus.
    NewGame,
    /// A folder.
    Load,
    /// An open book.
    Lessons,
    /// A flag.
    Scenarios,
    /// A cube in projection.
    Sandbox,
    /// A star.
    Achievements,
    /// Three stacked sheets.
    Mods,
    /// Three slide controls.
    Settings,
    /// A door with an arrow out of it.
    Exit,
}

/// Every icon mask the panes and the menu draw, each family in the order of
/// its list: an `ALL` or `ROLE_ICONS`, then the credit and pen masks.
#[derive(Resource)]
pub struct InterfaceIcons {
    pub(crate) sections: [Handle<Image>; SectionIconType::ALL.len()],
    pub(crate) bodies: [Handle<Image>; BodyIconType::ALL.len()],
    /// Item category masks shared with the HUD.
    pub item_categories: ItemCategoryIcons,
    pub(crate) charts: [Handle<Image>; ChartIconType::ALL.len()],
    pub(crate) jobs: [Handle<Image>; JobIconType::ALL.len()],
    pub(crate) roles: [Handle<Image>; ROLE_ICONS.len()],
    pub(crate) menu: [Handle<Image>; MenuIconType::ALL.len()],
    pub(crate) credit: Handle<Image>,
    pub(crate) research_bonus: Handle<Image>,
    pub(crate) rating_star: Handle<Image>,
    pub(crate) rating_slot: Handle<Image>,
    pub(crate) pen: Handle<Image>,
    pub(crate) hatch: Handle<Image>,
}

impl InterfaceIcons {
    /// The mask of a section family.
    pub(crate) fn section(&self, icon: SectionIconType) -> Handle<Image> {
        self.sections[icon as usize].clone()
    }

    /// The mask of a map body.
    pub(crate) fn body(&self, icon: BodyIconType) -> Handle<Image> {
        self.bodies[icon as usize].clone()
    }

    /// A recipe's need tile of `need` of an item of `category`, in the
    /// category's icon and tone. The caller owns the `tally`.
    pub(crate) fn recipe_need(
        &self,
        name: &str,
        category: ItemCategoryType,
        need: u32,
        tally: RecipeTallyType,
    ) -> RecipeNeed {
        RecipeNeed {
            name: name.to_string(),
            icon: self.item_categories.icon(category),
            tone: category.tone(),
            need,
            tally,
            bought: false,
            card: None,
        }
    }

    /// The mask of a chart mark.
    pub(crate) fn chart(&self, icon: ChartIconType) -> Handle<Image> {
        self.charts[icon as usize].clone()
    }

    /// The mask of a job kind.
    pub(crate) fn job(&self, icon: JobIconType) -> Handle<Image> {
        self.jobs[icon as usize].clone()
    }

    /// The mask of a start role's icon.
    pub fn role(&self, icon: RoleIconType) -> Handle<Image> {
        self.roles[icon as usize].clone()
    }

    /// The mask of a main-menu entry.
    pub fn menu(&self, icon: MenuIconType) -> Handle<Image> {
        self.menu[icon as usize].clone()
    }

    /// The credit mask: a ring cut by a vertical bar.
    pub fn credit(&self) -> Handle<Image> {
        self.credit.clone()
    }

    /// A filled rating star: one point of a star rating.
    pub fn rating_star(&self) -> Handle<Image> {
        self.rating_star.clone()
    }

    /// An outlined rating star: a slot of a star rating that is not filled.
    pub fn rating_slot(&self) -> Handle<Image> {
        self.rating_slot.clone()
    }

    /// The pen mask: a pencil leaning right, its tip at the lower left.
    pub(crate) fn pen(&self) -> Handle<Image> {
        self.pen.clone()
    }

    /// The hatch tile: diagonal stripes, bottom left to top right, that a
    /// tiled image repeats seamlessly.
    pub(crate) fn hatch(&self) -> Handle<Image> {
        self.hatch.clone()
    }
}

/// Signed distance to the outline of an axis-aligned box of half size `h`
/// around `c`, stroked `w` wide.
fn box_outline(p: Vec2, c: Vec2, h: Vec2, w: f32) -> f32 {
    let q = (p - c).abs() - h;
    let outside = q.max(Vec2::ZERO).length() + q.x.max(q.y).min(0.0);
    outside.abs() - w * 0.5
}

/// Signed distance to a chevron pointing right, its tip at `tip`, `len`
/// long on each arm, stroked `w` wide.
fn chevron(p: Vec2, tip: Vec2, len: f32, w: f32) -> f32 {
    segment(p, tip + Vec2::new(-len, -len), tip, w).min(segment(
        p,
        tip + Vec2::new(-len, len),
        tip,
        w,
    ))
}

impl SectionIconType {
    pub(crate) const ALL: [Self; 7] = [
        Self::Weapon,
        Self::Thruster,
        Self::Controller,
        Self::Hull,
        Self::Docking,
        Self::Mining,
        Self::CargoIntake,
    ];

    /// The family a section kind belongs to.
    pub(crate) fn of(kind: SectionClass) -> Self {
        match kind {
            SectionClass::Turret | SectionClass::Torpedo | SectionClass::Railgun => Self::Weapon,
            SectionClass::Thruster => Self::Thruster,
            SectionClass::Controller => Self::Controller,
            SectionClass::Hull => Self::Hull,
            SectionClass::Docking => Self::Docking,
            SectionClass::Mining => Self::Mining,
            SectionClass::CargoIntake => Self::CargoIntake,
        }
    }

    /// The legend word.
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Weapon => "Weapon",
            Self::Thruster => "Thruster",
            Self::Controller => "Controller",
            Self::Hull => "Hull",
            Self::Docking => "Docking",
            Self::Mining => "Mining",
            Self::CargoIntake => "Cargo Intake",
        }
    }

    /// The tint of the family's icon and of the Catalogue ghost's fill. Hull
    /// keeps the ink colour, so the bulk of a ship reads as the hull and the
    /// rest stands out.
    pub(crate) fn color(self) -> UiColorType {
        match self {
            Self::Weapon => UiColorType::Danger,
            Self::Thruster => UiColorType::Info,
            Self::Controller => UiColorType::AccentLight,
            Self::Hull => UiColorType::Text,
            Self::Docking => UiColorType::Nominal,
            Self::Mining => UiColorType::Accent,
            Self::CargoIntake => UiColorType::AccentLight,
        }
    }

    /// Alpha of the 3D block fill. Hull stays faint so the other sections
    /// inside the outline read first; `block_fill_alpha` in `hull::sections`
    /// makes a hurt hull denser.
    pub(crate) fn block_alpha(self) -> f32 {
        match self {
            Self::Hull => 0.22,
            _ => 0.5,
        }
    }

    /// Each family has its own silhouette: a reticle for a weapon, a nozzle
    /// and plume for a thruster, a diamond core for the controller, a riveted
    /// plate for hull, a clamped collar for docking, a beam for mining, and an
    /// open cargo door for the intake.
    fn coverage(self, p: Vec2, px: f32) -> f32 {
        match self {
            Self::Weapon => {
                let ticks = [Vec2::X, Vec2::NEG_X, Vec2::Y, Vec2::NEG_Y]
                    .into_iter()
                    .map(|axis| segment(p, axis * 0.3, axis * 0.95, 0.14))
                    .fold(f32::INFINITY, f32::min);
                let reticle =
                    ring(p, Vec2::ZERO, 0.62, 0.14)
                        .min(ticks)
                        .min(circle(p, Vec2::ZERO, 0.11));
                solid(reticle, px)
            }
            Self::Thruster => {
                let bell = polygon(
                    p,
                    &[
                        Vec2::new(-0.22, -0.85),
                        Vec2::new(0.22, -0.85),
                        Vec2::new(0.62, 0.15),
                        Vec2::new(-0.62, 0.15),
                    ],
                );
                let plume = polygon(
                    p,
                    &[
                        Vec2::new(-0.42, 0.3),
                        Vec2::new(0.42, 0.3),
                        Vec2::new(0.0, 0.95),
                    ],
                );
                solid(bell, px).max(solid(plume, px) * 0.6)
            }
            Self::Controller => {
                let diamond = (p.x.abs() + p.y.abs() - 0.85) * std::f32::consts::FRAC_1_SQRT_2;
                solid(diamond.abs() - 0.07, px).max(solid(circle(p, Vec2::ZERO, 0.27), px))
            }
            Self::Hull => {
                let hexagon: Vec<Vec2> = (0..6)
                    .map(|corner| {
                        let angle = std::f32::consts::FRAC_PI_3 * corner as f32;
                        Vec2::new(angle.cos(), angle.sin()) * 0.88
                    })
                    .collect();
                let plate = polygon(p, &hexagon);
                let rivets = circle(p, Vec2::new(-0.38, 0.0), 0.11).min(circle(
                    p,
                    Vec2::new(0.38, 0.0),
                    0.11,
                ));
                (solid(plate, px) * 0.35)
                    .max(solid(plate.abs() - 0.07, px))
                    .max(solid(rivets, px))
            }
            Self::Docking => {
                let clamps = [45.0f32, 135.0, 225.0, 315.0]
                    .into_iter()
                    .map(|degrees| {
                        let axis = Vec2::from_angle(degrees.to_radians());
                        segment(p, axis * 0.66, axis * 0.95, 0.24)
                    })
                    .fold(f32::INFINITY, f32::min);
                solid(ring(p, Vec2::ZERO, 0.5, 0.16).min(clamps), px)
                    .max(solid(circle(p, Vec2::ZERO, 0.16), px) * 0.6)
            }
            Self::Mining => {
                let casing = polygon(
                    p,
                    &[
                        Vec2::new(-0.5, 0.35),
                        Vec2::new(0.5, 0.35),
                        Vec2::new(0.5, 0.8),
                        Vec2::new(-0.5, 0.8),
                    ],
                );
                let emitter = segment(p, Vec2::new(0.0, 0.28), Vec2::new(0.0, -0.25), 0.2);
                let beam = segment(p, Vec2::new(0.0, -0.32), Vec2::new(0.0, -0.9), 0.1);
                solid(casing, px)
                    .max(solid(emitter, px))
                    .max(solid(beam, px))
            }
            Self::CargoIntake => {
                let door = polygon(
                    p,
                    &[
                        Vec2::new(-0.88, -0.78),
                        Vec2::new(0.88, -0.78),
                        Vec2::new(0.7, 0.78),
                        Vec2::new(-0.7, 0.78),
                    ],
                );
                let mouth = polygon(
                    p,
                    &[
                        Vec2::new(-0.58, -0.43),
                        Vec2::new(0.58, -0.43),
                        Vec2::new(0.46, 0.48),
                        Vec2::new(-0.46, 0.48),
                    ],
                );
                let sill = segment(p, Vec2::new(-0.7, 0.76), Vec2::new(0.7, 0.76), 0.13);
                solid(door.max(-mouth), px).max(solid(sill, px))
            }
        }
    }
}

impl BodyIconType {
    pub(crate) const ALL: [Self; 5] = [
        Self::Ship,
        Self::Station,
        Self::Asteroid,
        Self::Planet,
        Self::Objective,
    ];

    /// A chevron for a ship, the chart's cube for a station, a rough lump
    /// for an asteroid, a ringed disc for a planet and a diamond for a nav
    /// point.
    fn coverage(self, p: Vec2, px: f32) -> f32 {
        match self {
            Self::Ship => {
                let starboard = polygon(
                    p,
                    &[
                        Vec2::new(0.0, -0.9),
                        Vec2::new(0.7, 0.75),
                        Vec2::new(0.0, 0.4),
                    ],
                );
                let port = polygon(
                    p,
                    &[
                        Vec2::new(0.0, -0.9),
                        Vec2::new(0.0, 0.4),
                        Vec2::new(-0.7, 0.75),
                    ],
                );
                solid(starboard.min(port), px)
            }
            Self::Station => ChartIconType::Station.coverage(p, px),
            Self::Asteroid => {
                let lump = polygon(
                    p,
                    &[
                        Vec2::new(-0.2, -0.8),
                        Vec2::new(0.45, -0.7),
                        Vec2::new(0.82, -0.12),
                        Vec2::new(0.62, 0.6),
                        Vec2::new(-0.05, 0.82),
                        Vec2::new(-0.68, 0.45),
                        Vec2::new(-0.78, -0.3),
                    ],
                );
                let crater = circle(p, Vec2::new(0.2, 0.1), 0.18);
                solid(lump, px).min(1.0 - solid(crater, px) * 0.6)
            }
            Self::Planet => {
                let disc = circle(p, Vec2::ZERO, 0.5);
                let band = ring(p, Vec2::ZERO, 0.8, 0.1).max(p.y.abs() - 0.18);
                solid(disc, px).max(solid(band, px))
            }
            Self::Objective => {
                let diamond = (p.x.abs() + p.y.abs() - 0.8) * std::f32::consts::FRAC_1_SQRT_2;
                solid(diamond.abs() - 0.09, px).max(solid(circle(p, Vec2::ZERO, 0.16), px))
            }
        }
    }
}

impl ChartIconType {
    pub(crate) const ALL: [Self; 4] = [Self::Sector, Self::Station, Self::Job, Self::You];

    /// The legend word.
    pub(crate) const fn label(self) -> &'static str {
        match self {
            Self::Sector => "Sector",
            Self::Station => "Station",
            Self::Job => "Job",
            Self::You => "You",
        }
    }

    /// The tint of the icon, and of the cell fill or the mark it stands
    /// for: a living station's ink for the station icon, the nav colour for
    /// you. The shared chart builder paints the same tones.
    pub(crate) const fn color(self) -> UiColorType {
        match self {
            Self::Sector => UiColorType::TextMuted,
            Self::Station => UiColorType::Text,
            Self::Job => UiColorType::Accent,
            Self::You => UiColorType::Nav,
        }
    }

    /// A framed dot for a cell, a cube in projection for a station, the
    /// map's nav diamond for a job and the own-ship dot in a faint ring.
    fn coverage(self, p: Vec2, px: f32) -> f32 {
        match self {
            Self::Sector => solid(box_outline(p, Vec2::ZERO, Vec2::splat(0.72), 0.12), px)
                .max(solid(circle(p, Vec2::ZERO, 0.14), px)),
            Self::Station => {
                let front = box_outline(p, Vec2::new(-0.15, 0.15), Vec2::new(0.55, 0.55), 0.12);
                let back = box_outline(p, Vec2::new(0.2, -0.2), Vec2::new(0.55, 0.55), 0.08);
                let edges = [
                    (Vec2::new(-0.7, -0.4), Vec2::new(-0.35, -0.75)),
                    (Vec2::new(0.4, -0.4), Vec2::new(0.75, -0.75)),
                    (Vec2::new(0.4, 0.7), Vec2::new(0.75, 0.35)),
                ]
                .into_iter()
                .map(|(a, b)| segment(p, a, b, 0.08))
                .fold(f32::INFINITY, f32::min);
                solid(front, px).max(solid(back.min(edges), px) * 0.6)
            }
            Self::Job => BodyIconType::Objective.coverage(p, px),
            Self::You => solid(circle(p, Vec2::ZERO, 0.32), px)
                .max(solid(ring(p, Vec2::ZERO, 0.7, 0.08), px) * 0.6),
        }
    }
}

/// Signed distance to a line through `points`, stroked `w` wide.
fn stroke(p: Vec2, points: &[Vec2], w: f32) -> f32 {
    points
        .windows(2)
        .map(|ends| segment(p, ends[0], ends[1], w))
        .fold(f32::INFINITY, f32::min)
}

impl MenuIconType {
    /// Every menu icon, in the order of the menu.
    pub const ALL: [Self; 10] = [
        Self::Continue,
        Self::NewGame,
        Self::Load,
        Self::Lessons,
        Self::Scenarios,
        Self::Sandbox,
        Self::Achievements,
        Self::Mods,
        Self::Settings,
        Self::Exit,
    ];

    /// The mask's coverage for [`icon_mask`]: one family of line drawings, two
    /// units thick on a grid of 24.
    pub fn coverage(self, p: Vec2, px: f32) -> f32 {
        const W: f32 = 2.0 / 12.0;
        let line = |points: &[(f32, f32)]| {
            let points: Vec<Vec2> = points
                .iter()
                .map(|(x, y)| Vec2::new(*x, *y) / 12.0 - Vec2::ONE)
                .collect();
            stroke(p, &points, W)
        };
        let knob = |x: f32, y: f32| ring(p, Vec2::new(x, y) / 12.0 - Vec2::ONE, 2.5 / 12.0, W);
        let all = |shapes: &[f32]| shapes.iter().copied().fold(f32::INFINITY, f32::min);
        let shape = match self {
            Self::Continue => line(&[(7.0, 4.5), (19.0, 12.0), (7.0, 19.5), (7.0, 4.5)]),
            Self::NewGame => all(&[
                line(&[(12.0, 4.0), (12.0, 20.0)]),
                line(&[(4.0, 12.0), (20.0, 12.0)]),
            ]),
            Self::Load => line(&[
                (3.0, 19.0),
                (3.0, 5.0),
                (9.0, 5.0),
                (11.0, 8.0),
                (21.0, 8.0),
                (21.0, 19.0),
                (3.0, 19.0),
            ]),
            Self::Lessons => all(&[
                line(&[(12.0, 7.0), (12.0, 20.0)]),
                line(&[
                    (12.0, 7.0),
                    (9.0, 5.0),
                    (3.0, 5.0),
                    (3.0, 18.0),
                    (9.0, 18.0),
                    (12.0, 20.0),
                    (15.0, 18.0),
                    (21.0, 18.0),
                    (21.0, 5.0),
                    (15.0, 5.0),
                    (12.0, 7.0),
                ]),
            ]),
            Self::Scenarios => line(&[
                (6.0, 21.0),
                (6.0, 4.0),
                (19.0, 4.0),
                (15.0, 8.5),
                (19.0, 13.0),
                (6.0, 13.0),
            ]),
            Self::Sandbox => all(&[
                line(&[
                    (12.0, 3.0),
                    (20.0, 7.5),
                    (20.0, 16.5),
                    (12.0, 21.0),
                    (4.0, 16.5),
                    (4.0, 7.5),
                    (12.0, 3.0),
                ]),
                line(&[(4.0, 7.5), (12.0, 12.0), (20.0, 7.5)]),
                line(&[(12.0, 12.0), (12.0, 21.0)]),
            ]),
            Self::Achievements => line(&[
                (12.0, 3.0),
                (14.7, 9.0),
                (21.0, 9.6),
                (16.2, 13.9),
                (17.6, 20.2),
                (12.0, 16.9),
                (6.4, 20.2),
                (7.8, 13.9),
                (3.0, 9.6),
                (9.3, 9.0),
                (12.0, 3.0),
            ]),
            Self::Mods => all(&[
                line(&[
                    (12.0, 3.0),
                    (21.0, 7.8),
                    (12.0, 12.6),
                    (3.0, 7.8),
                    (12.0, 3.0),
                ]),
                line(&[(3.0, 12.3), (12.0, 17.1), (21.0, 12.3)]),
                line(&[(3.0, 16.6), (12.0, 21.4), (21.0, 16.6)]),
            ]),
            Self::Settings => all(&[
                line(&[(3.0, 6.0), (12.5, 6.0)]),
                line(&[(17.5, 6.0), (21.0, 6.0)]),
                line(&[(3.0, 12.0), (6.5, 12.0)]),
                line(&[(11.5, 12.0), (21.0, 12.0)]),
                line(&[(3.0, 18.0), (14.5, 18.0)]),
                line(&[(19.5, 18.0), (21.0, 18.0)]),
                knob(15.0, 6.0),
                knob(9.0, 12.0),
                knob(17.0, 18.0),
            ]),
            Self::Exit => all(&[
                line(&[(13.0, 4.0), (4.0, 4.0), (4.0, 20.0), (13.0, 20.0)]),
                line(&[(9.0, 12.0), (21.0, 12.0)]),
                line(&[(16.5, 7.5), (21.0, 12.0), (16.5, 16.5)]),
            ]),
        };
        solid(shape, px)
    }
}

impl JobIconType {
    pub(crate) const ALL: [Self; 6] = [
        Self::Bring,
        Self::Recover,
        Self::Escort,
        Self::Answer,
        Self::Neutralize,
        Self::Supply,
    ];

    /// The icon of a job kind.
    pub(crate) const fn of(kind: &JobType) -> Self {
        match kind {
            JobType::Delivery { .. } => Self::Bring,
            JobType::Salvage { .. } => Self::Recover,
            JobType::Escort { .. } => Self::Escort,
            JobType::Distress { .. } => Self::Answer,
            JobType::Bounty { .. } => Self::Neutralize,
            JobType::Supply { .. } => Self::Supply,
        }
    }

    /// The tint of every job icon: the accent, as the chart's job mark.
    pub(crate) const fn color(self) -> UiColorType {
        UiColorType::Accent
    }

    /// A strapped crate for a procurement, a hook over a cracked hull for a
    /// recovery, two chevrons for an escort, a ringed exclamation mark for a
    /// distress call, a reticle for a neutralize and a strapped crate with a
    /// chevron out for a supply job.
    fn coverage(self, p: Vec2, px: f32) -> f32 {
        match self {
            Self::Bring => {
                let shell = box_outline(p, Vec2::new(0.0, 0.1), Vec2::new(0.72, 0.62), 0.14);
                let lid = segment(p, Vec2::new(-0.72, -0.22), Vec2::new(0.72, -0.22), 0.1);
                let strap = segment(p, Vec2::new(0.0, -0.22), Vec2::new(0.0, 0.72), 0.1);
                solid(shell.min(lid).min(strap), px)
            }
            Self::Recover => {
                let line = segment(p, Vec2::new(0.1, -0.95), Vec2::new(0.1, -0.2), 0.12);
                let hook = ring(p, Vec2::new(-0.12, 0.0), 0.24, 0.12).max(p.y - 0.12);
                let hull = polygon(
                    p,
                    &[
                        Vec2::new(-0.85, 0.5),
                        Vec2::new(0.4, 0.5),
                        Vec2::new(0.7, 0.85),
                        Vec2::new(-0.6, 0.85),
                    ],
                );
                let crack = segment(p, Vec2::new(-0.1, 0.45), Vec2::new(0.15, 0.9), 0.1);
                solid(line.min(hook), px).max(solid(hull.max(-crack), px) * 0.8)
            }
            Self::Escort => {
                let lead = chevron(p, Vec2::new(0.1, 0.0), 0.55, 0.16);
                let wing = chevron(p, Vec2::new(0.75, 0.0), 0.55, 0.16);
                solid(lead.min(wing), px)
            }
            Self::Answer => {
                let beacon = ring(p, Vec2::ZERO, 0.78, 0.13);
                let bar = segment(p, Vec2::new(0.0, -0.45), Vec2::new(0.0, 0.1), 0.17);
                let dot = circle(p, Vec2::new(0.0, 0.42), 0.11);
                solid(beacon.min(bar).min(dot), px)
            }
            Self::Neutralize => {
                let ticks = [Vec2::X, Vec2::NEG_X, Vec2::Y, Vec2::NEG_Y]
                    .into_iter()
                    .map(|axis| segment(p, axis * 0.35, axis * 0.95, 0.13))
                    .fold(f32::INFINITY, f32::min);
                let reticle =
                    ring(p, Vec2::ZERO, 0.6, 0.13)
                        .min(ticks)
                        .min(circle(p, Vec2::ZERO, 0.1));
                solid(reticle, px)
            }
            Self::Supply => {
                let shell = box_outline(p, Vec2::new(-0.3, 0.05), Vec2::new(0.45, 0.45), 0.13);
                let strap = segment(p, Vec2::new(-0.3, -0.4), Vec2::new(-0.3, 0.5), 0.09);
                let out = chevron(p, Vec2::new(0.88, 0.05), 0.33, 0.15);
                solid(shell.min(strap).min(out), px)
            }
        }
    }
}

/// Every role icon, in declaration order, which is the order its mask is
/// stored in: [`InterfaceIcons::role`] indexes by `icon as usize`.
const ROLE_ICONS: [RoleIconType; 6] = [
    RoleIconType::Drill,
    RoleIconType::Claw,
    RoleIconType::Container,
    RoleIconType::Star,
    RoleIconType::Shield,
    RoleIconType::Blades,
];

// A role icon listed out of declaration order would draw another icon's
// mask, so the build fails instead.
const _: () = {
    let mut index = 0;
    while index < ROLE_ICONS.len() {
        assert!(
            ROLE_ICONS[index] as usize == index,
            "ROLE_ICONS must list RoleIconType in declaration order"
        );
        index += 1;
    }
};

/// A grooved drill bit, a three-pronged grabber, a ribbed freight container,
/// a five-pointed star, a shield with a rank chevron and two crossed blades.
/// None repeats a job icon's shape, so a role never reads as a job kind.
fn role_coverage(icon: RoleIconType, p: Vec2, px: f32) -> f32 {
    match icon {
        RoleIconType::Drill => {
            let shank = polygon(
                p,
                &[
                    Vec2::new(-0.2, -0.95),
                    Vec2::new(0.2, -0.95),
                    Vec2::new(0.2, -0.5),
                    Vec2::new(-0.2, -0.5),
                ],
            );
            let bit = polygon(
                p,
                &[
                    Vec2::new(-0.55, -0.42),
                    Vec2::new(0.55, -0.42),
                    Vec2::new(0.0, 0.95),
                ],
            );
            let grooves = [-0.2f32, 0.2, 0.55]
                .into_iter()
                .map(|y| segment(p, Vec2::new(-0.6, y - 0.12), Vec2::new(0.6, y + 0.12), 0.1))
                .fold(f32::INFINITY, f32::min);
            solid(shank.min(bit.max(-grooves)), px)
        }
        RoleIconType::Claw => {
            let hub = Vec2::new(0.0, -0.35);
            let stem = segment(p, Vec2::new(0.0, -0.95), hub, 0.16);
            let prong = |side: f32| {
                let knee = Vec2::new(0.6 * side, 0.15);
                segment(p, hub, knee, 0.14).min(segment(p, knee, Vec2::new(0.3 * side, 0.8), 0.14))
            };
            let middle = segment(p, hub, Vec2::new(0.0, 0.55), 0.14);
            let claw = stem
                .min(circle(p, hub, 0.2))
                .min(prong(-1.0))
                .min(prong(1.0))
                .min(middle);
            solid(claw, px)
        }
        RoleIconType::Container => {
            let shell = box_outline(p, Vec2::ZERO, Vec2::new(0.85, 0.55), 0.14);
            let ribs = [-0.42f32, 0.0, 0.42]
                .into_iter()
                .map(|x| segment(p, Vec2::new(x, -0.55), Vec2::new(x, 0.55), 0.08))
                .fold(f32::INFINITY, f32::min);
            let corners = [
                Vec2::new(-0.85, -0.55),
                Vec2::new(0.85, -0.55),
                Vec2::new(0.85, 0.55),
                Vec2::new(-0.85, 0.55),
            ]
            .into_iter()
            .map(|corner| circle(p, corner, 0.13))
            .fold(f32::INFINITY, f32::min);
            solid(shell.min(ribs).min(corners), px)
        }
        RoleIconType::Star => star_coverage(p, px),
        RoleIconType::Shield => {
            let shield = polygon(
                p,
                &[
                    Vec2::new(-0.75, -0.8),
                    Vec2::new(0.75, -0.8),
                    Vec2::new(0.75, 0.05),
                    Vec2::new(0.0, 0.95),
                    Vec2::new(-0.75, 0.05),
                ],
            );
            let rim = shield.abs() - 0.07;
            let chevron = segment(p, Vec2::new(-0.4, -0.3), Vec2::new(0.0, 0.1), 0.15)
                .min(segment(p, Vec2::new(0.0, 0.1), Vec2::new(0.4, -0.3), 0.15));
            solid(rim.min(chevron), px)
        }
        RoleIconType::Blades => {
            let blade = |side: f32| {
                let flip = Vec2::new(side, 1.0);
                let hilt = Vec2::new(-0.5, 0.5) * flip;
                segment(p, hilt, Vec2::new(0.82, -0.82) * flip, 0.14)
                    .min(segment(
                        p,
                        Vec2::new(-0.72, 0.28) * flip,
                        Vec2::new(-0.28, 0.72) * flip,
                        0.12,
                    ))
                    .min(segment(p, hilt, Vec2::new(-0.82, 0.82) * flip, 0.13))
            };
            solid(blade(1.0).min(blade(-1.0)), px)
        }
    }
}

/// The tips and the inner corners of a five-pointed star, its top tip up:
/// `inner[k]` lies between tip `k` and tip `k + 1`. In increasing screen
/// angle, so a piece built from them winds clockwise.
fn star_corners(outer: f32, inner: f32) -> ([Vec2; 5], [Vec2; 5]) {
    let at = |degrees: f32, radius: f32| Vec2::from_angle(degrees.to_radians()) * radius;
    (
        std::array::from_fn(|k| at(-90.0 + 72.0 * k as f32, outer)),
        std::array::from_fn(|k| at(-54.0 + 72.0 * k as f32, inner)),
    )
}

/// A filled five-pointed star: the bounty role's icon and a filled rating
/// star. Built from convex pieces, a pentagon and a triangle per tip,
/// because [`polygon`] takes only convex shapes.
fn star_coverage(p: Vec2, px: f32) -> f32 {
    let (tips, inner) = star_corners(0.95, 0.4);
    let points = (0..5)
        .map(|k| polygon(p, &[tips[k], inner[k], inner[(k + 4) % 5]]))
        .fold(polygon(p, &inner), f32::min);
    solid(points, px)
}

/// The outline of the same star, stroked inside the mask, for a rating
/// slot that is not filled. The stroke is wide enough to stay visible at
/// 13 px.
fn star_slot_coverage(p: Vec2, px: f32) -> f32 {
    const STROKE: f32 = 0.16;
    let outer = 0.95 - STROKE * 0.5;
    let (tips, inner) = star_corners(outer, outer * 0.4 / 0.95);
    let outline = (0..5)
        .map(|k| {
            segment(p, tips[k], inner[k], STROKE).min(segment(
                p,
                inner[k],
                tips[(k + 1) % 5],
                STROKE,
            ))
        })
        .fold(f32::INFINITY, f32::min);
    solid(outline, px)
}

/// A ring cut by a vertical bar that runs past it top and bottom, so the
/// mark reads as a currency sign beside digits at 12 px.
fn credit_coverage(p: Vec2, px: f32) -> f32 {
    let ring = ring(p, Vec2::ZERO, 0.55, 0.2);
    let bar = segment(p, Vec2::new(0.0, -0.95), Vec2::new(0.0, 0.95), 0.18);
    solid(ring.min(bar), px)
}

/// Two upward chevrons distinguish a bonus from a tier unlock.
fn research_bonus_coverage(p: Vec2, px: f32) -> f32 {
    let chevron = |y: f32| {
        let peak = Vec2::new(0.0, y - 0.6);
        segment(p, Vec2::new(-0.7, y + 0.1), peak, 0.22).min(segment(
            p,
            peak,
            Vec2::new(0.7, y + 0.1),
            0.22,
        ))
    };
    solid(chevron(0.0).min(chevron(0.6)), px)
}

/// A pencil leaning right, its tip at the lower left, so the mark reads as
/// "write here" beside a name at 14 px.
fn pen_coverage(p: Vec2, px: f32) -> f32 {
    let body = segment(p, Vec2::new(-0.36, 0.36), Vec2::new(0.62, -0.62), 0.34);
    let tip = polygon(
        p,
        &[
            Vec2::new(-0.85, 0.85),
            Vec2::new(-0.52, 0.28),
            Vec2::new(-0.28, 0.52),
        ],
    );
    solid(body.min(tip), px)
}

/// Hatch tile edge and stripe period, in texels.
const HATCH_TEXELS: u32 = 8;

/// Draw the hatch tile: half of each period along x + y is a stripe. Nearest
/// sampling keeps the edges sharp where a tiled image repeats it.
fn hatch_mask(images: &mut Assets<Image>) -> Handle<Image> {
    let mut data = Vec::with_capacity((HATCH_TEXELS * HATCH_TEXELS * 4) as usize);
    for y in 0..HATCH_TEXELS {
        for x in 0..HATCH_TEXELS {
            let alpha = if (x + y) % HATCH_TEXELS < HATCH_TEXELS / 2 {
                255
            } else {
                0
            };
            data.extend_from_slice(&[255, 255, 255, alpha]);
        }
    }
    let mut image = Image::new(
        Extent3d {
            width: HATCH_TEXELS,
            height: HATCH_TEXELS,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        data,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::default(),
    );
    image.sampler = ImageSampler::nearest();
    images.add(image)
}

/// Draw the interface masks once and attach the shared item category handles.
/// Initialize `ItemCategoryIcons` before the startup schedule.
pub fn init_interface_icons(
    mut commands: Commands,
    mut images: ResMut<Assets<Image>>,
    item_categories: Res<ItemCategoryIcons>,
) {
    commands.insert_resource(InterfaceIcons {
        sections: SectionIconType::ALL
            .map(|icon| icon_mask(&mut images, |p, px| icon.coverage(p, px))),
        bodies: BodyIconType::ALL.map(|body| icon_mask(&mut images, |p, px| body.coverage(p, px))),
        item_categories: item_categories.clone(),
        charts: ChartIconType::ALL.map(|icon| icon_mask(&mut images, |p, px| icon.coverage(p, px))),
        jobs: JobIconType::ALL.map(|icon| icon_mask(&mut images, |p, px| icon.coverage(p, px))),
        roles: ROLE_ICONS.map(|icon| icon_mask(&mut images, |p, px| role_coverage(icon, p, px))),
        menu: MenuIconType::ALL.map(|icon| icon_mask(&mut images, |p, px| icon.coverage(p, px))),
        credit: icon_mask(&mut images, credit_coverage),
        research_bonus: icon_mask(&mut images, research_bonus_coverage),
        rating_star: icon_mask(&mut images, star_coverage),
        rating_slot: icon_mask(&mut images, star_slot_coverage),
        pen: icon_mask(&mut images, pen_coverage),
        hatch: hatch_mask(&mut images),
    });
}

/// An icon mask tinted by the theme, `size` px square.
pub fn icon_node(image: Handle<Image>, tint: UiColorType, size: f32) -> impl Bundle {
    (
        ImageNode::new(image),
        Node {
            width: Val::Px(size),
            height: Val::Px(size),
            flex_shrink: 0.0,
            ..default()
        },
        ThemedImageTint::new(tint),
        Pickable::IGNORE,
    )
}
