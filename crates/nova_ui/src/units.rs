//! Player-facing distance/speed formatting: the single policy for turning the
//! meters the domain already carries into the strings the HUD and the interface show.
//! Distance below 1000 m in integer meters (`840 m`), at/above in kilometers to
//! two decimals (`1.24 km`); speed and closing speed in m/s to one decimal
//! (`50.0 m/s`, `+200.0 m/s`).
//!
//! Nothing here converts. A [`Meters`] arrives in meters and leaves as a
//! string, so a readout cannot pick up a second factor of ten on the way to the
//! screen. Code holding a world-space Bevy or avian number crosses the seam
//! once, with [`Meters::from_engine`], and hands the result in.

use nova_events::units::prelude::*;

/// Distance threshold, in meters, at/above which [`distance`] switches from
/// integer meters to kilometers. Exactly `1000 m` reads as `1.00 km`.
pub const KM_THRESHOLD_M: Meters = Meters(1000.0);

/// Format a distance for a player-facing readout: integer meters below the
/// [`KM_THRESHOLD_M`], kilometers to two decimals at/above it.
///
/// ```
/// # use nova_ui::units::distance;
/// # use nova_events::prelude::Meters;
/// assert_eq!(distance(Meters(840.0)), "840 m");
/// assert_eq!(distance(Meters(1500.0)), "1.50 km");
/// ```
pub fn distance(meters: Meters) -> String {
    let meters = meters.get();
    // Switch on the ROUNDED meters, not the raw value, so the last half-meter
    // below the threshold reads `1.00 km` instead of printing a four-digit
    // `1000 m` the km branch exists to avoid.
    if meters.round() < KM_THRESHOLD_M.get() {
        format!("{meters:.0} m")
    } else {
        format!("{:.2} km", meters / KM_THRESHOLD_M.get())
    }
}

/// Format a speed as meters per second to one decimal.
///
/// ```
/// # use nova_ui::units::speed;
/// # use nova_events::prelude::MetersPerSecond;
/// assert_eq!(speed(MetersPerSecond(50.0)), "50.0 m/s");
/// ```
pub fn speed(speed: MetersPerSecond) -> String {
    format!("{:.1} m/s", speed.get())
}

/// Format a closing speed as signed meters per second to one decimal -
/// positive when the range is shrinking (approaching).
///
/// ```
/// # use nova_ui::units::closing_speed;
/// # use nova_events::prelude::MetersPerSecond;
/// assert_eq!(closing_speed(MetersPerSecond(200.0)), "+200.0 m/s");
/// assert_eq!(closing_speed(MetersPerSecond(-32.1)), "-32.1 m/s");
/// ```
pub fn closing_speed(closing: MetersPerSecond) -> String {
    format!("{:+.1} m/s", closing.get())
}
