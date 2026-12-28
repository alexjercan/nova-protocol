//! Repeatable chance and even spreads.

use bevy::prelude::*;
use nova_protocol::prelude::*;

/// A repeatable number in `[0, 1)` for the pair `(n, lane)`: the drills' only
/// chance, so a second run does the same things.
pub fn dice(n: u32, lane: u32) -> f32 {
    let mut x = n
        .wrapping_mul(0x9E37_79B9)
        .wrapping_add(lane.wrapping_mul(0x85EB_CA6B))
        .wrapping_add(0x2545_F491);
    x ^= x >> 15;
    x = x.wrapping_mul(0x2C1B_3C6D);
    x ^= x >> 12;
    x = x.wrapping_mul(0x297A_2D39);
    x ^= x >> 15;
    (x >> 8) as f32 / (1u32 << 24) as f32
}

/// A repeatable direction for `n`.
pub fn dice_direction(n: u32) -> Vec3 {
    Vec3::new(
        dice(n, 1) * 2.0 - 1.0,
        dice(n, 2) * 2.0 - 1.0,
        dice(n, 3) * 2.0 - 1.0,
    )
    .normalize_or(Vec3::X)
}

/// Point `i` of `count` on a sphere of `radius`, evenly spread.
pub fn shell_point(i: u32, count: u32, radius: Meters) -> Meters3 {
    let golden = std::f32::consts::PI * (3.0 - 5.0_f32.sqrt());
    let y = 1.0 - (i as f32 / (count.max(2) - 1) as f32) * 2.0;
    let ring = (1.0 - y * y).max(0.0).sqrt();
    let theta = golden * i as f32;
    Meters3(Vec3::new(theta.cos() * ring, y, theta.sin() * ring) * radius.get())
}

/// One of `list`, by the dice of `(n, lane)`.
pub fn pick<T>(list: &[T], n: u32, lane: u32) -> Option<&T> {
    list.get((dice(n, lane) * list.len() as f32) as usize)
}
