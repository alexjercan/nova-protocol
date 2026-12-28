//! The mass of a ship's cargo, as part of the ship's physics mass.
//!
//! avian weighs a ship from its section colliders. [`CargoMassPlugin`] adds
//! what the ship's [`ShipInventory`] carries as a point mass at the sections'
//! centre of mass: a loaded ship accelerates slower under the same thrust,
//! while its turn rate, its thrust balance and its centre of mass stay as the
//! sections give them.

use avian3d::{
    dynamics::rigid_body::mass_properties::{
        components::RecomputeMassProperties, MassPropertyHelper, MassPropertySystems,
    },
    prelude::*,
};
use bevy::prelude::*;

use crate::{
    inventory::{GameItems, ShipInventory},
    markers::SpaceshipRootMarker,
};

/// Grams in one unit of physics mass, which is one tonne.
const GRAMS_PER_MASS_UNIT: f64 = 1_000_000.0;

/// Adds each ship's cargo to its physics mass.
pub struct CargoMassPlugin;

impl Plugin for CargoMassPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<GameItems>();
        // After avian has queued the bodies to weigh and before it weighs
        // them, so new cargo and new sections count in the same step.
        app.add_systems(
            FixedPostUpdate,
            weigh_cargo
                .in_set(PhysicsSystems::Prepare)
                .after(MassPropertySystems::QueueRecomputation)
                .before(MassPropertySystems::UpdateComputedMassProperties),
        );
    }
}

/// On a ship whose [`Mass`] and [`CenterOfMass`] hold its cargo. An empty
/// ship has none of the three.
#[derive(Component, Clone, Copy, Debug)]
struct CargoMass;

/// Write each ship's cargo into the root's own mass, which avian adds to the
/// sections' mass, whenever the cargo or the sections change.
#[expect(
    clippy::type_complexity,
    reason = "the filter names each change that moves the cargo or its place"
)]
fn weigh_cargo(
    mut commands: Commands,
    items: Res<GameItems>,
    q_ships: Query<
        (Entity, &ShipInventory, Has<CargoMass>),
        (
            With<SpaceshipRootMarker>,
            With<RigidBody>,
            Or<(
                Changed<ShipInventory>,
                Changed<RigidBodyColliders>,
                With<RecomputeMassProperties>,
            )>,
        ),
    >,
    sections: MassPropertyHelper,
) {
    for (ship, inventory, weighed) in &q_ships {
        let grams = inventory.used_g(&items);
        if grams > 0 {
            let center = sections.descendants_mass_properties(ship).center_of_mass;
            commands.entity(ship).insert((
                CargoMass,
                Mass((grams as f64 / GRAMS_PER_MASS_UNIT) as f32),
                CenterOfMass(center),
                RecomputeMassProperties,
            ));
        } else if weighed {
            commands
                .entity(ship)
                .remove::<(CargoMass, Mass, CenterOfMass)>()
                .insert(RecomputeMassProperties);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        prelude::ItemDesignId,
        test_support::{settle, test_items, unfinished_integrity_physics_app},
    };

    /// The physics mass, centre of mass and inverse inertia of `ship`.
    fn weighed(app: &App, ship: Entity) -> (f32, Vec3, Mat3) {
        let ship = app.world().entity(ship);
        (
            ship.get::<ComputedMass>().unwrap().value(),
            ship.get::<ComputedCenterOfMass>().unwrap().0,
            ship.get::<ComputedAngularInertia>()
                .unwrap()
                .inverse()
                .to_mat3(),
        )
    }

    #[test]
    fn cargo_adds_its_mass_and_leaves_the_balance_and_the_turning_alone() {
        let mut app = unfinished_integrity_physics_app();
        app.add_plugins(CargoMassPlugin);
        app.finish();
        app.insert_resource(test_items());
        let ship = app
            .world_mut()
            .spawn((
                SpaceshipRootMarker,
                RigidBody::Dynamic,
                Transform::default(),
                ShipInventory::new(&test_items(), 1_000_000, []),
            ))
            .id();
        let mut sections = Vec::new();
        for z in [0.0, 1.0, 2.0] {
            sections.push(
                app.world_mut()
                    .spawn((
                        ChildOf(ship),
                        Transform::from_xyz(3.0, 0.0, z),
                        Collider::cuboid(1.0, 1.0, 1.0),
                        ColliderDensity(1.0),
                    ))
                    .id(),
            );
        }
        settle(&mut app);
        let empty = weighed(&app, ship);
        assert!(
            (empty.0 - 3.0).abs() < 1e-4,
            "three 1 t sections: {empty:?}"
        );

        let ore = ItemDesignId::from("base/IronOre");
        let grams = test_items().design(&ore).stack_mass_g(20);
        app.world_mut()
            .get_mut::<ShipInventory>(ship)
            .unwrap()
            .add(&test_items(), &ore, 20);
        settle(&mut app);
        let loaded = weighed(&app, ship);
        let cargo_t = grams as f32 / 1_000_000.0;
        assert!(cargo_t > 0.0);
        assert!((loaded.0 - empty.0 - cargo_t).abs() < 1e-4, "{loaded:?}");
        assert!(loaded.1.distance(empty.1) < 1e-4, "{loaded:?}");
        assert!(loaded.2.abs_diff_eq(empty.2, 1e-4), "{loaded:?}");

        app.world_mut().entity_mut(sections[2]).despawn();
        settle(&mut app);
        let cut = weighed(&app, ship);
        assert!((cut.0 - 2.0 - cargo_t).abs() < 1e-4, "{cut:?}");
        assert!(
            cut.1.distance(Vec3::new(3.0, 0.0, 0.5)) < 1e-4,
            "the cargo moves to the centre of the sections left: {cut:?}"
        );

        app.world_mut()
            .get_mut::<ShipInventory>(ship)
            .unwrap()
            .remove(&ore, 20);
        settle(&mut app);
        assert!((weighed(&app, ship).0 - 2.0).abs() < 1e-4);
    }
}
