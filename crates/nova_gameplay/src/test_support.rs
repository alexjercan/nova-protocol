//! The crate's headless avian test app, behind the `test-support` feature.
//!
//! The avian-free halves of nova's pipelines are unit-tested directly in their
//! own modules (driving `ConnectedTo` / `HealthApplyDamage` by hand). These
//! helpers cover the other half - anything whose inputs are physics-driven
//! (collision and blast damage, ship graph publication, the flight controller,
//! the turret and torpedo sections) and
//! so needs a real avian world to produce `ColliderOf` links and
//! `ComputedMass`.
//!
//! Behind a FEATURE, not `#[cfg(test)]`: a `cfg(test)` module is invisible
//! across a crate boundary, and the crates split out of `nova_gameplay` test
//! against this same harness. The feature keeps avian's test wiring out of
//! every release build, which a plain `pub` would not.

use core::time::Duration;

use avian3d::prelude::*;
use bevy::{prelude::*, time::TimeUpdateStrategy};

use crate::integrity::NovaIntegrityPlugin;

/// A headless avian app wired with the full integrity pipeline.
///
/// Mirrors avian's own test harness (`MinimalPlugins` + `TransformPlugin` + `AssetPlugin` +
/// `MeshPlugin` + `PhysicsPlugins`); `MeshPlugin` is required because nova enables avian's
/// `collider-from-mesh` feature, whose collider backend reads `AssetEvent<Mesh>` and panics
/// on a `Messages<AssetEvent<Mesh>>` that was never initialized. A fixed manual timestep
/// makes stepping deterministic, and gravity is zeroed so a body stays exactly where the
/// test puts it.
pub fn integrity_physics_app() -> App {
    let mut app = unfinished_integrity_physics_app();
    app.finish();
    app
}

/// The same harness without `finish()`, for tests that must add further
/// plugins first (the flight tests add the bcs PD controller); the caller
/// finishes the app itself.
pub fn unfinished_integrity_physics_app() -> App {
    unfinished_integrity_physics_app_with(PhysicsPlugins::default())
}

/// The same harness with a caller-supplied physics plugin group, for tests
/// that need a non-default physics setup (the projectile-hook tests register
/// `with_collision_hooks`, as `NovaGameplayPlugin` does).
pub fn unfinished_integrity_physics_app_with(physics: impl PluginGroup) -> App {
    let mut app = App::new();
    app.add_plugins((
        MinimalPlugins,
        TransformPlugin,
        bevy::asset::AssetPlugin::default(),
        bevy::mesh::MeshPlugin,
    ));
    app.add_plugins(physics);
    app.add_plugins(crate::contact_model::ContactModelPlugin);
    app.add_plugins(crate::position_carry::PositionCarryPlugin);
    // NovaIntegrityPlugin brings the health store with it.
    app.add_plugins(NovaIntegrityPlugin);
    app.insert_resource(Gravity(Vec3::ZERO));
    app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f32(
        1.0 / 60.0,
    )));
    app
}

/// Step the app enough times for avian to link colliders (`ColliderOf`) and finalize masses
/// (`ComputedMass`). A single update is not enough - mass is computed over the first few
/// steps, and reading it too early yields `NaN`.
pub fn settle(app: &mut App) {
    for _ in 0..4 {
        app.update();
    }
}

/// An item catalog with the base game's items and their base values, for
/// tests that move stock without merging content. Mirrors the base content
/// builder (`nova_authoring`'s `base_content::items`); a test that reads a
/// mass or a price reads it through this catalog, never as a literal.
pub fn test_items() -> crate::inventory::GameItems {
    use crate::inventory::{ItemCategoryType::*, *};
    let item = |id: &str, name: &str, category, mass_g, price_lot, ask_cr, bid_cr| ItemDesign {
        id: ItemDesignId::from(id),
        name: name.to_string(),
        about: format!("{name} for tests."),
        category,
        mass_g,
        price_lot,
        ask_cr,
        bid_cr,
    };
    let role = |role: ItemRoleType, name: &str, category, mass_g, price_lot, ask_cr, bid_cr| {
        item(role.id(), name, category, mass_g, price_lot, ask_cr, bid_cr)
    };
    GameItems::new([
        role(
            ItemRoleType::HullPlate,
            "Hull plate",
            Repair,
            10_000,
            1,
            40,
            30,
        ),
        role(ItemRoleType::PdcRound, "PDC round", Ammo, 200, 100, 10, 7),
        role(ItemRoleType::RailSlug, "Rail slug", Ammo, 20_000, 1, 40, 30),
        role(ItemRoleType::Torpedo, "Torpedo", Ammo, 150_000, 1, 400, 300),
        role(ItemRoleType::StoneOre, "Stone ore", Raw, 10_000, 1, 4, 3),
        role(ItemRoleType::IronOre, "Iron ore", Raw, 10_000, 1, 16, 12),
        role(ItemRoleType::WaterIce, "Water ice", Raw, 10_000, 1, 12, 9),
        role(ItemRoleType::CarbonOre, "Carbon ore", Raw, 10_000, 1, 8, 6),
        role(ItemRoleType::Rations, "Rations", Food, 2_000, 1, 8, 6),
        role(
            ItemRoleType::SalvagedParts,
            "Salvaged parts",
            Parts,
            25_000,
            1,
            120,
            90,
        ),
        role(ItemRoleType::Medkit, "Medkit", Repair, 2_000, 1, 60, 45),
        item("SectionPanel", "Section panel", Parts, 10_000, 1, 20, 15),
        item("FrameSpar", "Frame spar", Parts, 40_000, 1, 60, 45),
        item("ActuatorPack", "Actuator pack", Parts, 15_000, 1, 80, 60),
        item("TurretBody", "Turret body", Parts, 60_000, 1, 200, 150),
        item("TurretBarrel", "Turret barrel", Parts, 20_000, 1, 60, 45),
        item("DriveBell", "Drive bell", Parts, 80_000, 1, 160, 120),
        item(
            "FlightCore",
            "Flight computer core",
            Parts,
            10_000,
            1,
            400,
            300,
        ),
        item(
            "CapacitorBank",
            "Capacitor bank",
            Parts,
            40_000,
            1,
            240,
            180,
        ),
        item("TorpedoTube", "Torpedo tube", Parts, 80_000, 1, 240, 180),
        item(
            "DockingCollar",
            "Docking collar",
            Parts,
            80_000,
            1,
            200,
            150,
        ),
        item("AlloyPlate", "Alloy plate", Parts, 30_000, 1, 90, 68),
        item(
            "UnmarkedCores",
            "Unmarked cores",
            Contraband,
            10_000,
            1,
            300,
            240,
        ),
        item("RepairKit", "Repair kit", Repair, 20_000, 1, 120, 90),
    ])
}

/// Show every interface feature, as a generated world does, in a test app
/// that never runs the scenario loader. The loader inserts
/// [`InterfaceFeatures`](crate::interface_features::InterfaceFeatures) at
/// load; without it the interface does not open.
pub fn show_every_interface_feature(app: &mut App) {
    app.insert_resource(crate::interface_features::InterfaceFeatures::every());
}
