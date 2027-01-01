//! `ShipScan`: a ship sweeps the space around it with a fan of laser light.
//!
//! The action puts a [`ShipScan`] on the ship. It ages on the game clock, so a
//! pause holds it, and it leaves by itself. The scan decides nothing: a
//! scenario that waits for its result times that in its own sequence. A save
//! made in the middle of a scan does not keep it.

use bevy::prelude::*;
use nova_events::prelude::*;

use crate::prelude::*;

/// The longest time one scan may last, in seconds.
pub const SHIP_SCAN_SECONDS_MAX: f32 = 60.0;
/// The shortest time one sweep may take, in seconds. A faster one is a flash.
pub const SHIP_SCAN_SWEEP_SECONDS_MIN: f32 = 1.0;

/// Sweep the space in front of a ship with a fan of laser light. What the light
/// hits glows along the line of the fan. RON: `ShipScan((ship: "player",
/// seconds: 12.0, sweeps: 3, target: Some("wreck"), color: Srgba((red: 0.2,
/// green: 0.9, blue: 1.0, alpha: 1.0))))`.
#[derive(Clone, Debug, PartialEq, Reflect)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct ShipScanActionConfig {
    /// The scoped ship that scans.
    #[reflect(@Names::Object)]
    pub ship: String,
    /// How long the scan lasts.
    pub seconds: f32,
    /// How many times the fan crosses everything ahead of the ship.
    pub sweeps: u32,
    /// The object the scan finds. One more sweep, a narrow one, goes over it
    /// at the end.
    #[reflect(@Names::Object)]
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub target: Option<String>,
    /// The color of the light.
    pub color: Color,
}

impl ShipScanActionConfig {
    /// How long one sweep takes. Every sweep of a scan takes the same time.
    #[expect(clippy::cast_precision_loss, reason = "a small count")]
    fn sweep_seconds(&self) -> f32 {
        self.seconds / (self.sweeps + u32::from(self.target.is_some())) as f32
    }

    /// Why the scan cannot run, if it cannot. The lint reads this, and the load
    /// refuses what the lint refuses.
    pub fn fault(&self) -> Option<String> {
        if !(self.seconds > 0.0 && self.seconds <= SHIP_SCAN_SECONDS_MAX) {
            return Some(format!(
                "must last more than 0 and at most {SHIP_SCAN_SECONDS_MAX} seconds, got {}",
                self.seconds
            ));
        }
        if self.sweeps == 0 {
            return Some("needs at least 1 sweep".to_string());
        }
        let sweep = self.sweep_seconds();
        (sweep < SHIP_SCAN_SWEEP_SECONDS_MIN).then(|| {
            format!(
                "gives each sweep {sweep:.1} seconds; less than {SHIP_SCAN_SWEEP_SECONDS_MIN} is \
                 a flash"
            )
        })
    }
}

/// A scan that runs, on the ship that scans.
#[derive(Component, Clone, Debug)]
pub struct ShipScan {
    /// Seconds since it started.
    pub age: f32,
    /// How long it lasts.
    pub seconds: f32,
    /// How long one sweep takes.
    pub sweep_seconds: f32,
    /// How many wide sweeps it makes.
    pub sweeps: u32,
    /// What the last, narrow sweep goes over.
    pub target: Option<Entity>,
    /// The color of the light.
    pub color: Color,
}

impl EventAction<NovaEventWorld> for ShipScanActionConfig {
    fn action(&self, world: &mut NovaEventWorld, _: &GameEventInfo) {
        let config = self.clone();
        debug!("ShipScan: '{}' for {}s", config.ship, config.seconds);
        world.push_command(move |commands| {
            commands.queue(move |world: &mut World| {
                let Some(ship) = scoped_ship(world, &config.ship) else {
                    warn!("ShipScan: no scoped ship with id '{}'", config.ship);
                    return;
                };
                let target = config.target.as_ref().and_then(|id| {
                    let found = scoped_entity(world, id);
                    if found.is_none() {
                        warn!("ShipScan: no scoped object with id '{id}'");
                    }
                    found
                });
                world.entity_mut(ship).insert(ShipScan {
                    age: 0.0,
                    seconds: config.seconds,
                    sweep_seconds: config.sweep_seconds(),
                    sweeps: config.sweeps,
                    target,
                    color: config.color,
                });
            });
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scan() -> ShipScanActionConfig {
        ShipScanActionConfig {
            ship: "player".to_string(),
            seconds: 12.0,
            sweeps: 3,
            target: Some("wreck".to_string()),
            color: Color::srgb(0.2, 0.9, 1.0),
        }
    }

    #[test]
    fn a_scan_outside_its_bounds_is_a_fault() {
        assert_eq!(scan().fault(), None);
        for seconds in [0.0, -1.0, 61.0, f32::NAN, f32::INFINITY] {
            assert!(
                ShipScanActionConfig { seconds, ..scan() }.fault().is_some(),
                "{seconds} seconds"
            );
        }
        for sweeps in [0, 12] {
            assert!(
                ShipScanActionConfig { sweeps, ..scan() }.fault().is_some(),
                "{sweeps} sweeps: the one over the target counts too"
            );
        }
    }

    #[cfg(feature = "serde")]
    #[test]
    fn a_scan_round_trips_through_authored_ron() {
        let text = ron::to_string(&EventActionConfig::ShipScan(scan())).unwrap();
        let EventActionConfig::ShipScan(read) = ron::from_str(&text).unwrap() else {
            panic!("ShipScan variant");
        };
        assert_eq!(read, scan());
    }
}
