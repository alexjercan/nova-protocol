//! The things a scenario can place in the world - asteroids, beacons, lights,
//! spaceships, trigger areas - one module each.
//!
//! Each submodule owns its authored config, its spawn bundle and its plugin;
//! [`ScenarioObjectsPlugin`] adds them all and is the only registration point.
//!
//! Touch this module when adding a new kind of authored world object.

/// Anchor scenario object: an invisible authored point publishing a
/// deterministic gravity well (camera framing, orbit targets) with no body.
pub mod anchor;
/// Scenario trigger areas: sensor volumes that fire `OnEnter`/`OnExit` events.
pub mod area;
/// Asteroid scenario object: mobile noise-generated rocks that feel gravity wells.
pub mod asteroid;
/// The faceted rock: its facets, and the paint of its skin and its holes.
pub mod asteroid_body;
/// The signed field behind a carvable rock, and the remesh that follows a hit.
pub mod asteroid_carve;
/// The chips a carve throws off a rock.
pub mod asteroid_impact;
/// What a rock is made of, and the palette and noise knobs that makes it wear.
pub mod asteroid_kind;
/// Angular-size LOD, lazy Near meshing, and shared Far pool for asteroids.
pub mod asteroid_lod;
/// The solid under a rock's facets, and the surface a carve leaves of it.
mod asteroid_solid;
/// How a rock is shaded (face paint or triplanar image) and how its
/// silhouette is shaped (`RockHeight`).
pub mod asteroid_surface;
pub mod beacon;
/// Cloud scenario object: faceted dust or gas that hides ships and stops nothing.
pub mod cloud;
/// The player's fleet: hired escorts that follow the player ship.
pub mod fleet;
/// Decorative ice field scenario object built on the shared scatter primitive.
pub mod ice_field;
/// Light scenario object: the authored directional and point lights a scene
/// lights itself with.
pub mod light;
/// The player's hulls a station parks at its docking ports.
pub mod parked_hulls;
/// The authored planet OBJECT: the components a spawned world carries, the
/// gravity well it becomes, and the plugin that draws it.
pub mod planet;
/// The shared seeded planet visual and its render pipeline.
mod planet_gas;
/// Angular-size LOD for planet body meshes.
pub mod planet_lod;
mod planet_ring;
pub mod planet_surface;
mod planet_terrain;
/// What KIND of world a planetoid is: the authored types, the biomes each may
/// draw from, and the seeded draw that turns one into the other.
pub mod planet_type;
/// Minimum-fit restoration of an existing authored hull.
pub mod refurbishment;
/// Shared GPU-batched non-physics decorative scatter (ice fields, planet rings).
pub mod scatter;
/// The SHIP DESIGN content kind: an assembled section list authored once and
/// spawned by id.
pub mod ship_design;
/// Spaceship scenario object: player/AI ships built from a section list.
pub mod spaceship;
/// The START ROLE content kind: one New Game start, a hull and a kit.
pub mod start_role;
/// The STATION content kind and object: a parked hull with a docking port,
/// authored once and spawned by id.
pub mod station;
/// The Switch that hands the player's control to another hull of its own.
pub mod switch;

/// Every scenario object submodule's prelude plus `ScenarioObjectsPlugin`.
pub mod prelude {
    pub use super::{
        anchor::prelude::*, area::prelude::*, asteroid::prelude::*, asteroid_body::prelude::*,
        asteroid_carve::prelude::*, asteroid_impact::prelude::*, asteroid_kind::prelude::*,
        asteroid_lod::prelude::*, asteroid_surface::prelude::*, beacon::prelude::*,
        cloud::prelude::*, fleet::prelude::*, ice_field::prelude::*, light::prelude::*,
        parked_hulls::prelude::*, planet::prelude::*, planet_lod::prelude::*,
        planet_surface::prelude::*, planet_type::prelude::*, refurbishment::prelude::*,
        scatter::prelude::*, ship_design::prelude::*, spaceship::prelude::*,
        start_role::prelude::*, station::prelude::*, switch::prelude::*, ScenarioObjectsPlugin,
    };
}

use bevy::prelude::*;

/// Aggregates the scenario-object plugins (asteroid, spaceship, area, beacon,
/// light) into one group. `render` is threaded to the
/// render-bearing members so headless tools can spawn objects without their
/// visuals.
/// Adds each object type's own plugin (see [`asteroid::AsteroidPlugin`],
/// [`spaceship::SpaceshipPlugin`], [`area::ScenarioAreaPlugin`],
/// [`beacon::BeaconPlugin`], [`light::LightPlugin`]) at build time.
pub struct ScenarioObjectsPlugin {
    /// Whether the render-bearing object plugins spawn their visuals (false for headless tools).
    pub render: bool,
}

impl Plugin for ScenarioObjectsPlugin {
    fn build(&self, app: &mut App) {
        trace!("ScenarioObjectsPlugin: build");

        // The merge replaces it with the loaded roles, and `SpawnStartRole`
        // reads both. They have no systems, so they have no plugin of their
        // own.
        app.init_resource::<start_role::GameStartRoles>();
        app.init_resource::<start_role::OwnedHullIdAllocator>();
        app.add_plugins(anchor::AnchorPlugin);
        app.add_plugins(asteroid::AsteroidPlugin {
            render: self.render,
        });
        app.add_plugins(asteroid_carve::AsteroidCarvePlugin);
        app.add_plugins(asteroid_impact::AsteroidImpactPlugin {
            render: self.render,
        });
        app.register_type::<ice_field::IceFieldMarker>();
        app.register_type::<ice_field::IceFieldConfig>();
        app.register_type::<cloud::CloudConfig>();
        app.register_type::<scatter::ScatterVolume>();
        app.add_plugins(scatter::DecorativeScatterPlugin {
            render: self.render,
        });
        app.add_plugins(planet::PlanetPlugin {
            render: self.render,
        });
        app.add_plugins(spaceship::SpaceshipPlugin);
        app.add_plugins(switch::SwitchPlugin);
        app.add_plugins(parked_hulls::ParkedHullsPlugin);
        app.add_plugins(fleet::FleetPlugin);
        app.add_plugins(area::ScenarioAreaPlugin);
        app.add_plugins(beacon::BeaconPlugin {
            render: self.render,
        });
        app.add_plugins(cloud::CloudPlugin {
            render: self.render,
        });
        app.add_plugins(light::LightPlugin {
            render: self.render,
        });
    }
}
