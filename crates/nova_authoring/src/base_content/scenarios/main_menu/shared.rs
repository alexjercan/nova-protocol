//! Shared stage builders for private main-menu backdrop scenarios.

use bevy::prelude::*;
use nova_events::prelude::*;
use nova_gameplay::prelude::ShipInventoryStock;
use nova_scenario::prelude::*;
use nova_ship::prelude::WellTargetType;

use crate::base_content::ships;

/// The body every backdrop is framed around, by the id an orbiter names to
/// orbit it.
const MENU_PLANETOID_ID: &str = "menu_planetoid";

/// The body the menu is framed around.
///
/// A TEMPERATE world, the most detailed type available: this is the game's
/// first frame, so the backdrop carries visible coastline and cloud. Every
/// other type is available to a backdrop that wants a different look.
///
/// 900 m of mean radius puts the surface at 945 m, within 0.5% of the 940.6 m
/// body the rock here published, so the orbiter's ring and the well the menu
/// ambience flies against are unchanged.
pub(super) fn backdrop_planetoid(mass: f32) -> ScenarioObjectConfig {
    ScenarioObjectConfig {
        base: BaseScenarioObjectConfig {
            id: MENU_PLANETOID_ID.to_string(),
            name: "Menu Planetoid".to_string(),
            position: Meters3::ZERO,
            rotation: Quat::IDENTITY,
        },
        kind: ScenarioObjectKind::Planet(PlanetConfig::new(
            MENU_PLANETOID_TYPE,
            Meters(900.0),
            MENU_PLANETOID_SEED,
            mass,
        )),
    }
}

/// The menu world's type (see [`backdrop_planetoid`]).
pub(super) const MENU_PLANETOID_TYPE: PlanetType = PlanetType::Temperate;
/// Draws deep sea broken by pale-sand shelves and green continents, under a
/// bright cap. Picked against the menu's own key light, which is strong enough
/// to wash a shallower draw out to olive.
pub(super) const MENU_PLANETOID_SEED: u32 = 7;

/// The backdrop camera contract: every backdrop poses its OWN camera with a
/// `SetCamera` in its OnStart (lint makes a poseless backdrop an Error).
/// The menu derives nothing - the authored position IS the framing, fully
/// deterministic. The reference pose is `(0, 570, 1920)` m looking at the
/// origin (a 4:3 window then sees ~+-1,060 m at origin depth, 16:9 ~+-1,410);
/// a 4:3 half-width is ~0.55 x the camera's distance, so pull further back for
/// a wider stage.
///
/// The pose is an AUDIO decision as well as a framing one. A backdrop has no
/// player ship, so it is heard from the camera, and each sound category has
/// its own reach (`SoundCategoryType` in `nova_sound`: 2.5 km for a hit, 3 km
/// for a gun, 8 km for a blast), so an actor further out than that is mute
/// however good the shot is. The duel and the weave are framed inside the gun
/// reach for this reason: at 3,130 m the guns and the hits sit past it. The gauntlet and the
/// waystation did NOT: each is pinned by its own composition, and both say so
/// at their own `SetCamera`.
pub(super) fn backdrop_camera(position: Meters3) -> EventActionConfig {
    EventActionConfig::SetCamera(SetCameraActionConfig {
        blend: None,
        position,
        look_at: Meters3::ZERO,
    })
}

/// A small AI ship on the orbit directive around the backdrop planetoid -
/// the proven menu actor (the ORBIT autopilot plans its ring from the
/// well's runtime geometry). Never `SpaceshipController::Player`: the
/// spaceship input sets are LIVE in MainMenu (see menu_ambience's warning).
pub(super) fn backdrop_orbiter(
    id: &str,
    name: &str,
    position: Meters3,
    // The silhouette knob: `true` flies the light freighter with its solar
    // wings, `false` the narrow mining tug on its bow boom - a backdrop is
    // read at two kilometres, where width separates two hulls and detail
    // does not.
    cargo: bool,
) -> ScenarioObjectConfig {
    let hull = if cargo {
        ships::LIGHT_FREIGHTER_SHIP_ID
    } else {
        ships::MINING_TUG_SHIP_ID
    };
    ScenarioObjectConfig {
        base: BaseScenarioObjectConfig {
            id: id.to_string(),
            name: name.to_string(),
            position,
            rotation: Quat::IDENTITY,
        },
        kind: ScenarioObjectKind::Spaceship(SpaceshipConfig {
            allegiance: None,
            controller: SpaceshipController::AI(AIControllerConfig {
                orbit: Some(WellTargetType::Authored(MENU_PLANETOID_ID.to_string())),
                ..Default::default()
            }),
            design: ShipDesignSource::prototype(hull),
            look: ships::look(hull),
            lootable: false,
            inventory: ShipInventoryStock::new([]),
            credits: 2_000,
            ..Default::default()
        }),
    }
}

/// The shared backdrop rig: the standard three-point key/rim/fill, aimed at the
/// planetoid every menu scene frames, scaled to the backdrop's ~2 km stage.
///
/// Every backdrop carries one - deleting the engine's hardcoded key light made
/// lighting authored content, and a menu scene that authors none renders black.
pub(super) fn backdrop_rig(prefix: &str) -> ThreePointRig {
    ThreePointRig::around(prefix, Meters3::ZERO, 20.0)
}

/// A warm positional lamp just off the planetoid's limb: the falloff a
/// directional light cannot give, so near dressing reads brighter than far.
pub(super) fn planetoid_glow(id: &str) -> ScenarioObjectConfig {
    ScenarioObjectConfig {
        base: BaseScenarioObjectConfig {
            id: id.to_string(),
            name: "Planetoid Glow".to_string(),
            position: Meters3::new(-600.0, 200.0, 900.0),
            rotation: Quat::IDENTITY,
        },
        kind: ScenarioObjectKind::Light(LightConfig::Point {
            // Lumens at backdrop scale: the lamp sits ~1.1 km from the
            // planetoid and must still register against an 11000 lux key.
            intensity: 2_500_000.0,
            range: Meters(4_000.0),
            radius: Meters(120.0),
            color: Color::srgb(1.0, 0.82, 0.6),
            shadows: false,
        }),
    }
}

/// A static dressing beacon (label + warm little light). Below the orbit
/// plane and outside the planetoid's geometric radius, like everything
/// else in a backdrop.
pub(super) fn backdrop_beacon(
    id: &str,
    label: &str,
    position: Meters3,
    color: Color,
) -> ScenarioObjectConfig {
    ScenarioObjectConfig {
        base: BaseScenarioObjectConfig {
            id: id.to_string(),
            name: label.to_string(),
            position,
            rotation: Quat::IDENTITY,
        },
        kind: ScenarioObjectKind::Beacon(BeaconConfig {
            label: label.to_string(),
            radius: Meters(20.0),
            color,
            area_radius: None,
            lock_signature: None,
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The menu backdrop kept its geometry across the move to a planet.
    ///
    /// Same derivation as the belt bodies
    /// (`the_belt_planets_keep_the_body_radius_their_rocks_published`): the
    /// rock here published a 940.6 m body radius, and the menu orbiter is
    /// posed against that, not against the 200 m designation in its config.
    #[test]
    fn the_menu_world_keeps_the_body_radius_its_rock_published() {
        let object = backdrop_planetoid(30_000.0);
        let ScenarioObjectKind::Planet(planet) = &object.kind else {
            panic!("the menu backdrop must be a planet");
        };
        let drift = (planet.body_radius().0 - 940.6) / 940.6;
        assert!(
            drift.abs() < 0.01,
            "the menu world measures {:.1} m against the 940.6 m its rock \
             published ({:.1}% off)",
            planet.body_radius().0,
            drift * 100.0
        );
    }
}
