//! The timed jobs a ship runs on itself, as the speed chip shows them: which
//! job is the front one, how far it has run, its tone, and the glyph that
//! names its kind.
//!
//! A ship can run a rescue call, a consumable, repair jobs, a craft queue and
//! a hull strip at once. The speed chip shows one of them as an icon in a
//! progress ring and counts the rest as `+n`; [`pick_ship_job`] is that rule.
//! The glyphs are white masks drawn once at startup and tinted by the theme
//! where they are shown, like the interface's icons, so a theme change never
//! redraws a mask.

use bevy::{
    asset::RenderAssetUsages,
    prelude::*,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
};

/// The job pick, its inputs and the glyph masks.
pub mod prelude {
    pub use super::{
        pick_ship_job, RunningShipJob, ShipJobGlyphs, ShipJobIcon, ShipJobToneType, ShipJobType,
    };
}

/// What a running ship job is. The declaration order is the order the speed
/// chip picks the front job in, except that a repair and a rebuild share one
/// rank ([`ShipJobType::rank`]).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Reflect)]
pub enum ShipJobType {
    /// A rescue call waiting for its answer.
    Rescue,
    /// A consumable running out, such as a repair kit.
    Kit,
    /// A plate repair job on a live section.
    Repair,
    /// A field rebuild of a lost section.
    Rebuild,
    /// The front step of the craft queue.
    Craft,
    /// A whole-hull strip of a docked wreck.
    Strip,
}

impl ShipJobType {
    /// Every kind, in the order [`ShipJobGlyphs`] stores its mask.
    pub const ALL: [Self; 6] = [
        Self::Rescue,
        Self::Kit,
        Self::Repair,
        Self::Rebuild,
        Self::Craft,
        Self::Strip,
    ];

    /// The pick order: a rescue call, then a consumable, then the repair
    /// jobs in their start order, then the craft queue, then a strip. A
    /// repair and a rebuild are both repair jobs, so they share a rank and
    /// the first started is the front one.
    fn rank(self) -> u8 {
        match self {
            Self::Rescue => 0,
            Self::Kit => 1,
            Self::Repair | Self::Rebuild => 2,
            Self::Craft => 3,
            Self::Strip => 4,
        }
    }

    /// The glyph: a bar over a dot for a rescue call, a dot for a
    /// consumable, a plus for a repair, a square for a rebuild, a diamond for
    /// a craft step and three cuts for a strip. Each fits inside the job ring.
    fn coverage(self, p: Vec2, px: f32) -> f32 {
        // The mockup's 14 px icon box: one unit is 7 px, the ring's inner
        // edge sits at about 5 px, and each glyph keeps inside 3 px.
        let u = |v: f32| v / 7.0;
        match self {
            Self::Rescue => {
                let bar = segment(p, Vec2::new(0.0, u(-3.0)), Vec2::new(0.0, u(1.0)), u(1.6));
                let dot = segment(p, Vec2::new(0.0, u(2.6)), Vec2::new(0.0, u(3.4)), u(1.6));
                solid(bar.min(dot), px)
            }
            Self::Kit => solid(p.length() - u(2.0), px),
            Self::Repair => {
                let upright = segment(p, Vec2::new(0.0, u(-3.0)), Vec2::new(0.0, u(3.0)), u(1.6));
                let across = segment(p, Vec2::new(u(-3.0), 0.0), Vec2::new(u(3.0), 0.0), u(1.6));
                solid(upright.min(across), px)
            }
            Self::Rebuild => {
                let q = p.abs() - Vec2::splat(u(2.5));
                let outside = q.max(Vec2::ZERO).length() + q.x.max(q.y).min(0.0);
                solid(outside.abs() - u(1.4) * 0.5, px)
            }
            Self::Craft => {
                // A diamond outline: the square's distance, turned 45 degrees.
                let d = (p.x.abs() + p.y.abs() - u(3.0)) * std::f32::consts::FRAC_1_SQRT_2;
                solid(d.abs() - u(1.3) * 0.5, px)
            }
            Self::Strip => {
                let long = segment(
                    p,
                    Vec2::new(u(-2.5), u(2.5)),
                    Vec2::new(u(2.5), u(-2.5)),
                    u(1.3),
                );
                let high = segment(
                    p,
                    Vec2::new(u(-2.5), u(-0.5)),
                    Vec2::new(u(-0.5), u(-2.5)),
                    u(1.3),
                );
                let low = segment(
                    p,
                    Vec2::new(u(0.5), u(2.5)),
                    Vec2::new(u(2.5), u(0.5)),
                    u(1.3),
                );
                solid(long.min(high).min(low), px)
            }
        }
    }
}

/// How a job icon is toned.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Reflect)]
pub enum ShipJobToneType {
    /// A job that runs: the chip's own ink.
    Plain,
    /// A job held until the player acts: a strip with the hold full.
    Held,
    /// A job the player is waiting on to be saved: a rescue call.
    Alarm,
}

/// One running job, as the chip reads it.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct RunningShipJob {
    /// What the job is.
    pub kind: ShipJobType,
    /// How full its ring is, in `[0, 1]`: the share done, or for a rescue
    /// call and a consumable the share of time left, so their ring drains.
    pub ring: f32,
    /// How it is toned.
    pub tone: ShipJobToneType,
}

/// The front job the speed chip shows, and how many more run.
#[derive(Clone, Copy, PartialEq, Debug, Reflect)]
pub struct ShipJobIcon {
    /// What the front job is.
    pub kind: ShipJobType,
    /// How full its ring is, in `[0, 1]`.
    pub ring: f32,
    /// How it is toned.
    pub tone: ShipJobToneType,
    /// How many other jobs run: the chip's `+n`, hidden at zero.
    pub more: usize,
}

/// The job the speed chip shows: the first of `running` by
/// [`ShipJobType::rank`], and on a tie the first listed, with every other
/// running job counted in `more`. `None` while nothing runs.
pub fn pick_ship_job(running: &[RunningShipJob]) -> Option<ShipJobIcon> {
    let front = running.iter().min_by_key(|job| job.kind.rank())?;
    Some(ShipJobIcon {
        kind: front.kind,
        ring: front.ring.clamp(0.0, 1.0),
        tone: front.tone,
        more: running.len() - 1,
    })
}

/// The glyph mask of every [`ShipJobType`], in [`ShipJobType::ALL`] order.
#[derive(Resource, Clone, Debug)]
pub struct ShipJobGlyphs([Handle<Image>; ShipJobType::ALL.len()]);

impl ShipJobGlyphs {
    /// The mask of `kind`.
    pub fn glyph(&self, kind: ShipJobType) -> Handle<Image> {
        self.0[kind as usize].clone()
    }
}

/// Texels across one glyph mask: four per logical pixel of the 14 px icon,
/// so the mask stays smooth at a 200 % interface.
const GLYPH_TEXELS: u32 = 56;

/// Draw the glyph masks once. An app with no image assets (a headless test)
/// has nothing to draw into and no glyph to show.
pub(crate) fn init_ship_job_glyphs(mut commands: Commands, images: Option<ResMut<Assets<Image>>>) {
    let Some(mut images) = images else {
        return;
    };
    commands.insert_resource(ShipJobGlyphs(
        ShipJobType::ALL.map(|kind| glyph_mask(&mut images, |p, px| kind.coverage(p, px))),
    ));
}

/// A white mask whose alpha is `coverage` at each texel centre.
fn glyph_mask(images: &mut Assets<Image>, coverage: impl Fn(Vec2, f32) -> f32) -> Handle<Image> {
    let px = 2.0 / GLYPH_TEXELS as f32;
    let mut data = Vec::with_capacity((GLYPH_TEXELS * GLYPH_TEXELS * 4) as usize);
    for y in 0..GLYPH_TEXELS {
        for x in 0..GLYPH_TEXELS {
            let p = Vec2::new(x as f32 + 0.5, y as f32 + 0.5) * px - Vec2::ONE;
            let alpha = (coverage(p, px).clamp(0.0, 1.0) * 255.0).round() as u8;
            data.extend_from_slice(&[255, 255, 255, alpha]);
        }
    }
    images.add(Image::new(
        Extent3d {
            width: GLYPH_TEXELS,
            height: GLYPH_TEXELS,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        data,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::RENDER_WORLD,
    ))
}

/// Coverage of a shape whose signed distance at a texel is `d`.
fn solid(d: f32, px: f32) -> f32 {
    (0.5 - d / px).clamp(0.0, 1.0)
}

/// Signed distance to a stroke from `a` to `b`, `w` wide.
fn segment(p: Vec2, a: Vec2, b: Vec2, w: f32) -> f32 {
    let t = ((p - a).dot(b - a) / (b - a).length_squared()).clamp(0.0, 1.0);
    (p - (a + (b - a) * t)).length() - w * 0.5
}

#[cfg(test)]
mod tests {
    use super::*;

    fn job(kind: ShipJobType, ring: f32) -> RunningShipJob {
        RunningShipJob {
            kind,
            ring,
            tone: ShipJobToneType::Plain,
        }
    }

    #[test]
    fn nothing_running_shows_no_job_icon() {
        assert_eq!(pick_ship_job(&[]), None);
    }

    /// The front job is a rescue call over a consumable, over the repair
    /// jobs, over the craft queue, over a strip, whatever order they are
    /// listed in; every other job is counted.
    #[test]
    fn the_front_job_follows_the_pick_order_and_counts_the_rest() {
        let strip = RunningShipJob {
            tone: ShipJobToneType::Held,
            ..job(ShipJobType::Strip, 0.4)
        };
        let all = [
            strip,
            job(ShipJobType::Craft, 0.3),
            job(ShipJobType::Repair, 0.2),
            job(ShipJobType::Kit, 0.9),
            RunningShipJob {
                tone: ShipJobToneType::Alarm,
                ..job(ShipJobType::Rescue, 0.7)
            },
        ];
        let expected = [
            (ShipJobType::Rescue, ShipJobToneType::Alarm),
            (ShipJobType::Kit, ShipJobToneType::Plain),
            (ShipJobType::Repair, ShipJobToneType::Plain),
            (ShipJobType::Craft, ShipJobToneType::Plain),
            (ShipJobType::Strip, ShipJobToneType::Held),
        ];
        for (dropped, (kind, tone)) in expected.into_iter().enumerate() {
            let running: Vec<_> = all[..all.len() - dropped].to_vec();
            let icon = pick_ship_job(&running).expect("a job runs");
            assert_eq!((icon.kind, icon.tone), (kind, tone), "{running:?}");
            assert_eq!(icon.more, running.len() - 1);
        }
    }

    /// Repair jobs and rebuilds share one list in start order: the first
    /// started is the front one, whichever kind it is.
    #[test]
    fn a_rebuild_started_first_leads_the_repair_jobs() {
        let icon = pick_ship_job(&[
            job(ShipJobType::Rebuild, 0.75),
            job(ShipJobType::Repair, 0.4),
        ])
        .expect("two jobs run");
        assert_eq!(icon.kind, ShipJobType::Rebuild);
        assert_eq!(icon.ring, 0.75);
        assert_eq!(icon.more, 1);
    }
}
