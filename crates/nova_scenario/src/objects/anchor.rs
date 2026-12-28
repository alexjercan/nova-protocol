//! Anchor scenario object: an invisible authored point that satisfies
//! position-plus-radius contracts (the menu camera, orbit directives) without
//! spawning a body. It carries a [`GravityWell`] with an AUTHORED radius - so
//! anything reading well geometry sees a deterministic value instead of a
//! noise-mesh derivation - but no mesh, no collider, and no `BodyRadius`:
//! nothing can see it, hit it, or steer around it.

use avian3d::prelude::*;
use bevy::prelude::*;
use nova_events::prelude::*;
use nova_gameplay::prelude::*;

/// The anchor scenario object: `AnchorConfig` and `AnchorPlugin`.
pub mod prelude {
    pub use super::{
        anchor_scenario_object, AnchorBodyRadius, AnchorConfig, AnchorMarker, AnchorMass,
        AnchorPlugin,
    };
}

/// The scenario/modding RON surface for an anchor: the well geometry it
/// publishes and the optional pull. Passed to [`anchor_scenario_object`].
#[derive(Clone, Debug, Reflect)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct AnchorConfig {
    /// The well's published body radius. Authored, so every consumer (menu
    /// camera framing, orbit rings) sees the same value on every load.
    pub body_radius: Meters,
    /// Well STRENGTH: the gravitational parameter `mu`, same authoring unit as
    /// planet mass. `None` = an inert anchor: the well exists with zero
    /// strength, so it frames and anchors without pulling anything.
    ///
    /// A designer dial, not an SI mass. `mu` carries a length CUBED over a time
    /// squared, so it stays on the engine side with the integrator that spends
    /// it; the published figures derived from it - surface gravity, the sphere
    /// of influence - are the ones a creator reads, and those are SI.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub mass: Option<f32>,
}

/// Marks an anchor scenario object root.
#[derive(Component, Clone, Debug, Default, Reflect)]
#[reflect(Component)]
pub struct AnchorMarker;

/// The authored well radius in WORLD UNITS, consumed by `insert_anchor_well`:
/// the well itself is integrated in engine space beside avian.
#[derive(Component, Clone, Debug, Deref, Reflect)]
#[reflect(Component)]
pub struct AnchorBodyRadius(pub f32);

/// The authored mass (`None` = zero-strength), consumed by `insert_anchor_well`.
#[derive(Component, Clone, Debug, Deref, Reflect)]
#[reflect(Component)]
pub struct AnchorMass(pub Option<f32>);

/// Build the anchor bundle from an [`AnchorConfig`]: the marker plus the
/// authored well inputs. On rails like every well source - the force system
/// reads well positions through the physics transform, and an anchor that
/// could be shoved would drag its consumers with it.
pub fn anchor_scenario_object(config: AnchorConfig) -> impl Bundle {
    trace!("anchor_scenario_object: config {:?}", config);

    (
        AnchorMarker,
        EntityTypeName::new(ANCHOR_TYPE_NAME),
        AnchorBodyRadius(config.body_radius.to_engine()),
        AnchorMass(config.mass),
        RigidBody::Static,
    )
}

/// The invisible anchor scenario object: publishes a deterministic
/// [`GravityWell`] and nothing else. No render flag - there is nothing to
/// render.
pub struct AnchorPlugin;

impl Plugin for AnchorPlugin {
    fn build(&self, app: &mut App) {
        trace!("AnchorPlugin: build");

        app.register_type::<AnchorMarker>()
            .register_type::<AnchorBodyRadius>()
            .register_type::<AnchorMass>();
        app.add_observer(insert_anchor_well);
    }
}

/// Give each anchor its authored well. [`GravityWell::from_mass`] keeps the
/// same strength cap and SOI derivation as planet wells; a mass of `None`
/// authors `mu = 0` - a well that frames (radius, SOI = radius) but never
/// pulls.
fn insert_anchor_well(
    add: On<Add<AnchorMarker>>,
    mut commands: Commands,
    settings: Res<GravitySettings>,
    q_anchor: Query<(&AnchorBodyRadius, &AnchorMass), With<AnchorMarker>>,
) {
    let entity = add.entity;
    let Ok((body_radius, mass)) = q_anchor.get(entity) else {
        return;
    };

    commands.entity(entity).insert(GravityWell::from_mass(
        mass.unwrap_or(0.0),
        **body_radius,
        &settings,
    ));
}
