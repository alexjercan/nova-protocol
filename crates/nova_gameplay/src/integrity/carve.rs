//! WHERE a body was hit, kept as spheres of material taken out of it.
//!
//! The other half of the damage picture. [`DamageLevel`](super::erosion) says
//! how far gone a body is and every effect that grades a whole body - cracks,
//! sparks - reads that. This says where the hits LANDED, and it is what any
//! effect that has to change a body's SHAPE reads instead.
//!
//! # Why a level could never carve
//!
//! A level is one number for a whole body, so the only geometry it can drive is
//! geometry that changes everywhere at once. Applied to a clad hull that comes
//! out as every plate sagging by the same proportion: the hull keeps its
//! outline and loses its relief, which reads as a smaller, plainer ship rather
//! than a damaged one. Damage has to ADD detail - a rim, a bite, a hole - and
//! nothing driven by a single scalar can put that detail anywhere in
//! particular.
//!
//! So a hit records a MARK: a sphere, centred where the hit landed, sized by
//! what the hit cost. Geometry is then whatever is left of the body once every
//! mark has been subtracted from it, which is the one operation that reads as
//! broken instead of worn.
//!
//! # The frame, and why marks are stored and not derived
//!
//! Marks live in the LOCAL frame of the body carrying them - a ship root, an
//! asteroid - so they ride along with it and a reload restores the same
//! damage. Nothing else records them, because nothing else could: a health
//! pool remembers how much was spent and cannot remember where.
//!
//! A hit is recorded on the nearest ancestor that carries [`DamageMarks`],
//! never on whatever collider it happened to meet. That is what makes a carve
//! CONTINUOUS: a ship's plates each derive their own geometry from the same
//! list, so two plates sharing a boundary sample compute the same depression at
//! it and the crater crosses the seam between them instead of stopping at it.
//!
//! # What a hit may take
//!
//! A mark is priced by the damage the hit actually SPENT, never by the damage
//! it asked for - see [`absorbed_by`]. The two differ every time a round
//! overkills what it hits, and the difference compounds: a slug that crosses a
//! plate is charged for the plate and then charged again, in full, for the hull
//! behind it. One round, priced twice.
//!
//! The same defect wearing a different hat is a blast, which asks for its
//! pressure once per collider it overlaps. A ship built out of hundreds of
//! them would grow one crater hundreds of times and throw the debris to match -
//! see [`record_blast_marks`], which sums a blast's contributions per body and
//! cuts them as one.

use avian3d::prelude::Collider;
use bevy::prelude::*;

use super::health::prelude::{Health, HealthZeroMarker};
use crate::damage::prelude::DamageType;

/// `CarveSpew`, `DamageMark`, `DamageMarks`, `mark_radius`,
/// `record_damage_mark` and `record_blast_marks`.
pub mod prelude {
    pub use super::{
        mark_radius, record_blast_marks, record_damage_mark, CarveSpew, DamageMark, DamageMarks,
        HitPlace, MarkBudget, SolidThrough, DAMAGE_PER_UNIT_VOLUME,
    };
}

/// Hit points a hit has to spend to take one cubic unit of material off.
///
/// The price of the stuff bodies are made of, and the whole coupling between
/// what a weapon costs and what it looks like it did. NOT the toughness a
/// ship's CLADDING is built at - a plate one cell thick, charged against rocks
/// of 140 to 34,000 cubic units, leaves three hundred real PDC rounds moving a
/// radius-3 rock from 6,160 triangles to 6,164 and a torpedo taking nothing off
/// any rock in the game. Ten times softer is the rate at which a rock wears
/// down under the guns that are actually pointed at it.
///
/// Absolute, never relative to what was hit. The same round makes the same size
/// hole in a pebble and in a planetoid, because the hole is what the round's
/// energy is worth and a rock has no say in it. Pricing a crater against the
/// body it landed on is the other design, and it makes a big rock unshootable
/// and a small one vanish on contact.
///
/// PUBLIC because a mark is one sphere shared by everything it reaches, so
/// anything that has to size a crater against a damage number - a scenario
/// laying out a cut, a gallery - has to price it the same way.
pub const DAMAGE_PER_UNIT_VOLUME: f32 = 8.0;

/// The smallest mark worth keeping, in units.
///
/// A sphere this small cannot reach a boundary sample of the cell it lands in,
/// so it would cost a slot in the budget and change nothing. Grazing fire is
/// the case: it should crack, which is the level's job, not this one.
const MARK_MIN_RADIUS: f32 = 0.15;

/// The furthest a crater may reach for a new hit, as a multiple of the INCOMING
/// hit's own radius.
///
/// A CEILING rather than the reach itself: [`DamageMark::accepts`] takes the
/// smallest of this, the crater's own radius and [`MERGE_MAX`], so a FRESH
/// crater captures exactly as far as it is wide - 0.62 units of world for a
/// kinetic PDC round - and only a hole that has already grown past four bites
/// ever feels this one.
///
/// It is a proportion, so it moved when the price of material did: a bite is
/// `(damage / DAMAGE_PER_UNIT_VOLUME)^(1/3)`, and making rock ten times softer
/// made every bite 2.15 times wider and this reach 2.15 times longer with it.
/// That is why the absolute cap exists.
const MERGE_REACH: f32 = 4.0;

/// The furthest a crater may reach for a new hit, in WORLD units, whatever the
/// bite.
///
/// The merge has exactly one job: a held burst has to dig ONE hole rather than
/// two dozen dents. That is a job with a SIZE - the width of the hole the last
/// round made - and nothing about it should scale with how much material the
/// round bought. [`MERGE_REACH`] alone did scale with it, and when rock went ten
/// times softer the capture radius went from 1.15 units to 2.48: on an arena
/// junk rock, 3.8 to 11.5 units across, that is most of the face the player is
/// shooting at, so every round fed the first crater and the hole stopped moving
/// with the aim.
///
/// One unit is "the round landed IN the hole the last one made": the shipped PDC
/// round carves 0.62 units, so two craters a unit apart still overlap and come
/// off as one pit, while anything further is a different place on the rock and
/// gets its own.
///
/// WORLD units, converted into the body's own frame by [`DamageMarks::add`]. A
/// rock keeps its marks in unit space at its own scale, so the same cap written
/// in local units would be five times wider on a radius-5 rock than on a
/// radius-1 one - the same defect wearing a different hat.
const MERGE_MAX: f32 = 1.0;

/// How many marks one body remembers.
///
/// A cap and not a hint. Past the budget the SMALLEST crater is folded into its
/// own nearest neighbour to free a slot rather than anything being dropped or
/// rotated out - see [`DamageMarks::add`] - so damage still only ever grows and
/// an old crater cannot heal because something was shot somewhere else.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq, Reflect)]
#[reflect(Component)]
pub struct MarkBudget(pub usize);

impl MarkBudget {
    /// A hull's: a capital in a long fight takes thousands of hits, and every
    /// mark is re-subtracted from every plate whenever the list moves.
    pub const HULL: Self = Self(24);

    /// A rock's. Its shape IS its marks, so the budget is how many separate
    /// holes it can have: at a hull's, the 25th hole melts into the others and
    /// a held gun digs one pit out of everything it was aimed at. A rock pays
    /// for its marks once per cut, on a worker.
    ///
    /// Past it craters are joined, and a joined one is bigger than the two it
    /// replaces: at 512, 10,000 rounds took five times the rock they hit.
    pub const ROCK: Self = Self(2048);
}

impl Default for MarkBudget {
    fn default() -> Self {
        Self::HULL
    }
}

/// A body that is solid under its surface, so that a crater in it has a floor
/// to dig at.
///
/// Such a body gets the surface its marks leave some steps after the hit. A
/// round that lands in between meets the old surface, over a hole that is
/// there already; [`DamageMarks::floor`] flies it on to where the solid is, or
/// out of the far side. A hull has no such floor: what is behind its plate is
/// the next section, which takes its own hits.
#[derive(Component, Clone, Copy, Debug, Default, Reflect)]
#[reflect(Component)]
pub struct SolidThrough;

/// Where a hit lands, in WORLD space.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HitPlace {
    /// The contact point.
    pub at: Vec3,
    /// The way the round was flying, any length; zero for a hit that flew no
    /// path (a ram, a charge, a scripted hit).
    pub along: Vec3,
}

impl From<Vec3> for HitPlace {
    fn from(at: Vec3) -> Self {
        Self {
            at,
            along: Vec3::ZERO,
        }
    }
}

/// The part of a crater's radius that is sure to be open.
///
/// A crater is cut in flat sides, which stand between this and its full radius
/// from its middle. So a hit on a side that is already cut is outside, and
/// [`DamageMarks::floor`] leaves it where it is.
const CRATER_OPEN: f32 = 0.9;

/// How far past a crossing of a surface the search for the next one starts, in
/// world units, so that it does not find the same one again.
const SURFACE_STEP: f32 = 0.05;

/// One sphere of material a hit took out of a body.
#[derive(Clone, Copy, Debug, PartialEq, Reflect)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields))]
pub struct DamageMark {
    /// Centre, in the local frame of the body carrying the mark.
    pub at: Vec3,
    /// Radius, in the same units.
    pub radius: f32,
}

impl DamageMark {
    /// Whether `mark` lands close enough to count as another bite out of THIS
    /// crater rather than a hole somewhere else.
    ///
    /// Capped against the INCOMING bite, never against how big this crater has
    /// grown. Testing the grown radius alone is what let a crater's own growth
    /// widen the area that captured the next hit, which widened it again: one
    /// crater ended up eating the whole body, and a shot at a fresh part of a
    /// rock deepened the old hole instead of opening a new one. The cap breaks
    /// that loop because it does not depend on `radius` at all.
    ///
    /// Still capped BY `radius` as well, so capture can never exceed the hole
    /// that is actually there - a big hit legitimately captures across its own
    /// width, a small one may not reach past what it took.
    ///
    /// And capped by `cap`, which is [`MERGE_MAX`] in this body's own units: the
    /// two proportional terms both move with the price of material, and the
    /// absolute one does not.
    fn accepts(&self, mark: &Self, cap: f32) -> bool {
        let reach = self.radius.min(MERGE_REACH * mark.radius).min(cap);
        self.at.distance_squared(mark.at) <= reach * reach
    }

    /// Add `other`'s paid volume without moving this crater.
    ///
    /// Radius cubed is proportional to sphere volume, so this conserves what
    /// the hit bought. A bounding sphere is deliberately wrong here: one
    /// distant round could otherwise inflate a crater across the whole body.
    fn absorb_volume(&mut self, other: &Self) {
        self.radius = (self.radius.powi(3) + other.radius.powi(3)).cbrt();
    }
}

/// Every hit a body remembers, in its own local frame.
///
/// Carried by the body whose SHAPE the marks change - a ship root, so its whole
/// skin reads one list. Nothing walks down from here; consumers walk up.
#[derive(Component, Clone, Debug, Default, Reflect)]
#[reflect(Component)]
#[require(MarkBudget)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields))]
pub struct DamageMarks(pub Vec<DamageMark>);

impl DamageMarks {
    /// Where a hit at `at`, flying `along`, meets solid: `at` itself, unless
    /// that is in the open part of a crater. Both in the body's own frame.
    ///
    /// The far side of each crater on the path in turn, so a hit digs as deep
    /// as it would with every crater already cut, however late the cut lands.
    fn floor(&self, at: Vec3, along: Vec3) -> Vec3 {
        let along = along.normalize_or_zero();
        let mut flown = 0.0;
        // Each pass leaves one crater for good, so there are no more passes
        // than craters.
        for _ in 0..self.0.len() {
            let here = at + along * flown;
            let furthest = self
                .0
                .iter()
                .filter_map(|mark| {
                    let open = CRATER_OPEN * mark.radius;
                    let from = here - mark.at;
                    let inside = open * open - from.length_squared();
                    let middle = from.dot(along);
                    (inside > 0.0).then(|| (middle * middle + inside).sqrt() - middle)
                })
                .fold(0.0, f32::max);
            // The last crater's edge again, off by a rounding.
            if furthest <= 1e-4 {
                break;
            }
            flown += furthest;
        }
        at + along * flown
    }

    /// Record `mark` on a [`SolidThrough`] body.
    ///
    /// Held fire on such a body cuts tunnels, which are rows of craters. When
    /// the `budget` is full, two neighbours of a row become one, so a long
    /// barrage leaves tunnels a little wider. [`Self::add`] alone would fold the
    /// crater a gun is digging right now into the end of the nearest tunnel,
    /// hit after hit, and swell that end into a ball.
    fn dig(&mut self, mark: DamageMark, scale: f32, budget: MarkBudget) -> bool {
        let cap = MERGE_MAX / scale.max(f32::EPSILON);
        if self.0.len() >= budget.0 && !self.0.iter().any(|old| old.accepts(&mark, cap)) {
            self.join_neighbours(cap);
        }
        self.add(mark, scale, budget)
    }

    /// Replace the two craters that one sphere stands in for best with that
    /// sphere, which holds both. Does nothing when no two are near enough.
    ///
    /// Only craters that take no more hits count: a smaller one is still being
    /// dug. And only two that open into each other, so separate holes stay
    /// separate. A crater inside another one goes first.
    fn join_neighbours(&mut self, cap: f32) {
        // Along one axis, so each crater meets its neighbours only: a full list
        // comes here on every fresh crater, and has 130,000 pairs.
        let mut order: Vec<usize> = (0..self.0.len()).collect();
        order.sort_unstable_by(|a, b| self.0[*a].at.x.total_cmp(&self.0[*b].at.x));
        let widest = self.0.iter().map(|mark| mark.radius).fold(0.0, f32::max);
        let mut best: Option<(f32, usize, usize, DamageMark)> = None;
        for (n, &i) in order.iter().enumerate() {
            let a = &self.0[i];
            for &j in &order[n + 1..] {
                let b = &self.0[j];
                if b.at.x - a.at.x >= CRATER_OPEN * (a.radius + widest) {
                    break;
                }
                let (big, small) = if a.radius >= b.radius { (a, b) } else { (b, a) };
                let apart = big.at.distance(small.at);
                let inside = apart + small.radius <= big.radius;
                let open = apart < CRATER_OPEN * (big.radius + small.radius);
                if !inside && (!open || CRATER_OPEN * small.radius < cap) {
                    continue;
                }
                let joined = if inside {
                    *big
                } else {
                    let radius = (apart + big.radius + small.radius) * 0.5;
                    let toward = (small.at - big.at) / apart;
                    DamageMark {
                        at: big.at + toward * (radius - big.radius),
                        radius,
                    }
                };
                let more = joined.radius.powi(3) - big.radius.powi(3) - small.radius.powi(3);
                if best.as_ref().is_none_or(|(least, ..)| more < *least) {
                    best = Some((more, i, j, joined));
                }
            }
        }
        if let Some((_, i, j, joined)) = best {
            self.0[i] = joined;
            self.0.swap_remove(j);
        }
    }

    /// Record `mark`, compacting if the `budget` is full.
    ///
    /// `scale` is how many world units one of this body's own units is, which is
    /// what turns [`MERGE_MAX`] into the frame the marks are kept in.
    ///
    /// Three outcomes, and all of them add the hit's paid volume:
    ///
    /// - a hit within an existing crater's reach grows the nearest such crater;
    /// - a separate hit opens a crater while the budget has room;
    /// - at the budget, the SMALLEST crater is folded into its own nearest
    ///   neighbour and the freed slot goes to the hit that just landed.
    ///
    /// [`DamageMark::accepts`] is the whole of the first rule and the reason a
    /// hole stops growing once it is shot somewhere else. The LAST rule used to
    /// grow whichever crater was nearest the new hit, which put a bite up to ten
    /// units from where the player aimed - the same complaint the reach cap
    /// answers, arriving by a different route. Folding the least visible crater
    /// instead keeps every property that mattered: no mark is dropped, the total
    /// paid volume is conserved, and the hit that just landed is recorded WHERE
    /// it landed.
    ///
    /// Returns whether the body's shape changed. Every positive-radius hit
    /// changes it, which is what tells [`CarveSpew`] material came off.
    pub fn add(&mut self, mark: DamageMark, scale: f32, budget: MarkBudget) -> bool {
        let cap = MERGE_MAX / scale.max(f32::EPSILON);
        if let Some(existing) = self
            .0
            .iter_mut()
            .filter(|existing| existing.accepts(&mark, cap))
            .min_by(|a, b| {
                a.at.distance_squared(mark.at)
                    .total_cmp(&b.at.distance_squared(mark.at))
            })
        {
            existing.absorb_volume(&mark);
            return true;
        }
        if self.0.len() < budget.0 {
            self.0.push(mark);
            return true;
        }
        let Some(freed) = self.fold_smallest_crater() else {
            return false;
        };
        self.0[freed] = mark;
        true
    }

    /// Fold the smallest crater into its own nearest neighbour and hand back the
    /// slot it left.
    ///
    /// `None` only when there is nothing to fold INTO - a list of one, which the
    /// budget makes unreachable and which the caller then treats as "no room".
    /// The volume moves, so a body never gets material back; what it loses is the
    /// exact place of its least significant bite, which is the cheapest thing on
    /// the list to be wrong about.
    fn fold_smallest_crater(&mut self) -> Option<usize> {
        let smallest =
            (0..self.0.len()).min_by(|a, b| self.0[*a].radius.total_cmp(&self.0[*b].radius))?;
        let into = (0..self.0.len())
            .filter(|slot| *slot != smallest)
            .min_by(|a, b| {
                self.0[smallest]
                    .at
                    .distance_squared(self.0[*a].at)
                    .total_cmp(&self.0[smallest].at.distance_squared(self.0[*b].at))
            })?;
        let folded = self.0[smallest];
        self.0[into].absorb_volume(&folded);
        Some(smallest)
    }
}

/// The radius a hit costing `amount` carves.
///
/// A hit lands ON a surface, so what it takes out is a HEMISPHERE - hence the
/// `2/3` rather than `4/3` - of a volume priced at
/// [`DAMAGE_PER_UNIT_VOLUME`]. Pure, so the curve can be read without a running
/// app, and it is the whole coupling between what a weapon costs and what it
/// looks like it did.
pub fn mark_radius(amount: f32) -> f32 {
    if amount <= 0.0 {
        return 0.0;
    }
    let volume = amount / DAMAGE_PER_UNIT_VOLUME;
    (volume * 3.0 / (2.0 * std::f32::consts::PI)).cbrt()
}

/// What a hit of `amount` on `target` actually COST, which is all it may take
/// in material.
///
/// The first [`Health`] at or above the hit is the node that pays for it - the
/// same node [`on_damage`](super::health) charges - so a round asking for more
/// than a plate has left carves the plate and not the plate plus a bonus. A
/// node already spent pays nothing at all, and therefore carves nothing.
///
/// A body with NO pool anywhere up the chain spends the whole hit in material.
/// That is the asteroid rule rather than a fallback: a rock's remaining solid
/// IS its durability, and clamping it against a pool it does not have would
/// stop rocks carving altogether.
fn absorbed_by(world: &World, target: Entity, amount: f32) -> f32 {
    let mut current = target;
    loop {
        if let Some(health) = world.get::<Health>(current) {
            let spent = health.current <= 0.0 || world.get::<HealthZeroMarker>(current).is_some();
            return if spent {
                0.0
            } else {
                amount.min(health.current)
            };
        }
        let Some(&ChildOf(parent)) = world.get::<ChildOf>(current) else {
            return amount;
        };
        current = parent;
    }
}

/// Where a round that met the `surface` of a [`SolidThrough`] body at `place`
/// digs, in WORLD space; `None` when it flies through and out.
///
/// The `surface` may be older than the `marks`. In each stretch of the path
/// that is inside it, the round digs at the first solid that no crater has
/// taken. Without the way out a round through a hole would leave a crater in
/// the empty space behind the body, and the next round one further on.
fn solid_on_path(
    marks: &DamageMarks,
    surface: Option<&Collider>,
    frame: &GlobalTransform,
    HitPlace { at, along }: HitPlace,
) -> Option<Vec3> {
    let along = along.normalize_or_zero();
    let Some(surface) = surface.filter(|_| along != Vec3::ZERO) else {
        return Some(at);
    };
    let (_, rotation, position) = frame.to_scale_rotation_translation();
    let to_local = frame.affine().inverse();
    let mut crossings: Vec<f32> = Vec::new();
    loop {
        let from = crossings.last().copied().unwrap_or(0.0) + SURFACE_STEP;
        let origin = at + along * from;
        let Some((distance, _)) =
            surface.cast_ray(position, rotation, origin, along, f32::MAX, false)
        else {
            break;
        };
        crossings.push(from + distance);
    }
    // The path ends outside, so the count says where it starts. The contact
    // point is off the surface by more than the step when the body moves, and
    // a path that starts in front of it must not take the way in for the way
    // out.
    if crossings.len() % 2 == 1 || crossings.is_empty() {
        crossings.insert(0, 0.0);
    }
    // A hit on an edge crosses nothing more, and digs where it landed.
    if crossings.len() == 1 {
        crossings.push(0.0);
    }
    crossings
        .as_chunks()
        .0
        .iter()
        .find_map(|&[way_in, way_out]| {
            let from = at + along * way_in;
            let floor = frame.transform_point(marks.floor(
                to_local.transform_point3(from),
                to_local.transform_vector3(along),
            ));
            (way_in + from.distance(floor) <= way_out + SURFACE_STEP).then_some(floor)
        })
}

/// Cut one crater of `world_radius` into `owner` at `at` (WORLD space) and
/// announce what came off, as `kind` took it off.
///
/// The one place a mark is written, so the frame conversion and the spew that
/// follows it cannot drift between the single-hit and the blast paths.
fn carve_body(
    world: &mut World,
    owner: Entity,
    place: HitPlace,
    world_radius: f32,
    kind: DamageType,
) {
    let at = place.at;
    let Some(frame) = world.get::<GlobalTransform>(owner).copied() else {
        return;
    };
    // Into the owner's frame, so the mark rides with the body. UNIFORM scale is
    // assumed: the position crosses on the affine, and the radius has to be
    // divided by that same scale by hand or a body drawn in unit space (an
    // asteroid's mesh node, scaled by its radius) would be carved by a sphere
    // its own size. A non-uniform scale would need the mark to become an
    // ellipsoid rather than just move, and nothing authors one.
    let scale = frame.scale().max_element().max(f32::EPSILON);
    let to_local = frame.affine().inverse();
    let solid_through = world.get::<SolidThrough>(owner).is_some();
    let surface = world.get::<Collider>(owner).cloned();
    let Some(budget) = world.get::<MarkBudget>(owner).copied() else {
        return;
    };
    let Some(mut marks) = world.get_mut::<DamageMarks>(owner) else {
        return;
    };
    let dug = if solid_through {
        let Some(place) = solid_on_path(&marks, surface.as_ref(), &frame, place) else {
            return;
        };
        marks.dig(
            DamageMark {
                at: to_local.transform_point3(place),
                radius: world_radius / scale,
            },
            scale,
            budget,
        )
    } else {
        marks.add(
            DamageMark {
                at: to_local.transform_point3(at),
                radius: world_radius / scale,
            },
            scale,
            budget,
        )
    };
    if !dug {
        return;
    }
    // Material was removed, so material has to go somewhere. Announced in WORLD
    // terms because that is what a spectator sees; the mark itself stays in the
    // body's frame.
    world.trigger(CarveSpew {
        entity: owner,
        at,
        radius: world_radius,
        kind,
    });
}

/// Remember that `target` was hit at `place` for `amount` by a `kind` round.
///
/// Queued rather than done here because the work is a walk up the hierarchy and
/// a transform read, neither of which a `Commands`-only caller has. Called from
/// [`apply_damage`](crate::damage::apply_damage), so every weapon marks its
/// target the same way and nothing has a private path to a body's shape.
///
/// The queue is FIFO and `apply_damage` queues this BEFORE it triggers the
/// health event, so [`absorbed_by`] reads the pool the hit is about to spend.
/// Two rounds landing in one flush interleave the same way, and each is priced
/// against what the first left.
///
/// Silently does nothing when no ancestor carries [`DamageMarks`]. That is the
/// normal case for most of a scenario - a bare prop has no shape to change -
/// and it is what keeps this off the critical path for everything that does not
/// opt in.
pub fn record_damage_mark(
    commands: &mut Commands,
    target: Entity,
    place: HitPlace,
    amount: f32,
    kind: DamageType,
) {
    // Cheap pre-filter on the REQUESTED amount. Absorption only ever reduces
    // it, so a hit too small to carve at full price cannot become big enough
    // once clamped, and a graze never costs a command.
    if mark_radius(amount) < MARK_MIN_RADIUS {
        return;
    }
    commands.queue(move |world: &mut World| {
        let paid = absorbed_by(world, target, amount);
        let world_radius = mark_radius(paid);
        if world_radius < MARK_MIN_RADIUS {
            return;
        }
        let Some(owner) = mark_owner(world, target) else {
            return;
        };
        carve_body(world, owner, place, world_radius, kind);
    });
}

/// Record ONE crater per body for a blast centred at `at` (WORLD space) that
/// reached `hits`, each `(collider, pressure)`.
///
/// A blast is a single sphere of material removed. It damages every collider it
/// overlaps and that is correct, but a body that happens to be built out of two
/// hundred colliders must not therefore lose two hundred craters' worth of
/// material and throw two hundred piles of debris. Contributions are summed per
/// owning body - the material the blast really destroyed there - and cut as
/// one.
///
/// Summed rather than maxed because [`DAMAGE_PER_UNIT_VOLUME`] says what it
/// says: material lost is material paid for. Once [`absorbed_by`] has clamped
/// each contribution, the total is bounded by the hit points that were really
/// inside the sphere, and it is the same volume-add that sustained fire into
/// one spot already gets from [`DamageMark::absorb_volume`]. The crater is
/// capped at `max_radius`, the blast's own reach - a hole wider than the sphere
/// that made it is nonsense.
///
/// Queue this BEFORE the tick's health triggers: every body then resolves
/// against one pre-damage snapshot, which is the contract
/// [`NovaBlast`](crate::damage::NovaBlast) already states for its pressure
/// pass.
pub fn record_blast_marks(
    commands: &mut Commands,
    at: Vec3,
    max_radius: f32,
    hits: Vec<(Entity, f32)>,
    kind: DamageType,
) {
    commands.queue(move |world: &mut World| {
        // A linear scan, because a blast reaches a handful of BODIES however
        // many colliders it overlapped.
        let mut totals: Vec<(Entity, f32)> = Vec::new();
        for (target, amount) in hits {
            let paid = absorbed_by(world, target, amount);
            if paid <= 0.0 {
                continue;
            }
            let Some(owner) = mark_owner(world, target) else {
                continue;
            };
            match totals.iter_mut().find(|(entity, _)| *entity == owner) {
                Some((_, total)) => *total += paid,
                None => totals.push((owner, paid)),
            }
        }

        for (owner, paid) in totals {
            let world_radius = mark_radius(paid).min(max_radius);
            if world_radius < MARK_MIN_RADIUS {
                continue;
            }
            carve_body(world, owner, at.into(), world_radius, kind);
        }
    });
}

/// Announces that a carve took material off `entity`, so something can be seen
/// leaving.
///
/// Fired only when a mark changed the body's shape. Repeated fire into one
/// crater grows it, so every paid hit announces what it removed. `at` and
/// `radius` are in WORLD space: a spectator does not care what frame the body
/// keeps its marks in.
///
/// [`kind`](Self::kind) says what TOOK the material, and nothing here says what
/// that should look like - including whether it should be seen at all. A carve
/// reports a fact; the observer owns the read, so a mod that wants sparks, a
/// puff, or nothing observes this instead of patching the carve.
#[derive(EntityEvent, Clone, Copy, Debug)]
pub struct CarveSpew {
    /// The body that lost the material.
    pub entity: Entity,
    /// Where the crater is, in world space.
    pub at: Vec3,
    /// The crater's radius, in world units.
    pub radius: f32,
    /// The weapon class that cut it.
    pub kind: DamageType,
}

/// The nearest entity at or above `target` that remembers marks.
fn mark_owner(world: &World, target: Entity) -> Option<Entity> {
    let mut current = target;
    loop {
        if world.get::<DamageMarks>(current).is_some() {
            return Some(current);
        }
        current = world.get::<ChildOf>(current)?.0;
    }
}

/// Registers the mark store's reflected types.
///
/// No systems: recording is a command and reading is each effect's own job, so
/// there is nothing here that runs every frame.
pub struct DamageMarksPlugin;

impl Plugin for DamageMarksPlugin {
    fn build(&self, app: &mut App) {
        trace!("DamageMarksPlugin: build");

        app.register_type::<(DamageMarks, MarkBudget, SolidThrough)>();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mark(at: Vec3, radius: f32) -> DamageMark {
        DamageMark { at, radius }
    }

    /// The coupling the whole effect rests on: a bigger hit takes a bigger
    /// bite, and the smallest round in the game takes one the grid a rock is
    /// drawn on can hold.
    #[test]
    fn a_bigger_hit_carves_a_bigger_sphere() {
        assert_eq!(mark_radius(0.0), 0.0);
        assert!(mark_radius(20.0) < mark_radius(80.0));
        assert!(mark_radius(80.0) < mark_radius(500.0));

        // The shipped kinetic PDC round against the half-unit world cell a
        // carvable rock is gridded at (`asteroid_carve::FIELD_CELL_WORLD`). A
        // round that carved less than a cell is a round that changes nothing,
        // which is the defect the price was cut for.
        let round = mark_radius(4.0);
        assert!(
            round > 0.5,
            "the shipped PDC round carves under one grid cell, got {round}"
        );
    }

    /// Held fire on a surface that is late: every round meets the same old
    /// face, and the hole still goes down along the line of fire instead of
    /// swelling at its mouth.
    #[test]
    fn rounds_on_a_late_surface_dig_the_hole_deeper() {
        let mut marks = DamageMarks::default();
        for _ in 0..60 {
            let at = marks.floor(Vec3::ZERO, Vec3::NEG_Y * 1800.0);
            marks.add(mark(at, 0.62), 1.0, MarkBudget::ROCK);
        }
        let deepest = marks.0.iter().map(|mark| mark.at.y).fold(0.0, f32::min);
        let widest = marks.0.iter().map(|mark| mark.radius).fold(0.0, f32::max);
        assert!(deepest < -6.0, "the hole stopped {deepest} down");
        assert!(widest < 1.5, "the hole swelled to {widest}");
        assert!(marks.0.iter().all(|mark| mark.at.xz().length() < 1e-3));
    }

    /// A round that goes right through leaves no crater in the empty space
    /// behind the rock, and one that meets a second wall digs there.
    #[test]
    fn a_round_through_a_hole_digs_only_where_there_is_rock() {
        let wall = Collider::cuboid(4.0, 1.0, 4.0);
        let two = Collider::compound(vec![
            (Vec3::ZERO, Quat::IDENTITY, wall.clone()),
            (Vec3::NEG_Y * 5.0, Quat::IDENTITY, wall.clone()),
        ]);
        let frame = GlobalTransform::IDENTITY;
        let hit = HitPlace {
            at: Vec3::Y * 0.5,
            along: Vec3::NEG_Y * 1800.0,
        };
        let whole = DamageMarks::default();
        assert_eq!(
            solid_on_path(&whole, Some(&wall), &frame, hit),
            Some(hit.at)
        );
        let holed = DamageMarks(vec![mark(Vec3::ZERO, 1.0)]);
        assert_eq!(solid_on_path(&holed, Some(&wall), &frame, hit), None);
        let behind = solid_on_path(&holed, Some(&two), &frame, hit).expect("the second wall");
        assert!((behind.y + 4.5).abs() < 0.01, "{behind}");
    }

    /// A contact point a little in front of the face is still a hit on the near
    /// side: held fire digs down from there, never into the far side, and never
    /// stops digging while there is rock.
    #[test]
    fn a_contact_in_front_of_the_face_digs_the_near_side() {
        let wall = Collider::cuboid(8.0, 40.0, 8.0);
        let frame = GlobalTransform::IDENTITY;
        for gap in [-0.04, 0.0, 0.04, 0.06, 0.2] {
            let mut marks = DamageMarks::default();
            let hit = HitPlace {
                at: Vec3::Y * (20.0 + gap),
                along: Vec3::NEG_Y * 1800.0,
            };
            let mut deepest = 20.0f32;
            for round in 0..60 {
                let at = solid_on_path(&marks, Some(&wall), &frame, hit)
                    .unwrap_or_else(|| panic!("round {round} at {gap} dug nothing"));
                assert!(
                    at.y > deepest - 2.0,
                    "round {round} at {gap} jumped from {deepest} to {at}"
                );
                deepest = deepest.min(at.y);
                marks.dig(mark(at, 0.62), 1.0, MarkBudget::ROCK);
            }
            assert!(deepest < 14.0, "the hole at {gap} stopped at {deepest}");
        }
    }

    /// Many guns on one rock for minutes take no more of it than they shot:
    /// joining craters to stay in the budget must not hollow it out.
    #[test]
    fn a_long_barrage_takes_no_more_rock_than_it_shot() {
        const HOLES: usize = 96;
        const RADIUS: i32 = 27;
        const ROUNDS: usize = 10_000;
        let mut marks = DamageMarks::default();
        for round in 0..ROUNDS {
            let hole = round % HOLES;
            let height = 1.0 - 2.0 * (hole as f32 + 0.5) / HOLES as f32;
            let turn = Quat::from_rotation_y(hole as f32 * 2.399_963);
            let out = turn * Vec3::new((1.0 - height * height).sqrt(), height, 0.0);
            // Four guns that stand a little apart.
            let gun = (round / HOLES % 4) as f32 - 1.5;
            let from = out * RADIUS as f32 + out.any_orthonormal_vector() * gun * 0.7;
            let at = marks.floor(from, -out);
            marks.dig(mark(at, 0.62), 1.0, MarkBudget::ROCK);
        }
        let steps = || -RADIUS..=RADIUS;
        let gone = steps()
            .flat_map(|x| steps().flat_map(move |y| steps().map(move |z| IVec3::new(x, y, z))))
            .map(IVec3::as_vec3)
            .filter(|at| at.length() <= RADIUS as f32)
            .filter(|at| {
                marks
                    .0
                    .iter()
                    .any(|mark| mark.at.distance(*at) < mark.radius)
            })
            .count();
        let shot = ROUNDS as f32 * 4.0 / 3.0 * std::f32::consts::PI * 0.62f32.powi(3);
        assert!((gone as f32) < shot, "{gone} units gone, {shot} shot away");
    }

    /// A gun held on one place of a body with a full list goes on digging a
    /// tunnel: no crater swells into a ball, and nothing solid comes back.
    #[test]
    fn a_full_list_joins_the_craters_of_a_tunnel() {
        let budget = MarkBudget(24);
        let mut marks = DamageMarks::default();
        for _ in 0..1200 {
            let at = marks.floor(Vec3::ZERO, Vec3::NEG_Y);
            marks.dig(mark(at, 0.4), 1.0, budget);
        }
        assert_eq!(marks.0.len(), budget.0, "delivery guard: it filled up");
        let deepest = marks.0.iter().map(|mark| mark.at.y).fold(0.0, f32::min);
        let widest = marks.0.iter().map(|mark| mark.radius).fold(0.0, f32::max);
        assert!(deepest < -35.0, "the tunnel stopped {deepest} down");
        assert!(widest < 2.7, "a crater swelled to {widest}");
        for step in 0..350 {
            let at = Vec3::NEG_Y * 0.1 * step as f32;
            assert!(
                marks
                    .0
                    .iter()
                    .any(|mark| mark.at.distance(at) < mark.radius),
                "the tunnel is blocked at {at}"
            );
        }
    }

    /// A hit on solid, on a side a crater was cut to, or with no line of
    /// flight digs where it lands.
    #[test]
    fn a_hit_on_solid_digs_where_it_lands() {
        let marks = DamageMarks(vec![mark(Vec3::ZERO, 1.0)]);
        for at in [Vec3::X * 3.0, Vec3::NEG_Y * 0.94, Vec3::NEG_Y] {
            assert_eq!(marks.floor(at, Vec3::NEG_Y), at);
        }
        assert_eq!(marks.floor(Vec3::ZERO, Vec3::ZERO), Vec3::ZERO);
        assert!(marks.floor(Vec3::ZERO, Vec3::NEG_Y).y < -0.89);
    }

    /// A burst into one spot becomes one larger crater without spending the
    /// mark budget, and the radius preserves the volume every round paid for.
    #[test]
    fn repeated_hits_add_their_volume_to_one_crater() {
        let mut marks = DamageMarks::default();
        marks.add(mark(Vec3::ZERO, 1.0), 1.0, MarkBudget::HULL);
        marks.add(mark(Vec3::X * 0.2, 0.5), 1.0, MarkBudget::HULL);

        assert_eq!(marks.0.len(), 1, "the burst uses one crater");
        let expected = (1.0f32.powi(3) + 0.5f32.powi(3)).cbrt();
        assert!((marks.0[0].radius - expected).abs() < 1e-6);
    }

    #[test]
    fn a_separate_hit_opens_a_separate_crater_while_there_is_room() {
        let mut marks = DamageMarks::default();
        marks.add(mark(Vec3::ZERO, 0.5), 1.0, MarkBudget::HULL);
        marks.add(mark(Vec3::X * 2.0, 0.5), 1.0, MarkBudget::HULL);

        assert_eq!(marks.0.len(), 2);
    }

    /// Past the budget the list stops growing, and what is already carved stays
    /// carved: nothing is shrunk and no paid volume is lost.
    #[test]
    fn a_full_list_folds_a_crater_instead_of_forgetting_one() {
        let volume =
            |marks: &DamageMarks| -> f32 { marks.0.iter().map(|m| m.radius.powi(3)).sum() };
        let mut marks = DamageMarks::default();
        for step in 0..MarkBudget::HULL.0 {
            marks.add(
                mark(Vec3::X * step as f32 * 10.0, 0.5),
                1.0,
                MarkBudget::HULL,
            );
        }
        assert_eq!(
            marks.0.len(),
            MarkBudget::HULL.0,
            "delivery guard: it filled up"
        );
        let before = volume(&marks);

        marks.add(mark(Vec3::Y * 300.0, 0.4), 1.0, MarkBudget::HULL);

        assert_eq!(marks.0.len(), MarkBudget::HULL.0, "the list is capped");
        let expected = before + 0.4f32.powi(3);
        assert!(
            (volume(&marks) - expected).abs() < 1e-5,
            "the paid volume is conserved: {} want {expected}",
            volume(&marks)
        );
    }

    /// THE reason the budget folds the smallest crater rather than growing
    /// whichever one is nearest: a hit past the budget still has to be recorded
    /// WHERE it landed. Growing the nearest put a bite hundreds of units from
    /// the aim point, which reads as a hole that will not move with the gun.
    #[test]
    fn a_hit_past_the_budget_is_still_recorded_where_it_landed() {
        let mut marks = DamageMarks::default();
        for step in 0..MarkBudget::HULL.0 {
            marks.add(
                mark(Vec3::X * step as f32 * 10.0, 0.5),
                1.0,
                MarkBudget::HULL,
            );
        }

        let elsewhere = Vec3::Y * 300.0;
        marks.add(mark(elsewhere, 0.4), 1.0, MarkBudget::HULL);

        let nearest = marks
            .0
            .iter()
            .map(|mark| mark.at.distance(elsewhere))
            .fold(f32::INFINITY, f32::min);
        assert_eq!(
            nearest, 0.0,
            "the new hit has its own crater at its own place"
        );
        // And the fold went where it costs least: the smallest crater's volume
        // moved into its own neighbour, not across the body.
        assert!(marks.0.iter().all(|mark| mark.radius < 1.0));
    }

    /// A crater that has been fired into for long enough must not swallow a hit
    /// somewhere else on the rock. Capture against the accumulated hole widens
    /// the area that captures the next one on every merge, and one crater ends
    /// up eating the whole body.
    #[test]
    fn a_grown_crater_does_not_swallow_a_hit_somewhere_else() {
        // The shipped kinetic PDC round.
        let round = mark_radius(4.0);
        let mut marks = DamageMarks::default();
        for _ in 0..1000 {
            marks.add(mark(Vec3::ZERO, round), 1.0, MarkBudget::HULL);
        }
        assert_eq!(marks.0.len(), 1, "delivery guard: the burst is one hole");
        let grown = marks.0[0].radius;
        assert!(
            grown > 2.5,
            "delivery guard: it grew past an arena rock's radius, got {grown}"
        );

        // Just outside the cap, and far INSIDE what the crater has grown to:
        // the band the old rule swallowed whole.
        let elsewhere = MERGE_MAX * 1.2;
        assert!(
            elsewhere < grown,
            "delivery guard: the second place is inside the hole, {elsewhere} vs {grown}"
        );
        marks.add(mark(Vec3::X * elsewhere, round), 1.0, MarkBudget::HULL);

        assert_eq!(marks.0.len(), 2, "the second place got its own hole");
        assert!(
            (marks.0[0].radius - grown).abs() < 1e-6,
            "and the first stopped growing: {} was {grown}",
            marks.0[0].radius
        );
    }

    /// What the reach buys, and the whole of its job: a burst wanders while it
    /// digs, and inside [`MERGE_MAX`] it still has to read as ONE deepening hole
    /// rather than a row of separate dents.
    #[test]
    fn a_burst_that_wanders_still_digs_one_hole() {
        let round = mark_radius(4.0);
        let mut marks = DamageMarks::default();
        for step in 0..300 {
            let turn = step as f32 * 0.7;
            // Drift opens up as the hole does: the first rounds land on one
            // point and the rest wander inside what they have already opened,
            // out to the cap and no further.
            let drift = step as f32 / 300.0 * MERGE_MAX * 0.9;
            marks.add(
                mark(Vec3::new(turn.cos(), turn.sin(), 0.0) * drift, round),
                1.0,
                MarkBudget::HULL,
            );
        }

        assert_eq!(marks.0.len(), 1, "sustained fire is one hole");
        let expected = round * 300.0f32.cbrt();
        assert!(
            (marks.0[0].radius - expected).abs() < 1e-3,
            "and it holds every round it was paid: got {} want {expected}",
            marks.0[0].radius
        );
    }

    /// The complaint the cap answers: the hole has to move with the gun. A
    /// crater fed a long burst must not capture a round landing a rock's width
    /// away just because the bite got bigger.
    #[test]
    fn the_hole_follows_the_aim_and_not_the_bite() {
        let round = mark_radius(4.0);
        let mut marks = DamageMarks::default();
        for _ in 0..500 {
            marks.add(mark(Vec3::ZERO, round), 1.0, MarkBudget::HULL);
        }
        assert_eq!(marks.0.len(), 1, "delivery guard: the burst is one hole");

        // Half the radius of the SMALLEST rock a scenario scatters, which is
        // 3.8 units across: the player has visibly moved the aim.
        marks.add(mark(Vec3::X * 1.9, round), 1.0, MarkBudget::HULL);

        assert_eq!(marks.0.len(), 2, "the second aim point got its own hole");
        assert!(
            marks.0[1].at.distance(Vec3::X * 1.9) < 1e-6,
            "centred where it was shot, at {}",
            marks.0[1].at
        );
    }

    /// A graze is not a bite. It cannot reach a boundary sample of the cell it
    /// lands in, so recording one would cost a budget slot for no change.
    #[test]
    fn a_graze_is_not_recorded() {
        let mut app = App::new();
        let body = app.world_mut().spawn(DamageMarks::default()).id();
        let mut commands = app.world_mut().commands();
        record_damage_mark(
            &mut commands,
            body,
            Vec3::ZERO.into(),
            0.01,
            DamageType::Kinetic,
        );
        app.world_mut().flush();

        assert!(app.world().get::<DamageMarks>(body).unwrap().0.is_empty());
    }

    /// The rule that makes a carve continuous: a hit on a child is remembered
    /// by the body that owns the shape, in THAT body's frame, so every one of
    /// its parts derives its own geometry from the same list.
    #[test]
    fn a_hit_on_a_part_is_remembered_by_the_body_that_owns_the_shape() {
        let mut app = App::new();
        let root = app
            .world_mut()
            .spawn((
                DamageMarks::default(),
                GlobalTransform::from_translation(Vec3::new(10.0, 0.0, 0.0)),
            ))
            .id();
        let section = app.world_mut().spawn(ChildOf(root)).id();
        let plate = app.world_mut().spawn(ChildOf(section)).id();

        let mut commands = app.world_mut().commands();
        record_damage_mark(
            &mut commands,
            plate,
            Vec3::new(11.0, 0.0, 0.0).into(),
            200.0,
            DamageType::Kinetic,
        );
        app.world_mut().flush();

        assert!(
            app.world().get::<DamageMarks>(plate).is_none(),
            "the part does not keep its own list"
        );
        let marks = &app.world().get::<DamageMarks>(root).unwrap().0;
        assert_eq!(marks.len(), 1, "the root remembers it");
        assert!(
            marks[0].at.abs_diff_eq(Vec3::X, 1e-5),
            "in the root's own frame, got {}",
            marks[0].at
        );
    }

    /// A body that keeps marks and no hit points spends the whole hit in
    /// material. A rock's remaining solid IS its durability, so a clamp against
    /// a pool it does not have would stop rocks carving.
    #[test]
    fn a_body_with_no_hit_points_spends_the_whole_hit_in_material() {
        let mut app = App::new();
        let root = app
            .world_mut()
            .spawn((DamageMarks::default(), GlobalTransform::IDENTITY))
            .id();
        let node = app.world_mut().spawn(ChildOf(root)).id();

        let mut commands = app.world_mut().commands();
        record_damage_mark(
            &mut commands,
            node,
            Vec3::ZERO.into(),
            600.0,
            DamageType::Kinetic,
        );
        app.world_mut().flush();

        let marks = &app.world().get::<DamageMarks>(root).unwrap().0;
        assert_eq!(marks.len(), 1);
        assert!(
            (marks[0].radius - mark_radius(600.0)).abs() < 1e-6,
            "a rock pays the full price, got {}",
            marks[0].radius
        );
    }

    /// THE pricing rule: a mark costs what the hit DESTROYED, not what the
    /// round asked for. A 100-damage slug crossing a 20 hp plate takes 20
    /// hit points of material there and carries the other 80 to whatever is
    /// behind it - the round, once, instead of the 180 the requested amount
    /// used to buy.
    #[test]
    fn a_mark_is_priced_by_what_the_hit_destroyed_not_by_what_it_asked_for() {
        let mut app = App::new();
        let root = app
            .world_mut()
            .spawn((DamageMarks::default(), GlobalTransform::IDENTITY))
            .id();
        let plate = app
            .world_mut()
            .spawn((ChildOf(root), Health::new(20.0)))
            .id();

        let mut commands = app.world_mut().commands();
        record_damage_mark(
            &mut commands,
            plate,
            Vec3::ZERO.into(),
            100.0,
            DamageType::Kinetic,
        );
        app.world_mut().flush();

        let marks = &app.world().get::<DamageMarks>(root).unwrap().0;
        assert_eq!(marks.len(), 1);
        assert!(
            (marks[0].radius - mark_radius(20.0)).abs() < 1e-6,
            "priced at the plate's 20 hp, not the round's 100: got {} want {}",
            marks[0].radius,
            mark_radius(20.0)
        );
    }

    /// A hit on a corpse costs nobody anything, so it takes no material and
    /// throws no debris. This is most of a second warhead into a chewed hull.
    #[test]
    fn a_hit_on_a_spent_node_takes_no_material() {
        // Both ways a node reads as spent: an emptied pool, and one the
        // destruction pipeline has already marked but not yet swept away.
        let drained = Health {
            current: 0.0,
            max: 50.0,
        };
        for (case, pool, marked) in [
            ("drained", drained, false),
            ("marked", Health::new(50.0), true),
        ] {
            let mut app = App::new();
            let root = app
                .world_mut()
                .spawn((DamageMarks::default(), GlobalTransform::IDENTITY))
                .id();
            let mut plate = app.world_mut().spawn((ChildOf(root), pool));
            if marked {
                plate.insert(HealthZeroMarker);
            }
            let plate = plate.id();

            let mut commands = app.world_mut().commands();
            record_damage_mark(
                &mut commands,
                plate,
                Vec3::ZERO.into(),
                500.0,
                DamageType::Kinetic,
            );
            app.world_mut().flush();

            assert!(
                app.world().get::<DamageMarks>(root).unwrap().0.is_empty(),
                "{case}: a corpse has nothing left to lose"
            );
        }
    }

    /// The command order the pricing rests on: a mark is queued before its own
    /// health event, so two rounds landing in one flush are each priced against
    /// what the one before it left. 60 into a 100 hp plate takes 60, the next
    /// 60 takes the remaining 40, and the crater holds exactly the plate.
    #[test]
    fn two_rounds_in_one_flush_are_each_priced_against_what_is_left() {
        use crate::damage::prelude::apply_damage;

        let mut app = App::new();
        app.add_plugins(super::super::health::NovaHealthPlugin);
        let root = app
            .world_mut()
            .spawn((DamageMarks::default(), GlobalTransform::IDENTITY))
            .id();
        let plate = app
            .world_mut()
            .spawn((ChildOf(root), Health::new(100.0)))
            .id();

        let mut commands = app.world_mut().commands();
        for _ in 0..2 {
            apply_damage(
                &mut commands,
                plate,
                None,
                60.0,
                DamageType::Kinetic,
                Some(Vec3::ZERO.into()),
            );
        }
        app.world_mut().flush();

        assert_eq!(app.world().get::<Health>(plate).unwrap().current, 0.0);
        let marks = &app.world().get::<DamageMarks>(root).unwrap().0;
        assert_eq!(marks.len(), 1, "both rounds hit the same spot");
        assert!(
            (marks[0].radius - mark_radius(100.0)).abs() < 1e-5,
            "the crater holds the plate and no more: got {} want {}",
            marks[0].radius,
            mark_radius(100.0)
        );
    }

    /// Most of a scenario has no shape to change, and nothing may fail because
    /// of it.
    #[test]
    fn a_hit_on_a_body_that_remembers_nothing_is_dropped() {
        let mut app = App::new();
        let prop = app.world_mut().spawn(GlobalTransform::IDENTITY).id();
        let mut commands = app.world_mut().commands();
        record_damage_mark(
            &mut commands,
            prop,
            Vec3::ZERO.into(),
            200.0,
            DamageType::Kinetic,
        );
        app.world_mut().flush();

        assert!(app.world().get::<DamageMarks>(prop).is_none());
    }
}
