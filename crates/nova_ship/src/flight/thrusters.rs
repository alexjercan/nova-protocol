//! Engine bookkeeping: cluster the live thrusters into direction groups,
//! pick the cheapest group for a burn, allocate a demand across the whole
//! engine set as a torque-nulling throttle vector, and spool each input
//! toward it. Shared by the autopilot and the manual burn.

use bevy::{ecs::query::QueryFilter, prelude::*};

use crate::prelude::*;

/// Projected-gradient iterations for the thrust balancer
/// ([`balance_throttles`]). The problem is a tiny convex QP (one equality, box
/// bounds, a firing set of a few engines) that converges in a handful of steps;
/// this is a generous cap.
const BALANCE_ITERS: usize = 40;

/// Bisection iterations for the balancer's capacity projection
/// ([`project_onto_demand`]) - enough to pin the multiplier to f32 precision.
const BALANCE_PROJECT_ITERS: usize = 40;

/// Weight of the squared net off-axis force (perpendicular to the burn) against
/// the squared net torque in the balance objective ([`balance_throttles`]).
/// This is the "bounded lateral drift" trade: recruiting an off-axis thruster
/// for counter-torque adds a sideways force the maneuver did not ask for, so
/// the allocator pays for it - softly, not with a hard zero constraint, because
/// a hard zero needs an opposing pair and gives no help to a ship whose damage
/// left it exactly one usable lateral. The weight has units of lever-arm
/// squared: an off-axis engine with lever arm `r` about the COM nulls all but
/// `w / (r^2 + w)` of the torque it is recruited against, so at 0.05 a one-unit
/// lever leaves ~5% residual (well inside the PD's hold) while an engine
/// mounted nearly through the COM - huge force for no torque - is correctly not
/// worth firing.
const LATERAL_PENALTY: f32 = 0.05;

/// Spooled input at or below which an engine counts as dark for
/// [`hold_for_opposed_wind_down`].
const OPPOSED_WIND_DOWN: f32 = 0.005;

/// A cluster of live engines that push the ship in (roughly) the same world
/// direction, with their summed per-tick authority. The planner's unit of
/// choice: rotate whichever group is cheapest onto the needed burn.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct ThrusterGroup {
    pub(super) world_dir: Vec3,
    pub(super) authority: f32,
}

/// Greedily cluster engines (`(world thrust dir, magnitude)`) into direction
/// groups: an engine joins the first group within `cone_cos` of its
/// direction, else seeds a new one. Group direction is the magnitude-weighted
/// mean. Pure for unit testing.
pub(super) fn cluster_thrusters(engines: &[(Vec3, f32)], cone_cos: f32) -> Vec<ThrusterGroup> {
    let mut sums: Vec<(Vec3, f32)> = Vec::new();
    for &(dir, magnitude) in engines {
        if magnitude <= 0.0 {
            continue;
        }
        match sums
            .iter_mut()
            .find(|(sum, _)| sum.normalize_or_zero().dot(dir) >= cone_cos)
        {
            Some((sum, authority)) => {
                *sum += dir * magnitude;
                *authority += magnitude;
            }
            None => sums.push((dir * magnitude, magnitude)),
        }
    }
    sums.into_iter()
        .map(|(sum, authority)| ThrusterGroup {
            world_dir: sum.normalize_or_zero(),
            authority,
        })
        .collect()
}

/// Estimated seconds for `group` to deliver a `delta_v` burn along
/// `burn_dir`: time to rotate the group onto the burn (weighted by the
/// rotation bias - turning feels expensive) plus time to burn the impulse at
/// the group's authority. Pure for unit testing.
fn group_time_score(
    group: &ThrusterGroup,
    burn_dir: Vec3,
    delta_v: f32,
    mass: f32,
    dt: f32,
    turn_rate: f32,
    bias: f32,
) -> f32 {
    let rotation_time = group.world_dir.angle_between(burn_dir) / turn_rate.max(1e-3);
    let burn_time = if group.authority > 0.0 {
        delta_v * mass * dt / group.authority
    } else {
        f32::INFINITY
    };
    rotation_time * bias + burn_time
}

/// The fastest group for a burn, per [`group_time_score`].
pub(super) fn choose_group(
    groups: &[ThrusterGroup],
    burn_dir: Vec3,
    delta_v: f32,
    mass: f32,
    dt: f32,
    turn_rate: f32,
    bias: f32,
) -> Option<&ThrusterGroup> {
    groups.iter().min_by(|a, b| {
        group_time_score(a, burn_dir, delta_v, mass, dt, turn_rate, bias).total_cmp(
            &group_time_score(b, burn_dir, delta_v, mass, dt, turn_rate, bias),
        )
    })
}

/// Main-drive input (`0..1`) to deliver `impulse` this tick given the drive's
/// per-tick authority. Pure for unit testing.
pub(super) fn burn_input(impulse: f32, authority: f32) -> f32 {
    if authority <= 0.0 {
        return 0.0;
    }
    (impulse / authority).clamp(0.0, 1.0)
}

/// One engine's linear contribution to the thrust-balance problem, all per
/// unit of input (`0..1`). `primary` marks the firing set - the engines
/// inside the burn's alignment cone that the demand is budgeted against;
/// everything else is a counter-torque candidate the allocator may recruit.
/// `forward` is the thrust the engine adds along the burn direction: real for
/// primary engines (they carry the demand equality), and zero by convention
/// for recruits - a recruit is fired for its `torque` alone, so its ENTIRE
/// thrust vector goes into `lateral`, the force the maneuver did not ask for.
/// Billing the whole recruit force to the penalty (rather than crediting its
/// along-burn component to the equality) keeps a saturated demand feasible -
/// at full stick the equality has zero slack, and a recruit whose drift-tilted
/// thrust fights the burn by epsilon would otherwise be projected straight
/// back to zero - and makes a recruited retro honestly pay for the thrust it
/// cancels instead of the mains silently over-throttling. `torque` is
/// `(engine_pos - com) x thrust`. Given in any single consistent frame - the
/// balance objective (null torque, minimal off-axis force) is
/// frame-invariant.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct BalanceEngine {
    pub(super) forward: f32,
    pub(super) lateral: Vec3,
    pub(super) torque: Vec3,
    pub(super) primary: bool,
}

/// Wrench allocation: per-engine inputs (each `0..1`) that deliver `demand`
/// units of thrust along the burn direction while routing the resultant force
/// as close to *through* the center of mass as the whole live engine set
/// allows - recruiting off-axis engines (laterals, retros) purely for their
/// counter-torque when the firing set cannot balance itself.
///
/// Solves the tiny convex QP `min ||sum torque_i u_i||^2 + LATERAL_PENALTY *
/// ||sum lateral_i u_i||^2` subject to `sum forward_i u_i = demand` and `0 <=
/// u_i <= 1` by projected gradient: a ship has a handful of engines, so a
/// handful of steps converge. The equality is the maneuver's demand (deliver
/// the thrust the pilot/autopilot asked for); the objective nulls the net
/// torque while keeping bounded the sideways force that nulling costs (see
/// [`LATERAL_PENALTY`]). The seed is the uniform throttle over the firing set
/// (`demand / sum(primary forward)`, off-axis engines at zero) - always
/// feasible, and a stationary point whenever the net torque is already null, so
/// a balanced (symmetric) drive returns unchanged and idle off-axis engines are
/// never lit gratuitously. When nothing can help - a lone off-center engine
/// with no off-axis thruster left - the demand wins and the residual torque is
/// left for the PD controller, exactly the pre-allocation behavior. Pure for
/// unit testing.
pub(super) fn balance_throttles(engines: &[BalanceEngine], demand: f32) -> Vec<f32> {
    let n = engines.len();
    if n == 0 {
        return Vec::new();
    }
    let primary_forward: f32 = engines
        .iter()
        .filter(|e| e.primary)
        .map(|e| e.forward.max(0.0))
        .sum();
    if primary_forward <= 1e-6 {
        return vec![0.0; n];
    }
    // Clamp the demand into what the firing set can deliver, then seed at its
    // uniform throttle: sum_primary forward_i * (demand/total) = demand, each
    // in [0,1], every off-axis engine dark.
    let demand = demand.clamp(0.0, primary_forward);
    let mut u: Vec<f32> = engines
        .iter()
        .map(|e| {
            if e.primary {
                demand / primary_forward
            } else {
                0.0
            }
        })
        .collect();

    // A single engine has no redistribution freedom - throttle scales its
    // magnitude, not its line of action - so the uniform seed (which for n = 1
    // is exactly demand/forward) is already the answer; skip the solve.
    if n == 1 {
        return u;
    }

    // Gradient of ||T u||^2 + w ||L u||^2 is 2 (T^T T + w L^T L) u; its
    // Lipschitz constant is bounded by 2 * (sum||T_i||^2 + w sum||L_i||^2).
    // A conservative (larger) bound just means smaller, still-convergent
    // steps. No torque or lateral at all -> the uniform seed is already
    // optimal.
    let lipschitz = 2.0
        * engines
            .iter()
            .map(|e| e.torque.length_squared() + LATERAL_PENALTY * e.lateral.length_squared())
            .sum::<f32>();
    if lipschitz <= 1e-12 {
        return u;
    }
    let step = 1.0 / lipschitz;

    for _ in 0..BALANCE_ITERS {
        let net_torque: Vec3 = engines.iter().zip(&u).map(|(e, &ui)| e.torque * ui).sum();
        let net_lateral: Vec3 = engines.iter().zip(&u).map(|(e, &ui)| e.lateral * ui).sum();
        for (e, ui) in engines.iter().zip(u.iter_mut()) {
            *ui -= step
                * 2.0
                * (e.torque.dot(net_torque) + LATERAL_PENALTY * e.lateral.dot(net_lateral));
        }
        project_onto_demand(&mut u, engines, demand);
    }
    u
}

/// Euclidean projection of `u` onto `{ sum forward_i u_i = demand } ∩ [0,1]^n`,
/// the balancer's feasible set. The projection has the form `u_i <- clamp(u_i +
/// mu * forward_i, 0, 1)` for a single multiplier `mu`. Zero-forward engines
/// (the off-axis recruits) are untouched by `mu` - the equality is the firing
/// set's contract alone. The math also survives signed coefficients: each
/// engine's mapped contribution `f_i * clamp(u_i + mu * f_i)` is nondecreasing
/// in `mu` (slope `f_i^2` where unclamped), so the mapped sum is monotone and a
/// bisection pins it to the demand. Pure.
fn project_onto_demand(u: &mut [f32], engines: &[BalanceEngine], demand: f32) {
    let mapped_sum = |mu: f32| -> f32 {
        engines
            .iter()
            .zip(u.iter())
            .map(|(e, &ui)| {
                let w = e.forward;
                w * (ui + mu * w).clamp(0.0, 1.0)
            })
            .sum::<f32>()
    };
    // Bracket the multiplier, expanding until the demand is enclosed.
    let mut lo = -1.0f32;
    let mut hi = 1.0f32;
    while mapped_sum(lo) > demand && lo > -1e6 {
        lo *= 2.0;
    }
    while mapped_sum(hi) < demand && hi < 1e6 {
        hi *= 2.0;
    }
    for _ in 0..BALANCE_PROJECT_ITERS {
        let mid = 0.5 * (lo + hi);
        if mapped_sum(mid) < demand {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    let mu = 0.5 * (lo + hi);
    for (e, ui) in engines.iter().zip(u.iter_mut()) {
        *ui = (*ui + mu * e.forward).clamp(0.0, 1.0);
    }
}

/// Whether this tick's allocation must wait: it raises an engine above its
/// spooled input while an opposed non-primary engine (thrust directions within
/// `align_cos` of opposite) is still winding down from above
/// [`OPPOSED_WIND_DOWN`]. The rising engine would spool up through the other's
/// tail and the ship would pay for thrust it cancels. A primary engine never
/// blocks, so a recruit cannot cut the burn it balances. A recruit ramping up
/// with the burn never blocks either: only a falling engine is a tail. The
/// autopilot never recruits an engine opposing its burn, so once the old tails
/// are dark no new one appears and the hold cannot chop the burn. `engines`
/// holds each engine's world thrust direction and primary flag; `spooled` and
/// `throttles` are the current and allocated inputs, all in allocation order.
/// Pure for unit testing.
pub(super) fn hold_for_opposed_wind_down(
    engines: &[(Vec3, bool)],
    spooled: &[f32],
    throttles: &[f32],
    align_cos: f32,
) -> bool {
    engines.iter().zip(spooled).zip(throttles).any(
        |((&(lit_dir, _), &lit_spooled), &lit_throttle)| {
            lit_throttle > lit_spooled
                && engines.iter().zip(spooled).zip(throttles).any(
                    |((&(dir, primary), &input), &throttle)| {
                        !primary
                            && input > OPPOSED_WIND_DOWN
                            && throttle < input
                            && lit_dir.dot(dir) <= -align_cos
                    },
                )
        },
    )
}

/// How close to its target an input snaps to it. The ramp alone only nears it,
/// so an engine that was cut would burn on at a throttle nobody sees.
const SPOOL_SNAP: f32 = 1e-4;

/// Move a thruster input toward `target` on an exponential ramp that ends on it -
/// framerate-independent, with distinct light-up and cut rates. Pure for unit
/// testing.
pub(crate) fn spool(current: f32, target: f32, up_rate: f32, down_rate: f32, dt: f32) -> f32 {
    let rate = if target > current { up_rate } else { down_rate };
    let alpha = 1.0 - (-rate * dt).exp();
    let next = current + (target - current) * alpha;
    if (target - next).abs() <= SPOOL_SNAP {
        return target.clamp(0.0, 1.0);
    }
    next.clamp(0.0, 1.0)
}

/// Drive every thruster of `ship` toward its allocated throttle, zero for the
/// ones the allocation left dark. Shared by the autopilot and the manual burn,
/// which ran byte-identical copies of it.
///
/// `throttles` is indexed by `allocation` position, which
/// [`balance_throttles`] guarantees by returning one entry per engine - so the
/// index cannot be out of bounds and is deliberately not bounds-checked.
///
/// The lookup stays a linear scan: `allocation` holds one entry per ENGINE on
/// one ship (single digits), and hoisting it into a `HashMap` traded the scan
/// for a heap allocation per ship per tick that the probe measured no gain
/// from.
pub(super) fn spool_allocated_thrusters<F: QueryFilter>(
    ship: Entity,
    allocation: &[(Entity, BalanceEngine)],
    throttles: &[f32],
    q_thruster: &mut Query<
        (
            Entity,
            &mut ThrusterSectionInput,
            &ThrusterSectionMagnitude,
            &Transform,
            &ChildOf,
        ),
        F,
    >,
    settings: &FlightSettings,
    dt: f32,
) {
    for (thruster, mut input, _, _, &ChildOf(parent)) in q_thruster.iter_mut() {
        if parent != ship {
            continue;
        }
        let target = allocation
            .iter()
            .position(|(e, _)| *e == thruster)
            .map_or(0.0, |i| throttles[i]);
        let next = spool(
            **input,
            target,
            settings.spool_up_rate,
            settings.spool_down_rate,
            dt,
        );
        if input.0 != next {
            input.0 = next;
        }
    }
}
