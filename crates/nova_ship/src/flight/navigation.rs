//! Leg navigation around sized bodies and hulls: the sphere-detour planner.
//!
//! `autopilot_step` plans every GOTO and GotoPos leg here, one tick at a time,
//! and flies the corner it gets back; the AI formation leg plans its own goal
//! the same way in the leader's frame. What a leg routes round comes from one
//! source, `flight::obstacles`; here every obstacle is a sphere.
//!
//! Nothing in this module decides policy. A caller states the clearance it
//! wants in a [`DetourPolicy`] and gets geometry back: there is no default
//! margin here, because what is safe for a skiff threading a belt is not what
//! is safe for a carrier.
//!
//! Engine units throughout: a world unit is 10 m.

use std::sync::LazyLock;

use bevy::prelude::*;

pub mod prelude {
    pub use super::{plan_leg, DetourPolicy, LegPlan};
}

/// How much room a mover wants around the bodies on its leg.
///
/// Every field is the CALLER's, and all three are measured from the mover's
/// centre, because that is the point the flight computer flies: a hull's own
/// arm belongs in [`DetourPolicy::clearance`], not in the body's radius.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DetourPolicy {
    /// Clearance (u) demanded outside a body's own radius before its leg
    /// counts as blocked: the mover's arm plus whatever margin it wants past
    /// its own skin.
    pub clearance: f32,
    /// The mover's own radius (u), the part of [`Self::clearance`] that is
    /// metal. A body whose clearance already holds the mover waives the margin
    /// and blocks only a leg that would carry this much of hull into it.
    pub hull: f32,
    /// Extra clearance (u) a DETOURING mover demands before it calls the
    /// direct leg clear again, so a leg grazing the margin cannot flip
    /// blocked/clear every tick - each flip moves the goal, and a moving goal
    /// resets the autopilot to its align phase for ever.
    pub hysteresis: f32,
    /// How near (u) the mover may be to a corner and call it reached.
    ///
    /// A corner is pushed out past this as well as past the clear check:
    /// anywhere the mover can call the corner reached must already see the
    /// direct leg comfortably clear, or the rounding stalls hopping corner to
    /// corner inside its own arrival window.
    pub arrive_radius: f32,
}

impl DetourPolicy {
    /// The clearance a leg must keep to be called CLEAR again, once the mover
    /// is already detouring.
    pub(super) fn clear_clearance(&self) -> f32 {
        self.clearance + self.hysteresis
    }
}

/// A sized body found sitting on a leg.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LegBlocker {
    /// The body's centre.
    pub center: Vec3,
    /// The body's own radius, with no clearance added.
    pub radius: f32,
    /// The point on the leg that passes nearest the centre.
    pub closest: Vec3,
}

/// What the planner says to fly this tick.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LegPlan {
    /// The position to fly at now.
    pub goal: Vec3,
    /// The corner to keep holding, or `None` when the direct leg is clear and
    /// the mover should fly at its real goal. A caller that stores the corner
    /// stores THIS, including when it is `None`.
    pub corner: Option<Vec3>,
}

/// The first sized body blocking the leg `from -> to`: its centre comes
/// within `body radius + clearance` of the leg, measured at the closest point
/// on the segment.
///
/// A body whose clearance already contains `from` is judged on contact, not
/// on the margin: the mover is inside its bubble, so the margin is already
/// spent, and the leg counts as blocked only where it passes within
/// `body radius + hull` of the centre - the path that puts hull into rock. A
/// ship parked close to a rock (a mining park, a zero-standoff order) can
/// then fly away from it or around it, and never through it. The corner that
/// rounds such a body lies outside the bubble, so it steers the mover OUT.
///
/// A body whose clearance contains `to` is judged the same way: the leg's end
/// has already spent the margin, and a corner or a pushed goal that lands in
/// a neighbour's bubble is still a leg that must not cross that neighbour.
pub fn first_blocker(
    from: Vec3,
    to: Vec3,
    clearance: f32,
    hull: f32,
    obstacles: impl Iterator<Item = (Vec3, f32)>,
) -> Option<LegBlocker> {
    let leg = to - from;
    let len_sq = leg.length_squared();
    let mut best: Option<(f32, LegBlocker)> = None;
    for (center, radius) in obstacles {
        let bubble = radius + clearance;
        let bubble_sq = bubble * bubble;
        let endpoint_inside =
            from.distance_squared(center) < bubble_sq || to.distance_squared(center) < bubble_sq;
        let blocked_within = if endpoint_inside {
            radius + hull
        } else {
            bubble
        };
        let t = if len_sq > f32::EPSILON {
            ((center - from).dot(leg) / len_sq).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let closest = from + leg * t;
        if closest.distance_squared(center) >= blocked_within * blocked_within {
            continue;
        }
        if best.is_none_or(|(best_t, _)| t < best_t) {
            best = Some((
                t,
                LegBlocker {
                    center,
                    radius,
                    closest,
                },
            ));
        }
    }
    best.map(|(_, blocker)| blocker)
}

/// `goal`, pushed out of any sized body's clearance it sits inside - to the
/// nearest point on the bubble's surface, plus a step of slack.
///
/// A goal authored or scattered against a rock face is a routine hazard in a
/// dense band, and skipping such rocks in the blocker scan flies the leg
/// straight through them; flying AT the adjusted goal keeps the mover clear.
/// [`plan_leg`] pushes by the CLEAR clearance, so the adjusted goal sits
/// outside the band the held-corner check reads and the corner it took is
/// held, not dropped and re-taken every tick. Iterative because the pushed-out
/// point can land inside a neighbour's bubble; bounded so a pathological nest
/// cannot spin the loop.
pub fn goal_outside(goal: Vec3, clearance: f32, obstacles: &[(Vec3, f32)]) -> Vec3 {
    goal_outside_iter(goal, clearance, || obstacles.iter().copied())
}

/// Iterator form of [`goal_outside`], avoiding a temporary combined slice when
/// callers hold bodies and hulls separately.
fn goal_outside_iter<I: Iterator<Item = (Vec3, f32)>>(
    goal: Vec3,
    clearance: f32,
    obstacles: impl Fn() -> I,
) -> Vec3 {
    let mut adjusted = goal;
    for _ in 0..4 {
        let Some((center, radius)) = obstacles().find(|(center, radius)| {
            let clearance = radius + clearance;
            adjusted.distance_squared(*center) < clearance * clearance
        }) else {
            return adjusted;
        };
        let out = (adjusted - center).try_normalize().unwrap_or(Vec3::Y);
        adjusted = center + out * (radius + clearance + 1.0);
    }
    adjusted
}

/// How far (u, 10 m) every corner leans to the mover's right of its leg.
///
/// Two hulls that meet head-on each find the other dead on its leg. Each
/// rounds the other from the side the other's centre is off its own line,
/// and the two lines are the same offset seen from either end, so the sides
/// agree; dead on the line there is no side, and float rounding can pick
/// the same one for both, so both swerve into each other. With the lean the
/// side is the offset plus this much to the mover's right, and the two
/// movers' sides are exactly opposite: each passes the other on its own
/// right. A body well off the leg is still rounded on its own side.
const PASSING_HAND: f32 = 1.0;

/// The mover's right of a leg along `leg`: across it, level with the world's
/// +Y, or with +X for a leg along Y. The right of the reversed leg is the
/// opposite side.
fn right_of(leg: Vec3) -> Vec3 {
    let level = leg.cross(Vec3::Y);
    if level.length_squared() > 1e-6 * leg.length_squared() {
        level.normalize()
    } else {
        leg.cross(Vec3::X).normalize_or_zero()
    }
}

/// The corner that rounds `blocker`: pushed out from the body's centre
/// through the leg's closest point, leaning [`PASSING_HAND`] to the mover's
/// right, past the clear check and past the corner's own arrival window.
pub fn corner_around(from: Vec3, to: Vec3, blocker: LegBlocker, policy: DetourPolicy) -> Vec3 {
    let right = right_of(to - from);
    let side = (blocker.closest - blocker.center + right * PASSING_HAND)
        .try_normalize()
        .or_else(|| right.try_normalize())
        .unwrap_or(Vec3::X);
    blocker.center + side * (blocker.radius + policy.clear_clearance() + policy.arrive_radius)
}

/// Plan one tick of a leg from `from` to `goal`, given the corner the mover
/// is already holding.
///
/// A held corner is flown out until it is reached or the direct leg is
/// comfortably clear, and its OWN leg is re-validated every tick: momentum
/// and neighbours a single corner never saw can put a body on the way to it,
/// and a corner flown blind is exactly the crash the detour exists to
/// prevent. A blocked corner leg HOPS to a corner rounding that blocker. With
/// nothing held, a blocked leg takes a fresh corner and a clear leg flies
/// straight at the goal - pushed outside any bubble it was authored into.
///
/// A field is crossed one rounding at a time: reaching a corner with the leg
/// still blocked lands here again and picks the corner around the NEXT body.
pub fn plan_leg(
    from: Vec3,
    goal: Vec3,
    held: Option<Vec3>,
    policy: DetourPolicy,
    obstacles: &[(Vec3, f32)],
) -> LegPlan {
    plan_leg_iter(from, goal, held, policy, || obstacles.iter().copied())
}

/// Iterator form of [`plan_leg`], avoiding a temporary combined `Vec` when
/// bodies and hulls come from separate slices or shifted frames.
pub(crate) fn plan_leg_iter<I: Iterator<Item = (Vec3, f32)>>(
    from: Vec3,
    goal: Vec3,
    held: Option<Vec3>,
    policy: DetourPolicy,
    obstacles: impl Fn() -> I,
) -> LegPlan {
    let goal = goal_outside_iter(goal, policy.clear_clearance(), &obstacles);
    let mut corner = held;
    if let Some(held) = corner {
        let clear = first_blocker(
            from,
            goal,
            policy.clear_clearance(),
            policy.hull,
            obstacles(),
        )
        .is_none();
        if clear || from.distance(held) <= policy.arrive_radius {
            corner = None;
        } else if let Some(blocker) =
            first_blocker(from, held, policy.clearance, policy.hull, obstacles())
        {
            corner = Some(corner_around(from, held, blocker, policy));
        }
    }
    if corner.is_none() {
        corner = first_blocker(from, goal, policy.clearance, policy.hull, obstacles())
            .map(|blocker| corner_around(from, goal, blocker, policy));
    }
    LegPlan {
        goal: corner.unwrap_or(goal),
        corner,
    }
}

/// How many directions [`search_leg`] tries a corner in about its goal.
const SEARCH_DIRECTIONS: usize = 128;

/// The nearest a [`search_leg`] corner stands from its goal, engine units;
/// each further ring doubles it up to the mover's own distance.
const SEARCH_NEAREST: f32 = 8.0;

/// How many first corners and how many last corners, each the shortest
/// through itself, [`search_leg`] pairs when no single corner serves: at most
/// this squared pairs are sorted and tested.
const SEARCH_PAIRED: usize = 96;

/// How many shells about its body [`clear_point_beside`] looks on.
const BESIDE_SHELLS: usize = 4;

/// A point beside the body at `center`, outside every sphere in `obstacles` by
/// `clearance`: a goal for [`search_leg`], which never moves the goal it is
/// given. It looks on [`BESIDE_SHELLS`] shells, the nearest just outside the
/// body's own clearance and the last `outer` from its centre, and takes a
/// point on the first shell that has one: a body that passes close by can
/// close the near shells and leave the last open. On a shell the point
/// straight below `from` goes first, then the nearest to `from` of
/// [`SEARCH_DIRECTIONS`]. `None` when no shell has a clear point.
pub(super) fn clear_point_beside(
    from: Vec3,
    (center, radius): (Vec3, f32),
    outer: f32,
    clearance: f32,
    obstacles: &[(Vec3, f32)],
) -> Option<Vec3> {
    let inner = radius + clearance + 1.0;
    let clear = |point: &Vec3| {
        obstacles.iter().all(|(center, radius)| {
            let keep = radius + clearance;
            point.distance_squared(*center) >= keep * keep
        })
    };
    let below = (from - center).normalize_or(Vec3::Y);
    (0..BESIDE_SHELLS).find_map(|shell| {
        let out = inner + (outer - inner) * shell as f32 / (BESIDE_SHELLS - 1) as f32;
        Some(center + below * out).filter(clear).or_else(|| {
            SEARCH_UNIT_DIRECTIONS
                .iter()
                .map(|&direction| center + direction * out)
                .filter(clear)
                .min_by(|a, b| {
                    from.distance_squared(*a)
                        .total_cmp(&from.distance_squared(*b))
                })
        })
    })
}

/// What [`search_leg`] says to fly this tick, and the length of the path it
/// planned to the goal: through both corners when it needed two.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct SearchedLeg {
    /// The position to fly at now and the corner to hold.
    pub(super) plan: LegPlan,
    /// The planned path's length, engine units.
    pub(super) length: f32,
}

/// Reusable scratch buffers for [`search_leg_with_scratch`], preserving exact
/// candidate order and tie breaks without reallocating on every search.
#[derive(Default)]
pub(super) struct SearchScratch {
    rings: Vec<f32>,
    candidates: Vec<Vec3>,
    first: Vec<Vec3>,
    last: Vec<Vec3>,
    pairs: Vec<(f32, Vec3, Vec3)>,
}

/// Plan one tick of a leg to a `goal` that must not move, round `obstacles`
/// that stand still in the frame the leg is flown in.
///
/// A DOCK approach's leg A flies here in its station's frame, where a planet
/// the station orbits closely is a ring of spheres with the station's bubble
/// in its hole. [`plan_leg`] rounds the first blocker only, so its corner
/// lands in the next sphere and hops between them; the way round the ring is
/// never tried.
///
/// The direct leg is flown once it is clear, by the clear clearance while a
/// corner is held. A held corner is kept while its leg stays clear, until it
/// is reached. Otherwise corners are searched: [`SEARCH_DIRECTIONS`]
/// directions about the goal at distances doubling from [`SEARCH_NEAREST`] to
/// the mover's own distance, each past the mover's arrival window from it and
/// outside every bubble by the clear clearance plus that window, as
/// [`corner_around`] places its corner: wherever the mover calls a corner
/// reached, it stands outside every bubble, so its next leg is never judged on
/// contact alone. The shortest corner whose leg is clear
/// and that sees the goal by the clear clearance wins. With none, the shortest
/// pair of corners, from the [`SEARCH_PAIRED`] shortest of each, does, where the first is held and the second is searched
/// again once the first is reached. With no pair, the corner rounds the first
/// blocker as [`plan_leg`] does.
#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "production passes reusable scratch via search_leg_with_scratch; tests keep calling search_leg directly"
    )
)]
pub(super) fn search_leg(
    from: Vec3,
    goal: Vec3,
    held: Option<Vec3>,
    policy: DetourPolicy,
    obstacles: &[(Vec3, f32)],
) -> SearchedLeg {
    let mut scratch = SearchScratch::default();
    search_leg_with_scratch(from, goal, held, policy, obstacles, &mut scratch)
}

/// [`search_leg`] reusing caller-owned scratch buffers across ticks.
pub(super) fn search_leg_with_scratch(
    from: Vec3,
    goal: Vec3,
    held: Option<Vec3>,
    policy: DetourPolicy,
    obstacles: &[(Vec3, f32)],
    scratch: &mut SearchScratch,
) -> SearchedLeg {
    let blocked = |a: Vec3, b: Vec3, clearance: f32| {
        first_blocker(a, b, clearance, policy.hull, obstacles.iter().copied()).is_some()
    };
    let through = |corner: Vec3| SearchedLeg {
        plan: LegPlan {
            goal: corner,
            corner: Some(corner),
        },
        length: from.distance(corner) + corner.distance(goal),
    };
    let direct_clearance = if held.is_some() {
        policy.clear_clearance()
    } else {
        policy.clearance
    };
    if !blocked(from, goal, direct_clearance) {
        return SearchedLeg {
            plan: LegPlan { goal, corner: None },
            length: from.distance(goal),
        };
    }
    if let Some(held) = held.filter(|&held| {
        from.distance(held) > policy.arrive_radius && !blocked(from, held, policy.clearance)
    }) {
        return through(held);
    }

    let span = from.distance(goal);
    scratch.rings.clear();
    let mut distance = SEARCH_NEAREST;
    while distance < span {
        scratch.rings.push(distance);
        distance *= 2.0;
    }
    scratch.rings.push(span);
    scratch.candidates.clear();
    let directions = &*SEARCH_UNIT_DIRECTIONS;
    for &distance in &scratch.rings {
        for &direction in directions {
            let corner = goal + direction * distance;
            if from.distance(corner) > policy.arrive_radius
                && obstacles.iter().all(|(center, radius)| {
                    let keep = radius + policy.clear_clearance() + policy.arrive_radius;
                    corner.distance_squared(*center) >= keep * keep
                })
            {
                scratch.candidates.push(corner);
            }
        }
    }
    scratch.first.clear();
    scratch.first.extend(
        scratch
            .candidates
            .iter()
            .copied()
            .filter(|&corner| !blocked(from, corner, policy.clearance)),
    );
    let sighted = |corner: Vec3| !blocked(corner, goal, policy.clear_clearance());
    if let Some(corner) = scratch
        .first
        .iter()
        .copied()
        .filter(|&corner| sighted(corner))
        .min_by(|a, b| through(*a).length.total_cmp(&through(*b).length))
    {
        return through(corner);
    }
    let shorten = |corners: &mut Vec<Vec3>| {
        corners.sort_by(|a, b| through(*a).length.total_cmp(&through(*b).length));
        corners.truncate(SEARCH_PAIRED);
    };
    shorten(&mut scratch.first);
    scratch.last.clear();
    scratch.last.extend(
        scratch
            .candidates
            .iter()
            .copied()
            .filter(|&corner| sighted(corner)),
    );
    shorten(&mut scratch.last);
    scratch.pairs.clear();
    for &one in &scratch.first {
        for &two in &scratch.last {
            scratch.pairs.push((
                from.distance(one) + one.distance(two) + two.distance(goal),
                one,
                two,
            ));
        }
    }
    scratch.pairs.sort_by(|a, b| a.0.total_cmp(&b.0));
    if let Some(&(length, one, _)) = scratch
        .pairs
        .iter()
        .find(|(_, one, two)| !blocked(*one, *two, policy.clearance))
    {
        return SearchedLeg {
            plan: LegPlan {
                goal: one,
                corner: Some(one),
            },
            length,
        };
    }
    match first_blocker(
        from,
        goal,
        policy.clearance,
        policy.hull,
        obstacles.iter().copied(),
    ) {
        Some(blocker) => through(corner_around(from, goal, blocker, policy)),
        None => SearchedLeg {
            plan: LegPlan { goal, corner: None },
            length: span,
        },
    }
}

/// [`SEARCH_DIRECTIONS`] unit directions spread evenly over the sphere: a
/// Fibonacci lattice, computed once as a constant table.
static SEARCH_UNIT_DIRECTIONS: LazyLock<[Vec3; SEARCH_DIRECTIONS]> = LazyLock::new(|| {
    let golden = core::f32::consts::PI * (3.0 - 5.0_f32.sqrt());
    core::array::from_fn(|index| {
        let y = 1.0 - (index as f32 + 0.5) * 2.0 / SEARCH_DIRECTIONS as f32;
        let ring = (1.0 - y * y).max(0.0).sqrt();
        let angle = golden * index as f32;
        Vec3::new(ring * angle.cos(), y, ring * angle.sin())
    })
});

#[cfg(test)]
mod tests {
    use super::*;

    const POLICY: DetourPolicy = DetourPolicy {
        clearance: 20.0,
        hull: 4.0,
        hysteresis: 10.0,
        arrive_radius: 75.0,
    };
    const GOAL: Vec3 = Vec3::new(0.0, 0.0, -400.0);

    #[test]
    fn a_clear_leg_has_no_blocker() {
        let rocks = [(Vec3::new(0.0, 80.0, -200.0), 40.0)];
        assert!(first_blocker(
            Vec3::ZERO,
            GOAL,
            POLICY.clearance,
            POLICY.hull,
            rocks.iter().copied()
        )
        .is_none());
    }

    #[test]
    fn the_nearest_intruding_body_blocks_the_leg() {
        let near = (Vec3::new(10.0, 0.0, -150.0), 40.0);
        let far = (Vec3::new(-10.0, 0.0, -300.0), 40.0);
        let blocker = first_blocker(
            Vec3::ZERO,
            GOAL,
            POLICY.clearance,
            POLICY.hull,
            [far, near].iter().copied(),
        )
        .expect("both intrude; the leg is blocked");
        assert_eq!(
            (blocker.center, blocker.radius),
            near,
            "the FIRST body on the leg wins"
        );
    }

    #[test]
    fn a_wider_clearance_blocks_a_leg_a_narrow_one_flies() {
        // The whole point of the policy: the same rock and the same leg, and
        // the answer is the mover's, not the geometry's.
        let rocks = [(Vec3::new(55.0, 0.0, -200.0), 40.0)];
        assert!(
            first_blocker(Vec3::ZERO, GOAL, 10.0, POLICY.hull, rocks.iter().copied()).is_none(),
            "a hull that wants 100 m of room threads this"
        );
        assert!(
            first_blocker(Vec3::ZERO, GOAL, 30.0, POLICY.hull, rocks.iter().copied()).is_some(),
            "a hull that wants 300 m does not"
        );
    }

    #[test]
    fn a_body_hugging_the_goal_blocks_only_where_the_hull_would_touch_it() {
        // The goal sits inside the rock's 20 u margin either way; the margin
        // is spent by the leg's end, so only hull contact (40 + 4 u) blocks.
        let hugging = [(GOAL + Vec3::new(0.0, 50.0, 0.0), 40.0)];
        assert!(
            first_blocker(
                Vec3::ZERO,
                GOAL,
                POLICY.clearance,
                POLICY.hull,
                hugging.iter().copied()
            )
            .is_none(),
            "a goal 50 u off the centre leaves the hull 6 u clear of the rock"
        );
        let swallowing = [(GOAL + Vec3::new(0.0, 30.0, 0.0), 40.0)];
        assert!(
            first_blocker(
                Vec3::ZERO,
                GOAL,
                POLICY.clearance,
                POLICY.hull,
                swallowing.iter().copied()
            )
            .is_some(),
            "a goal inside the rock itself is a leg into the rock"
        );
    }

    #[test]
    fn a_leg_ending_inside_a_bubble_is_still_blocked_through_the_body() {
        // Mover and leg end both inside the 40 + 20 u bubble of the rock at
        // 55 u: the leg through the centre is blocked, the leg that keeps the
        // hull off the rock (closest approach 49 u, past 40 + 4) flies.
        let rock = (Vec3::new(0.0, 0.0, -55.0), 40.0);
        let through = first_blocker(
            Vec3::ZERO,
            Vec3::new(0.0, 0.0, -105.0),
            POLICY.clearance,
            POLICY.hull,
            [rock].iter().copied(),
        );
        assert!(
            through.is_some(),
            "a leg ending inside the bubble never flies through the rock"
        );
        let beside = first_blocker(
            Vec3::ZERO,
            Vec3::new(40.0, 0.0, -20.0),
            POLICY.clearance,
            POLICY.hull,
            [rock].iter().copied(),
        );
        assert!(
            beside.is_none(),
            "inside the bubble only hull contact blocks, got {beside:?}"
        );
    }

    #[test]
    fn a_goal_pushed_off_a_rock_face_keeps_its_corner_on_the_next_tick() {
        // The raw goal sits inside the rock; the planner pushes it out past
        // the clear band, so the body that pushed it is read by the clear
        // check and the corner taken on tick one is still held on tick two.
        let rock = (Vec3::new(0.0, 0.0, -200.0), 40.0);
        let raw_goal = Vec3::new(0.0, 0.0, -230.0);
        let first = plan_leg(Vec3::ZERO, raw_goal, None, POLICY, &[rock]);
        let corner = first
            .corner
            .expect("the leg to the far face crosses the rock");
        let pushed = goal_outside(raw_goal, POLICY.clear_clearance(), &[rock]);
        assert!(
            pushed.distance(rock.0) > rock.1 + POLICY.clear_clearance(),
            "the pushed goal sits outside the clear band"
        );
        let step = (corner - Vec3::ZERO).normalize() * 5.0;
        let second = plan_leg(step, raw_goal, Some(corner), POLICY, &[rock]);
        assert_eq!(
            second.corner,
            Some(corner),
            "the corner is held, not dropped and re-taken"
        );
    }

    #[test]
    fn a_body_whose_bubble_holds_the_mover_blocks_only_a_contact_leg() {
        // A ship parked 15 u off a 40 u rock, inside its 20 u margin. The leg
        // abeam passes 54 u from the centre - inside the margin, but with the
        // hull (4 u) clear of the rock - and flies; the leg through the centre
        // does not.
        let rock = (Vec3::new(0.0, 0.0, -55.0), 40.0);
        let clear_of_the_rock = Vec3::new(400.0, 0.0, -55.0);
        let blocked = first_blocker(
            Vec3::ZERO,
            GOAL,
            POLICY.clearance,
            POLICY.hull,
            [rock].iter().copied(),
        );
        assert!(
            blocked.is_some(),
            "a leg through the rock is blocked even from inside its bubble"
        );
        let grazing = first_blocker(
            Vec3::ZERO,
            clear_of_the_rock,
            POLICY.clearance,
            POLICY.hull,
            [rock].iter().copied(),
        );
        assert!(
            grazing.is_none(),
            "inside the bubble the margin is waived: a leg that carries no \
             hull into the rock flies, got {grazing:?}"
        );
    }

    #[test]
    fn a_mover_inside_a_bubble_is_steered_out_and_around() {
        let rock = (Vec3::new(0.0, 0.0, -55.0), 40.0);
        let plan = plan_leg(Vec3::ZERO, GOAL, None, POLICY, &[rock]);
        let corner = plan.corner.expect("the leg through the rock is blocked");
        assert!(corner.is_finite());
        assert!(
            corner.distance(rock.0) > rock.1 + POLICY.clearance,
            "the corner sits outside the bubble, so flying it leaves the rock"
        );
        // Flying the corner from the park never crosses the rock itself.
        assert!(
            first_blocker(Vec3::ZERO, corner, 0.0, POLICY.hull, [rock].iter().copied()).is_none(),
            "the corner leg keeps the hull off the rock"
        );
    }

    #[test]
    fn the_corner_clears_the_blocker_with_its_arrival_window() {
        let rocks = [(Vec3::new(15.0, 0.0, -200.0), 40.0)];
        let blocker = first_blocker(
            Vec3::ZERO,
            GOAL,
            POLICY.clearance,
            POLICY.hull,
            rocks.iter().copied(),
        )
        .expect("the rock sits on the leg");
        let corner = corner_around(Vec3::ZERO, GOAL, blocker, POLICY);
        assert!(
            corner.distance(rocks[0].0)
                > rocks[0].1 + POLICY.clearance + POLICY.hysteresis + POLICY.arrive_radius - 1.0,
            "the corner sits past the clear-check band plus its arrival window"
        );
    }

    #[test]
    fn a_dead_center_body_still_yields_a_corner() {
        let rocks = [(Vec3::new(0.0, 0.0, -200.0), 40.0)];
        let blocker = first_blocker(
            Vec3::ZERO,
            GOAL,
            POLICY.clearance,
            POLICY.hull,
            rocks.iter().copied(),
        )
        .expect("dead on the leg");
        let corner = corner_around(Vec3::ZERO, GOAL, blocker, POLICY);
        assert!(corner.is_finite());
        assert!(corner.distance(rocks[0].0) > rocks[0].1 + POLICY.clearance);
    }

    #[test]
    fn a_blocked_leg_is_planned_around_and_a_clear_one_is_not() {
        let rocks = [(Vec3::new(15.0, 0.0, -200.0), 40.0)];
        let blocked = plan_leg(Vec3::ZERO, GOAL, None, POLICY, &rocks);
        assert_eq!(
            blocked.corner,
            Some(blocked.goal),
            "a blocked leg flies its corner and holds it"
        );
        let clear = plan_leg(Vec3::ZERO, GOAL, None, POLICY, &[]);
        assert_eq!(
            clear,
            LegPlan {
                goal: GOAL,
                corner: None
            },
            "a clear leg flies the goal and holds nothing"
        );
    }

    #[test]
    fn a_held_corner_is_dropped_once_the_direct_leg_is_comfortably_clear() {
        // The rock is off the leg by more than the clear check wants, so a
        // mover still holding a corner for it is done detouring.
        let rocks = [(Vec3::new(90.0, 0.0, -200.0), 40.0)];
        let held = Vec3::new(120.0, 0.0, -200.0);
        let plan = plan_leg(Vec3::ZERO, GOAL, Some(held), POLICY, &rocks);
        assert_eq!(plan.corner, None, "the leg is clear; let the corner go");
        assert_eq!(plan.goal, GOAL);
    }

    #[test]
    fn a_corner_with_a_body_in_the_way_hops_to_another() {
        // A corner is a goal like any other: a body between the mover and it
        // is a body the mover would fly into.
        let on_the_leg = (Vec3::new(15.0, 0.0, -200.0), 40.0);
        let on_the_corner = (Vec3::new(40.0, 0.0, -100.0), 40.0);
        let held = Vec3::new(80.0, 0.0, -200.0);
        let plan = plan_leg(
            Vec3::ZERO,
            GOAL,
            Some(held),
            POLICY,
            &[on_the_leg, on_the_corner],
        );
        let corner = plan.corner.expect("the leg is still blocked");
        assert_ne!(corner, held, "the corner leg was blocked, so it hopped");
        assert!(
            corner.distance(on_the_corner.0) > on_the_corner.1 + POLICY.clearance,
            "and the hop clears what blocked it, got {corner:?}"
        );
    }

    #[test]
    fn a_goal_inside_a_bubble_is_flown_to_its_boundary() {
        let rocks = [(GOAL + Vec3::new(0.0, 30.0, 0.0), 40.0)];
        let plan = plan_leg(Vec3::ZERO, GOAL, None, POLICY, &rocks);
        assert!(
            plan.goal.distance(rocks[0].0) >= rocks[0].1 + POLICY.clearance,
            "the flown goal is pushed out of the bubble, got {:?}",
            plan.goal
        );
    }

    /// A station orbiting 148 u from an 89.5 u planet sees the planet as a
    /// ring of spheres about it, with its own 25 u bubble filling the ring's
    /// hole. A hull 336 u above the ring, on the far side from a goal below
    /// it, has no single clear corner; the search takes two, round the ring's
    /// rim, and every leg it flies stays clear.
    #[test]
    fn a_goal_past_a_ring_with_a_filled_hole_is_reached_by_clear_corners() {
        let policy = DetourPolicy {
            clearance: 30.0,
            hull: 10.0,
            hysteresis: 10.0,
            arrive_radius: 20.0,
        };
        let mut obstacles: Vec<(Vec3, f32)> = (0..60)
            .map(|index| {
                let angle = index as f32 * core::f32::consts::TAU / 60.0;
                (Vec3::new(angle.cos(), 0.0, angle.sin()) * 148.0, 89.5)
            })
            .collect();
        obstacles.push((Vec3::ZERO, 25.0));
        let axis = Vec3::new(0.5, -(60.0_f32).to_radians().sin(), 0.0).normalize();
        let goal = axis * 68.0;
        let start = Vec3::new(0.0, 336.0, 0.0);
        let clear = |from: Vec3, to: Vec3| {
            first_blocker(
                from,
                to,
                policy.clearance,
                policy.hull,
                obstacles.iter().copied(),
            )
            .is_none()
        };

        let first = search_leg(start, goal, None, policy, &obstacles);
        let corner = first.plan.corner.expect("the direct leg is blocked");
        assert!(
            !clear(corner, goal),
            "no single corner sees the goal: the first of two, got {corner:?}"
        );
        let mut from = start;
        let mut corners = 0;
        while let Some(corner) = search_leg(from, goal, None, policy, &obstacles).plan.corner {
            assert!(
                clear(from, corner),
                "the leg {from:?} -> {corner:?} is clear"
            );
            from = corner;
            corners += 1;
            assert!(corners <= 2, "two corners reach the goal");
        }
        assert!(clear(from, goal), "the last leg is clear");
    }

    #[test]
    fn reused_search_scratch_and_plan_leg_iter_match_fresh_results_exactly() {
        // Split bodies and hulls match the combined slice bit-for-bit across
        // clear, detour, held-corner, pushed-goal, and non-finite cases.
        let bodies = [
            (Vec3::new(15.0, 0.0, -200.0), 40.0),
            (Vec3::new(0.0, 80.0, -100.0), 20.0),
        ];
        let hulls = [(Vec3::new(40.0, 0.0, -100.0), 30.0)];
        let combined: Vec<(Vec3, f32)> = bodies.iter().chain(&hulls).copied().collect();
        for (from, goal, held) in [
            (Vec3::ZERO, Vec3::new(0.0, 200.0, -400.0), None),
            (Vec3::ZERO, GOAL, None),
            (Vec3::ZERO, GOAL, Some(Vec3::new(80.0, 0.0, -200.0))),
            (Vec3::ZERO, Vec3::new(15.0, 0.0, -220.0), None),
        ] {
            assert_eq!(
                plan_leg_iter(from, goal, held, POLICY, || bodies
                    .iter()
                    .chain(&hulls)
                    .copied()),
                plan_leg(from, goal, held, POLICY, &combined)
            );
        }
        let non_finite = [(Vec3::new(f32::NAN, 0.0, -150.0), 40.0)];
        let iter_refusal = plan_leg_iter(Vec3::ZERO, GOAL, None, POLICY, || {
            non_finite.iter().copied()
        });
        assert!(!iter_refusal.goal.is_finite());

        // Reusing one SearchScratch across clear, single-corner, and two-corner
        // ring searches produces bit-for-bit identical plans with no scratch bleed.
        let policy = DetourPolicy {
            clearance: 30.0,
            hull: 10.0,
            hysteresis: 10.0,
            arrive_radius: 20.0,
        };
        let mut ring: Vec<(Vec3, f32)> = (0..60)
            .map(|index| {
                let angle = index as f32 * core::f32::consts::TAU / 60.0;
                (Vec3::new(angle.cos(), 0.0, angle.sin()) * 148.0, 89.5)
            })
            .collect();
        ring.push((Vec3::ZERO, 25.0));
        let axis = Vec3::new(0.5, -(60.0_f32).to_radians().sin(), 0.0).normalize();
        let ring_goal = axis * 68.0;
        let ring_start = Vec3::new(0.0, 336.0, 0.0);
        let single_rock = [(Vec3::new(0.0, 0.0, -150.0), 40.0)];

        let mut scratch = SearchScratch::default();
        for (from, goal, held, obs) in [
            (ring_start, ring_goal, None, ring.as_slice()),
            (Vec3::ZERO, GOAL, None, single_rock.as_slice()),
            (
                Vec3::ZERO,
                Vec3::new(0.0, 200.0, -400.0),
                None,
                single_rock.as_slice(),
            ),
            (ring_start, ring_goal, None, ring.as_slice()),
        ] {
            let expected = search_leg(from, goal, held, policy, obs);
            let reused = search_leg_with_scratch(from, goal, held, policy, obs, &mut scratch);
            assert_eq!(reused, expected);
        }
    }
}
